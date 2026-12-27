//! The Windows calls of the launcher window. Each unsafe block has a SAFETY
//! comment (CONTRIBUTING.md rule 9).

#![allow(unsafe_code)]

use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};

/// In a GUI-subsystem build, prints go to the console that started us, if any.
pub fn attach_parent_console() -> bool {
    // SAFETY: a plain call with a constant; it fails harmlessly when there is
    // no parent console (started by launcherd).
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) != 0 }
}

/// Asks Windows to trim this process's working set while the window is hidden
/// behind an app (the lightness budget). Pages come back as they are touched.
pub fn trim_working_set() {
    // SAFETY: GetCurrentProcess returns a pseudo-handle that needs no closing;
    // (usize::MAX, usize::MAX) is the documented "trim as far as possible"
    // request and changes no limits.
    let ok = unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };
    if ok == 0 {
        eprintln!("The memory of the hidden window was not trimmed.");
    }
}

/// Plays a WAV file from memory through the standard sound output.
pub fn play_wav(wav: &'static [u8]) -> bool {
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
    // SAFETY: with SND_MEMORY the pointer is a whole WAV file in memory, not a
    // name; `wav` is 'static, so it outlives the playing SND_ASYNC starts. No
    // module handle is needed.
    unsafe { PlaySoundW(wav.as_ptr().cast(), std::ptr::null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT) != 0 }
}

/// This process's working set and committed memory (private bytes).
pub fn memory() -> Option<(usize, usize)> {
    use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    let mut counters =
        PROCESS_MEMORY_COUNTERS { cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32, ..Default::default() };
    // SAFETY: the pseudo-handle needs no closing; `counters` is a live, writable
    // struct whose size is passed in `cb`, as the call requires.
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.cb) };
    (ok != 0).then_some((counters.WorkingSetSize, counters.PagefileUsage))
}

/// The process heap (where Rust's allocator and the Windows libraries put
/// their blocks): bytes in blocks in use, and bytes committed for it.
pub fn heap() -> Option<(usize, usize)> {
    use windows_sys::Win32::System::Memory::{GetProcessHeap, HEAP_SUMMARY, HeapSummary};
    // SAFETY: a plain call; the process heap exists for the process's life
    // and needs no closing.
    let heap = unsafe { GetProcessHeap() };
    if heap.is_null() {
        return None;
    }
    let mut summary = HEAP_SUMMARY { cb: std::mem::size_of::<HEAP_SUMMARY>() as u32, ..Default::default() };
    // SAFETY: `heap` is the valid process heap; `summary` is a live, writable
    // struct whose size is passed in `cb`, as the call requires; no flags.
    let ok = unsafe { HeapSummary(heap, 0, &mut summary) };
    (ok != 0).then_some((summary.cbAllocated, summary.cbCommitted))
}

/// Asks the heap manager to give the room of freed blocks back to Windows
/// (decommit it). The heap keeps that room committed for the next blocks; as
/// different screens, rows and text sizes come and go, it grows towards the
/// most the window ever held at once (docs/testing/soak.md). False if
/// Windows refused (before Windows 8.1).
pub fn release_heap() -> bool {
    use windows_sys::Win32::System::Memory::{HeapOptimizeResources, HeapSetInformation};
    use windows_sys::Win32::System::SystemServices::{
        HEAP_OPTIMIZE_RESOURCES_CURRENT_VERSION, HEAP_OPTIMIZE_RESOURCES_INFORMATION,
    };
    let info = HEAP_OPTIMIZE_RESOURCES_INFORMATION { Version: HEAP_OPTIMIZE_RESOURCES_CURRENT_VERSION, Flags: 0 };
    // SAFETY: a null heap handle asks for every heap of this process (the
    // documented form); `info` is a live struct of the type the information
    // class names, with its size.
    let ok = unsafe {
        HeapSetInformation(
            std::ptr::null_mut(),
            HeapOptimizeResources,
            (&raw const info).cast(),
            std::mem::size_of::<HEAP_OPTIMIZE_RESOURCES_INFORMATION>(),
        )
    };
    ok != 0
}

/// Caps the memory this process may commit (a Job object that holds only this
/// process; Windows closes it when the process ends). Changes nothing else on
/// the system. False if Windows refused.
#[cfg(feature = "shell-packs")]
pub fn cap_memory(bytes: usize) -> bool {
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_PROCESS_MEMORY,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
    };
    // SAFETY: no security attributes and no name (both may be null): a new,
    // unnamed job. The handle is kept open on purpose until the process ends.
    let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
    if job.is_null() {
        return false;
    }
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_PROCESS_MEMORY;
    limits.ProcessMemoryLimit = bytes;
    let size = std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32;
    // SAFETY: `job` is the valid handle created above; `limits` is a live
    // struct of the type the information class names, with its size.
    let set =
        unsafe { SetInformationJobObject(job, JobObjectExtendedLimitInformation, (&raw const limits).cast(), size) };
    // SAFETY: both handles are valid (ours, and the current-process pseudo-handle).
    set != 0 && unsafe { AssignProcessToJobObject(job, GetCurrentProcess()) } != 0
}
