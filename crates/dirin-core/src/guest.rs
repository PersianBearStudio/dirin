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
    #[serde(default)]
    pub dns: String,
    #[serde(default = "default_keepalive")]
    pub keepalive: u16,
    #[serde(default = "default_messenger_enabled")]
    pub messenger_enabled: bool,
    #[serde(default = "default_messenger_port")]
    pub messenger_port: u16,
}

fn default_guest_iface() -> String {
    GUEST_IFACE.into()
}

fn default_keepalive() -> u16 {
    25
}

fn default_messenger_enabled() -> bool {
    true
}

fn default_messenger_port() -> u16 {
    51821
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
            dns: String::new(),
            keepalive: default_keepalive(),
            messenger_enabled: default_messenger_enabled(),
            messenger_port: default_messenger_port(),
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

#[derive(Debug, Clone, Serialize, Deserialize)]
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
    pub dns: String,
    pub keepalive: u16,
    pub messenger_enabled: bool,
    pub messenger_port: u16,
    pub host_name: String,
}

impl Default for ImportResult {
    fn default() -> Self {
        ImportResult {
            ok: false,
            source: String::new(),
            endpoint: String::new(),
            port: 0,
            host_public: String::new(),
            address: String::new(),
            allowed: String::new(),
            subnet: String::new(),
            summary: String::new(),
            error: String::new(),
            text: String::new(),
            dns: String::new(),
            keepalive: default_keepalive(),
            messenger_enabled: default_messenger_enabled(),
            messenger_port: default_messenger_port(),
            host_name: String::new(),
        }
    }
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
    let host_name = text
        .lines()
        .find_map(|line| {
            let line = line.trim();
            let rest = line.strip_prefix("# Dirin host (")?;
            rest.strip_suffix(')').map(|name| name.trim().to_string())
        })
        .unwrap_or_default();
    result.ok = true;
    result.source = "file".into();
    result.endpoint = endpoint;
    result.port = port;
    result.host_public = public;
    result.address = address.clone();
    result.allowed = values.get("allowed_ips").cloned().unwrap_or_default();
    result.subnet = subnet_of(&address);
    result.dns = values.get("dns").cloned().unwrap_or_default();
    result.keepalive = values
        .get("keepalive")
        .and_then(|value| value.trim().parse::<u16>().ok())
        .unwrap_or_else(default_keepalive);
    result.host_name = host_name;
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
            Ok(profile) => ImportResult {
                ok: true,
                source: "code".into(),
                endpoint: profile.endpoint.clone(),
                port: profile.port,
                host_public: profile.host_public.clone(),
                address: profile.address.clone(),
                allowed: profile.allowed_ips(),
                subnet: subnet_of(&profile.address),
                summary: format!("{}:{}", profile.endpoint, profile.port),
                dns: profile.dns.clone(),
                keepalive: profile.keepalive,
                messenger_enabled: profile.messenger_enabled,
                messenger_port: profile.messenger_port,
                host_name: profile.host_name.clone(),
                text: profile.conf_text(),
                ..Default::default()
            },
            Err(err) => ImportResult {
                error: err.0,
                ..Default::default()
            },
        };
    }
    if value.contains("[Interface]") && value.contains("[Peer]") {
        return inspect_config(value);
    }
    if sharecode::looks_like_code(value)
        || sharecode::normalise(value).starts_with(sharecode::PREFIX)
    {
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
                endpoint: ip.clone(),
                port,
                host_public: expected_host_public.to_string(),
                summary: format!("{ip}:{port}"),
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
        Err(out
            .trim()
            .chars()
            .rev()
            .take(300)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect())
    }
}

fn guest_messenger_port() -> u16 {
    let profile = load_profile();
    if profile.ready() {
        if !profile.messenger_enabled {
            return 0;
        }
        if profile.messenger_port >= 1024 {
            return profile.messenger_port;
        }
    }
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
    helper_call(
        "guest-up",
        &[&conf.to_string_lossy(), iface, &port, &subnet],
    )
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
                online = ago
                    .map(|s| s >= 0 && s < HANDSHAKE_MAX_AGE)
                    .unwrap_or(false);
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
        host_name: profile.host_name.clone(),
        interface: GUEST_IFACE.into(),
        code: code.to_string(),
        saved_at: now_secs(),
        source: "code".into(),
        dns: profile.dns.clone(),
        keepalive: profile.keepalive,
        messenger_enabled: profile.messenger_enabled,
        messenger_port: profile.messenger_port,
    })
}

/// What one guest join prepares from a D2 code, a config file or the saved
/// config.
#[derive(Debug, Clone)]
pub struct PreparedJoin {
    pub profile: GuestProfile,
    pub config: String,
    pub apply_settings: bool,
}

/// Decode the code/config and build the complete guest profile. For a D2
/// profile every field (including DNS, keepalive, messenger port and host
/// name) comes from the code; for a `dirin.conf` file the local messenger
/// settings are kept.
pub fn prepare_join(input: &str) -> Result<PreparedJoin, String> {
    let trimmed = input.trim();
    let from_d2 = sharecode::looks_like_profile(trimmed);
    let existing = load_profile();
    let settings = crate::settings::Settings::load();
    let (source, parsed, text) = if trimmed.is_empty() {
        let saved = load_saved_config();
        if saved.trim().is_empty() {
            return Err("Paste a D2 code or dirin.conf first".into());
        }
        let info = inspect_config(&saved);
        if !info.ok {
            return Err(if info.error.is_empty() {
                "The config is missing a key or address".into()
            } else {
                info.error
            });
        }
        (String::from("saved"), info, saved)
    } else {
        let parsed = parse_input(trimmed, "", 0);
        if !parsed.ok {
            return Err(if parsed.error.is_empty() {
                "Could not read that code".into()
            } else {
                parsed.error
            });
        }
        if parsed.text.trim().is_empty() {
            return Err("That code only carries the address. Use a D2 code or dirin.conf".into());
        }
        let mut info = inspect_config(&parsed.text);
        if !info.ok {
            return Err(if info.error.is_empty() {
                "The config is missing a key or address".into()
            } else {
                info.error
            });
        }
        if from_d2 {
            info.dns = parsed.dns.clone();
            info.keepalive = parsed.keepalive;
            info.messenger_enabled = parsed.messenger_enabled;
            info.messenger_port = parsed.messenger_port;
            info.host_name = parsed.host_name.clone();
        }
        (parsed.source.clone(), info, parsed.text.clone())
    };
    let values = read_config(&text);
    let (host_name, dns, keepalive, messenger_enabled, messenger_port) = if from_d2 {
        (
            parsed.host_name.clone(),
            parsed.dns.clone(),
            parsed.keepalive,
            parsed.messenger_enabled,
            parsed.messenger_port,
        )
    } else if trimmed.is_empty() && existing.ready() {
        (
            if parsed.host_name.is_empty() {
                existing.host_name.clone()
            } else {
                parsed.host_name.clone()
            },
            if parsed.dns.is_empty() {
                existing.dns.clone()
            } else {
                parsed.dns.clone()
            },
            parsed.keepalive,
            existing.messenger_enabled,
            if existing.messenger_port >= 1024 {
                existing.messenger_port
            } else {
                settings.messenger_port
            },
        )
    } else {
        (
            parsed.host_name.clone(),
            parsed.dns.clone(),
            parsed.keepalive,
            settings.messenger_enabled,
            settings.messenger_port,
        )
    };
    let profile = GuestProfile {
        endpoint: parsed.endpoint.clone(),
        port: parsed.port,
        host_public: values
            .get("public_key")
            .cloned()
            .unwrap_or_else(|| parsed.host_public.clone()),
        allowed: values
            .get("allowed_ips")
            .cloned()
            .unwrap_or_else(|| parsed.allowed.clone()),
        subnet: if parsed.subnet.is_empty() {
            subnet_of(values.get("address").map(|s| s.as_str()).unwrap_or(""))
        } else {
            parsed.subnet.clone()
        },
        host_name,
        interface: GUEST_IFACE.into(),
        code: if trimmed.is_empty() {
            existing.code.clone()
        } else {
            trimmed.to_string()
        },
        saved_at: now_secs(),
        source: if trimmed.is_empty() {
            "saved".into()
        } else {
            source
        },
        dns,
        keepalive,
        messenger_enabled,
        messenger_port,
    };
    Ok(PreparedJoin {
        profile,
        config: text,
        apply_settings: from_d2,
    })
}

/// Apply the host's messenger port and enabled state from a D2 profile so the
/// guest's listener and firewall match the host without manual Settings work.
pub fn apply_profile_settings(profile: &GuestProfile) -> Result<(), String> {
    let mut settings = crate::settings::Settings::load();
    let mut changed = false;
    if profile.messenger_port >= 1024 && settings.messenger_port != profile.messenger_port {
        settings.messenger_port = profile.messenger_port;
        changed = true;
    }
    if settings.messenger_enabled != profile.messenger_enabled {
        settings.messenger_enabled = profile.messenger_enabled;
        changed = true;
    }
    if changed {
        settings.save();
    }
    Ok(())
}
