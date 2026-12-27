//! The connection to the daemon (plan §3.7), behind one trait so the screens
//! and the tests run with no daemon:
//! - `pipe::PipeLink`: `\.\pipe\tv-launcher-ui`, JSON lines, the same as
//!   launcher/src-tauri/src/bridge.rs (reconnects every second, sends the
//!   last `ready` again on every new connection);
//! - `offline::OfflineLink`: answers like a daemon (launcher/ui/src/core/link.ts
//!   createMockLink) and records what was sent, for tests and screenshots;
//! - `NoDaemonLink`: a real run whose pipe could not start: nothing answers,
//!   so the TV says the daemon is gone instead of showing sample answers.
//!
//! Messages from the daemon go into the `Inbox`; the app drains it on the UI
//! thread after every event, so no handler runs inside another.

pub mod offline;
#[cfg(not(target_arch = "wasm32"))]
pub mod pipe;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use launcher_core::protocol::{DaemonMessage, MAX_LINE_BYTES, UiMessage};

pub trait DaemonLink {
    fn send(&mut self, message: &UiMessage);
    /// The 2 s heartbeat (plan §3.5 rule 6) follows the daemon's session:
    /// on whenever the last `state` is not `app`, off while an app is in
    /// front. The link sends it from its own thread, so slow work on the UI
    /// thread never delays it.
    fn set_heartbeat(&mut self, on: bool);
    /// Whether the heartbeat is on (for tests).
    fn heartbeat(&self) -> bool;
    /// Everything sent so far (offline mode only; the pipe keeps nothing).
    fn sent(&self) -> Vec<UiMessage> {
        Vec::new()
    }
}

/// Stands in when the pipe could not start in a real run: every message is
/// dropped and nothing answers (never the offline link's sample answers).
pub struct NoDaemonLink;

impl DaemonLink for NoDaemonLink {
    fn send(&mut self, _message: &UiMessage) {}
    fn set_heartbeat(&mut self, _on: bool) {}
    fn heartbeat(&self) -> bool {
        false
    }
}

/// Daemon messages waiting for the UI thread.
pub type Inbox = Rc<RefCell<VecDeque<DaemonMessage>>>;

/// One message as a line of JSON.
pub fn line(message: &UiMessage) -> String {
    let mut text = serde_json::to_string(message).unwrap_or_default();
    text.push('\n');
    text
}

/// Splits bytes into lines of at most `MAX_LINE_BYTES`; longer lines are dropped.
#[derive(Default)]
pub struct Lines {
    buffer: Vec<u8>,
    discarding: bool,
}

impl Lines {
    pub fn push(&mut self, bytes: &[u8]) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        for &b in bytes {
            if b == b'\n' {
                if !self.discarding && !self.buffer.is_empty() {
                    out.push(std::mem::take(&mut self.buffer));
                }
                self.buffer.clear();
                self.discarding = false;
            } else if self.buffer.len() >= MAX_LINE_BYTES {
                self.discarding = true;
                self.buffer.clear();
            } else if !self.discarding {
                self.buffer.push(b);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_no_daemon_nothing_answers_and_nothing_is_kept() {
        let mut link = NoDaemonLink;
        link.send(&UiMessage::Launch { app_id: "news".into() });
        link.set_heartbeat(true);
        assert!(!link.heartbeat());
        assert!(link.sent().is_empty());
    }

    #[test]
    fn lines_split_and_cap() {
        let mut l = Lines::default();
        assert!(l.push(b"{\"type\":").is_empty());
        assert_eq!(l.push(b"\"home\"}\n\n{}\n"), vec![b"{\"type\":\"home\"}".to_vec(), b"{}".to_vec()]);
        let long = vec![b'x'; MAX_LINE_BYTES + 1];
        assert!(l.push(&long).is_empty());
        assert_eq!(l.push(b"\nok\n"), vec![b"ok".to_vec()]);
    }

    #[test]
    fn ready_line_is_the_wire_format() {
        let text = line(&UiMessage::Ready { protocol: 1, shell: "living-room".into() });
        assert_eq!(text, "{\"type\":\"ready\",\"protocol\":1,\"shell\":\"living-room\"}\n");
    }
}
