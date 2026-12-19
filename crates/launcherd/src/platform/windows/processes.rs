//! `AppProcesses` for Windows (plan §3.6, §4.3, §4.5; spike 0.5).
//!
//! - **Programs** start suspended, join a job object with
//!   `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`, then run, so every child (browser
//!   renderers, Electron helpers, a launcher's game) is in the tree from the
//!   first instruction, and the tree ends if the daemon dies.
//! - **Shortcuts** (`.lnk`, `.url`) open through `ShellExecuteExW`; the process
//!   it reports, if any, joins the job. Their window may belong to another
//!   process; `fullscreen.rs` matches it by being new.
//! - **Store apps** (`shell:AppsFolder\<AUMID>`) start through
//!   `IApplicationActivationManager`, which works without Explorer. The
//!   activated process is tracked by its handle.
//! - **Browser hand-over** (plan §4.3): a browser process outside the job whose
//!   command line names the app's profile folder counts as part of the tree.
//!
//! Launch-and-fullscreen agent.
#![allow(unsafe_code)] // Win32 process and job calls; each block has a SAFETY comment.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::c_void;
use std::path::Path;

use windows_sys::Wdk::System::Threading::{NtQueryInformationProcess, ProcessCommandLineInformation};
use windows_sys::Win32::Foundation::{
    CloseHandle, HANDLE, INVALID_HANDLE_VALUE, STILL_ACTIVE, UNICODE_STRING, WAIT_EVENT, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::System::Com::{
    CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_BASIC_PROCESS_ID_LIST,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectBasicProcessIdList, JobObjectExtendedLimitInformation,
    QueryInformationJobObject, SetInformationJobObject, TerminateJobObject,
};
use windows_sys::Win32::System::Threading::{
    CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessW, GetExitCodeProcess, GetProcessId, OpenProcess,
    PROCESS_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, ResumeThread,
    STARTUPINFOW, TerminateProcess, WaitForSingleObject,
};
use windows_sys::Win32::UI::Shell::{
    ApplicationActivationManager, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
    ShellExecuteExW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows_sys::core::GUID;

use crate::platform::AppProcesses;
use crate::platform::windows::window_list::process_path;
use crate::supervisor::STORE_APP_PREFIX;

/// IID of `IApplicationActivationManager` (shobjidl_core.h).
const IID_APPLICATION_ACTIVATION_MANAGER: GUID = GUID::from_u128(0x2e941141_7f97_4756_ba1d_9decde894a3d);

/// The start of `IApplicationActivationManager`'s vtable (IUnknown, then
/// ActivateApplication); windows-sys has no COM interfaces, so it is spelled out.
#[repr(C)]
struct ActivationVtbl {
    query_interface: usize,
    add_ref: usize,
    release: unsafe extern "system" fn(this: *mut c_void) -> u32,
    activate_application: unsafe extern "system" fn(
        this: *mut c_void,
        app_user_model_id: *const u16,
        arguments: *const u16,
        options: u32,
        process_id: *mut u32,
    ) -> windows_sys::core::HRESULT,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// One argument quoted the way `CommandLineToArgvW` and the C runtime read it.
fn quote(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '\n', '"']) {
        return arg.to_string();
    }
    let mut out = String::from("\"");
    let mut backslashes = 0;
    for c in arg.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                out.extend(std::iter::repeat_n('\\', backslashes));
                out.push(c);
                backslashes = 0;
            }
        }
    }
    out.extend(std::iter::repeat_n('\\', backslashes * 2));
    out.push('"');
    out
}

pub(crate) fn command_line(program: &str, args: &[String]) -> String {
    std::iter::once(quote(program)).chain(args.iter().map(|a| quote(a))).collect::<Vec<_>>().join(" ")
}

/// The profile folder a browser was given, lower-case with `\` separators and
/// no trailing one: `--user-data-dir=<dir>` (Chromium) or `-profile <dir>` (Firefox).
pub(crate) fn profile_marker(args: &[String]) -> Option<String> {
    let folder = |d: &str| d.replace('/', "\\").trim_end_matches('\\').to_lowercase();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if let Some(dir) = a.strip_prefix("--user-data-dir=") {
            return Some(folder(dir));
        }
        if a == "-profile" {
            return it.next().map(|d| folder(d));
        }
    }
    None
}

/// A command line split into arguments the way the C runtime reads it (the
/// reverse of [`quote`]).
fn split_command_line(line: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut chars = line.chars().peekable();
    loop {
        while chars.next_if(|c| *c == ' ' || *c == '\t').is_some() {}
        if chars.peek().is_none() {
            return args;
        }
        let (mut arg, mut quoted) = (String::new(), false);
        while let Some(&c) = chars.peek() {
            if !quoted && (c == ' ' || c == '\t') {
                break;
            }
            chars.next();
            match c {
                '\\' => {
                    let mut n = 1;
                    while chars.next_if_eq(&'\\').is_some() {
                        n += 1;
                    }
                    if chars.peek() == Some(&'"') {
                        arg.extend(std::iter::repeat_n('\\', n / 2));
                        if n % 2 == 1 {
                            chars.next();
                            arg.push('"');
                        }
                    } else {
                        arg.extend(std::iter::repeat_n('\\', n));
                    }
                }
                '"' if quoted && chars.next_if_eq(&'"').is_some() => arg.push('"'),
                '"' => quoted = !quoted,
                _ => arg.push(c),
            }
        }
        args.push(arg);
    }
}

/// The profile folder another process's command line names, as [`profile_marker`] gives it.
fn command_line_profile(line: &str) -> Option<String> {
    profile_marker(&split_command_line(line))
}

struct Tree {
    job: HANDLE,
    /// The started (or activated) process; null when a shortcut handed over.
    main: HANDLE,
    /// Browser executable name and profile folder, for the hand-over match.
    profile: Option<(String, String)>,
    /// A game: the folder its programs run from, lower case, ending in `\`.
    /// Nothing else is tracked then (the store started it).
    folder: Option<String>,
    killed: bool,
    /// Seen with nothing left (no job process, main ended, no browser on the
    /// profile): the browser was closed. Nothing can come back on that profile
    /// unless Tenfoot starts the app again (a new tree), so it is not looked
    /// for again: an idle home takes no process snapshots for closed apps.
    ended: Cell<bool>,
}

impl Tree {
    fn close_handles(&mut self) {
        // SAFETY: both handles are owned by this tree and closed once (then nulled).
        unsafe {
            if !self.main.is_null() {
                CloseHandle(self.main);
                self.main = std::ptr::null_mut();
            }
            if !self.job.is_null() {
                // Ends anything left in the job (KILL_ON_JOB_CLOSE).
                CloseHandle(self.job);
                self.job = std::ptr::null_mut();
            }
        }
    }
}

/// `ResumeThread`'s answer: the thread's earlier suspend count, or `u32::MAX`
/// when it failed (the program then never starts).
fn resume_failed(previous_count: u32) -> bool {
    previous_count == u32::MAX
}

/// Whether a process still runs, or its exit code (`None`: not readable).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ProcessState {
    Running,
    Ended(Option<i32>),
}

/// A zero-timeout wait on the handle decides whether the process ended: a
/// program may end with code 259, which is also `STILL_ACTIVE`. Only when the
/// wait itself fails does the exit code decide.
fn process_state(wait: WAIT_EVENT, code: Option<u32>) -> ProcessState {
    match wait {
        WAIT_OBJECT_0 => ProcessState::Ended(code.map(|c| c as i32)),
        WAIT_TIMEOUT => ProcessState::Running,
        _ => match code {
            Some(c) if c != STILL_ACTIVE as u32 => ProcessState::Ended(Some(c as i32)),
            _ => ProcessState::Running,
        },
    }
}

fn state_of(process: HANDLE) -> Option<ProcessState> {
    if process.is_null() {
        return None;
    }
    let mut code = 0u32;
    // SAFETY: a process handle owned by a tree (opened with SYNCHRONIZE or
    // full access); the wait returns at once, and the call writes one u32.
    let (wait, ok) = unsafe { (WaitForSingleObject(process, 0), GetExitCodeProcess(process, &mut code)) };
    Some(process_state(wait, (ok != 0).then_some(code)))
}

fn alive(process: HANDLE) -> bool {
    state_of(process) == Some(ProcessState::Running)
}

fn exit_code_of(process: HANDLE) -> Option<i32> {
    match state_of(process) {
        Some(ProcessState::Ended(code)) => code,
        _ => None,
    }
}

fn job_pids(job: HANDLE) -> BTreeSet<u32> {
    if job.is_null() {
        return BTreeSet::new();
    }
    // Header (two u32 = one usize) plus up to 1023 IDs.
    let mut buf = vec![0usize; 1024];
    // SAFETY: the buffer is large enough for the header and the IDs Windows
    // reports, and its byte size is passed; Windows fills the struct in place.
    unsafe {
        let ok = QueryInformationJobObject(
            job,
            JobObjectBasicProcessIdList,
            buf.as_mut_ptr().cast(),
            (buf.len() * std::mem::size_of::<usize>()) as u32,
            std::ptr::null_mut(),
        );
        if ok == 0 {
            return BTreeSet::new();
        }
        let list = &*(buf.as_ptr() as *const JOBOBJECT_BASIC_PROCESS_ID_LIST);
        let n = (list.NumberOfProcessIdsInList as usize).min(buf.len() - 1);
        let ids = std::slice::from_raw_parts(list.ProcessIdList.as_ptr(), n);
        ids.iter().map(|&p| p as u32).collect()
    }
}

/// Every process: (PID, lower-case executable name).
fn all_processes() -> Vec<(u32, String)> {
    let mut out = Vec::new();
    // SAFETY: the snapshot handle is closed at the end; PROCESSENTRY32W is plain
    // data with dwSize set as the API requires.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE || snap.is_null() {
            return out;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snap, &mut entry) != 0;
        while more {
            let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
            out.push((entry.th32ProcessID, String::from_utf16_lossy(&entry.szExeFile[..len]).to_ascii_lowercase()));
            more = Process32NextW(snap, &mut entry) != 0;
        }
        CloseHandle(snap);
    }
    out
}

/// Another process's command line (Windows 8.1 and later).
fn command_line_of(pid: u32) -> Option<String> {
    // SAFETY: the process handle is opened and closed here. The first call
    // reports the size; the second fills a buffer of that size, which starts
    // with a UNICODE_STRING pointing into the same buffer.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let mut needed = 0u32;
        NtQueryInformationProcess(process, ProcessCommandLineInformation, std::ptr::null_mut(), 0, &mut needed);
        let mut result = None;
        if needed as usize >= std::mem::size_of::<UNICODE_STRING>() && needed < 1 << 20 {
            let mut buf = vec![0usize; (needed as usize).div_ceil(std::mem::size_of::<usize>())];
            let status = NtQueryInformationProcess(
                process,
                ProcessCommandLineInformation,
                buf.as_mut_ptr().cast(),
                needed,
                &mut needed,
            );
            if status >= 0 {
                let s = &*(buf.as_ptr() as *const UNICODE_STRING);
                if !s.Buffer.is_null() {
                    let text = std::slice::from_raw_parts(s.Buffer, s.Length as usize / 2);
                    result = Some(String::from_utf16_lossy(text));
                }
            }
        }
        CloseHandle(process);
        result
    }
}

/// A folder as the start of the paths in it. `None` for a drive or a folder
/// right on it: too much would be the game's.
fn folder_prefix(folder: &Path) -> Option<String> {
    let text = folder.to_string_lossy().replace('/', "\\").to_lowercase();
    let text = text.trim_end_matches('\\');
    (folder.is_absolute() && folder.components().count() > 3).then(|| format!("{text}\\"))
}

/// Opens an address with the program Windows has for it. Its process is left alone.
fn open_address(address: &str) -> Result<(), String> {
    let (file, verb) = (wide(address), wide("open"));
    // SAFETY: SHELLEXECUTEINFOW is plain data with cbSize set; the strings
    // live until the call returns. No process handle is asked for.
    unsafe {
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC;
        info.lpVerb = verb.as_ptr();
        info.lpFile = file.as_ptr();
        info.nShow = SW_SHOWNORMAL;
        if ShellExecuteExW(&mut info) == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
    }
    Ok(())
}

pub struct WinProcesses {
    trees: BTreeMap<String, Tree>,
    /// PID to the profile folder its command line names, if any.
    profile_cache: RefCell<BTreeMap<u32, Option<String>>>,
    /// PID to its program's path, so a game's folder costs one look per process.
    path_cache: RefCell<BTreeMap<u32, Option<String>>>,
    /// Process snapshots taken, for the test that an idle home takes none.
    snapshots: Cell<u32>,
}

impl Default for WinProcesses {
    fn default() -> Self {
        WinProcesses::new()
    }
}

impl WinProcesses {
    pub fn new() -> WinProcesses {
        // SAFETY: COM for this thread (shortcuts and Store activation need it);
        // a second call on the same thread is harmless.
        unsafe { CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32) };
        WinProcesses {
            trees: BTreeMap::new(),
            profile_cache: RefCell::new(BTreeMap::new()),
            path_cache: RefCell::new(BTreeMap::new()),
            snapshots: Cell::new(0),
        }
    }

    fn new_job() -> Result<HANDLE, String> {
        // SAFETY: creates a job owned by the caller; the limits struct is plain
        // data passed with its size.
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return Err("Windows could not create a job object".into());
            }
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            Ok(job)
        }
    }

    fn start_program(job: HANDLE, program: &Path, args: &[String], dir: Option<&Path>) -> Result<HANDLE, String> {
        let mut line = wide(&command_line(&program.to_string_lossy(), args));
        let dir_w = dir.map(|d| wide(&d.to_string_lossy()));
        // SAFETY: `line` is a mutable NUL-terminated buffer as CreateProcessW
        // requires; STARTUPINFOW is plain data with cb set. The thread handle is
        // resumed and closed here; the process handle is returned to the owner,
        // or, when the thread cannot be resumed, ended and closed here.
        unsafe {
            let mut si: STARTUPINFOW = std::mem::zeroed();
            si.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
            let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
            let ok = CreateProcessW(
                std::ptr::null(),
                line.as_mut_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                0,
                CREATE_SUSPENDED | CREATE_UNICODE_ENVIRONMENT,
                std::ptr::null(),
                dir_w.as_ref().map_or(std::ptr::null(), |d| d.as_ptr()),
                &si,
                &mut pi,
            );
            if ok == 0 {
                return Err(format!("{}: {}", program.display(), std::io::Error::last_os_error()));
            }
            if AssignProcessToJobObject(job, pi.hProcess) == 0 {
                // Still run it; the tree is then only the main process.
                eprintln!("launcherd: could not put {} in a job object", program.display());
            }
            if resume_failed(ResumeThread(pi.hThread)) {
                // Still suspended: it would never run, yet count as started.
                let error = std::io::Error::last_os_error();
                TerminateProcess(pi.hProcess, 1);
                CloseHandle(pi.hThread);
                CloseHandle(pi.hProcess);
                return Err(format!("{}: {error}", program.display()));
            }
            CloseHandle(pi.hThread);
            Ok(pi.hProcess)
        }
    }

    fn open_shortcut(job: HANDLE, path: &Path) -> Result<HANDLE, String> {
        let file = wide(&path.to_string_lossy());
        let verb = wide("open");
        // SAFETY: SHELLEXECUTEINFOW is plain data with cbSize set; the strings
        // live until the call returns. A returned process handle is owned by the caller.
        unsafe {
            let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
            info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC;
            info.lpVerb = verb.as_ptr();
            info.lpFile = file.as_ptr();
            info.nShow = SW_SHOWNORMAL;
            if ShellExecuteExW(&mut info) == 0 {
                return Err(format!("{}: {}", path.display(), std::io::Error::last_os_error()));
            }
            if !info.hProcess.is_null() {
                AssignProcessToJobObject(job, info.hProcess);
            }
            Ok(info.hProcess)
        }
    }

    fn activate_store_app(job: HANDLE, aumid: &str) -> Result<HANDLE, String> {
        let id = wide(aumid);
        // SAFETY: standard COM activation: the object is created, used through
        // its vtable (layout per shobjidl_core.h) and released here. The process
        // handle that is opened is returned to the owner.
        unsafe {
            let mut object: *mut c_void = std::ptr::null_mut();
            let hr = CoCreateInstance(
                &ApplicationActivationManager,
                std::ptr::null_mut(),
                CLSCTX_LOCAL_SERVER,
                &IID_APPLICATION_ACTIVATION_MANAGER,
                &mut object,
            );
            if hr < 0 || object.is_null() {
                return Err(format!("Store apps cannot be started on this Windows (error {hr:#x})"));
            }
            let vtbl = *(object as *const *const ActivationVtbl);
            let mut pid = 0u32;
            let hr = ((*vtbl).activate_application)(object, id.as_ptr(), std::ptr::null(), 0, &mut pid);
            ((*vtbl).release)(object);
            if hr < 0 {
                return Err(format!("the Store app {aumid} did not start (error {hr:#x})"));
            }
            let process =
                OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, 0, pid);
            if !process.is_null() {
                // Packaged apps may refuse a second job; the handle still tracks them.
                AssignProcessToJobObject(job, process);
            }
            Ok(process)
        }
    }

    /// Every process, counted (one snapshot; shared by every tree in one look).
    fn snapshot(&self) -> Vec<(u32, String)> {
        self.snapshots.set(self.snapshots.get() + 1);
        all_processes()
    }

    /// Browser processes outside the job that were started with this profile.
    fn profile_pids(
        &self,
        processes: &[(u32, String)],
        exe: &str,
        marker: &str,
        in_job: &BTreeSet<u32>,
    ) -> BTreeSet<u32> {
        let mut cache = self.profile_cache.borrow_mut();
        let present: BTreeSet<u32> = processes.iter().map(|(p, _)| *p).collect();
        cache.retain(|pid, _| present.contains(pid));
        processes
            .iter()
            .filter(|(pid, name)| name == exe && !in_job.contains(pid))
            .filter(|(pid, _)| {
                // The whole folder: `news-edge` must not match `news-edge-kids-edge`.
                let folder =
                    cache.entry(*pid).or_insert_with(|| command_line_of(*pid).and_then(|l| command_line_profile(&l)));
                folder.as_deref() == Some(marker)
            })
            .map(|(pid, _)| *pid)
            .collect()
    }

    /// Processes whose program is inside `folder`.
    fn folder_pids(&self, processes: &[(u32, String)], folder: &str) -> BTreeSet<u32> {
        let mut cache = self.path_cache.borrow_mut();
        let present: BTreeSet<u32> = processes.iter().map(|(p, _)| *p).collect();
        cache.retain(|pid, _| present.contains(pid));
        let inside = |pid: &u32| {
            let path = cache.entry(*pid).or_insert_with(|| process_path(*pid));
            path.as_deref().is_some_and(|p| p.starts_with(folder))
        };
        present.into_iter().filter(inside).collect()
    }

    /// The tree's processes. A snapshot is taken (into `snapshot`, so one look
    /// over every tree shares it) only for a browser profile that is still
    /// looked for; a tree seen empty is marked ended.
    fn tree_pids(&self, tree: &Tree, snapshot: &mut Option<Vec<(u32, String)>>) -> BTreeSet<u32> {
        if let Some(folder) = &tree.folder {
            return self.folder_pids(snapshot.get_or_insert_with(|| self.snapshot()), folder);
        }
        let mut pids = job_pids(tree.job);
        let main_alive = alive(tree.main);
        if main_alive {
            // SAFETY: a live process handle owned by the tree.
            pids.insert(unsafe { GetProcessId(tree.main) });
        }
        if !tree.killed
            && !tree.ended.get()
            && let Some((exe, marker)) = &tree.profile
        {
            let processes = snapshot.get_or_insert_with(|| self.snapshot());
            let extra = self.profile_pids(processes, exe, marker, &pids);
            if extra.is_empty() && pids.is_empty() && !main_alive {
                tree.ended.set(true);
            }
            pids.extend(extra);
        }
        pids
    }
}

impl AppProcesses for WinProcesses {
    fn spawn(&mut self, app: &str, program: &Path, args: &[String], working_dir: Option<&Path>) -> Result<u32, String> {
        if let Some(mut old) = self.trees.remove(app) {
            old.close_handles();
        }
        let job = Self::new_job()?;
        let text = program.to_string_lossy();
        let lower = text.to_ascii_lowercase();
        let started = if let Some(aumid) = text.strip_prefix(STORE_APP_PREFIX) {
            Self::activate_store_app(job, aumid)
        } else if lower.ends_with(".lnk") || lower.ends_with(".url") {
            Self::open_shortcut(job, program)
        } else {
            Self::start_program(job, program, args, working_dir)
        };
        let main = match started {
            Ok(h) => h,
            Err(e) => {
                // SAFETY: the job was created above and is owned here.
                unsafe { CloseHandle(job) };
                return Err(e);
            }
        };
        let exe = program.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        let profile = profile_marker(args).map(|m| (exe, m));
        // SAFETY: GetProcessId accepts a null or live process handle.
        let pid = if main.is_null() { 0 } else { unsafe { GetProcessId(main) } };
        self.trees
            .insert(app.to_string(), Tree { job, main, profile, folder: None, killed: false, ended: Cell::new(false) });
        Ok(pid)
    }

    fn start_game(&mut self, app: &str, address: &str, folder: &Path) -> Result<(), String> {
        let folder = folder_prefix(folder).ok_or("its folder is not known")?;
        // No job and no handle: if Steam starts now, it is not Tenfoot's to end.
        open_address(address)?;
        if let Some(mut old) = self.trees.remove(app) {
            old.close_handles();
        }
        let (job, main) = (std::ptr::null_mut(), std::ptr::null_mut());
        let tree = Tree { job, main, profile: None, folder: Some(folder), killed: false, ended: Cell::new(false) };
        self.trees.insert(app.to_string(), tree);
        Ok(())
    }

    fn forget_game(&mut self, app: &str) {
        if self.trees.get(app).is_some_and(|t| t.folder.is_some()) {
            self.trees.remove(app);
        }
    }

    fn pids(&self, app: &str) -> BTreeSet<u32> {
        let Some(tree) = self.trees.get(app) else { return BTreeSet::new() };
        self.tree_pids(tree, &mut None)
    }

    fn exit_code(&self, app: &str) -> Option<i32> {
        self.trees.get(app).and_then(|t| exit_code_of(t.main))
    }

    fn kill_tree(&mut self, app: &str) {
        let outside: BTreeSet<u32> = {
            let Some(tree) = self.trees.get(app) else { return };
            match (&tree.folder, &tree.profile) {
                // Looked at afresh: Windows may have given a number to another program.
                (Some(folder), _) => {
                    let inside = |pid: &u32| process_path(*pid).is_some_and(|p| p.starts_with(folder.as_str()));
                    self.snapshot().into_iter().map(|(pid, _)| pid).filter(inside).collect()
                }
                (None, Some((exe, marker))) => self.profile_pids(&self.snapshot(), exe, marker, &job_pids(tree.job)),
                (None, None) => BTreeSet::new(),
            }
        };
        let Some(tree) = self.trees.get_mut(app) else { return };
        tree.killed = true;
        // SAFETY: the job and main handles are owned by the tree; the outside
        // browser processes carry this app's own profile folder, and a game's run
        // from its own install folder, so they are the app's.
        unsafe {
            if !tree.job.is_null() {
                TerminateJobObject(tree.job, 1);
            }
            if alive(tree.main) {
                TerminateProcess(tree.main, 1);
            }
            for pid in outside {
                let p = OpenProcess(PROCESS_TERMINATE, 0, pid);
                if !p.is_null() {
                    TerminateProcess(p, 1);
                    CloseHandle(p);
                }
            }
        }
    }

    fn running(&self) -> Vec<String> {
        // One snapshot at most for every tree, and none once the trees ended.
        let mut snapshot = None;
        self.trees
            .iter()
            .filter(|(_, tree)| !self.tree_pids(tree, &mut snapshot).is_empty())
            .map(|(a, _)| a.clone())
            .collect()
    }
}

impl Drop for WinProcesses {
    fn drop(&mut self) {
        for tree in self.trees.values_mut() {
            tree.close_handles();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Review 12 December (second), #1: the daemon asks which apps run every
    /// tick. Browser apps whose window was closed must not cost a process
    /// snapshot each time: one look shares one snapshot, and a tree seen with
    /// nothing left is not looked for again.
    #[test]
    fn closed_browser_apps_cost_no_snapshots_at_home() {
        let mut p = WinProcesses::new();
        for app in ["a", "b"] {
            let profile = Some(("tenfoot-no-such-browser.exe".to_string(), "tenfoot-test-profile".to_string()));
            let tree = Tree {
                job: std::ptr::null_mut(),
                main: std::ptr::null_mut(),
                profile,
                folder: None,
                killed: false,
                ended: Cell::new(false),
            };
            p.trees.insert(app.into(), tree);
        }
        assert!(p.running().is_empty());
        assert_eq!(p.snapshots.get(), 1, "two browser trees share one snapshot");
        assert!(p.running().is_empty());
        assert!(p.pids("a").is_empty());
        assert_eq!(p.snapshots.get(), 1, "ended trees are not looked for again");
    }

    #[test]
    fn a_games_folder_is_the_start_of_its_programs_paths() {
        let prefix = |p: &str| folder_prefix(Path::new(p));
        let half_life = prefix(r"D:\Steam/steamapps/common\Half-Life\");
        assert_eq!(half_life.as_deref(), Some(r"d:\steam\steamapps\common\half-life\"));
        // A neighbour with a longer name is another game.
        assert!(!r"d:\games\doom eternal\x.exe".starts_with(&prefix(r"D:\Games\Doom").unwrap()));
        for too_much in [r"C:\", r"C:\Games", "Doom", ""] {
            assert_eq!(prefix(too_much), None, "{too_much}");
        }
    }

    /// This test's own program stands in for a game.
    #[test]
    fn a_game_is_every_program_in_its_folder() {
        let mut p = WinProcesses::new();
        let folder = std::env::current_exe().unwrap().parent().unwrap().to_path_buf();
        let tree = |folder: &Path| Tree {
            job: std::ptr::null_mut(),
            main: std::ptr::null_mut(),
            profile: None,
            folder: folder_prefix(folder),
            killed: false,
            ended: Cell::new(false),
        };
        p.trees.insert("game".into(), tree(&folder));
        p.trees.insert("other".into(), tree(&folder.join("not-here")));
        assert!(p.pids("game").contains(&std::process::id()));
        assert!(p.pids("other").is_empty());
        assert_eq!(p.running(), ["game"]);
        p.forget_game("game");
        assert!(p.pids("game").is_empty());
    }

    #[test]
    fn quoting_follows_the_c_runtime_rules() {
        assert_eq!(quote("plain"), "plain");
        assert_eq!(quote(""), "\"\"");
        assert_eq!(quote("two words"), "\"two words\"");
        assert_eq!(quote(r#"say "hi""#), r#""say \"hi\"""#);
        assert_eq!(quote(r"C:\Program Files\"), r#""C:\Program Files\\""#);
        assert_eq!(
            command_line(r"C:\Program Files\app.exe", &["--user-data-dir=C:\\p q".into()]),
            r#""C:\Program Files\app.exe" "--user-data-dir=C:\p q""#
        );
        let args: Vec<String> =
            ["", "two words", r#"say "hi""#, r"C:\Program Files\", r"a\\b", "x"].map(String::from).into();
        assert_eq!(split_command_line(&command_line("app.exe", &args))[1..], args[..]);
    }

    #[test]
    fn profile_folders_are_found_in_both_browser_styles() {
        assert_eq!(
            profile_marker(&["--app=x".into(), "--user-data-dir=C:\\P\\YouTube-edge".into()]).as_deref(),
            Some("c:\\p\\youtube-edge")
        );
        assert_eq!(
            profile_marker(&["-profile".into(), "C:\\P\\ff".into(), "--kiosk".into()]).as_deref(),
            Some("c:\\p\\ff")
        );
        assert_eq!(profile_marker(&["--kiosk".into()]), None);
    }

    /// Audit 19 December, #3: a program that ends with code 259 (the value
    /// of STILL_ACTIVE) has ended; only the handle's wait can tell.
    #[test]
    fn an_exit_code_of_259_after_the_end_is_an_end() {
        let still_active = STILL_ACTIVE as u32;
        assert_eq!(process_state(WAIT_OBJECT_0, Some(still_active)), ProcessState::Ended(Some(259)));
        assert_eq!(process_state(WAIT_OBJECT_0, Some(0)), ProcessState::Ended(Some(0)));
        assert_eq!(process_state(WAIT_OBJECT_0, None), ProcessState::Ended(None));
        assert_eq!(process_state(WAIT_TIMEOUT, Some(still_active)), ProcessState::Running);
        // The wait failed (no SYNCHRONIZE right): the exit code is the guide.
        let failed = u32::MAX;
        assert_eq!(process_state(failed, Some(still_active)), ProcessState::Running);
        assert_eq!(process_state(failed, Some(3)), ProcessState::Ended(Some(3)));
        assert_eq!(process_state(failed, None), ProcessState::Running);
    }

    /// Audit 19 December, #2: a program whose first thread cannot be resumed
    /// never runs; its start is a failure, not a success.
    #[test]
    fn a_thread_that_cannot_be_resumed_is_a_failed_start() {
        assert!(resume_failed(u32::MAX));
        assert!(!resume_failed(1), "suspended once (CREATE_SUSPENDED), now running");
        assert!(!resume_failed(0));
    }

    /// Audit 19 December, #1: apps `news` and `news-edge-kids` have the
    /// profile folders `news-edge` and `news-edge-kids-edge`. Closing the first
    /// must not count (or end) the second's browser processes.
    #[test]
    fn a_profile_folder_matches_whole_not_as_the_start_of_another() {
        let ours = profile_marker(&["--user-data-dir=C:\\P\\news-edge".into()]).unwrap();
        let other = r#""C:\Edge\msedge.exe" --type=renderer "--user-data-dir=C:\P\news-edge-kids-edge" --x"#;
        assert_eq!(command_line_profile(other).as_deref(), Some(r"c:\p\news-edge-kids-edge"));
        assert_ne!(command_line_profile(other), Some(ours.clone()));
        for same in [
            r#""C:\Edge\msedge.exe" --type=gpu-process "--user-data-dir=C:\P\News-Edge" --y"#,
            r"C:\Edge\msedge.exe --user-data-dir=C:/P/news-edge\ --z",
        ] {
            assert_eq!(command_line_profile(same), Some(ours.clone()), "{same}");
        }
        let fox = r#""C:\FF\firefox.exe" -profile "C:\P\ff kids" --kiosk"#;
        assert_eq!(command_line_profile(fox).as_deref(), Some(r"c:\p\ff kids"));
        assert_eq!(command_line_profile(r#""C:\Edge\msedge.exe" --news-edge"#), None);
    }
}
