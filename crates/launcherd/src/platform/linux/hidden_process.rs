//! `HiddenProcess` for Linux: the music player's mpv, with no window. It must
//! never be left playing alone, so a small shell stands between: the daemon
//! holds one end of its input, and when that closes (the daemon ended, however
//! that happened) the shell ends the player.

use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::platform::HiddenProcess;

/// `$@` is the player and its options, never text for the shell to read.
const WATCH: &str = r#"exec 3<&0
"$@" 3<&- </dev/null &
player=$!
{ cat <&3 >/dev/null; kill -9 "$player" 2>/dev/null; } &
watch=$!
wait "$player"
code=$?
kill "$watch" 2>/dev/null
exit "$code""#;
/// How long the player gets to end after its line was closed.
const END_LIMIT: Duration = Duration::from_secs(2);

#[derive(Default)]
pub struct LinuxHiddenProcess(Mutex<Option<Child>>);

impl LinuxHiddenProcess {
    fn lock(&self) -> MutexGuard<'_, Option<Child>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn end(mut shell: Child) {
    drop(shell.stdin.take());
    let started = Instant::now();
    while started.elapsed() < END_LIMIT {
        if !matches!(shell.try_wait(), Ok(None)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let _ = shell.kill();
    let _ = shell.wait();
}

impl HiddenProcess for LinuxHiddenProcess {
    fn start(&self, program: &Path, args: &[String]) -> Result<(), String> {
        let mut slot = self.lock();
        if let Some(old) = slot.take() {
            end(old);
        }
        let shell = Command::new("/bin/sh")
            .args(["-c", WATCH, "tenfoot-player"])
            .arg(program)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("{} could not start ({e})", program.display()))?;
        *slot = Some(shell);
        Ok(())
    }

    fn stop(&self) {
        if let Some(shell) = self.lock().take() {
            end(shell);
        }
    }

    fn ended(&self) -> Option<i32> {
        let mut slot = self.lock();
        let status = slot.as_mut()?.try_wait().ok()??;
        *slot = None;
        status.code().or_else(|| status.signal().map(|s| 128 + s))
    }
}

impl Drop for LinuxHiddenProcess {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::linux::proc;

    /// The processes with `word` on their command line, without the shell.
    fn players(word: &str) -> usize {
        let is_it = |pid: &u32| {
            let args = proc::arguments(*pid);
            args.first().is_some_and(|a| a == "sleep") && args.iter().any(|a| a == word)
        };
        proc::all().keys().filter(|p| is_it(p)).count()
    }

    fn until(what: &str, mut done: impl FnMut() -> bool) {
        let started = Instant::now();
        while !done() {
            assert!(started.elapsed() < Duration::from_secs(10), "waited too long: {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn says_its_exit_code_once() {
        let p = LinuxHiddenProcess::default();
        p.start(Path::new("/bin/sh"), &["-c".into(), "exit 3".into()]).unwrap();
        let mut code = None;
        until("the end", || {
            code = p.ended();
            code.is_some()
        });
        assert_eq!(code, Some(3));
        assert_eq!(p.ended(), None);
    }

    #[test]
    fn stops_when_told_and_when_replaced() {
        let p = LinuxHiddenProcess::default();
        p.start(Path::new("sleep"), &["61.01".into()]).unwrap();
        until("the first", || players("61.01") == 1);
        p.start(Path::new("sleep"), &["61.02".into()]).unwrap();
        until("the second", || players("61.02") == 1);
        assert_eq!(players("61.01"), 0, "one at a time");
        p.stop();
        until("the stop", || players("61.02") == 0);
        assert_eq!(p.ended(), None, "stopped, not ended by itself");
    }

    /// What happens when the daemon dies: nobody says stop, the line just closes.
    #[test]
    fn ends_when_the_daemon_is_gone() {
        let p = LinuxHiddenProcess::default();
        p.start(Path::new("sleep"), &["61.03".into()]).unwrap();
        until("the player", || players("61.03") == 1);
        drop(p.lock().as_mut().unwrap().stdin.take());
        until("the end", || players("61.03") == 0);
    }
}
