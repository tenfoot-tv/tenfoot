//! The network screen (owner's request, 7 December 2026): how the TV is
//! connected, the Wi-Fi networks in reach, joining one and forgetting a
//! saved one. Everything goes to the daemon as `wifi {action}`; the answers
//! are `wifiNetworks`, `wifiResult` and `network` (rule 1: the screen starts
//! nothing itself).
//!
//! - Opened from the home screens' network chip without the settings code
//!   (opening the screen never asks) and from Settings' list. Joining a new
//!   network and forgetting one ask for the code when the gate says so
//!   (`codeAsks.wifiChanges`, `Ctx::needs_code`); joining a saved one never asks.
//! - A password comes from the core (`Ctx::request_text`), never from a
//!   keyboard of this screen's own. Back on the keyboard keeps what was typed
//!   for the next try.
//!
//! - Forget asks first ("forget"): to join again the password must be typed
//!   with a remote. The focus starts on Keep it.
//!
//! Views: "" (the list, after a scan), and for the contract test and the
//! screenshots "password" (the keyboard for a new secured network), "forget"
//! (the question before forgetting), "code" (the code before forgetting) and
//! "no-adapter" (a PC without Wi-Fi).

use std::rc::Rc;

use launcher_core::protocol::{
    Action, ConnectionKind, DaemonMessage, NetworkStatus, UiMessage, WifiNetwork, WifiRequest, signal_bars,
};
use slint::{ComponentHandle, ModelRc, VecModel};

use super::{Ctx, Guarded, Screen, TextMode, TextRequest};
use crate::core::input::digit_of;
use crate::{NetRow, NetworkState, icons};

pub const VIEWS: &[&str] = &["", "password", FORGET, "code", "no-adapter"];

const CODE_LENGTH: usize = 4;
/// The `Ctx::request_text` key of the password.
const PASSWORD: &str = "password";
/// The Back handler of the code view.
const CODE: &str = "code";
/// The question before forgetting (its view and Back handler), and its answers.
const FORGET: &str = "forget";
const FORGET_YES: &str = "network-forget-yes";
const FORGET_NO: &str = "network-forget-no";
/// The secured network the "password" view opens the keyboard for (sample data).
const SAMPLE_NEW_NETWORK: &str = "Upstairs";
const SAMPLE_KNOWN_NETWORK: &str = "Home-5G";

pub fn make() -> Box<dyn Screen> {
    Box::new(Network::default())
}

/// What the screen is waiting for from the daemon.
#[derive(Clone, Debug, Default, PartialEq)]
enum Waiting {
    #[default]
    Nothing,
    Scan,
    Connect(String),
    Forget(String),
}

/// A Wi-Fi change that asks for the settings code first (`codeAsks.wifiChanges`).
#[derive(Clone, Debug, PartialEq)]
enum Change {
    Forget(String),
    /// Joining a network the TV has not joined before.
    Join(String),
}

impl Change {
    fn ssid(&self) -> &str {
        match self {
            Change::Forget(s) | Change::Join(s) => s,
        }
    }
}

#[derive(Default)]
struct Network {
    status: Option<NetworkStatus>,
    networks: Vec<WifiNetwork>,
    waiting: Waiting,
    /// The last result: (sentence, is a problem).
    message: Option<(String, bool)>,
    /// The network a password is being typed for, and the text so far.
    joining: Option<String>,
    password: String,
    /// The code view: the change it is for and the digits typed.
    asking: Option<Change>,
    typed: String,
    code_message: String,
    /// The network the forget question is about.
    forgetting: Option<String>,
    /// The "no-adapter" view's stand-in status.
    sample_status: Option<NetworkStatus>,
}

fn state<'a>(ctx: &'a Ctx) -> NetworkState<'a> {
    ctx.ui.global::<NetworkState>()
}

/// The connection in words: (headline, line under it, warning).
pub fn describe(status: Option<&NetworkStatus>) -> (String, String, bool) {
    let Some(s) = status else {
        return ("Checking the connection…".into(), "This takes a moment.".into(), false);
    };
    // The home chip's words, with a capital (crate::data::network_words).
    let (_, link) = crate::data::network_words(Some(s));
    let mut first = link.chars();
    let headline = first.next().map(|c| c.to_uppercase().chain(first).collect()).unwrap_or_default();
    let (line, warning) = match (s.kind, s.internet) {
        (ConnectionKind::None, _) if s.wifi_adapter => {
            ("Choose a Wi-Fi network below, or plug in a network cable.", true)
        }
        (ConnectionKind::None, _) if cfg!(target_os = "android") => ("Connect in the TV's own settings.", true),
        (ConnectionKind::None, _) => ("Plug in a network cable.", true),
        (_, true) => ("The internet works.", false),
        (_, false) => ("No internet. Check that the router is on and connected.", true),
    };
    (headline, line.into(), warning)
}

/// A network's line under its name.
fn detail(n: &WifiNetwork) -> &'static str {
    match (n.connected, n.known, n.secure) {
        (true, _, _) => "Connected",
        (false, true, _) => "Saved. Choose it to connect.",
        (false, false, true) => "Needs a password.",
        (false, false, false) => "Open network, no password.",
    }
}

fn signal_words(bars: u8) -> &'static str {
    match bars {
        0 | 1 => "weak signal",
        2 => "fair signal",
        3 => "good signal",
        _ => "strong signal",
    }
}

impl Network {
    fn status(&self, ctx: &Ctx) -> Option<NetworkStatus> {
        self.sample_status.clone().or_else(|| self.status.clone()).or_else(|| ctx.shared.network.clone())
    }

    fn has_adapter(&self, ctx: &Ctx) -> bool {
        // Until the daemon says, assume Wi-Fi may be there.
        self.status(ctx).is_none_or(|s| s.wifi_adapter)
    }

    fn show(&self, ctx: &Ctx) {
        let s = state(ctx);
        let status = self.status(ctx);
        let (headline, line, warning) = describe(status.as_ref());
        s.set_headline(headline.into());
        s.set_subline(line.into());
        s.set_status_warning(warning);
        let (icon, _) = crate::data::network_words(status.as_ref());
        s.set_status_icon(icons::image(&icon));
        s.set_lock_icon(icons::image(&icons::lock()));
        let adapter = self.has_adapter(ctx);
        s.set_has_adapter(adapter);
        s.set_scanning(self.waiting == Waiting::Scan);
        let rows: Vec<NetRow> = if adapter {
            self.networks
                .iter()
                .map(|n| {
                    let bars = signal_bars(n.signal);
                    NetRow {
                        ssid: n.ssid.as_str().into(),
                        detail: detail(n).into(),
                        icon: icons::image(&icons::wifi(bars)),
                        secure: n.secure,
                        known: n.known,
                        connected: n.connected,
                        label: format!("{}, {}. {}", n.ssid, signal_words(bars), detail(n)).into(),
                    }
                })
                .collect()
        } else {
            Vec::new()
        };
        s.set_any_known(rows.iter().any(|r| r.known));
        s.set_rows(ModelRc::from(Rc::new(VecModel::from(rows))));
        let (message, warning) = match (&self.waiting, &self.message) {
            (Waiting::Connect(ssid), _) => (format!("Connecting to {ssid}…"), false),
            (Waiting::Forget(ssid), _) => (format!("Forgetting {ssid}…"), false),
            (_, Some((m, w))) => (m.clone(), *w),
            _ => (String::new(), false),
        };
        s.set_message(message.into());
        s.set_message_warning(warning);
        s.set_code_typed(self.typed.len() as i32);
        s.set_code_message(self.code_message.as_str().into());
        let title = match &self.asking {
            Some(Change::Forget(ssid)) => format!("Type the settings code to forget {ssid}"),
            Some(Change::Join(ssid)) => format!("Type the settings code to join {ssid}"),
            None => String::new(),
        };
        s.set_code_title(title.into());
    }

    fn scan(&mut self, ctx: &mut Ctx) {
        if !self.has_adapter(ctx) {
            return;
        }
        self.waiting = Waiting::Scan;
        self.message = None;
        ctx.send(UiMessage::Wifi(WifiRequest::Scan));
        self.show(ctx);
    }

    /// OK on a network: join it (asking for the password first when needed).
    fn choose(&mut self, ctx: &mut Ctx, index: usize) {
        let Some(n) = self.networks.get(index).cloned() else { return };
        if n.connected {
            self.message = Some((format!("This PC is already connected to {}.", n.ssid), false));
            self.show(ctx);
            return;
        }
        if !n.known && ctx.needs_code(Guarded::WifiChanges) {
            self.ask_code(ctx, Change::Join(n.ssid));
            return;
        }
        self.join(ctx, &n);
    }

    /// Joins a network (the code, when asked, is already right).
    fn join(&mut self, ctx: &mut Ctx, n: &WifiNetwork) {
        if n.secure && !n.known {
            self.ask_password(ctx, &n.ssid);
        } else {
            self.connect(ctx, &n.ssid, None);
        }
    }

    fn ask_password(&mut self, ctx: &mut Ctx, ssid: &str) {
        // The text typed before (Back on the keyboard) comes back for the same network.
        if self.joining.as_deref() != Some(ssid) {
            self.password.clear();
        }
        self.joining = Some(ssid.to_string());
        ctx.request_text(TextRequest {
            key: PASSWORD.into(),
            mode: TextMode::Password,
            title: format!("Password for {ssid}"),
            initial: self.password.clone(),
            max_len: None,
        });
    }

    fn connect(&mut self, ctx: &mut Ctx, ssid: &str, password: Option<String>) {
        self.waiting = Waiting::Connect(ssid.to_string());
        self.message = None;
        ctx.send(UiMessage::Wifi(WifiRequest::Connect { ssid: ssid.to_string(), password }));
        self.show(ctx);
    }

    /// Forget on a saved network: asks first, the focus on Keep it.
    fn ask_forget(&mut self, ctx: &mut Ctx, index: usize) {
        let Some(ssid) = self.networks.get(index).map(|n| n.ssid.clone()) else { return };
        state(ctx).set_forget_ssid(ssid.as_str().into());
        self.forgetting = Some(ssid);
        state(ctx).set_view(FORGET.into());
        ctx.push_back(FORGET);
        ctx.focus_item(FORGET_NO);
    }

    /// Leaves the question: back to the list, on the network's Forget.
    fn leave_forget(&mut self, ctx: &mut Ctx) -> Option<String> {
        let ssid = self.forgetting.take();
        ctx.pop_back(FORGET);
        state(ctx).set_view("list".into());
        self.show(ctx);
        match ssid.as_ref().and_then(|s| self.networks.iter().position(|n| n.ssid == *s)) {
            Some(i) => ctx.focus_item(&format!("network-forget-{i}")),
            None => ctx.focus_item("network-back"),
        }
        ssid
    }

    /// Forget, answered yes: the code first when the gate asks for it.
    fn start_forget(&mut self, ctx: &mut Ctx, ssid: String) {
        if !ctx.needs_code(Guarded::WifiChanges) {
            self.forget(ctx, &ssid);
            return;
        }
        self.ask_code(ctx, Change::Forget(ssid));
    }

    /// The code view, before a change the gate protects.
    fn ask_code(&mut self, ctx: &mut Ctx, change: Change) {
        self.asking = Some(change);
        self.typed.clear();
        self.code_message.clear();
        state(ctx).set_view(CODE.into());
        ctx.push_back(CODE);
        self.show(ctx);
        ctx.focus_item("network-code-1");
    }

    fn forget(&mut self, ctx: &mut Ctx, ssid: &str) {
        self.waiting = Waiting::Forget(ssid.to_string());
        self.message = None;
        ctx.send(UiMessage::Wifi(WifiRequest::Forget { ssid: ssid.to_string() }));
        self.show(ctx);
    }

    /// Back to the list, the focus on the item the change started from.
    fn leave_code(&mut self, ctx: &mut Ctx) {
        let change = self.asking.take();
        self.typed.clear();
        self.code_message.clear();
        ctx.pop_back(CODE);
        state(ctx).set_view("list".into());
        self.show(ctx);
        let index = change.as_ref().and_then(|c| self.networks.iter().position(|n| n.ssid == c.ssid()));
        match (index, change) {
            (Some(i), Some(Change::Forget(_))) => ctx.focus_item(&format!("network-forget-{i}")),
            (Some(i), _) => ctx.focus_item(&format!("network-row-{i}")),
            (None, _) => ctx.focus_item("network-back"),
        }
    }

    fn type_digit(&mut self, ctx: &mut Ctx, digit: char) {
        if self.typed.len() >= CODE_LENGTH {
            return;
        }
        self.typed.push(digit);
        self.code_message.clear();
        if self.typed.len() == CODE_LENGTH {
            if ctx.code_is_right(&self.typed) {
                ctx.code_entered();
                let change = self.asking.clone();
                self.leave_code(ctx);
                match change {
                    Some(Change::Forget(ssid)) => self.forget(ctx, &ssid),
                    Some(Change::Join(ssid)) => {
                        if let Some(n) = self.networks.iter().find(|n| n.ssid == ssid).cloned() {
                            self.join(ctx, &n);
                        }
                    }
                    None => {}
                }
                return;
            }
            self.typed.clear();
            self.code_message = "That code is not right. Try again.".into();
        }
        self.show(ctx);
    }

    fn index_after(item: &str, prefix: &str) -> Option<usize> {
        item.strip_prefix(prefix).and_then(|i| i.parse().ok())
    }

    fn focus_network(&self, ctx: &mut Ctx, ssid: &str) {
        match self.networks.iter().position(|n| n.ssid == ssid) {
            Some(i) => ctx.focus_item(&format!("network-row-{i}")),
            None => ctx.focus_item("network-back"),
        }
    }
}

impl Screen for Network {
    fn enter(&mut self, ctx: &mut Ctx, view: &str) {
        *self = Network { status: ctx.shared.network.clone(), ..Network::default() };
        state(ctx).set_view("list".into());
        if view == "no-adapter" {
            self.sample_status =
                Some(NetworkStatus { kind: ConnectionKind::Wired, internet: true, ..NetworkStatus::default() });
        }
        self.show(ctx);
        self.scan(ctx);
        match view {
            "password" => self.ask_password(ctx, SAMPLE_NEW_NETWORK),
            "code" => {
                // The sample list: the saved network is in it once the scan answered.
                self.networks = vec![WifiNetwork {
                    ssid: SAMPLE_KNOWN_NETWORK.into(),
                    signal: 82,
                    secure: true,
                    known: true,
                    connected: false,
                }];
                self.ask_code(ctx, Change::Forget(SAMPLE_KNOWN_NETWORK.into()));
            }
            FORGET => {
                self.networks = vec![WifiNetwork {
                    ssid: SAMPLE_KNOWN_NETWORK.into(),
                    signal: 82,
                    secure: true,
                    known: true,
                    connected: false,
                }];
                self.show(ctx);
                self.ask_forget(ctx, 0);
            }
            _ => ctx.focus_item("network-back"),
        }
    }

    fn leave(&mut self, _ctx: &mut Ctx) {
        self.asking = None;
        self.forgetting = None;
        self.typed.clear();
    }

    fn select(&mut self, ctx: &mut Ctx, item: &str) {
        if let Some(d) = item.strip_prefix("network-code-").and_then(|d| d.chars().next()).filter(char::is_ascii_digit)
        {
            self.type_digit(ctx, d);
            return;
        }
        match item {
            "network-back" => ctx.close(),
            "network-scan" => self.scan(ctx),
            "network-code-cancel" => self.leave_code(ctx),
            FORGET_NO => {
                self.leave_forget(ctx);
            }
            FORGET_YES => {
                if let Some(ssid) = self.leave_forget(ctx) {
                    self.start_forget(ctx, ssid);
                }
            }
            "network-code-delete" => {
                self.typed.pop();
                self.show(ctx);
            }
            _ => {
                if let Some(i) = Self::index_after(item, "network-row-") {
                    self.choose(ctx, i);
                } else if let Some(i) = Self::index_after(item, "network-forget-") {
                    self.ask_forget(ctx, i);
                }
            }
        }
    }

    fn back(&mut self, ctx: &mut Ctx, key: &str) {
        if key == CODE {
            self.leave_code(ctx);
        } else if key == FORGET {
            self.leave_forget(ctx);
        }
    }

    fn action(&mut self, ctx: &mut Ctx, action: Action) {
        if let Some(d) = digit_of(action)
            && self.asking.is_some()
        {
            self.type_digit(ctx, char::from(b'0' + d));
        }
    }

    fn text_entered(&mut self, ctx: &mut Ctx, key: &str, text: &str, done: bool) {
        if key != PASSWORD {
            return;
        }
        self.password = text.to_string();
        let Some(ssid) = self.joining.clone() else { return };
        if !done {
            // Back: nothing is sent; the text waits for the next try.
            self.focus_network(ctx, &ssid);
            return;
        }
        if text.is_empty() {
            self.message = Some((format!("{ssid} needs a password. Choose it again to type one."), true));
            self.show(ctx);
            self.focus_network(ctx, &ssid);
            return;
        }
        self.connect(ctx, &ssid, Some(text.to_string()));
        self.focus_network(ctx, &ssid);
    }

    fn message(&mut self, ctx: &mut Ctx, message: &DaemonMessage) {
        match message {
            DaemonMessage::Network { status } => self.status = Some(status.clone()),
            DaemonMessage::WifiNetworks { networks } => {
                self.networks = networks.clone();
                if self.waiting == Waiting::Scan {
                    self.waiting = Waiting::Nothing;
                }
            }
            DaemonMessage::WifiResult { ok, message } => {
                if *ok
                    && let Waiting::Connect(ssid) = &self.waiting
                    && self.joining.as_deref() == Some(ssid.as_str())
                {
                    self.joining = None;
                    self.password.clear();
                }
                self.waiting = Waiting::Nothing;
                self.message = Some((message.clone(), !ok));
            }
            _ => return,
        }
        if ctx.is_shown() {
            self.show(ctx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_connection_in_words() {
        let wired = NetworkStatus { kind: ConnectionKind::Wired, internet: true, ..Default::default() };
        assert_eq!(describe(Some(&wired)).0, "Connected by cable");
        let wifi = NetworkStatus {
            kind: ConnectionKind::Wifi,
            internet: false,
            ssid: Some("Home-5G".into()),
            signal: Some(70),
            wifi_adapter: true,
        };
        let (headline, line, warning) = describe(Some(&wifi));
        assert_eq!(headline, "Connected to Home-5G");
        assert!(line.starts_with("No internet") && warning);
        let none = NetworkStatus::default();
        assert_eq!(describe(Some(&none)), ("Not connected".into(), "Plug in a network cable.".into(), true));
    }

    /// Code-quality review #10: the Network screen's headline is the home
    /// chip's words, and both show the same icon.
    #[test]
    fn the_screen_and_the_home_chip_say_the_same() {
        let statuses = [
            NetworkStatus { kind: ConnectionKind::Wired, internet: true, ..NetworkStatus::default() },
            NetworkStatus {
                kind: ConnectionKind::Wifi,
                ssid: Some("Home".into()),
                signal: Some(40),
                ..NetworkStatus::default()
            },
            NetworkStatus { kind: ConnectionKind::Wifi, ..NetworkStatus::default() },
            NetworkStatus::default(),
        ];
        for status in &statuses {
            let (headline, ..) = describe(Some(status));
            let (chip_icon, _, chip_label, _) = crate::data::network_chip(Some(status));
            let said = chip_label.trim_start_matches("Network: ").trim_end_matches(", no internet");
            assert_eq!(headline.to_lowercase(), said.to_lowercase(), "{status:?}");
            assert_eq!(crate::data::network_words(Some(status)).0, chip_icon);
        }
    }
}
