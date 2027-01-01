//! What is our public address, and can anyone actually reach it?

use std::collections::BTreeMap;
use std::fs;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::paths;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LocalNet {
    pub iface: String,
    pub ip: String,
    pub mac: String,
    pub gateway: String,
}

impl LocalNet {
    pub fn prefix(&self) -> u8 {
        24
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PublicAddress {
    pub ip: String,
    pub votes: BTreeMap<String, String>,
    pub checked_at: f64,
    pub error: String,
}

impl PublicAddress {
    pub fn agree(&self) -> usize {
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for value in self.votes.values() {
            *counts.entry(value.as_str()).or_insert(0) += 1;
        }
        counts.values().copied().max().unwrap_or(0)
    }

    pub fn total(&self) -> usize {
        self.votes.len()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Handshake {
    pub public_key: String,
    pub seconds_ago: Option<i64>,
}

pub fn run(cmd: &[&str], timeout_secs: u64) -> (i32, String) {
    let mut command = Command::new(cmd[0]);
    command.args(&cmd[1..]);
    let result = run_command_with_timeout(command, timeout_secs);
    match result {
        Ok((code, out)) => (code, out),
        Err(exc) => (1, exc),
    }
}

fn hide_console(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    #[cfg(not(windows))]
    let _ = command;
}

fn run_command_with_timeout(
    mut command: Command,
    timeout_secs: u64,
) -> Result<(i32, String), String> {
    use std::process::Stdio;
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    hide_console(&mut command);
    let mut child = command.spawn().map_err(|e| e.to_string())?;
    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let output = child.wait_with_output().map_err(|e| e.to_string())?;
                let text = format!(
                    "{}{}",
                    String::from_utf8_lossy(&output.stdout),
                    String::from_utf8_lossy(&output.stderr)
                );
                return Ok((status.code().unwrap_or(1), text));
            }
            Ok(None) => {
                if Instant::now() > deadline {
                    let _ = child.kill();
                    return Err("command timed out".into());
                }
                std::thread::sleep(Duration::from_millis(30));
            }
            Err(e) => return Err(e.to_string()),
        }
    }
}

fn parse_proc_route() -> (String, String) {
    let Ok(text) = fs::read_to_string("/proc/net/route") else {
        return (String::new(), String::new());
    };
    let mut candidates: Vec<(u32, String, String)> = Vec::new();
    let mut fallback: Option<(String, String)> = None;
    for line in text.lines().skip(1) {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 7 || fields[1] != "00000000" {
            continue;
        }
        let gateway = u32::from_str_radix(fields[2], 16)
            .map(|v| Ipv4Addr::from(v.to_le_bytes()).to_string())
            .unwrap_or_default();
        if gateway == "0.0.0.0" || gateway.is_empty() {
            if fallback.is_none() {
                fallback = Some((fields[0].to_string(), gateway));
            }
            continue;
        }
        let metric = u32::from_str_radix(fields[6], 16).unwrap_or(0);
        candidates.push((metric, fields[0].to_string(), gateway));
    }
    candidates.sort_by_key(|(metric, _, _)| *metric);
    if let Some((_, iface, gateway)) = candidates.into_iter().next() {
        return (iface, gateway);
    }
    fallback.unwrap_or_else(|| (String::new(), String::new()))
}

fn windows_default_route() -> (String, String) {
    let script = "Get-NetRoute -DestinationPrefix '0.0.0.0/0' | Sort-Object RouteMetric | Select-Object -First 1 | ForEach-Object { \"$($_.InterfaceAlias)|$($_.NextHop)\" }";
    let (code, out) = run(
        &[
            "powershell",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            script,
        ],
        6,
    );
    if code == 0 {
        for line in out.lines() {
            let line = line.trim();
            if let Some((iface, gateway)) = line.split_once('|') {
                return (iface.trim().to_string(), gateway.trim().to_string());
            }
        }
    }
    (String::new(), String::new())
}

pub fn default_route() -> (String, String) {
    if cfg!(windows) {
        windows_default_route()
    } else {
        parse_proc_route()
    }
}

fn linux_egress_route() -> (String, String) {
    let (code, out) = run(&["ip", "-4", "route", "get", "1.1.1.1"], 3);
    if code != 0 {
        return (String::new(), String::new());
    }
    let mut iface = String::new();
    let mut gateway = String::new();
    let mut tokens = out.split_whitespace();
    while let Some(token) = tokens.next() {
        match token {
            "dev" => {
                if let Some(value) = tokens.next() {
                    iface = value.to_string();
                }
            }
            "via" => {
                if let Some(value) = tokens.next() {
                    gateway = value.to_string();
                }
            }
            _ => {}
        }
    }
    (iface, gateway)
}

/// The interface that actually carries traffic to the internet, including
/// policy routing and device routes that `/proc/net/route` hides or ranks
/// differently. Used for VPN detection, not for physical LAN discovery.
pub fn egress_route() -> (String, String) {
    if cfg!(windows) {
        return windows_default_route();
    }
    let (iface, gateway) = linux_egress_route();
    if iface.is_empty() {
        default_route()
    } else {
        (iface, gateway)
    }
}

fn udp_local_ip() -> String {
    for target in ["8.8.8.8:80", "1.1.1.1:80"] {
        if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
            if sock.connect(target).is_ok() {
                if let Ok(SocketAddr::V4(addr)) = sock.local_addr() {
                    if !addr.ip().is_loopback() && !addr.ip().is_unspecified() {
                        return addr.ip().to_string();
                    }
                }
            }
        }
    }
    String::new()
}

fn linux_local_ip(iface: &str) -> String {
    if iface.is_empty() {
        return String::new();
    }
    let (code, out) = run(&["ip", "-4", "-o", "addr", "show", "dev", iface], 4);
    if code == 0 {
        let mut after_inet = false;
        for token in out.split_whitespace() {
            if after_inet {
                if let Some(ip) = token
                    .split('/')
                    .next()
                    .and_then(|value| value.parse::<Ipv4Addr>().ok())
                {
                    if !ip.is_loopback() && !ip.is_link_local() {
                        return ip.to_string();
                    }
                }
                after_inet = false;
            }
            if token == "inet" {
                after_inet = true;
            }
        }
    }
    String::new()
}

fn windows_iface_ip(iface: &str) -> String {
    if iface.is_empty() {
        return String::new();
    }
    let escaped = iface.replace('\'', "''");
    let script = format!(
        "(Get-NetIPAddress -InterfaceAlias '{escaped}' -AddressFamily IPv4 -ErrorAction SilentlyContinue | Where-Object {{ $_.IPAddress -notlike '127.*' -and $_.IPAddress -notlike '169.254.*' }} | Select-Object -First 1).IPAddress"
    );
    let (code, out) = run(
        &[
            "powershell",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            &script,
        ],
        6,
    );
    if code == 0 {
        return out.trim().to_string();
    }
    String::new()
}

fn local_ip(iface: &str) -> String {
    if cfg!(windows) {
        let from_iface = windows_iface_ip(iface);
        if !from_iface.is_empty() {
            return from_iface;
        }
        let ip = udp_local_ip();
        if !ip.is_empty() {
            return ip;
        }
        let (code, out) = run(
            &[
                "powershell",
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "(Get-NetIPAddress -AddressFamily IPv4 | Where-Object { $_.IPAddress -notlike '127.*' -and $_.IPAddress -notlike '169.254.*' } | Select-Object -First 1).IPAddress",
            ],
            6,
        );
        if code == 0 {
            return out.trim().to_string();
        }
        return String::new();
    }
    let from_iface = linux_local_ip(iface);
    if !from_iface.is_empty() {
        return from_iface;
    }
    let ip = udp_local_ip();
    if !ip.is_empty() {
        return ip;
    }
    let (code, out) = run(&["hostname", "-I"], 4);
    if code == 0 {
        for token in out.split_whitespace() {
            if token.parse::<Ipv4Addr>().is_ok() {
                return token.to_string();
            }
        }
    }
    String::new()
}

fn local_mac(iface: &str) -> String {
    if iface.is_empty() || cfg!(windows) {
        return String::new();
    }
    let path = format!("/sys/class/net/{iface}/address");
    fs::read_to_string(path)
        .map(|s| s.trim().to_uppercase())
        .unwrap_or_default()
}

pub fn local_net() -> LocalNet {
    let (iface, gateway) = default_route();
    let ip = local_ip(&iface);
    let mac = local_mac(&iface);
    LocalNet {
        iface,
        ip,
        mac,
        gateway,
    }
}

static LOCAL_CACHE: std::sync::OnceLock<std::sync::Mutex<Option<(Instant, LocalNet)>>> =
    std::sync::OnceLock::new();

fn local_cache() -> &'static std::sync::Mutex<Option<(Instant, LocalNet)>> {
    LOCAL_CACHE.get_or_init(|| std::sync::Mutex::new(None))
}

fn store_local_net(net: &LocalNet) {
    if let Ok(mut guard) = local_cache().lock() {
        *guard = Some((Instant::now(), net.clone()));
    }
}

/// Cached local network details for UI and hot paths. The background
/// dashboard refresh updates this cache with `local_net_refresh`.
pub fn local_net_cached() -> LocalNet {
    if let Some((at, net)) = local_cache().lock().ok().and_then(|guard| guard.clone()) {
        if at.elapsed() < Duration::from_secs(30) {
            return net;
        }
    }
    let net = local_net();
    store_local_net(&net);
    net
}

/// Fresh local network details, also refreshing the cache used by hot paths.
pub fn local_net_refresh() -> LocalNet {
    let net = local_net();
    store_local_net(&net);
    net
}

fn is_public_ipv4(value: &str) -> bool {
    let Ok(ip) = value.trim().parse::<Ipv4Addr>() else {
        return false;
    };
    let octets = ip.octets();
    if ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_multicast()
        || ip.is_unspecified()
        || ip.is_documentation()
    {
        return false;
    }
    // Carrier-grade NAT and other reserved ranges are not dialable.
    if octets[0] == 100 && (64..=127).contains(&octets[1]) {
        return false;
    }
    if octets[0] == 0 || octets[0] >= 224 {
        return false;
    }
    if octets[0] == 198 && (18..=19).contains(&octets[1]) {
        return false;
    }
    true
}

fn clean(value: &str) -> String {
    let trimmed = value.trim().trim_matches('"').trim_matches('\'');
    if is_public_ipv4(trimmed) {
        trimmed.to_string()
    } else {
        String::new()
    }
}

const ECHO_SOURCES: &[(&str, &str, &str)] = &[
    ("icanhazip", "https://icanhazip.com", "plain"),
    (
        "cloudflare",
        "https://www.cloudflare.com/cdn-cgi/trace",
        "trace",
    ),
    ("aws", "https://checkip.amazonaws.com", "plain"),
    ("myip.wtf", "https://myip.wtf/text", "plain"),
    ("ipify", "https://api.ipify.org", "plain"),
    ("ipinfo", "https://ipinfo.io/ip", "plain"),
];

const DNS_ECHO: &[(&str, &str, &str)] = &[
    ("opendns", "myip.opendns.com", "resolver1.opendns.com"),
    ("akamai", "whoami.akamai.net", "ns1-1.akamaitech.net"),
];

fn fetch(url: &str, kind: &str, timeout: u64) -> String {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(timeout))
        .try_proxy_from_env(false)
        .build();
    let Ok(response) = agent.get(url).call() else {
        return String::new();
    };
    let Ok(text) = response.into_string() else {
        return String::new();
    };
    if kind == "trace" {
        for line in text.lines() {
            if let Some((key, value)) = line.split_once('=') {
                if key.trim() == "ip" {
                    return clean(value);
                }
            }
        }
        return String::new();
    }
    clean(text.lines().next().unwrap_or(""))
}

fn dns_echo(name: &str, server: &str) -> String {
    let (code, out) = run(
        &[
            "dig",
            "+short",
            "+time=1",
            "+tries=1",
            name,
            &format!("@{server}"),
        ],
        2,
    );
    if code != 0 {
        return String::new();
    }
    for line in out.lines() {
        let candidate = clean(line);
        if !candidate.is_empty() {
            return candidate;
        }
    }
    String::new()
}

/// Majority vote over independent witnesses, queried in parallel so a blocked
/// or slow source cannot stall the whole lookup.
pub fn public_address(iface: &str, timeout: u64) -> PublicAddress {
    public_address_with_cache(iface, timeout, false)
}

/// Same as [`public_address`], but bypasses the short cache. Used by the
/// explicit Refresh button after the user turns a VPN off or changes network.
pub fn public_address_forced(iface: &str, timeout: u64) -> PublicAddress {
    public_address_with_cache(iface, timeout, true)
}

fn public_address_with_cache(iface: &str, timeout: u64, force: bool) -> PublicAddress {
    let _ = iface;
    use std::sync::Mutex;
    static CACHE: Mutex<Option<(f64, PublicAddress)>> = Mutex::new(None);
    if !force {
        if let Ok(guard) = CACHE.lock() {
            if let Some((at, cached)) = guard.as_ref() {
                if now() - *at < 20.0 {
                    return cached.clone();
                }
            }
        }
    }
    let mut result = PublicAddress {
        checked_at: now(),
        ..Default::default()
    };
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut votes: Vec<(String, String)> = Vec::new();
    std::thread::scope(|scope| {
        let mut handles = Vec::new();
        for (name, url, kind) in ECHO_SOURCES {
            handles.push(scope.spawn(move || {
                let value = fetch(url, kind, timeout);
                if value.is_empty() {
                    None
                } else {
                    Some(((*name).to_string(), value))
                }
            }));
        }
        for (name, question, server) in DNS_ECHO {
            handles.push(scope.spawn(move || {
                let value = dns_echo(question, server);
                if value.is_empty() {
                    None
                } else {
                    Some(((*name).to_string(), value))
                }
            }));
        }
        for handle in handles {
            if let Ok(Some((name, value))) = handle.join() {
                votes.push((name, value));
            }
        }
    });
    for (name, value) in votes {
        result.votes.insert(name, value.clone());
        *counts.entry(value).or_insert(0) += 1;
    }
    if counts.is_empty() {
        result.error = "No source answered (internet or DNS is unavailable)".into();
        if let Ok(mut guard) = CACHE.lock() {
            *guard = Some((now(), result.clone()));
        }
        return result;
    }
    let best = counts
        .iter()
        .max_by(|a, b| a.1.cmp(b.1).then_with(|| a.0.cmp(b.0)))
        .map(|(ip, _)| ip.clone())
        .unwrap_or_default();
    result.ip = best.clone();
    let needed = std::cmp::max(2, (result.votes.len() + 1) / 2);
    if counts.get(&best).copied().unwrap_or(0) < needed {
        result.error = "Sources disagreed; the result is not reliable".into();
    }
    if let Ok(mut guard) = CACHE.lock() {
        *guard = Some((now(), result.clone()));
    }
    result
}

pub fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VpnStatus {
    pub active: bool,
    pub interfaces: Vec<String>,
    pub default_iface: String,
    pub default_via_vpn: bool,
}

fn looks_like_vpn_iface(name: &str) -> bool {
    let lower = name.to_lowercase();
    const PREFIXES: &[&str] = &[
        "tun",
        "tap",
        "utun",
        "wg",
        "ppp",
        "ipsec",
        "vpn",
        "tailscale",
        "zt",
        "nordlynx",
        "proton",
        "mullvad",
        "warp",
        "sing-box",
        "clash",
        "mihomo",
        "openvpn",
        "wireguard",
        "amnezia",
        "outline",
        "shadowsocks",
        "v2ray",
        "xray",
        "torguard",
        "pia",
        "foxhole",
        "arman",
        "lantern",
    ];
    PREFIXES.iter().any(|prefix| lower.starts_with(prefix))
}

/// Dirin's own tunnel and guest interface must never be reported as a VPN.
fn is_ignored_vpn_iface(name: &str, own_iface: &str) -> bool {
    let lower = name.to_lowercase();
    let own = own_iface.to_lowercase();
    lower == "lo"
        || (!own.is_empty() && lower == own)
        || lower == "dirin-guest"
        || lower.starts_with("dirin")
}

fn linux_iface_type(name: &str) -> Option<u32> {
    fs::read_to_string(format!("/sys/class/net/{name}/type"))
        .ok()?
        .trim()
        .parse()
        .ok()
}

fn linux_iface_is_tunnel(name: &str) -> bool {
    if let Some(kind) = linux_iface_type(name) {
        if kind != 1 && kind != 772 {
            return true;
        }
    }
    sysfs_iface_flags(name)
        .map(|flags| flags & 0x10 != 0)
        .unwrap_or(false)
}

/// Detect VPN/TUN interfaces that can hide the real public IP or break
/// incoming WireGuard traffic. `own_iface` is Dirin's own tunnel and is ignored,
/// along with the guest tunnel (`dirin-guest`) and any other `dirin*` interface.
pub fn vpn_status(own_iface: &str) -> VpnStatus {
    let (default_iface, _) = egress_route();
    let mut found: Vec<String> = Vec::new();
    if cfg!(windows) {
        let script = "Get-NetAdapter -IncludeHidden | Where-Object { $_.Status -eq 'Up' -and ($_.Name -match 'VPN|WireGuard|TAP|TUN|OpenVPN|NordLynx|Proton|Tailscale|WARP|Mullvad|Amnezia|Outline' -or $_.InterfaceDescription -match 'VPN|WireGuard|TAP|TUN|OpenVPN|NordLynx|Proton|Tailscale|WARP|Mullvad|Amnezia|Outline') } | ForEach-Object { $_.Name }";
        let (code, out) = run(
            &[
                "powershell",
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                script,
            ],
            6,
        );
        if code == 0 {
            for line in out.lines() {
                let name = line.trim();
                if !name.is_empty() && !is_ignored_vpn_iface(name, own_iface) {
                    found.push(name.to_string());
                }
            }
        }
    } else {
        if let Ok(entries) = fs::read_dir("/sys/class/net") {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if is_ignored_vpn_iface(&name, own_iface) || !interface_up(&name) {
                    continue;
                }
                if looks_like_vpn_iface(&name) || linux_iface_is_tunnel(&name) {
                    found.push(name);
                }
            }
        }
        let (code, out) = run(&["wg", "show", "interfaces"], 4);
        if code == 0 {
            for name in out.split_whitespace() {
                if is_ignored_vpn_iface(name, own_iface)
                    || !interface_up(name)
                    || found.iter().any(|f| f == name)
                {
                    continue;
                }
                found.push(name.to_string());
            }
        }
    }
    found.sort();
    found.dedup();
    let default_is_tunnel = if cfg!(windows) {
        looks_like_vpn_iface(&default_iface)
    } else {
        looks_like_vpn_iface(&default_iface) || linux_iface_is_tunnel(&default_iface)
    };
    let default_via_vpn = !default_iface.is_empty()
        && !is_ignored_vpn_iface(&default_iface, own_iface)
        && (default_is_tunnel || found.iter().any(|f| f.eq_ignore_ascii_case(&default_iface)));
    if default_via_vpn && !found.iter().any(|f| f == &default_iface) {
        found.push(default_iface.clone());
        found.sort();
    }
    VpnStatus {
        active: !found.is_empty() || default_via_vpn,
        interfaces: found,
        default_iface,
        default_via_vpn,
    }
}

pub fn is_private_wan(ip: &str) -> bool {
    let Ok(address) = ip.parse::<Ipv4Addr>() else {
        return false;
    };
    let octets = address.octets();
    (octets[0] == 100 && (64..=127).contains(&octets[1])) || address.is_private()
}

fn wg_executable() -> String {
    if cfg!(windows) {
        for candidate in [
            "C:\\Program Files\\WireGuard\\wg.exe",
            "C:\\Program Files (x86)\\WireGuard\\wg.exe",
        ] {
            if Path::new(candidate).is_file() {
                return candidate.to_string();
            }
        }
    }
    "wg".to_string()
}

fn sysfs_iface_flags(iface: &str) -> Option<u32> {
    let text = fs::read_to_string(format!("/sys/class/net/{iface}/flags")).ok()?;
    let text = text.trim();
    let hex = text
        .strip_prefix("0x")
        .or_else(|| text.strip_prefix("0X"))
        .unwrap_or(text);
    u32::from_str_radix(hex, 16).ok()
}

fn flags_show_up(flags: u32) -> bool {
    flags & 0x1 != 0
}

pub fn tunnel_running(iface: &str) -> bool {
    let iface = iface.trim();
    if iface.is_empty() {
        return false;
    }
    if cfg!(windows) {
        let (code, out) = run(&[&wg_executable(), "show", iface], 8);
        if code == 0 && !out.trim().is_empty() {
            return true;
        }
        let service = format!("WireGuardTunnel${iface}");
        let (code, out) = run(&["sc", "query", &service], 8);
        return code == 0 && out.to_uppercase().contains("RUNNING");
    }
    if !interface_up(iface) {
        return false;
    }
    let (code, out) = run(&[&wg_executable(), "show", "interfaces"], 4);
    if code != 0 {
        return false;
    }
    out.split_whitespace().any(|name| name == iface) && !linux_local_ip(iface).is_empty()
}

pub fn interface_up(iface: &str) -> bool {
    if cfg!(windows) {
        let (code, out) = run(&["netsh", "interface", "show", "interface"], 6);
        return code == 0 && out.contains(iface);
    }
    if let Some(flags) = sysfs_iface_flags(iface) {
        return flags_show_up(flags);
    }
    let (code, out) = run(&["ip", "-o", "link", "show", "dev", iface], 6);
    if code != 0 {
        return false;
    }
    out.split('<')
        .nth(1)
        .and_then(|rest| rest.split('>').next())
        .map(|flags| flags.split(',').any(|flag| flag.trim() == "UP"))
        .unwrap_or(false)
}

pub fn peer_handshake(iface: &str) -> Vec<Handshake> {
    let (code, out) = run(&[&wg_executable(), "show", iface, "latest-handshakes"], 8);
    if code != 0 {
        return Vec::new();
    }
    let now_ts = now();
    let mut peers = Vec::new();
    for line in out.lines() {
        let bits: Vec<&str> = line.split_whitespace().collect();
        if bits.len() != 2 {
            continue;
        }
        let Ok(stamp) = bits[1].parse::<i64>() else {
            continue;
        };
        peers.push(Handshake {
            public_key: bits[0].to_string(),
            seconds_ago: if stamp > 0 {
                Some((now_ts as i64 - stamp).max(0))
            } else {
                None
            },
        });
    }
    peers
}

pub fn peer_handshake_all(ifaces: &[&str]) -> BTreeMap<String, Option<i64>> {
    let mut seen: BTreeMap<String, Option<i64>> = BTreeMap::new();
    for iface in ifaces {
        for row in peer_handshake(iface) {
            let key = row.public_key;
            let age = row.seconds_ago;
            let update = match seen.get(&key) {
                None => true,
                Some(None) => age.is_some(),
                Some(Some(previous)) => age.map(|a| a < *previous).unwrap_or(false),
            };
            if update {
                seen.insert(key, age);
            }
        }
    }
    seen
}

pub fn ports_free() -> Vec<String> {
    let (code, out) = run(&["ss", "-tlnH"], 5);
    if code != 0 {
        return Vec::new();
    }
    let mut listening = Vec::new();
    for line in out.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() > 3 {
            listening.push(parts[3].to_string());
        }
    }
    listening.sort();
    listening
}

pub fn log(message: &str) {
    let _ = paths::ensure_config_dir();
    let stamp = now() as u64;
    let line = format!("[{stamp}] {message}\n");
    use std::io::Write;
    if let Ok(mut file) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(paths::log_file())
    {
        let _ = file.write_all(line.as_bytes());
    }
}

pub fn is_public_ip(value: &str) -> bool {
    is_public_ipv4(value)
}

pub fn ip_is_loopback_or_private(ip: &str) -> bool {
    match ip.parse::<IpAddr>() {
        Ok(IpAddr::V4(v4)) => v4.is_private() || v4.is_loopback(),
        Ok(IpAddr::V6(v6)) => v6.is_loopback(),
        Err(_) => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dirin_interfaces_are_not_treated_as_vpn() {
        assert!(is_ignored_vpn_iface("dirin0", ""));
        assert!(is_ignored_vpn_iface("dirin-guest", "dirin0"));
        assert!(is_ignored_vpn_iface("dirin-home", ""));
        assert!(is_ignored_vpn_iface("my-custom", "my-custom"));
        assert!(is_ignored_vpn_iface("lo", ""));
        assert!(!is_ignored_vpn_iface("wg0", "dirin0"));
        assert!(!is_ignored_vpn_iface("tun0", "dirin0"));
        assert!(!is_ignored_vpn_iface("tailscale0", "dirin0"));
    }

    #[test]
    fn vpn_prefix_detection_stays_broad() {
        assert!(looks_like_vpn_iface("wg0"));
        assert!(looks_like_vpn_iface("tun0"));
        assert!(looks_like_vpn_iface("Tailscale0"));
        assert!(looks_like_vpn_iface("foxhole0"));
        assert!(!looks_like_vpn_iface("eth0"));
        assert!(!looks_like_vpn_iface("dirin0"));
    }

    #[test]
    fn interface_flags_detect_up_state() {
        assert!(flags_show_up(0x91));
        assert!(!flags_show_up(0x90));
        assert!(!flags_show_up(0));
    }
}
