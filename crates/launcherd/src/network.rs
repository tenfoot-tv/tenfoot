//! Network status and Wi-Fi for the TV (added on slint-rebuild, owner's
//! request, 7 December 2026). The platform does the work behind
//! [`NetworkControl`]; this file decides what the TV is told.
//!
//! - [`watch`] polls the status on its own thread every [`POLL`] and hands
//!   each change to the run loop as `Incoming::JobDone` with a `network`
//!   message (the poll is the debounce: never more than one change in
//!   [`POLL`]). The run loop keeps the last one for `ready` and
//!   `launcherctl status`.
//! - [`handle`] answers one `wifi {action}`; the run loop runs it as a
//!   background job (a scan takes seconds; the heartbeat rule). Requests run
//!   one at a time ([`ONE_AT_A_TIME`]).

use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use launcher_core::protocol::{DaemonMessage, WifiNetwork, WifiRequest};
use launcher_core::sentences;

use crate::ipc::{Incoming, JobDone};
use crate::platform::{NetworkControl, WifiError};

/// How often the status is read (cheap: adapter list, connectivity, the Wi-Fi connection).
pub const POLL: Duration = Duration::from_secs(5);

/// Wi-Fi requests never overlap (a scan during a join confuses the adapter).
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// Starts the status watcher. It ends when the run loop is gone.
pub fn watch(control: Arc<dyn NetworkControl>, incoming: Sender<Incoming>) {
    let spawned = std::thread::Builder::new().name("network-watch".into()).spawn(move || {
        if let Some(line) = control.missing() {
            println!("{line}");
        }
        let mut last = None;
        loop {
            let status = control.status();
            if last.as_ref() != Some(&status) {
                last = Some(status.clone());
                let done = JobDone { messages: vec![DaemonMessage::Network { status }], ..JobDone::default() };
                if incoming.send(Incoming::JobDone(done)).is_err() {
                    return;
                }
            }
            std::thread::sleep(POLL);
        }
    });
    if let Err(e) = spawned {
        eprintln!("launcherd: the network status could not be watched ({e}); the home screen shows no network state");
    }
}

/// One network per name, strongest first; hidden networks (no name) left out.
/// Windows lists a network once per saved profile and once without.
pub fn tidy(networks: Vec<WifiNetwork>) -> Vec<WifiNetwork> {
    let mut out: Vec<WifiNetwork> = Vec::new();
    for n in networks.into_iter().filter(|n| !n.ssid.trim().is_empty()) {
        match out.iter_mut().find(|o| o.ssid == n.ssid) {
            Some(o) => {
                o.signal = o.signal.max(n.signal);
                o.secure |= n.secure;
                o.known |= n.known;
                o.connected |= n.connected;
            }
            None => out.push(WifiNetwork { signal: n.signal.min(100), ..n }),
        }
    }
    out.sort_by(|a, b| b.signal.cmp(&a.signal).then_with(|| a.ssid.cmp(&b.ssid)));
    out
}

/// The plain sentence for a failed request about `ssid`.
pub fn error_message(error: &WifiError, ssid: &str) -> String {
    match error {
        _ if cfg!(target_os = "android") => "Change the Wi-Fi in the TV's own settings.".into(),
        WifiError::NoAdapter => "This PC has no Wi-Fi. Use a network cable.".into(),
        WifiError::ServiceMissing => if cfg!(windows) {
            "Wi-Fi is not set up in Windows on this PC."
        } else {
            "Wi-Fi needs NetworkManager, which is not running on this PC. Install or start it, or use a cable."
        }
        .into(),
        WifiError::RadioOff => if cfg!(windows) {
            "Wi-Fi is switched off on this PC. Turn it on in Windows, then scan again."
        } else {
            "Wi-Fi is switched off on this PC. Turn it on, then scan again."
        }
        .into(),
        WifiError::NotFound => sentences::wifi_out_of_reach(ssid),
        WifiError::NeedsPassword => sentences::wifi_needs_password(ssid),
        WifiError::WrongPassword => sentences::wifi_wrong_password(),
        WifiError::TimedOut => format!("{ssid} did not answer. Try again, or move the TV closer to the router."),
        WifiError::Unsupported(what) => format!("{ssid} uses {what}, which Tenfoot cannot join."),
        WifiError::Failed(detail) => format!("Tenfoot could not do that ({detail})."),
    }
}

fn result(ok: bool, message: String) -> DaemonMessage {
    DaemonMessage::WifiResult { ok, message }
}

fn list(networks: Result<Vec<WifiNetwork>, WifiError>) -> DaemonMessage {
    DaemonMessage::WifiNetworks { networks: tidy(networks.unwrap_or_default()) }
}

/// Answers one `wifi {action}` (on a background thread).
pub fn handle(control: &dyn NetworkControl, request: &WifiRequest) -> Vec<DaemonMessage> {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let status = || DaemonMessage::Network { status: control.status() };
    match request {
        WifiRequest::Scan => match control.scan() {
            Ok(networks) => vec![list(Ok(networks))],
            // The list still comes, empty, so "Scanning…" ends.
            Err(e) => vec![list(Ok(Vec::new())), result(false, error_message(&e, ""))],
        },
        WifiRequest::Connect { ssid, password } => {
            let password = password.as_deref().filter(|p| !p.is_empty());
            match control.connect(ssid, password) {
                Ok(()) => vec![result(true, sentences::wifi_connected(ssid)), status(), list(control.networks())],
                Err(e) => vec![result(false, error_message(&e, ssid)), status()],
            }
        }
        WifiRequest::Forget { ssid } => match control.forget(ssid) {
            Ok(()) => vec![result(true, format!("This PC has forgotten {ssid}.")), status(), list(control.networks())],
            Err(e) => vec![result(false, error_message(&e, ssid))],
        },
        WifiRequest::Disconnect => {
            let was = control.status().ssid.unwrap_or_else(|| "Wi-Fi".into());
            match control.disconnect() {
                Ok(()) => vec![result(true, format!("This PC has left {was}.")), status(), list(control.networks())],
                Err(e) => vec![result(false, error_message(&e, &was))],
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::NoNetworkControl;
    use crate::platform::fake::network::{FakeNetwork, NetCall};
    use launcher_core::protocol::ConnectionKind;

    fn net(ssid: &str, signal: u8) -> WifiNetwork {
        WifiNetwork { ssid: ssid.into(), signal, secure: true, known: false, connected: false }
    }

    fn results(messages: &[DaemonMessage]) -> Vec<(bool, String)> {
        messages
            .iter()
            .filter_map(|m| match m {
                DaemonMessage::WifiResult { ok, message } => Some((*ok, message.clone())),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn tidy_merges_names_and_sorts_strongest_first() {
        let mut known = net("Home-5G", 40);
        known.known = true;
        let list = tidy(vec![net("Cafe", 20), net("Home-5G", 70), known, net("", 99), net("Attic", 70)]);
        let names: Vec<_> = list.iter().map(|n| (n.ssid.as_str(), n.signal, n.known)).collect();
        assert_eq!(names, [("Attic", 70, false), ("Home-5G", 70, true), ("Cafe", 20, false)]);
    }

    #[test]
    fn scan_lists_and_never_fails_without_an_adapter() {
        let fake = FakeNetwork::sample();
        let m = handle(&fake, &WifiRequest::Scan);
        let DaemonMessage::WifiNetworks { networks } = &m[0] else { panic!("{m:?}") };
        assert_eq!(networks[0].ssid, "Home-5G");
        assert_eq!(fake.calls(), [NetCall::Scan]);

        let m = handle(&NoNetworkControl, &WifiRequest::Scan);
        assert!(matches!(&m[0], DaemonMessage::WifiNetworks { networks } if networks.is_empty()));
        assert_eq!(results(&m), [(false, "This PC has no Wi-Fi. Use a network cable.".to_string())]);
    }

    #[test]
    fn connect_passes_the_password_and_reports_plainly() {
        let fake = FakeNetwork::sample();
        let m = handle(&fake, &WifiRequest::Connect { ssid: "Upstairs".into(), password: Some("wrong".into()) });
        assert_eq!(results(&m), [(false, "The password is not right. Try again.".to_string())]);
        let m =
            handle(&fake, &WifiRequest::Connect { ssid: "Upstairs".into(), password: Some("correct horse".into()) });
        assert_eq!(results(&m), [(true, "Connected to Upstairs.".to_string())]);
        assert!(
            fake.calls()
                .contains(&NetCall::Connect { ssid: "Upstairs".into(), password: Some("correct horse".into()) })
        );
        // The list after joining marks it joined and known.
        let Some(DaemonMessage::WifiNetworks { networks }) = m.last() else { panic!("{m:?}") };
        let upstairs = networks.iter().find(|n| n.ssid == "Upstairs").unwrap();
        assert!(upstairs.connected && upstairs.known);
        // An empty password counts as none.
        let m = handle(&fake, &WifiRequest::Connect { ssid: "Cafe-Guest".into(), password: Some(String::new()) });
        assert!(fake.calls().contains(&NetCall::Connect { ssid: "Cafe-Guest".into(), password: None }));
        assert!(results(&m)[0].0);
    }

    #[test]
    fn wifi_status_follows_a_join_on_a_pc_without_cable() {
        let fake = FakeNetwork::sample();
        fake.with(|n| n.status.kind = ConnectionKind::None);
        let m = handle(&fake, &WifiRequest::Connect { ssid: "Home-5G".into(), password: None });
        let status = m.iter().find_map(|m| match m {
            DaemonMessage::Network { status } => Some(status.clone()),
            _ => None,
        });
        let status = status.expect("a status after joining");
        assert_eq!(status.kind, ConnectionKind::Wifi);
        assert_eq!(status.ssid.as_deref(), Some("Home-5G"));
        let m = handle(&fake, &WifiRequest::Disconnect);
        assert_eq!(results(&m), [(true, "This PC has left Home-5G.".to_string())]);
    }

    #[test]
    fn forget_and_its_failures() {
        let fake = FakeNetwork::sample();
        let m = handle(&fake, &WifiRequest::Forget { ssid: "Home-5G".into() });
        assert_eq!(results(&m), [(true, "This PC has forgotten Home-5G.".to_string())]);
        let m = handle(&fake, &WifiRequest::Forget { ssid: "Home-5G".into() });
        assert!(!results(&m)[0].0);
        // Without the saved profile it now needs a password.
        let m = handle(&fake, &WifiRequest::Connect { ssid: "Home-5G".into(), password: None });
        assert_eq!(results(&m), [(false, "Home-5G needs a password.".to_string())]);
    }

    #[test]
    fn every_error_is_a_sentence() {
        for e in [
            WifiError::NoAdapter,
            WifiError::ServiceMissing,
            WifiError::RadioOff,
            WifiError::NotFound,
            WifiError::NeedsPassword,
            WifiError::WrongPassword,
            WifiError::TimedOut,
            WifiError::Unsupported("an older kind of security (WEP)".into()),
            WifiError::Failed("code 5".into()),
        ] {
            let m = error_message(&e, "Home-5G");
            assert!(m.ends_with('.') && m.chars().next().is_some_and(char::is_uppercase), "{m}");
        }
    }
}
