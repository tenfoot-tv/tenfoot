//! `launcherctl network status` and `launcherctl wifi scan` (added on
//! slint-rebuild, owner's request). Both only read: joining, leaving and
//! forgetting networks happen on the TV's network screen. The status comes
//! from the running daemon when there is one; otherwise, and for the scan
//! (a few seconds, longer than a control request may take), from Windows
//! directly.

use launcher_core::protocol::{ConnectionKind, NetworkStatus, WifiNetwork, signal_bars};

use crate::network::{error_message, tidy};
use crate::platform::NetworkControl;

pub const NETWORK_HELP: &str = "  launcherctl network status    cable, Wi-Fi or not connected, and internet (JSON)";
pub const WIFI_HELP: &str = "  launcherctl wifi scan         the Wi-Fi networks in reach (read only)";

#[cfg(windows)]
fn platform() -> Box<dyn NetworkControl> {
    Box::new(crate::platform::windows::network::WinNetwork::new())
}

#[cfg(target_os = "linux")]
fn platform() -> Box<dyn NetworkControl> {
    Box::new(crate::platform::linux::network::LinuxNetwork)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn platform() -> Box<dyn NetworkControl> {
    Box::new(crate::platform::NoNetworkControl)
}

fn from_daemon() -> Option<NetworkStatus> {
    let response =
        crate::ipc::pipe::CtlClient::connect().ok()?.request(&launcher_core::protocol::CtlRequest::Status).ok()?;
    response.status.map(|s| s.network)
}

pub fn run_network(args: &[String]) -> Result<(), String> {
    match args {
        [cmd] if cmd == "status" => {
            let status = from_daemon().unwrap_or_else(|| platform().status());
            println!("{}", serde_json::to_string_pretty(&status).map_err(|e| e.to_string())?);
            eprintln!("{}", describe(&status));
            Ok(())
        }
        _ => Err(format!("say what to show.\n{NETWORK_HELP}")),
    }
}

pub fn run_wifi(args: &[String]) -> Result<(), String> {
    match args {
        [cmd] if cmd == "scan" => {
            let control = platform();
            if let Some(line) = control.missing() {
                println!("{line}");
            }
            let networks = tidy(control.scan().map_err(|e| error_message(&e, ""))?);
            if networks.is_empty() {
                println!("No Wi-Fi networks in reach.");
            }
            for n in &networks {
                println!("{}", line(n));
            }
            Ok(())
        }
        _ => Err(format!("say what to do (only scan; joining is on the TV's network screen).\n{WIFI_HELP}")),
    }
}

fn describe(status: &NetworkStatus) -> String {
    let link = match status.kind {
        ConnectionKind::Wired => "Connected by cable".to_string(),
        ConnectionKind::Wifi => format!("Connected to {}", status.ssid.as_deref().unwrap_or("Wi-Fi")),
        ConnectionKind::None => "Not connected".to_string(),
    };
    let internet = if status.internet { "internet works" } else { "no internet" };
    let adapter = if status.wifi_adapter { "" } else { "; no Wi-Fi adapter" };
    format!("{link}, {internet}{adapter}.")
}

/// `####  82  Home-5G  (password, known, joined)`
fn line(n: &WifiNetwork) -> String {
    let bars = signal_bars(n.signal) as usize;
    let mut notes = Vec::new();
    if n.secure {
        notes.push("password");
    }
    if n.known {
        notes.push("known");
    }
    if n.connected {
        notes.push("joined");
    }
    let notes = if notes.is_empty() { String::new() } else { format!("  ({})", notes.join(", ")) };
    format!("{:<4} {:>3}  {}{notes}", "#".repeat(bars), n.signal, n.ssid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_and_sentences() {
        let n = WifiNetwork { ssid: "Home-5G".into(), signal: 82, secure: true, known: true, connected: false };
        assert_eq!(line(&n), "####  82  Home-5G  (password, known)");
        let s = NetworkStatus { kind: ConnectionKind::Wired, internet: true, ..Default::default() };
        assert_eq!(describe(&s), "Connected by cable, internet works; no Wi-Fi adapter.");
        assert!(run_wifi(&["join".into()]).is_err());
        assert!(run_network(&[]).is_err());
    }
}
