//! How the TV is connected. Android lets no ordinary app list, join or leave
//! Wi-Fi networks: its own settings do that.

use std::net::Ipv4Addr;

use jni::objects::{JObject, JValue};
use jni::{Env, jni_sig, jni_str};
use launcher_core::android::{java, text};
use launcher_core::protocol::{ConnectionKind, NetworkStatus, WifiNetwork};

pub use crate::platform::pairing_code;
use crate::platform::{HomeAddress, NetworkControl, WifiError};

/// `NetworkCapabilities.TRANSPORT_WIFI`, `TRANSPORT_ETHERNET` and `NET_CAPABILITY_VALIDATED`.
const WIFI: i32 = 1;
const ETHERNET: i32 = 3;
const REACHES_THE_INTERNET: i32 = 16;

pub struct AndroidNetwork;

impl NetworkControl for AndroidNetwork {
    fn status(&self) -> NetworkStatus {
        java(status).unwrap_or_default()
    }
    fn scan(&self) -> Result<Vec<WifiNetwork>, WifiError> {
        Err(WifiError::NoAdapter)
    }
    fn networks(&self) -> Result<Vec<WifiNetwork>, WifiError> {
        Err(WifiError::NoAdapter)
    }
    fn connect(&self, _: &str, _: Option<&str>) -> Result<(), WifiError> {
        Err(WifiError::NoAdapter)
    }
    fn forget(&self, _: &str) -> Result<(), WifiError> {
        Err(WifiError::NoAdapter)
    }
    fn disconnect(&self) -> Result<(), WifiError> {
        Err(WifiError::NoAdapter)
    }
}

/// The TV's address on the home network, for the phone remote.
pub fn phone_address() -> Option<HomeAddress> {
    let (ip, prefix) = java(addresses).ok()?.into_iter().find(|(ip, _)| ip.is_private())?;
    Some(HomeAddress { ip, prefix, private: None })
}

/// The IPv4 addresses of the connection in use, when it is a cable or Wi-Fi.
fn addresses<'l>(env: &mut Env<'l>, context: &JObject<'l>) -> jni::errors::Result<Vec<(Ipv4Addr, u8)>> {
    let mut found = Vec::new();
    let Some((manager, network)) = connection(env, context)? else { return Ok(found) };
    let status = status_of(env, &manager, &network)?;
    if status.kind == ConnectionKind::None {
        return Ok(found);
    }
    let sig = jni_sig!("(Landroid/net/Network;)Landroid/net/LinkProperties;");
    let link = env.call_method(&manager, jni_str!("getLinkProperties"), sig, &[JValue::Object(&network)])?.l()?;
    if link.is_null() {
        return Ok(found);
    }
    let list = env.call_method(&link, jni_str!("getLinkAddresses"), jni_sig!("()Ljava/util/List;"), &[])?.l()?;
    for i in 0..env.call_method(&list, jni_str!("size"), jni_sig!("()I"), &[])?.i()? {
        let one = env.call_method(&list, jni_str!("get"), jni_sig!("(I)Ljava/lang/Object;"), &[JValue::Int(i)])?.l()?;
        let prefix = env.call_method(&one, jni_str!("getPrefixLength"), jni_sig!("()I"), &[])?.i()?;
        let sig = jni_sig!("()Ljava/net/InetAddress;");
        let address = env.call_method(&one, jni_str!("getAddress"), sig, &[])?.l()?;
        let written =
            env.call_method(&address, jni_str!("getHostAddress"), jni_sig!("()Ljava/lang/String;"), &[])?.l()?;
        if let (Ok(ip), Ok(prefix)) = (text(env, &written)?.parse(), u8::try_from(prefix)) {
            found.push((ip, prefix));
        }
    }
    Ok(found)
}

/// Android's `ConnectivityManager` and the network in use.
fn connection<'l>(env: &mut Env<'l>, context: &JObject<'l>) -> jni::errors::Result<Option<(JObject<'l>, JObject<'l>)>> {
    let name = env.new_string("connectivity")?;
    let sig = jni_sig!("(Ljava/lang/String;)Ljava/lang/Object;");
    let manager = env.call_method(context, jni_str!("getSystemService"), sig, &[JValue::Object(&name)])?.l()?;
    let sig = jni_sig!("()Landroid/net/Network;");
    let network = env.call_method(&manager, jni_str!("getActiveNetwork"), sig, &[])?.l()?;
    Ok(if network.is_null() { None } else { Some((manager, network)) })
}

fn status<'l>(env: &mut Env<'l>, context: &JObject<'l>) -> jni::errors::Result<NetworkStatus> {
    match connection(env, context)? {
        Some((manager, network)) => status_of(env, &manager, &network),
        None => Ok(NetworkStatus::default()),
    }
}

fn status_of(env: &mut Env, manager: &JObject, network: &JObject) -> jni::errors::Result<NetworkStatus> {
    let sig = jni_sig!("(Landroid/net/Network;)Landroid/net/NetworkCapabilities;");
    let args = [JValue::Object(network)];
    let can = env.call_method(manager, jni_str!("getNetworkCapabilities"), sig, &args)?.l()?;
    if can.is_null() {
        return Ok(NetworkStatus::default());
    }
    let mut has = |what, number| env.call_method(&can, what, jni_sig!("(I)Z"), &[JValue::Int(number)])?.z();
    let kind = if has(jni_str!("hasTransport"), WIFI)? {
        ConnectionKind::Wifi
    } else if has(jni_str!("hasTransport"), ETHERNET)? {
        ConnectionKind::Wired
    } else {
        ConnectionKind::None
    };
    let internet = has(jni_str!("hasCapability"), REACHES_THE_INTERNET)?;
    Ok(NetworkStatus { kind, internet, ..NetworkStatus::default() })
}
