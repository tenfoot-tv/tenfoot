//! The network on Linux. How this computer is connected is read from `/proc`
//! and `/sys` (cheap: polled every few seconds); Wi-Fi goes through
//! NetworkManager, which Debian, Ubuntu, Fedora and CachyOS desktops all use.
//! Without it, the status still works and Wi-Fi says what is missing.
//!
//! Needs device test: no computer with Wi-Fi has run this yet.

use std::collections::HashMap;
use std::io::Read;
use std::net::{Ipv4Addr, UdpSocket};
use std::path::Path;
use std::time::{Duration, Instant};

use launcher_core::protocol::{ConnectionKind, NetworkStatus, WifiNetwork};
use zbus::blocking::connection::Builder;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

use crate::platform::{NetworkControl, WifiError};

const NM: &str = "org.freedesktop.NetworkManager";
const NM_PATH: &str = "/org/freedesktop/NetworkManager";
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const WIRELESS: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const POINT: &str = "org.freedesktop.NetworkManager.AccessPoint";
const SETTINGS: &str = "org.freedesktop.NetworkManager.Settings";
const SAVED: &str = "org.freedesktop.NetworkManager.Settings.Connection";
const ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";
const ANSWER: Duration = Duration::from_secs(10);
/// How long joining may take, password check and address included.
const JOIN: Duration = Duration::from_secs(45);
const SCAN: Duration = Duration::from_secs(8);

type Settings = HashMap<String, HashMap<String, OwnedValue>>;

// ----- what /proc and /sys say ------------------------------------------------

/// One line of `/proc/net/route`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Route {
    card: String,
    to: Ipv4Addr,
    gateway: Ipv4Addr,
    mask: Ipv4Addr,
    metric: u32,
}

fn parse_routes(text: &str) -> Vec<Route> {
    let address = |hex: &str| u32::from_str_radix(hex, 16).ok().map(|n| Ipv4Addr::from(n.to_ne_bytes()));
    text.lines()
        .skip(1)
        .filter_map(|line| {
            let f: Vec<&str> = line.split_whitespace().collect();
            Some(Route {
                card: f.first()?.to_string(),
                to: address(f.get(1)?)?,
                gateway: address(f.get(2)?)?,
                metric: f.get(6)?.parse().ok()?,
                mask: address(f.get(7)?)?,
            })
        })
        .collect()
}

/// The way out: the default route with the lowest metric, on a real card (not
/// a VPN's or a container's).
fn way_out(routes: &[Route], real: impl Fn(&str) -> bool) -> Option<&Route> {
    let default = routes.iter().filter(|r| r.to.is_unspecified() && !r.gateway.is_unspecified() && real(&r.card));
    default.min_by_key(|r| r.metric)
}

fn is_real(card: &str) -> bool {
    Path::new("/sys/class/net").join(card).join("device").exists()
}

fn is_wifi(card: &str) -> bool {
    Path::new("/sys/class/net").join(card).join("wireless").exists()
}

fn routes() -> Vec<Route> {
    parse_routes(&std::fs::read_to_string("/proc/net/route").unwrap_or_default())
}

/// This computer's address on the home network, for the phone remote: a cable
/// or Wi-Fi card with a gateway and a private address.
pub fn phone_address() -> Option<(Ipv4Addr, u8)> {
    let routes = routes();
    let out = way_out(&routes, is_real)?;
    // Connecting a datagram socket sends nothing: the system only chooses
    // the address it would send from.
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((out.gateway, 9)).ok()?;
    let std::net::IpAddr::V4(ip) = socket.local_addr().ok()?.ip() else { return None };
    let near = routes.iter().find(|r| {
        r.card == out.card && r.gateway.is_unspecified() && !r.mask.is_unspecified() && (ip & r.mask) == r.to
    })?;
    ip.is_private().then(|| (ip, u8::try_from(near.mask.to_bits().leading_ones()).unwrap_or(32)))
}

/// Four random digits from the system's generator.
pub fn pairing_code() -> Option<String> {
    let mut random = std::fs::File::open("/dev/urandom").ok()?;
    let mut bytes = [0; 4];
    random.read_exact(&mut bytes).ok()?;
    Some(format!("{:04}", u32::from_ne_bytes(bytes) % 10_000))
}

// ----- NetworkManager ------------------------------------------------------------

pub struct LinuxNetwork;

fn bus() -> Result<Connection, WifiError> {
    Builder::system().and_then(|b| b.method_timeout(ANSWER).build()).map_err(|_| WifiError::ServiceMissing)
}

fn failed(e: impl std::fmt::Display) -> WifiError {
    WifiError::Failed(e.to_string())
}

fn proxy<'a>(bus: &'a Connection, path: &'a str, interface: &'a str) -> Result<Proxy<'a>, WifiError> {
    zbus::blocking::proxy::Builder::new(bus)
        .destination(NM)
        .and_then(|b| b.path(path))
        .and_then(|b| b.interface(interface))
        .and_then(|b| b.cache_properties(zbus::proxy::CacheProperties::No).build())
        .map_err(failed)
}

struct Card {
    path: OwnedObjectPath,
    /// NetworkManager's number: 20 unavailable, 30 disconnected, 100 joined.
    state: u32,
}

fn wifi_card(bus: &Connection) -> Result<Card, WifiError> {
    let nm = proxy(bus, NM_PATH, NM)?;
    let devices: Vec<OwnedObjectPath> = nm.call("GetDevices", &()).map_err(|_| WifiError::ServiceMissing)?;
    let card = devices.into_iter().find_map(|path| {
        let d = proxy(bus, path.as_str(), DEVICE).ok()?;
        // 2 is Wi-Fi; "managed" off: another program looks after it.
        let ours = d.get_property::<u32>("DeviceType").ok()? == 2 && d.get_property::<bool>("Managed").ok()?;
        let state = d.get_property("State").ok()?;
        drop(d);
        ours.then_some(Card { path, state })
    });
    let card = card.ok_or(WifiError::NoAdapter)?;
    let on = |what: &str| nm.get_property::<bool>(what).unwrap_or(true);
    if on("WirelessEnabled") && on("WirelessHardwareEnabled") { Ok(card) } else { Err(WifiError::RadioOff) }
}

struct Point {
    path: OwnedObjectPath,
    ssid: String,
    signal: u8,
    security: Security,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Security {
    Open,
    /// A password (WPA or WPA2, or both WPA2 and WPA3).
    Password,
    /// WPA3 only.
    Sae,
    Wep,
    /// A company sign-in.
    Company,
}

/// From an access point's `Flags`, `WpaFlags` and `RsnFlags`.
fn security(flags: u32, wpa: u32, rsn: u32) -> Security {
    let keys = wpa | rsn;
    match (keys & 0x100 != 0, keys & 0x400 != 0) {
        (true, _) => Security::Password,
        (_, true) => Security::Sae,
        _ if keys & 0x200 != 0 => Security::Company,
        _ if flags & 1 != 0 => Security::Wep,
        _ => Security::Open,
    }
}

fn points(bus: &Connection, card: &Card) -> Result<Vec<Point>, WifiError> {
    let w = proxy(bus, card.path.as_str(), WIRELESS)?;
    let paths: Vec<OwnedObjectPath> = w.call("GetAllAccessPoints", &()).map_err(failed)?;
    let read = |path: OwnedObjectPath| {
        let p = proxy(bus, path.as_str(), POINT).ok()?;
        let number = |what: &str| p.get_property::<u32>(what).unwrap_or(0);
        let ssid = String::from_utf8_lossy(&p.get_property::<Vec<u8>>("Ssid").ok()?).into_owned();
        let signal = p.get_property::<u8>("Strength").unwrap_or(0).min(100);
        let security = security(number("Flags"), number("WpaFlags"), number("RsnFlags"));
        drop(p);
        // A network that hides its name has none.
        (!ssid.trim_matches('\0').is_empty()).then_some(Point { path, ssid, signal, security })
    };
    Ok(paths.into_iter().filter_map(read).collect())
}

/// The saved Wi-Fi networks: their name and NetworkManager's path to them.
fn saved(bus: &Connection) -> Result<Vec<(String, OwnedObjectPath)>, WifiError> {
    let s = proxy(bus, "/org/freedesktop/NetworkManager/Settings", SETTINGS)?;
    let paths: Vec<OwnedObjectPath> = s.call("ListConnections", &()).map_err(failed)?;
    let name = |path: &OwnedObjectPath| {
        let all: Settings = proxy(bus, path.as_str(), SAVED).ok()?.call("GetSettings", &()).ok()?;
        let ssid = all.get("802-11-wireless")?.get("ssid")?.try_clone().ok()?;
        Some(String::from_utf8_lossy(&Vec::<u8>::try_from(ssid).ok()?).into_owned())
    };
    Ok(paths.into_iter().filter_map(|p| Some((name(&p)?, p))).collect())
}

fn joined(bus: &Connection, card: &Card) -> Option<Point> {
    let w = proxy(bus, card.path.as_str(), WIRELESS).ok()?;
    let now: OwnedObjectPath = w.get_property("ActiveAccessPoint").ok()?;
    points(bus, card).ok()?.into_iter().find(|p| p.path == now)
}

/// One entry for each name, the strongest point of each, the joined one first.
fn listed(points: Vec<Point>, saved: &[String], joined: Option<&str>) -> Vec<WifiNetwork> {
    let mut best: HashMap<String, Point> = HashMap::new();
    for p in points {
        if best.get(&p.ssid).is_none_or(|b| b.signal < p.signal) {
            best.insert(p.ssid.clone(), p);
        }
    }
    let mut out: Vec<WifiNetwork> = best
        .into_values()
        .map(|p| WifiNetwork {
            signal: p.signal,
            secure: p.security != Security::Open,
            known: saved.contains(&p.ssid),
            connected: joined == Some(p.ssid.as_str()),
            ssid: p.ssid,
        })
        .collect();
    out.sort_by(|a, b| (b.connected, b.signal, &a.ssid).cmp(&(a.connected, a.signal, &b.ssid)));
    out
}

/// The settings for a network that is not saved yet.
fn new_settings<'a>(
    point: &Point,
    password: Option<&'a str>,
) -> Result<HashMap<&'static str, HashMap<&'static str, Value<'a>>>, WifiError> {
    let key = match point.security {
        Security::Open => return Ok(HashMap::new()),
        Security::Password => "wpa-psk",
        Security::Sae => "sae",
        Security::Wep => return Err(WifiError::Unsupported("WEP".into())),
        Security::Company => return Err(WifiError::Unsupported("a company sign-in".into())),
    };
    let password = password.filter(|p| !p.is_empty()).ok_or(WifiError::NeedsPassword)?;
    let secret = HashMap::from([("key-mgmt", Value::from(key)), ("psk", Value::from(password))]);
    Ok(HashMap::from([("802-11-wireless-security", secret)]))
}

/// Waits until the network is joined or refused.
fn wait_joined(bus: &Connection, card: &Card, active: &OwnedObjectPath) -> Result<(), WifiError> {
    let started = Instant::now();
    while started.elapsed() < JOIN {
        // 2 joined, 4 ended; the object goes away once it has ended.
        match proxy(bus, active.as_str(), ACTIVE)?.get_property::<u32>("State") {
            Ok(2) => return Ok(()),
            Ok(0 | 1) => std::thread::sleep(Duration::from_millis(250)),
            _ => {
                let why = proxy(bus, card.path.as_str(), DEVICE)?.get_property::<(u32, u32)>("StateReason");
                return Err(match why.map(|(_, reason)| reason) {
                    // No secrets, and the ways a wrong password shows itself.
                    Ok(7..=11) => WifiError::WrongPassword,
                    Ok(53) => WifiError::NotFound,
                    Ok(reason) => WifiError::Failed(format!("NetworkManager reason {reason}")),
                    Err(e) => failed(e),
                });
            }
        }
    }
    Err(WifiError::TimedOut)
}

impl NetworkControl for LinuxNetwork {
    fn status(&self) -> NetworkStatus {
        let routes = routes();
        let kind = match way_out(&routes, is_real) {
            Some(r) if is_wifi(&r.card) => ConnectionKind::Wifi,
            Some(_) => ConnectionKind::Wired,
            None => ConnectionKind::None,
        };
        let mut status = NetworkStatus { kind, internet: kind != ConnectionKind::None, ..Default::default() };
        let Ok(bus) = bus() else { return status };
        // 4 is "the internet answers"; 0 and unknown mean nobody looks.
        if let Ok(reach) = proxy(&bus, NM_PATH, NM).and_then(|p| p.get_property::<u32>("Connectivity").map_err(failed))
            && (1..4).contains(&reach)
        {
            status.internet = false;
        }
        if let Ok(card) = wifi_card(&bus) {
            status.wifi_adapter = true;
            if kind == ConnectionKind::Wifi
                && let Some(point) = joined(&bus, &card)
            {
                status.ssid = Some(point.ssid);
                status.signal = Some(point.signal);
            }
        }
        status
    }

    fn scan(&self) -> Result<Vec<WifiNetwork>, WifiError> {
        let bus = bus()?;
        let card = wifi_card(&bus)?;
        let w = proxy(&bus, card.path.as_str(), WIRELESS)?;
        let last = || w.get_property::<i64>("LastScan").unwrap_or(0);
        let before = last();
        // Refused when it has only just looked: then what it knows is fresh.
        if w.call_method("RequestScan", &(HashMap::<&str, Value<'_>>::new(),)).is_ok() {
            let started = Instant::now();
            while last() == before && started.elapsed() < SCAN {
                std::thread::sleep(Duration::from_millis(250));
            }
        }
        self.networks()
    }

    fn networks(&self) -> Result<Vec<WifiNetwork>, WifiError> {
        let bus = bus()?;
        let card = wifi_card(&bus)?;
        let saved: Vec<String> = saved(&bus)?.into_iter().map(|(name, _)| name).collect();
        let now = joined(&bus, &card).map(|p| p.ssid);
        Ok(listed(points(&bus, &card)?, &saved, now.as_deref()))
    }

    fn connect(&self, ssid: &str, password: Option<&str>) -> Result<(), WifiError> {
        let bus = bus()?;
        let card = wifi_card(&bus)?;
        let nm = proxy(&bus, NM_PATH, NM)?;
        let found = points(&bus, &card)?.into_iter().filter(|p| p.ssid == ssid).max_by_key(|p| p.signal);
        let point = found.ok_or(WifiError::NotFound)?;
        let old = saved(&bus)?.into_iter().find(|(name, _)| name == ssid).map(|(_, path)| path);
        // A saved network without a new password: only join it.
        if let (Some(old), None) = (&old, password) {
            let active: OwnedObjectPath =
                nm.call("ActivateConnection", &(old, &card.path, &point.path)).map_err(failed)?;
            return wait_joined(&bus, &card, &active);
        }
        let settings = new_settings(&point, password)?;
        let (new, active): (OwnedObjectPath, OwnedObjectPath) =
            nm.call("AddAndActivateConnection", &(settings, &card.path, &point.path)).map_err(failed)?;
        let result = wait_joined(&bus, &card, &active);
        // Keep one entry: the new one if it worked, else the one from before.
        let leave = if result.is_ok() { old } else { Some(new) };
        if let Some(path) = leave {
            let _ = proxy(&bus, path.as_str(), SAVED)?.call_method("Delete", &());
        }
        result
    }

    fn forget(&self, ssid: &str) -> Result<(), WifiError> {
        let bus = bus()?;
        for (_, path) in saved(&bus)?.into_iter().filter(|(name, _)| name == ssid) {
            proxy(&bus, path.as_str(), SAVED)?.call_method("Delete", &()).map_err(failed)?;
        }
        Ok(())
    }

    fn disconnect(&self) -> Result<(), WifiError> {
        let bus = bus()?;
        let card = wifi_card(&bus)?;
        // 30: not joined to anything.
        if card.state <= 30 {
            return Ok(());
        }
        proxy(&bus, card.path.as_str(), DEVICE)?.call_method("Disconnect", &()).map(drop).map_err(failed)
    }

    fn missing(&self) -> Option<String> {
        let there = bus().is_ok_and(|b| proxy(&b, NM_PATH, NM).is_ok_and(|p| p.get_property::<u32>("State").is_ok()));
        (!there).then(|| {
            crate::supervisor::missing_line(
                "NetworkManager (Wi-Fi)",
                "install the package network-manager, or use a cable",
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROUTES: &str = "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\n\
        tun0\t00000000\t0100080A\t0003\t0\t0\t50\t00000000\t0\t0\t0\n\
        wlan0\t00000000\t0101A8C0\t0003\t0\t0\t600\t00000000\t0\t0\t0\n\
        eth0\t00000000\t0101A8C0\t0003\t0\t0\t100\t00000000\t0\t0\t0\n\
        eth0\t0001A8C0\t00000000\t0001\t0\t0\t100\t00FFFFFF\t0\t0\t0\n";

    #[test]
    fn the_way_out_is_a_real_card_and_the_best_one() {
        let routes = parse_routes(ROUTES);
        assert_eq!(routes.len(), 4);
        let out = way_out(&routes, |card| card != "tun0").unwrap();
        assert_eq!((out.card.as_str(), out.gateway), ("eth0", Ipv4Addr::new(192, 168, 1, 1)));
        assert_eq!(routes[3].mask, Ipv4Addr::new(255, 255, 255, 0));
        assert_eq!(way_out(&routes, |_| false), None);
    }

    #[test]
    fn a_pairing_code_is_four_digits() {
        let code = pairing_code().unwrap();
        assert!(code.len() == 4 && code.bytes().all(|b| b.is_ascii_digit()));
    }

    fn point(ssid: &str, signal: u8, security: Security) -> Point {
        Point { path: OwnedObjectPath::try_from("/a").unwrap(), ssid: ssid.into(), signal, security }
    }

    #[test]
    fn one_line_for_each_network() {
        let points = vec![
            point("Home", 40, Security::Password),
            point("Home", 80, Security::Password),
            point("Cafe", 90, Security::Open),
        ];
        let list = listed(points, &["Home".to_string()], Some("Home"));
        assert_eq!(list.len(), 2);
        assert_eq!((list[0].ssid.as_str(), list[0].signal, list[0].known, list[0].connected), ("Home", 80, true, true));
        assert!(!list[1].secure && !list[1].known);
    }

    #[test]
    fn security_and_what_joining_needs() {
        assert_eq!(security(0, 0, 0), Security::Open);
        assert_eq!(security(1, 0, 0), Security::Wep);
        assert_eq!(security(1, 0, 0x188), Security::Password);
        assert_eq!(security(1, 0, 0x588), Security::Password, "WPA2 and WPA3 together");
        assert_eq!(security(1, 0, 0x488), Security::Sae);
        assert_eq!(security(1, 0, 0x288), Security::Company);
        let ask = |s, password| new_settings(&point("x", 1, s), password).map(|m| m.len());
        assert_eq!(ask(Security::Open, None), Ok(0));
        assert_eq!(ask(Security::Password, None), Err(WifiError::NeedsPassword));
        assert_eq!(ask(Security::Password, Some("secret12")), Ok(1));
        assert!(matches!(ask(Security::Company, Some("a")), Err(WifiError::Unsupported(_))));
    }
}
