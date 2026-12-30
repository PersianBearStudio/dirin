//! Guest mode: this machine joins someone else's network.
//!
//! A D2 whole-profile code is the normal path; a config file and a D1 address
//! update still work. Nothing is written to /etc by the unprivileged user.

use std::collections::BTreeMap;
use std::fs;
use std::net::Ipv4Addr;

use serde::{Deserialize, Serialize};

use crate::engine;
use crate::keys;
use crate::netinfo;
use crate::paths;
use crate::sharecode::{self, Profile};
use crate::state::now_secs;
use crate::wgconf::WgConf;

pub const GUEST_IFACE: &str = "dirin-guest";
pub const HANDSHAKE_MAX_AGE: i64 = 180;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GuestProfile {
    #[serde(default)]
    pub endpoint: String,
    #[serde(default)]
    pub port: u16,
    #[serde(default)]
    pub host_public: String,
    #[serde(default)]
    pub allowed: String,
    #[serde(default)]
    pub subnet: String,
    #[serde(default)]
    pub host_name: String,
    #[serde(default = "default_guest_iface")]
    pub interface: String,
    #[serde(default)]
    pub code: String,
    #[serde(default)]
    pub saved_at: f64,
    #[serde(default)]
    pub source: String,
}

fn default_guest_iface() -> String {
    GUEST_IFACE.into()
}

impl Default for GuestProfile {
    fn default() -> Self {
        GuestProfile {
            endpoint: String::new(),
            port: 0,
            host_public: String::new(),
            allowed: String::new(),
            subnet: String::new(),
            host_name: String::new(),
            interface: GUEST_IFACE.into(),
            code: String::new(),
            saved_at: 0.0,
            source: String::new(),
        }
    }
}

impl GuestProfile {
    pub fn ready(&self) -> bool {
        !self.endpoint.is_empty() && !self.host_public.is_empty()
    }
}

pub fn load_profile() -> GuestProfile {
    fs::read_to_string(paths::guest_profile_file())
        .ok()
        .and_then(|text| serde_json::from_str::<GuestProfile>(&text).ok())
        .unwrap_or_default()
}

pub fn save_profile(profile: &GuestProfile) -> Result<(), String> {
    let text = serde_json::to_string_pretty(profile).map_err(|e| e.to_string())? + "\n";
    paths::secure_write(&paths::guest_profile_file(), &text).map_err(|e| e.to_string())
}

pub fn load_saved_config() -> String {
    fs::read_to_string(paths::guest_conf_file()).unwrap_or_default()
}

pub fn save_saved_config(text: &str) -> Result<(), String> {
    paths::secure_write(&paths::guest_conf_file(), text).map_err(|e| e.to_string())
}

pub fn read_config(text: &str) -> BTreeMap<String, String> {
    let conf = WgConf::parse(text);
    let mut out = BTreeMap::new();
    out.insert(
        "private_key".into(),
        conf.get("Interface", "PrivateKey", ""),
    );
    out.insert("address".into(), conf.get("Interface", "Address", ""));
    out.insert("mtu".into(), conf.get("Interface", "MTU", ""));
    out.insert("dns".into(), conf.get("Interface", "DNS", ""));
    out.insert("public_key".into(), conf.get("Peer", "PublicKey", ""));
    out.insert("endpoint".into(), conf.get("Peer", "Endpoint", ""));
    out.insert("allowed_ips".into(), conf.get("Peer", "AllowedIPs", ""));
    out.insert(
        "keepalive".into(),
        conf.get("Peer", "PersistentKeepalive", ""),
    );
    out
}

pub fn subnet_of(address: &str) -> String {
    let Ok((ip, prefix)) = sharecode::parse_cidr(address) else {
        return String::new();
    };
    let mask = if prefix == 0 {
        0
    } else if prefix >= 32 {
        u32::MAX
    } else {
        u32::MAX << (32 - prefix)
    };
    let network = Ipv4Addr::from(u32::from(ip) & mask);
    format!("{network}/{prefix}")
}

pub fn host_ip_of(address: &str) -> String {
    let Ok((ip, prefix)) = sharecode::parse_cidr(address) else {
        return String::new();
    };
    let mask = if prefix == 0 {
        0
    } else if prefix >= 32 {
        u32::MAX
    } else {
        u32::MAX << (32 - prefix)
    };
    let network = u32::from(ip) & mask;
    Ipv4Addr::from(network.wrapping_add(1)).to_string()
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ImportResult {
    pub ok: bool,
    pub source: String,
    pub endpoint: String,
    pub port: u16,
    pub host_public: String,
    pub address: String,
    pub allowed: String,
    pub subnet: String,
    pub summary: String,
    pub error: String,
    pub text: String,
}

fn endpoint_parts(endpoint: &str) -> (String, u16) {
    if let Some((host, tail)) = endpoint.rsplit_once(':') {
        if let Ok(port) = tail.parse::<u16>() {
            return (host.to_string(), port);
        }
    }
    (endpoint.to_string(), 51820)
}

pub fn inspect_config(text: &str) -> ImportResult {
    let values = read_config(text);
    let mut result = ImportResult {
        text: text.to_string(),
        ..Default::default()
    };
    let private = values.get("private_key").cloned().unwrap_or_default();
    let public = values.get("public_key").cloned().unwrap_or_default();
    let address = values.get("address").cloned().unwrap_or_default();
    let endpoint_raw = values.get("endpoint").cloned().unwrap_or_default();
    if private.is_empty() || public.is_empty() || address.is_empty() {
        result.error = "The file is missing a key or an address".into();
        return result;
    }
    if !keys::is_valid_key(&private) || !keys::is_valid_key(&public) {
        result.error = "The file has an invalid WireGuard key".into();
        return result;
    }
    let (endpoint, port) = endpoint_parts(&endpoint_raw);
    if endpoint.is_empty() {
        result.error = "The file has no endpoint; enter the host address with a code".into();
        return result;
    }
    result.ok = true;
    result.source = "file".into();
    result.endpoint = endpoint;
    result.port = port;
    result.host_public = public;
    result.address = address.clone();
    result.allowed = values.get("allowed_ips").cloned().unwrap_or_default();
    result.subnet = subnet_of(&address);
    result.summary = format!("{}:{}", result.endpoint, result.port);
    result
}

pub fn load_config_file(path: &std::path::Path) -> ImportResult {
    match fs::read_to_string(path) {
        Ok(text) => inspect_config(&text),
        Err(err) => ImportResult {
            error: err.to_string(),
            ..Default::default()
        },
    }
}

pub fn update_endpoint(text: &str, endpoint: &str, port: u16) -> String {
    let mut conf = WgConf::parse(text);
    conf.set("Peer", "Endpoint", &format!("{endpoint}:{port}"));
    conf.dumps("")
}

pub fn parse_input(text: &str, expected_host_public: &str, peers: usize) -> ImportResult {
    let value = text.trim();
    let mut result = ImportResult::default();
    if value.is_empty() {
        result.error = "Nothing was entered".into();
        return result;
    }
    if sharecode::looks_like_profile(value) {
        return match sharecode::decode_profile(value) {
            Ok(profile) => {
                let out = ImportResult {
                    ok: true,
                    source: "code".into(),
                    endpoint: profile.endpoint.clone(),
                    port: profile.port,
                    host_public: profile.host_public.clone(),
                    address: profile.address.clone(),
                    allowed: profile.allowed_ips(),
                    subnet: subnet_of(&profile.address),
                    summary: format!("{}:{}", profile.endpoint, profile.port),
                    text: profile.conf_text(),
                    ..Default::default()
                };
                out
            }
            Err(err) => ImportResult {
                error: err.0,
                ..Default::default()
            },
        };
    }
    if value.contains("[Interface]") && value.contains("[Peer]") {
        return inspect_config(value);
    }
    if sharecode::looks_like_code(value) || sharecode::normalise(value).starts_with(sharecode::PREFIX) {
        if expected_host_public.is_empty() {
            return ImportResult {
                error: "The code only carries the address. You also need the host public key or their config file.".into(),
                ..Default::default()
            };
        }
        return match sharecode::decode(value, expected_host_public, peers) {
            Ok((ip, port)) => ImportResult {
                ok: true,
                source: "code".into(),
                endpoint: ip,
                port,
                host_public: expected_host_public.to_string(),
                summary: format!("{}:{}", "", port),
                ..Default::default()
            },
            Err(err) => ImportResult {
                error: err.0,
                ..Default::default()
            },
        };
    }
    // Bare IP or ip:port only makes sense with a known host key.
    let host = value.split(':').next().unwrap_or("").trim();
    if host.parse::<Ipv4Addr>().is_ok() {
        if expected_host_public.is_empty() {
            return ImportResult {
                error: "Enter a D2… code or a dirin.conf file".into(),
                ..Default::default()
            };
        }
        let port = value
            .split_once(':')
            .and_then(|(_, tail)| tail.trim().parse::<u16>().ok())
            .unwrap_or(51820);
        return ImportResult {
            ok: true,
            source: "address".into(),
            endpoint: host.to_string(),
            port,
            host_public: expected_host_public.to_string(),
            summary: format!("{host}:{port}"),
            ..Default::default()
        };
    }
    result.error = "Enter a D2… code, a dirin.conf file or an IPv4 address".into();
    result
}

pub fn profile_to_config(profile: &Profile) -> String {
    profile.conf_text()
}

fn helper_call(action: &str, extra: &[&str]) -> Result<(), String> {
    let helper = engine::helper_path()?;
    let method = engine::escalation_method();
    if method.is_empty() {
        return Err("Neither pkexec nor sudo is available".into());
    }
    let helper_s = helper.to_string_lossy().to_string();
    let mut base = vec![helper_s, action.to_string()];
    base.extend(extra.iter().map(|s| s.to_string()));
    let (code, out) = if method == "root" {
        let refs: Vec<&str> = base.iter().map(|s| s.as_str()).collect();
        crate::hostops::run_cmd(&refs, 150)
    } else if method == "pkexec" {
        let mut cmd = vec!["pkexec"];
        cmd.extend(base.iter().map(|s| s.as_str()));
        crate::hostops::run_cmd(&cmd, 150)
    } else {
        let mut cmd = vec!["sudo", "-n"];
        cmd.extend(base.iter().map(|s| s.as_str()));
        crate::hostops::run_cmd(&cmd, 150)
    };
    if code == 0 {
        Ok(())
    } else {
        Err(out.trim().chars().rev().take(300).collect::<Vec<_>>().into_iter().rev().collect())
    }
}

fn guest_messenger_port() -> u16 {
    let settings = crate::settings::Settings::load();
    if settings.messenger_enabled {
        settings.messenger_port
    } else {
        0
    }
}

fn guest_subnet(text: &str) -> String {
    let profile = load_profile();
    if !profile.subnet.trim().is_empty() {
        return profile.subnet;
    }
    let values = read_config(text);
    values
        .get("address")
        .map(|address| subnet_of(address))
        .unwrap_or_default()
}

/// Install the guest config and bring the tunnel up.
pub fn install_config(text: &str) -> Result<(), String> {
    let conf = paths::guest_conf_file();
    paths::secure_write(&conf, text).map_err(|e| e.to_string())?;
    let iface = GUEST_IFACE;
    let port = guest_messenger_port().to_string();
    let subnet = guest_subnet(text);
    helper_call("guest-up", &[&conf.to_string_lossy(), iface, &port, &subnet])
}

pub fn stop_tunnel() -> Result<(), String> {
    let port = guest_messenger_port().to_string();
    helper_call("guest-down", &[GUEST_IFACE, &port])
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TunnelState {
    pub up: bool,
    pub online: bool,
    pub iface: String,
    pub handshake_ago: Option<i64>,
}

pub fn tunnel_state(profile: &GuestProfile) -> TunnelState {
    let iface = if profile.interface.is_empty() {
        GUEST_IFACE.to_string()
    } else {
        profile.interface.clone()
    };
    let up = netinfo::tunnel_running(&iface);
    let mut online = false;
    let mut ago = None;
    if up {
        let conf_text = load_saved_config();
        let values = read_config(&conf_text);
        let host_key = values
            .get("public_key")
            .cloned()
            .unwrap_or_else(|| profile.host_public.clone());
        for row in netinfo::peer_handshake(&iface) {
            if row.public_key == host_key {
                ago = row.seconds_ago;
                online = ago.map(|s| s >= 0 && s < HANDSHAKE_MAX_AGE).unwrap_or(false);
                break;
            }
        }
    }
    TunnelState {
        up,
        online,
        iface,
        handshake_ago: ago,
    }
}

pub fn profile_from_code(code: &str) -> Result<GuestProfile, String> {
    let profile = sharecode::decode_profile(code).map_err(|e| e.0)?;
    Ok(GuestProfile {
        endpoint: profile.endpoint.clone(),
        port: profile.port,
        host_public: profile.host_public.clone(),
        allowed: profile.allowed_ips(),
        subnet: subnet_of(&profile.address),
        host_name: String::new(),
        interface: GUEST_IFACE.into(),
        code: code.to_string(),
        saved_at: now_secs(),
        source: "code".into(),
    })
}
