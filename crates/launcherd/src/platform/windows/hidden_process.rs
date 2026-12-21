//! `HiddenProcess` for Windows: the music player's mpv, with no window, in a
//! job object of its own that ends it when the daemon ends, however that
//! happens (the same limit the launched apps' jobs have, `processes.rs`).
#![allow(unsafe_code)] // Job object calls; each block has a SAFETY comment.

use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};

use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
};

use crate::platform::HiddenProcess;

/// `CREATE_NO_WINDOW`: no console window flashes on the TV.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

struct Running {
    child: Child,
    /// Closing it (a drop, or Windows when the daemon dies) ends the process.
    _job: OwnedHandle,
}

#[derive(Default)]
pub struct WinHiddenProcess(Mutex<Option<Running>>);

impl WinHiddenProcess {
    fn lock(&self) -> MutexGuard<'_, Option<Running>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The running process (by-hand tests).
    pub fn pid(&self) -> Option<u32> {
        self.lock().as_ref().map(|r| r.child.id())
    }
}

/// A job that ends its processes when its last handle closes.
fn job() -> Result<OwnedHandle, String> {
    // SAFETY: the new job handle is checked and owned from here on; the limits
    // struct is plain data (all zero is valid), passed with its exact size.
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job.is_null() {
            return Err(format!("no job object ({})", std::io::Error::last_os_error()));
        }
        let job = OwnedHandle::from_raw_handle(job);
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let set = SetInformationJobObject(
            job.as_raw_handle(),
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        );
        if set == 0 {
            return Err(format!("no limit on the job object ({})", std::io::Error::last_os_error()));
        }
        Ok(job)
    }
}

fn end(mut running: Running) {
    let _ = running.child.kill();
    let _ = running.child.wait();
}

impl HiddenProcess for WinHiddenProcess {
    fn start(&self, program: &Path, args: &[String]) -> Result<(), String> {
        let mut slot = self.lock();
        if let Some(old) = slot.take() {
            end(old);
        }
        let job = job()?;
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| e.to_string())?;
        // SAFETY: both handles are owned here and open through the call.
        let tied = unsafe { AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) };
        if tied == 0 {
            let why = std::io::Error::last_os_error();
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("it could not be tied to Tenfoot ({why})"));
        }
        *slot = Some(Running { child, _job: job });
        Ok(())
    }

    fn stop(&self) {
        if let Some(running) = self.lock().take() {
            end(running);
        }
    }

    fn ended(&self) -> Option<i32> {
        let mut slot = self.lock();
        let status = slot.as_mut()?.child.try_wait().ok()??;
        *slot = None;
        Some(status.code().unwrap_or(-1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::io::AsHandle;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Threading::WaitForSingleObject;

    /// A quiet Windows program that runs for about `seconds`.
    fn wait_program(seconds: u32) -> (std::path::PathBuf, Vec<String>) {
        let root = std::env::var_os("SystemRoot").expect("SystemRoot");
        let shell = Path::new(&root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
        (
            shell,
            vec![
                "-NoProfile".into(),
                "-NonInteractive".into(),
                "-Command".into(),
                format!("Start-Sleep -Seconds {seconds}"),
            ],
        )
    }

    // Keep the exact process even after replacement or a reused PID.
    fn process(p: &WinHiddenProcess) -> OwnedHandle {
        p.lock().as_ref().unwrap().child.as_handle().try_clone_to_owned().unwrap()
    }

    fn wait(handle: &OwnedHandle, millis: u32) -> u32 {
        // SAFETY: the duplicate process handle remains open for the entire wait.
        unsafe { WaitForSingleObject(handle.as_raw_handle(), millis) }
    }

    #[test]
    fn it_ends_when_stopped_replaced_or_dropped() {
        let p = WinHiddenProcess::default();
        let (program, args) = wait_program(60);
        p.start(&program, &args).unwrap();
        let first = process(&p);
        assert_eq!(wait(&first, 0), WAIT_TIMEOUT);
        assert_eq!(p.ended(), None, "it runs");
        p.start(&program, &args).unwrap();
        let second = process(&p);
        assert_eq!(wait(&first, 10_000), WAIT_OBJECT_0, "the one before has ended");
        p.stop();
        assert_eq!(wait(&second, 10_000), WAIT_OBJECT_0);
        assert_eq!(p.ended(), None, "stopping it is not an end by itself");
        p.start(&program, &args).unwrap();
        let third = process(&p);
        // Nothing but the job handle closes here, as when the daemon dies.
        drop(p);
        assert_eq!(wait(&third, 10_000), WAIT_OBJECT_0, "the job ends it");
    }

    #[test]
    fn an_end_by_itself_is_said_once() {
        let p = WinHiddenProcess::default();
        let root = std::env::var_os("SystemRoot").expect("SystemRoot");
        let cmd = Path::new(&root).join(r"System32\cmd.exe");
        p.start(&cmd, &["/c".into(), "exit 2".into()]).unwrap();
        let start = Instant::now();
        let code = loop {
            let code = p.ended();
            if code.is_some() || start.elapsed() > Duration::from_secs(10) {
                break code;
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        assert_eq!(code, Some(2));
        assert_eq!(p.ended(), None);
    }

    #[test]
    fn a_program_that_is_not_there_is_an_error() {
        assert!(WinHiddenProcess::default().start(Path::new(r"C:\no such\mpv.exe"), &[]).is_err());
    }
}
