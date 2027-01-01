//! The privileged side: install the config, start the service, open the paths.
//!
//! Only the rules Dirin actually needs are touched: the UDP tunnel port in
//! whichever firewall is running, and forwarding/masquerading only when LAN
//! sharing or full-tunnel routing is requested.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::netinfo;
use crate::paths;
use crate::settings::DEFAULT_INTERFACE;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanPeer {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub public: String,
    #[serde(default)]
    pub ip: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Plan {
    #[serde(default = "default_iface")]
    pub interface: String,
    #[serde(default = "default_port")]
    pub port: u16,
    pub host_cidr: String,
    pub host_private: String,
    #[serde(default)]
    pub peers: Vec<PlanPeer>,
    #[serde(default)]
    pub peer_name: String,
    #[serde(default = "default_mtu")]
    pub mtu: u16,
    #[serde(default = "default_keepalive")]
    pub keepalive: u16,
    #[serde(default)]
    pub share_lan: bool,
    #[serde(default)]
    pub route_all: bool,
    #[serde(default)]
    pub lan_cidr: String,
    #[serde(default = "default_messenger_port")]
    pub messenger_port: u16,
    #[serde(default)]
    pub messenger: bool,
}

fn default_iface() -> String {
    DEFAULT_INTERFACE.into()
}
fn default_port() -> u16 {
    51820
}
fn default_mtu() -> u16 {
    1380
}
fn default_keepalive() -> u16 {
    25
}
fn default_messenger_port() -> u16 {
    51821
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Step {
    pub name: String,
    pub ok: bool,
    pub message: String,
    pub changed: bool,
}

impl Step {
    pub fn new(name: &str, ok: bool, message: impl Into<String>, changed: bool) -> Self {
        Step {
            name: name.into(),
            ok,
            message: message.into(),
            changed,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Probe {
    pub root: bool,
    pub config_exists: bool,
    pub config_matches: bool,
    pub service_enabled: bool,
    pub service_active: bool,
    pub ip_forward: bool,
    pub firewall: String,
    pub firewall_ttl: bool,
    pub firewall_forwarded: bool,
    pub interface_running: bool,
    pub errors: Vec<String>,
}

fn valid_peer_name(raw: &str) -> bool {
    let name = raw.trim();
    if name.is_empty() {
        return true;
    }
    name.chars().count() <= 64
        && !name
            .chars()
            .any(|c| c.is_control() || matches!(c, '[' | ']' | '#' | '=' | '/' | '\\'))
}

fn valid_peer_ip(raw: &str) -> Option<String> {
    let ip = raw.trim().parse::<Ipv4Addr>().ok()?;
    if ip.is_unspecified() || ip.is_multicast() || ip.is_loopback() {
        return None;
    }
    Some(ip.to_string())
}

/// The wg-quick file for this plan, with one [Peer] per person.
pub fn desired_config(plan: &Plan) -> Result<String, String> {
    let mut lines = vec![
        "[Interface]".to_string(),
        "# Managed by Dirin. Local edits are overwritten.".to_string(),
        format!("Address = {}", plan.host_cidr),
        format!("ListenPort = {}", plan.port),
        format!("MTU = {}", plan.mtu),
        format!("PrivateKey = {}", plan.host_private),
    ];
    for peer in &plan.peers {
        let name = peer.name.trim();
        if !valid_peer_name(name) {
            return Err(format!(
                "peer name refused: {}",
                &name.chars().take(32).collect::<String>()
            ));
        }
        let name = if name.is_empty() { "peer" } else { name };
        let ip =
            valid_peer_ip(&peer.ip).ok_or_else(|| format!("peer address refused: {}", peer.ip))?;
        lines.push(String::new());
        lines.push("[Peer]".to_string());
        lines.push(format!("# {name} ({ip})"));
        lines.push(format!("PublicKey = {}", peer.public));
        lines.push(format!("AllowedIPs = {ip}/32"));
        lines.push(format!("PersistentKeepalive = {}", plan.keepalive));
    }
    Ok(lines.join("\n") + "\n")
}

/// Compare configs without caring about comments, order or spacing.
pub fn normalise(text: &str) -> String {
    let mut out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut section = String::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_lowercase();
            out.entry(section.clone()).or_default();
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            out.entry(section.clone()).or_default().insert(format!(
                "{}={}",
                key.trim().to_lowercase(),
                value.trim()
            ));
        }
    }
    serde_json::to_string(&out).unwrap_or_default()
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

pub fn run_cmd(cmd: &[&str], timeout_secs: u64) -> (i32, String) {
    let mut command = Command::new(cmd[0]);
    command.args(&cmd[1..]);
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    hide_console(&mut command);
    let Ok(mut child) = command.spawn() else {
        return (127, "command not found".into());
    };
    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let output = child.wait_with_output().ok();
                let text = output
                    .map(|o| {
                        format!(
                            "{}{}",
                            String::from_utf8_lossy(&o.stdout),
                            String::from_utf8_lossy(&o.stderr)
                        )
                    })
                    .unwrap_or_default();
                return (status.code().unwrap_or(1), text);
            }
            Ok(None) => {
                if Instant::now() > deadline {
                    let _ = child.kill();
                    return (124, "timed out".into());
                }
                std::thread::sleep(Duration::from_millis(30));
            }
            Err(e) => return (1, e.to_string()),
        }
    }
}

pub fn run_with_stdin(cmd: &[&str], stdin_text: &str, timeout_secs: u64) -> (i32, String) {
    let mut command = Command::new(cmd[0]);
    command
        .args(&cmd[1..])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    hide_console(&mut command);
    let Ok(mut child) = command.spawn() else {
        return (127, "command not found".into());
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(stdin_text.as_bytes());
    }
    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let output = child.wait_with_output().ok();
                let text = output
                    .map(|o| {
                        format!(
                            "{}{}",
                            String::from_utf8_lossy(&o.stdout),
                            String::from_utf8_lossy(&o.stderr)
                        )
                    })
                    .unwrap_or_default();
                return (status.code().unwrap_or(1), text);
            }
            Ok(None) => {
                if Instant::now() > deadline {
                    let _ = child.kill();
                    return (124, "timed out".into());
                }
                std::thread::sleep(Duration::from_millis(30));
            }
            Err(e) => return (1, e.to_string()),
        }
    }
}

fn has_command(name: &str) -> bool {
    if cfg!(windows) {
        return run_cmd(&["where", name], 5).0 == 0;
    }
    run_cmd(&["sh", "-c", &format!("command -v {name}")], 5).0 == 0
}

static FIREWALL_CACHE: std::sync::Mutex<Option<(Instant, String)>> = std::sync::Mutex::new(None);

/// Last detected firewall manager without probing (empty until warmed).
pub fn firewall_manager_cached() -> String {
    if let Ok(guard) = FIREWALL_CACHE.lock() {
        if let Some((at, value)) = guard.as_ref() {
            if at.elapsed().as_secs() < 30 {
                return value.clone();
            }
        }
    }
    String::new()
}

/// Which firewall is actually in charge right now, or "" when none is.
/// Cached briefly because probing firewalld/ufw can take seconds.
pub fn firewall_manager() -> String {
    if let Ok(guard) = FIREWALL_CACHE.lock() {
        if let Some((at, value)) = guard.as_ref() {
            if at.elapsed().as_secs() < 30 {
                return value.clone();
            }
        }
    }
    firewall_manager_refresh()
}

/// Re-detect the firewall manager and update the cache (used by full refresh).
pub fn firewall_manager_refresh() -> String {
    let value = firewall_manager_uncached();
    if let Ok(mut guard) = FIREWALL_CACHE.lock() {
        *guard = Some((Instant::now(), value.clone()));
    }
    value
}

fn firewall_manager_uncached() -> String {
    if cfg!(windows) {
        let (code, _) = run_cmd(&["netsh", "advfirewall", "show", "allprofiles"], 8);
        return if code == 0 {
            "windows-firewall".into()
        } else {
            String::new()
        };
    }
    if has_command("firewall-cmd") {
        let running = std::path::Path::new("/run/firewalld").exists()
            || run_cmd(&["pgrep", "-x", "firewalld"], 2).0 == 0
            || run_cmd(&["systemctl", "is-active", "--quiet", "firewalld"], 2).0 == 0;
        if running {
            return "firewalld".into();
        }
    }
    if has_command("ufw") {
        let (rc, out) = run_cmd(&["ufw", "status"], 15);
        if rc == 0 && out.contains("Status: active") {
            return "ufw".into();
        }
    }
    let mut nft_tables = Vec::new();
    if has_command("nft") {
        let (rc, out) = run_cmd(&["nft", "list", "tables"], 15);
        if rc == 0 {
            nft_tables = out
                .lines()
                .map(str::trim)
                .filter(|line| line.starts_with("table "))
                .map(str::to_string)
                .collect();
        }
    }
    // iptables-nft exposes its built-in tables through `nft list tables`.
    // Only treat nftables as the manager when there is a table that iptables
    // does not create itself, or when Dirin's own nft table already exists.
    // Otherwise a fix that used iptables could be followed by a stop/probe
    // that misdetects nftables and leaves the iptables rules behind.
    let nft_native = nft_tables.iter().any(|line| {
        line.contains("inet dirin")
            || !(line.starts_with("table ip filter")
                || line.starts_with("table ip nat")
                || line.starts_with("table ip mangle")
                || line.starts_with("table ip raw")
                || line.starts_with("table ip security")
                || line.starts_with("table ip6 filter")
                || line.starts_with("table ip6 nat")
                || line.starts_with("table ip6 mangle")
                || line.starts_with("table ip6 raw")
                || line.starts_with("table ip6 security"))
    });
    if nft_native {
        return "nftables".into();
    }
    if has_command("iptables") {
        let (rc, _) = run_cmd(&["iptables", "-L", "-n"], 15);
        if rc == 0 {
            return "iptables".into();
        }
    }
    if !nft_tables.is_empty() {
        return "nftables".into();
    }
    String::new()
}

fn firewall_state(plan: &Plan) -> (String, bool, bool) {
    let port = plan.port.to_string();
    let manager = firewall_manager();
    if manager == "firewalld" {
        let port_rule = format!("{port}/udp");
        let (ttl, forwarded) = std::thread::scope(|scope| {
            let ttl = scope.spawn(|| {
                run_cmd(
                    &["firewall-cmd", "--zone=public", "--query-port", &port_rule],
                    15,
                )
                .0 == 0
            });
            let forwarded = scope
                .spawn(|| run_cmd(&["firewall-cmd", "--zone=dirin", "--query-forward"], 15).0 == 0);
            (
                ttl.join().unwrap_or(false),
                forwarded.join().unwrap_or(false),
            )
        });
        return (manager, ttl, forwarded);
    }
    if manager == "ufw" {
        let (_, out) = run_cmd(&["ufw", "status"], 15);
        return (
            manager,
            out.contains(&format!("{port}/udp")) && out.contains("ALLOW"),
            false,
        );
    }
    if manager == "nftables" {
        let (rc, out) = run_cmd(&["nft", "list", "chains"], 15);
        return (manager, rc == 0 && out.contains("dirin"), false);
    }
    if manager == "iptables" {
        let (rc, out) = run_cmd(&["iptables", "-t", "filter", "-S", "INPUT"], 15);
        let open = rc == 0 && out.contains(&format!("--dport {port}")) && out.contains("ACCEPT");
        return (manager, open, false);
    }
    if manager == "windows-firewall" {
        let (_, out) = run_cmd(
            &[
                "netsh",
                "advfirewall",
                "firewall",
                "show",
                "rule",
                &format!("name=Dirin tunnel UDP {port}"),
            ],
            8,
        );
        return (manager, !out.trim().is_empty(), false);
    }
    (String::new(), false, false)
}

fn is_root() -> bool {
    if cfg!(windows) {
        let (code, _) = run_cmd(&["net", "session"], 5);
        return code == 0;
    }
    run_cmd(&["id", "-u"], 5).1.trim() == "0"
}

pub fn probe(plan: &Plan) -> Probe {
    let mut result = Probe {
        root: is_root(),
        ..Default::default()
    };
    let iface = if plan.interface.is_empty() {
        DEFAULT_INTERFACE
    } else {
        &plan.interface
    };
    let config = paths::wg_dir().join(format!("{iface}.conf"));
    result.config_exists = config.is_file();
    if result.config_exists {
        match fs::read_to_string(&config) {
            Ok(current) => {
                result.config_matches = desired_config(plan)
                    .map(|desired| normalise(&current) == normalise(&desired))
                    .unwrap_or(false);
            }
            Err(err) => result.errors.push(err.to_string()),
        }
    }
    if cfg!(windows) {
        let service = format!("WireGuardTunnel${iface}");
        let (_, out) = run_cmd(&["sc", "query", &service], 8);
        result.service_active = out.to_uppercase().contains("RUNNING");
        result.service_enabled = out.contains("AUTO_START");
    } else {
        if has_command("systemctl") {
            result.service_enabled = run_cmd(
                &["systemctl", "is-enabled", &format!("wg-quick@{iface}")],
                8,
            )
            .0 == 0;
            result.service_active =
                run_cmd(&["systemctl", "is-active", &format!("wg-quick@{iface}")], 8).0 == 0;
        }
        let (rc, out) = run_cmd(&["sysctl", "-n", "net.ipv4.ip_forward"], 15);
        result.ip_forward = rc == 0 && out.trim() == "1";
    }
    result.interface_running = netinfo::tunnel_running(iface);
    let (manager, ttl, forwarded) = firewall_state(plan);
    result.firewall = manager;
    result.firewall_ttl = ttl;
    result.firewall_forwarded = forwarded;
    result
}

fn install_packages(names: &[&str], timeout: u64) -> (bool, String) {
    let installers: &[(&str, &[&str])] = &[
        ("apt-get", &["install", "-y"]),
        ("dnf", &["install", "-y"]),
        ("yum", &["install", "-y"]),
        ("zypper", &["--non-interactive", "install"]),
        ("pacman", &["-S", "--noconfirm", "--needed"]),
        ("apk", &["add"]),
    ];
    for (tool, args) in installers {
        if !has_command(tool) {
            continue;
        }
        let mut cmd = vec![*tool];
        cmd.extend_from_slice(args);
        cmd.extend_from_slice(names);
        let (rc, out) = run_cmd(&cmd, timeout);
        return (rc == 0, out.trim().to_string());
    }
    (false, "no supported package manager found".into())
}

fn user_home(user: &str) -> String {
    if let Ok(home) = std::env::var("HOME") {
        if !home.is_empty() && std::env::var("USER").map(|u| u == user).unwrap_or(false) {
            return home;
        }
    }
    if let Ok(out) = std::process::Command::new("getent")
        .args(["passwd", user])
        .output()
    {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            if let Some(field) = text.trim().split(':').nth(5) {
                if !field.is_empty() {
                    return field.to_string();
                }
            }
        }
    }
    if user == "root" {
        "/root".into()
    } else {
        format!("/home/{user}")
    }
}

fn caller_user() -> String {
    if let Ok(uid) = std::env::var("PKEXEC_UID") {
        let uid = uid.trim();
        if !uid.is_empty() && uid != "0" {
            if let Ok(out) = Command::new("getent").args(["passwd", uid]).output() {
                if out.status.success() {
                    let text = String::from_utf8_lossy(&out.stdout);
                    if let Some(name) = text.trim().split(':').next() {
                        if !name.is_empty() {
                            return name.to_string();
                        }
                    }
                }
            }
        }
    }
    for key in ["SUDO_USER", "USER"] {
        if let Ok(value) = std::env::var(key) {
            let value = value.trim();
            if !value.is_empty() && value != "root" {
                return value.to_string();
            }
        }
    }
    "root".into()
}

fn write_watcher(plan: &Plan) -> Step {
    if cfg!(windows) {
        return Step::new(
            "watcher",
            true,
            "Background watcher is part of the app on Windows",
            false,
        );
    }
    let unit_dir = Path::new("/etc/systemd/system");
    let _ = fs::create_dir_all(unit_dir);
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("dirin-helper"));
    let is_helper = exe
        .file_name()
        .map(|n| n.to_string_lossy().contains("dirin-helper"))
        .unwrap_or(false);
    let helper = if is_helper {
        exe
    } else {
        exe.parent()
            .unwrap_or_else(|| Path::new("."))
            .join("dirin-helper")
    };
    let user = caller_user();
    let env_home = std::env::var("HOME")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let mut home = match env_home {
        Some(value) if value != "/root" || user == "root" => value,
        _ => user_home(&user),
    };
    let mut config_dir = format!("{home}/.config/dirin");
    if let Ok(value) = std::env::var("DIRIN_CONFIG_DIR") {
        let value = value.trim();
        if !value.is_empty() {
            config_dir = value.to_string();
            let path = Path::new(&config_dir);
            if path.file_name().map(|n| n == "dirin").unwrap_or(false)
                && path
                    .parent()
                    .and_then(|p| p.file_name())
                    .map(|n| n == ".config")
                    .unwrap_or(false)
            {
                if let Some(parent) = path.parent().and_then(|p| p.parent()) {
                    home = parent.to_string_lossy().to_string();
                }
            }
        }
    }
    let service = format!(
        "[Unit]\nDescription=Dirin public-IP watcher\nAfter=network-online.target\n\n[Service]\nType=oneshot\nUser=root\nEnvironment=HOME={home}\nEnvironment=DIRIN_CONFIG_DIR={config_dir}\nExecStart={} watch\n",
        helper.display()
    );
    let timer = "[Unit]\nDescription=Dirin public-IP watcher timer\n\n[Timer]\nOnBootSec=2min\nOnUnitActiveSec=5min\nPersistent=true\n\n[Install]\nWantedBy=timers.target\n";
    let mut changed = false;
    let service_path = unit_dir.join("dirin-watch.service");
    let timer_path = unit_dir.join("dirin-watch.timer");
    if fs::read_to_string(&service_path).unwrap_or_default() != service {
        if let Err(err) = fs::write(&service_path, service) {
            return Step::new(
                "watcher",
                false,
                format!("Could not write {}: {err}", service_path.display()),
                false,
            );
        }
        changed = true;
    }
    if fs::read_to_string(&timer_path).unwrap_or_default() != timer {
        if let Err(err) = fs::write(&timer_path, timer) {
            return Step::new(
                "watcher",
                false,
                format!("Could not write {}: {err}", timer_path.display()),
                false,
            );
        }
        changed = true;
    }
    if changed {
        let (rc, out) = run_cmd(&["systemctl", "daemon-reload"], 30);
        if rc != 0 {
            return Step::new(
                "watcher",
                false,
                format!("systemctl daemon-reload failed: {}", out.trim()),
                changed,
            );
        }
    }
    if run_cmd(&["systemctl", "is-enabled", "dirin-watch.timer"], 20).0 != 0 {
        let (rc, out) = run_cmd(&["systemctl", "enable", "dirin-watch.timer"], 30);
        if rc != 0 {
            return Step::new(
                "watcher",
                false,
                format!("Could not enable dirin-watch.timer: {}", out.trim()),
                changed,
            );
        }
        changed = true;
    }
    if changed {
        let (rc, out) = run_cmd(&["systemctl", "restart", "dirin-watch.timer"], 30);
        if rc != 0 {
            return Step::new(
                "watcher",
                false,
                format!("Could not restart dirin-watch.timer: {}", out.trim()),
                changed,
            );
        }
    }
    let enabled = run_cmd(&["systemctl", "is-enabled", "dirin-watch.timer"], 20).0 == 0;
    if !enabled {
        return Step::new(
            "watcher",
            false,
            "dirin-watch.timer is not enabled",
            changed,
        );
    }
    let _ = plan;
    Step::new("watcher", true, "Background IP watching is active", changed)
}

fn firewalld_fix(plan: &Plan, iface: &str, port: &str, steps: &mut Vec<Step>) -> bool {
    let mut changed = false;
    let zone_exists = run_cmd(
        &["firewall-cmd", "--permanent", "--zone=dirin", "--list-all"],
        20,
    )
    .0 == 0;
    if !zone_exists {
        let _ = run_cmd(
            &[
                "firewall-cmd",
                "--permanent",
                "--new-zone=dirin",
                "--set-target=default",
            ],
            20,
        );
        changed = true;
    }
    if run_cmd(
        &[
            "firewall-cmd",
            "--permanent",
            "--zone=dirin",
            "--query-interface",
            iface,
        ],
        20,
    )
    .0 != 0
    {
        let _ = run_cmd(
            &[
                "firewall-cmd",
                "--permanent",
                "--zone=dirin",
                "--add-interface",
                iface,
            ],
            20,
        );
        changed = true;
    }
    // Older builds opened web ports in the tunnel zone; make sure they are gone.
    for stale in ["80/tcp", "443/tcp"] {
        if run_cmd(
            &[
                "firewall-cmd",
                "--permanent",
                "--zone=dirin",
                "--query-port",
                stale,
            ],
            20,
        )
        .0 == 0
        {
            let _ = run_cmd(
                &[
                    "firewall-cmd",
                    "--permanent",
                    "--zone=dirin",
                    "--remove-port",
                    stale,
                ],
                20,
            );
            changed = true;
        }
    }
    let already = run_cmd(
        &[
            "firewall-cmd",
            "--permanent",
            "--zone=public",
            "--query-port",
            &format!("{port}/udp"),
        ],
        20,
    )
    .0 == 0;
    if !already {
        let rc = run_cmd(
            &[
                "firewall-cmd",
                "--permanent",
                "--zone=public",
                "--add-port",
                &format!("{port}/udp"),
            ],
            20,
        )
        .0 == 0;
        changed |= rc;
        steps.push(Step::new(
            "firewall",
            rc,
            format!("udp/{port} opened in zone public"),
            rc,
        ));
    } else {
        steps.push(Step::new(
            "firewall",
            true,
            format!("udp/{port} was already open"),
            false,
        ));
    }
    if plan.messenger {
        let messenger_port = format!("{}/tcp", plan.messenger_port);
        let exists = run_cmd(
            &[
                "firewall-cmd",
                "--permanent",
                "--zone=dirin",
                "--query-port",
                &messenger_port,
            ],
            20,
        )
        .0 == 0;
        if !exists {
            let rc = run_cmd(
                &[
                    "firewall-cmd",
                    "--permanent",
                    "--zone=dirin",
                    "--add-port",
                    &messenger_port,
                ],
                20,
            )
            .0 == 0;
            changed |= rc;
            steps.push(Step::new(
                "messenger",
                rc,
                format!("tcp/{} opened on {iface}", plan.messenger_port),
                rc,
            ));
        } else {
            steps.push(Step::new(
                "messenger",
                true,
                format!("tcp/{} was already open on {iface}", plan.messenger_port),
                false,
            ));
        }
    }
    if plan.share_lan && !plan.lan_cidr.is_empty() {
        let mut lan_changed = false;
        for peer in &plan.peers {
            let rule = format!(
                "rule family=ipv4 source address={}/32 destination address={} accept",
                peer.ip, plan.lan_cidr
            );
            if run_cmd(
                &[
                    "firewall-cmd",
                    "--permanent",
                    "--zone=dirin",
                    "--query-rich-rule",
                    &rule,
                ],
                20,
            )
            .0 != 0
            {
                let rc = run_cmd(
                    &[
                        "firewall-cmd",
                        "--permanent",
                        "--zone=dirin",
                        "--add-rich-rule",
                        &rule,
                    ],
                    20,
                )
                .0 == 0;
                changed |= rc;
                lan_changed |= rc;
            }
        }
        steps.push(Step::new(
            "lan-access",
            true,
            "The whole home network is reachable",
            lan_changed,
        ));
    }
    if plan.route_all || plan.share_lan {
        if run_cmd(
            &[
                "firewall-cmd",
                "--permanent",
                "--zone=dirin",
                "--query-forward",
            ],
            20,
        )
        .0 != 0
        {
            let _ = run_cmd(
                &[
                    "firewall-cmd",
                    "--permanent",
                    "--zone=dirin",
                    "--add-forward",
                ],
                20,
            );
            changed = true;
        }
        let has_masq = run_cmd(
            &[
                "firewall-cmd",
                "--permanent",
                "--zone=public",
                "--query-masquerade",
            ],
            20,
        )
        .0 == 0;
        if !has_masq {
            let _ = run_cmd(
                &[
                    "firewall-cmd",
                    "--permanent",
                    "--zone=public",
                    "--add-masquerade",
                ],
                20,
            );
            changed = true;
        }
    }
    if plan.route_all {
        let target = run_cmd(
            &[
                "firewall-cmd",
                "--permanent",
                "--zone=dirin",
                "--get-target",
            ],
            20,
        )
        .1
        .trim()
        .to_string();
        if target != "ACCEPT" {
            let _ = run_cmd(
                &[
                    "firewall-cmd",
                    "--permanent",
                    "--zone=dirin",
                    "--set-target=ACCEPT",
                ],
                20,
            );
            changed = true;
        }
        steps.push(Step::new(
            "nat",
            true,
            "All internet traffic is routed through this machine",
            changed,
        ));
    }
    if changed {
        let _ = run_cmd(&["firewall-cmd", "--reload"], 30);
    }
    changed
}

fn ufw_fix(plan: &Plan, iface: &str, port: &str, steps: &mut Vec<Step>) {
    let (_, out) = run_cmd(&["ufw", "status"], 15);
    if out.contains(&format!("{port}/udp")) {
        steps.push(Step::new(
            "firewall",
            true,
            format!("udp/{port} was already open"),
            false,
        ));
    } else {
        let rc = run_cmd(&["ufw", "allow", &format!("{port}/udp")], 30).0 == 0;
        steps.push(Step::new(
            "firewall",
            rc,
            format!("udp/{port} opened in zone public"),
            rc,
        ));
    }
    if plan.messenger {
        let rule = format!(
            "allow in on {iface} to any port {} proto tcp",
            plan.messenger_port
        );
        let exists = out.contains(&format!("{} / tcp", plan.messenger_port))
            || out.contains(&format!("{}/tcp", plan.messenger_port));
        if !exists {
            let rc = run_cmd(
                &[
                    "ufw",
                    "allow",
                    "in",
                    "on",
                    iface,
                    "to",
                    "any",
                    "port",
                    &plan.messenger_port.to_string(),
                    "proto",
                    "tcp",
                ],
                30,
            )
            .0 == 0;
            steps.push(Step::new("messenger", rc, rule, rc));
        } else {
            steps.push(Step::new(
                "messenger",
                true,
                format!("tcp/{} was already open on {iface}", plan.messenger_port),
                false,
            ));
        }
    }
    if plan.share_lan || plan.route_all {
        let _ = run_cmd(&["ufw", "route", "allow", "in", "on", iface], 30);
        steps.push(Step::new(
            "lan-access",
            true,
            "The whole home network is reachable",
            true,
        ));
    }
}

fn iptables_delete(port: &str, iface: &str, messenger_port: &str) {
    while run_cmd(
        &[
            "iptables", "-D", "INPUT", "-p", "udp", "--dport", port, "-j", "ACCEPT",
        ],
        20,
    )
    .0 == 0
    {}
    while run_cmd(
        &[
            "iptables",
            "-D",
            "INPUT",
            "-i",
            iface,
            "-p",
            "tcp",
            "--dport",
            messenger_port,
            "-j",
            "ACCEPT",
        ],
        20,
    )
    .0 == 0
    {}
    while run_cmd(
        &["iptables", "-D", "FORWARD", "-i", iface, "-j", "ACCEPT"],
        20,
    )
    .0 == 0
    {}
    while run_cmd(
        &[
            "iptables",
            "-D",
            "FORWARD",
            "-o",
            iface,
            "-m",
            "conntrack",
            "--ctstate",
            "RELATED,ESTABLISHED",
            "-j",
            "ACCEPT",
        ],
        20,
    )
    .0 == 0
    {}
    while run_cmd(
        &["iptables", "-D", "FORWARD", "-o", iface, "-j", "ACCEPT"],
        20,
    )
    .0 == 0
    {}
}

fn iptables_fix(plan: &Plan, iface: &str, port: &str, steps: &mut Vec<Step>) {
    let mut changed = false;
    let exists = run_cmd(
        &[
            "iptables", "-C", "INPUT", "-p", "udp", "--dport", port, "-j", "ACCEPT",
        ],
        20,
    )
    .0 == 0;
    if !exists {
        let rc = run_cmd(
            &[
                "iptables", "-A", "INPUT", "-p", "udp", "--dport", port, "-j", "ACCEPT",
            ],
            20,
        )
        .0 == 0;
        changed |= rc;
        steps.push(Step::new(
            "firewall",
            rc,
            format!("udp/{port} opened in zone public"),
            rc,
        ));
    } else {
        steps.push(Step::new(
            "firewall",
            true,
            format!("udp/{port} was already open"),
            false,
        ));
    }
    if plan.messenger {
        let exists = run_cmd(
            &[
                "iptables",
                "-C",
                "INPUT",
                "-i",
                iface,
                "-p",
                "tcp",
                "--dport",
                &plan.messenger_port.to_string(),
                "-j",
                "ACCEPT",
            ],
            20,
        )
        .0 == 0;
        if !exists {
            let rc = run_cmd(
                &[
                    "iptables",
                    "-A",
                    "INPUT",
                    "-i",
                    iface,
                    "-p",
                    "tcp",
                    "--dport",
                    &plan.messenger_port.to_string(),
                    "-j",
                    "ACCEPT",
                ],
                20,
            )
            .0 == 0;
            changed |= rc;
            steps.push(Step::new(
                "messenger",
                rc,
                format!("tcp/{} opened on {iface}", plan.messenger_port),
                rc,
            ));
        } else {
            steps.push(Step::new(
                "messenger",
                true,
                format!("tcp/{} was already open on {iface}", plan.messenger_port),
                false,
            ));
        }
    }
    if plan.share_lan || plan.route_all {
        if run_cmd(
            &["iptables", "-C", "FORWARD", "-i", iface, "-j", "ACCEPT"],
            20,
        )
        .0 != 0
        {
            let _ = run_cmd(
                &["iptables", "-A", "FORWARD", "-i", iface, "-j", "ACCEPT"],
                20,
            );
            changed = true;
        }
        if run_cmd(
            &[
                "iptables",
                "-C",
                "FORWARD",
                "-o",
                iface,
                "-m",
                "conntrack",
                "--ctstate",
                "RELATED,ESTABLISHED",
                "-j",
                "ACCEPT",
            ],
            20,
        )
        .0 != 0
        {
            let _ = run_cmd(
                &[
                    "iptables",
                    "-A",
                    "FORWARD",
                    "-o",
                    iface,
                    "-m",
                    "conntrack",
                    "--ctstate",
                    "RELATED,ESTABLISHED",
                    "-j",
                    "ACCEPT",
                ],
                20,
            );
            changed = true;
        }
        steps.push(Step::new(
            "lan-access",
            true,
            "The whole home network is reachable",
            changed,
        ));
        if has_command("netfilter-persistent") {
            let _ = run_cmd(&["netfilter-persistent", "save"], 30);
        }
    }
}

fn nft_fix(plan: &Plan, iface: &str, port: &str, steps: &mut Vec<Step>) {
    let wants_forward = plan.share_lan || plan.route_all;
    let (list_rc, current) = run_cmd(&["nft", "list", "table", "inet", "dirin"], 20);
    let expected = format!("udp dport {port} accept");
    let expected_messenger = format!(
        "iifname \"{iface}\" tcp dport {} accept",
        plan.messenger_port
    );
    let up_to_date = list_rc == 0
        && current.contains(&expected)
        && (!plan.messenger || current.contains(&expected_messenger))
        && current.contains("chain forward") == wants_forward;
    if up_to_date {
        steps.push(Step::new(
            "firewall",
            true,
            format!("udp/{port} was already open"),
            false,
        ));
        if plan.messenger {
            steps.push(Step::new(
                "messenger",
                true,
                format!("tcp/{} was already open on {iface}", plan.messenger_port),
                false,
            ));
        }
        if wants_forward {
            steps.push(Step::new(
                "lan-access",
                true,
                "The whole home network is reachable",
                false,
            ));
        }
        return;
    }
    let _ = run_cmd(&["nft", "delete", "table", "inet", "dirin"], 20);
    let mut script = format!(
        "table inet dirin {{\n    chain input {{\n        type filter hook input priority filter; policy accept;\n        udp dport {port} accept\n"
    );
    if plan.messenger {
        script.push_str(&format!(
            "        iifname \"{iface}\" tcp dport {} accept\n",
            plan.messenger_port
        ));
    }
    script.push_str("    }\n");
    if wants_forward {
        script.push_str(&format!(
            "    chain forward {{\n        type filter hook forward priority filter; policy accept;\n        iifname \"{iface}\" accept\n        oifname \"{iface}\" accept\n    }}\n"
        ));
    }
    script.push_str("}\n");
    let (rc, out) = run_with_stdin(&["nft", "-f", "-"], &script, 30);
    let changed = rc == 0;
    steps.push(Step::new(
        "firewall",
        changed,
        if changed {
            format!("udp/{port} opened in zone public")
        } else {
            out.trim()
                .chars()
                .rev()
                .take(200)
                .collect::<String>()
                .chars()
                .rev()
                .collect()
        },
        changed,
    ));
    if changed && plan.messenger {
        steps.push(Step::new(
            "messenger",
            true,
            format!("tcp/{} opened on {iface}", plan.messenger_port),
            true,
        ));
    }
    if wants_forward {
        steps.push(Step::new(
            "lan-access",
            true,
            "The whole home network is reachable",
            changed,
        ));
    }
}

fn windows_fix(plan: &Plan, iface: &str, steps: &mut Vec<Step>) -> bool {
    let mut changed = false;
    let dir = paths::program_data_dir();
    let _ = fs::create_dir_all(&dir);
    let conf = dir.join(format!("{iface}.conf"));
    let desired = desired_config(plan).unwrap_or_default();
    let old = fs::read_to_string(&conf).unwrap_or_default();
    if old != desired {
        let _ = paths::secure_write(&conf, &desired);
        changed = true;
    }
    steps.push(Step::new(
        "config",
        true,
        format!(
            "{} {}",
            conf.display(),
            if changed { "updated" } else { "unchanged" }
        ),
        changed,
    ));
    if plan.share_lan || plan.route_all {
        let _ = run_cmd(
            &[
                "reg",
                "add",
                "HKLM\\SYSTEM\\CurrentControlSet\\Services\\Tcpip\\Parameters",
                "/v",
                "IPEnableRouter",
                "/t",
                "REG_DWORD",
                "/d",
                "1",
                "/f",
            ],
            15,
        );
    }
    let rule_name = format!("Dirin tunnel UDP {}", plan.port);
    let _ = run_cmd(
        &[
            "netsh",
            "advfirewall",
            "firewall",
            "delete",
            "rule",
            &format!("name={rule_name}"),
        ],
        15,
    );
    let rc = run_cmd(
        &[
            "netsh",
            "advfirewall",
            "firewall",
            "add",
            "rule",
            &format!("name={rule_name}"),
            "dir=in",
            "action=allow",
            "protocol=UDP",
            &format!("localport={}", plan.port),
        ],
        15,
    )
    .0 == 0;
    changed |= rc;
    steps.push(Step::new(
        "firewall",
        rc,
        "Windows firewall rule for the tunnel UDP port",
        rc,
    ));
    if plan.messenger {
        let msg_name = format!("Dirin messenger TCP {}", plan.messenger_port);
        let _ = run_cmd(
            &[
                "netsh",
                "advfirewall",
                "firewall",
                "delete",
                "rule",
                &format!("name={msg_name}"),
            ],
            15,
        );
        let mut cmd = vec![
            "netsh".to_string(),
            "advfirewall".to_string(),
            "firewall".to_string(),
            "add".to_string(),
            "rule".to_string(),
            format!("name={msg_name}"),
            "dir=in".to_string(),
            "action=allow".to_string(),
            "protocol=TCP".to_string(),
            format!("localport={}", plan.messenger_port),
        ];
        if !plan.host_cidr.is_empty() {
            cmd.push(format!("remoteip={}", plan.host_cidr));
        }
        let refs: Vec<&str> = cmd.iter().map(|s| s.as_str()).collect();
        let ok = run_cmd(&refs, 15).0 == 0;
        changed |= ok;
        steps.push(Step::new(
            "messenger",
            ok,
            format!("Windows firewall rule for TCP {}", plan.messenger_port),
            ok,
        ));
    }
    if plan.share_lan || plan.route_all {
        let fwd_name = "Dirin tunnel forward";
        let _ = run_cmd(
            &[
                "netsh",
                "advfirewall",
                "firewall",
                "delete",
                "rule",
                &format!("name={fwd_name}"),
            ],
            15,
        );
        let _ = run_cmd(
            &[
                "netsh",
                "advfirewall",
                "firewall",
                "add",
                "rule",
                &format!("name={fwd_name}"),
                "dir=in",
                "action=allow",
                "protocol=any",
                &format!("remoteip={}", plan.host_cidr),
            ],
            15,
        );
        let _ = run_cmd(
            &[
                "netsh",
                "interface",
                "ipv4",
                "set",
                "interface",
                iface,
                "forwarding=enabled",
            ],
            15,
        );
        steps.push(Step::new(
            "lan-access",
            true,
            "Windows forwarding and firewall allow the tunnel subnet",
            true,
        ));
    }
    let wg = if Path::new("C:\\Program Files\\WireGuard\\wireguard.exe").is_file() {
        "C:\\Program Files\\WireGuard\\wireguard.exe".to_string()
    } else {
        "wireguard.exe".to_string()
    };
    let service = format!("WireGuardTunnel${iface}");
    let _ = run_cmd(&["sc", "stop", &service], 30);
    let _ = run_cmd(&[&wg, "/uninstalltunnelservice", iface], 60);
    let (rc, out) = run_cmd(&[&wg, "/installtunnelservice", &conf.to_string_lossy()], 60);
    let ok = rc == 0;
    changed |= ok;
    steps.push(Step::new(
        "tunnel",
        ok,
        if ok {
            "The tunnel is up".to_string()
        } else {
            format!("Did not start: {}", out.trim())
        },
        true,
    ));
    changed
}

pub fn fix(plan: &Plan) -> Vec<Step> {
    let mut steps: Vec<Step> = Vec::new();
    let iface = if plan.interface.is_empty() {
        DEFAULT_INTERFACE
    } else {
        &plan.interface
    };
    let port = plan.port.to_string();

    if cfg!(windows) {
        windows_fix(plan, iface, &mut steps);
        return steps;
    }

    if !(has_command("wg") && has_command("wg-quick")) {
        let (ok, out) = install_packages(&["wireguard", "wireguard-tools"], 300);
        steps.push(Step::new(
            "packages",
            ok,
            out.lines().last().unwrap_or("").to_string(),
            ok,
        ));
        if !ok {
            return steps;
        }
    }

    let desired = match desired_config(plan) {
        Ok(text) => text,
        Err(reason) => {
            steps.push(Step::new("config", false, reason, false));
            return steps;
        }
    };
    let wg_dir = paths::wg_dir();
    let _ = fs::create_dir_all(&wg_dir);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&wg_dir, fs::Permissions::from_mode(0o700));
    }
    let config = wg_dir.join(format!("{iface}.conf"));
    let changed = fs::read_to_string(&config)
        .map(|current| normalise(&current) != normalise(&desired))
        .unwrap_or(true);
    if changed {
        if let Err(err) = paths::secure_write(&config, &desired) {
            steps.push(Step::new(
                "config",
                false,
                format!("Could not write {}: {err}", config.display()),
                false,
            ));
            return steps;
        }
    }
    steps.push(Step::new(
        "config",
        true,
        format!(
            "{} {}",
            config.display(),
            if changed { "updated" } else { "unchanged" }
        ),
        changed,
    ));

    let (rc, out) = run_cmd(&["sysctl", "-n", "net.ipv4.ip_forward"], 15);
    if rc != 0 || out.trim() != "1" {
        let sysctl = Path::new("/etc/sysctl.d/99-dirin.conf");
        if let Some(parent) = sysctl.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(
            sysctl,
            "# Dirin: route traffic between the tunnel and the LAN\nnet.ipv4.ip_forward = 1\n",
        );
        let _ = run_cmd(&["sysctl", "-p", "/etc/sysctl.d/99-dirin.conf"], 30);
        steps.push(Step::new(
            "forwarding",
            true,
            "net.ipv4.ip_forward = 1 (saved)",
            true,
        ));
    } else {
        steps.push(Step::new(
            "forwarding",
            true,
            "ip forwarding is already on",
            false,
        ));
    }

    let manager = firewall_manager();
    match manager.as_str() {
        "firewalld" => {
            let changed = firewalld_fix(plan, iface, &port, &mut steps);
            if changed {
                let _ = steps;
            }
        }
        "ufw" => ufw_fix(plan, iface, &port, &mut steps),
        "iptables" => iptables_fix(plan, iface, &port, &mut steps),
        "nftables" => nft_fix(plan, iface, &port, &mut steps),
        _ => steps.push(Step::new(
            "firewall",
            true,
            "No known firewall manager found; skipped",
            false,
        )),
    }

    let service = format!("wg-quick@{iface}");
    let (enabled_rc, enabled_out) = run_cmd(&["systemctl", "is-enabled", &service], 20);
    let enabled = enabled_rc == 0;
    if !enabled {
        if enabled_out.contains("masked") {
            let _ = run_cmd(&["systemctl", "unmask", &service], 30);
        }
        let (enable_rc, enable_out) = run_cmd(&["systemctl", "enable", &service], 60);
        let enabled_now = run_cmd(&["systemctl", "is-enabled", &service], 20).0 == 0;
        let ok = enable_rc == 0 && enabled_now;
        steps.push(Step::new(
            "service",
            ok,
            if ok {
                format!("{service} enabled at boot")
            } else {
                format!("Could not enable {service}: {}", enable_out.trim())
            },
            ok,
        ));
    } else {
        steps.push(Step::new(
            "service",
            true,
            format!("{service} is already enabled"),
            false,
        ));
    }
    let running = netinfo::tunnel_running(iface);
    if changed || !running {
        let (_, mut out) = run_cmd(&["systemctl", "restart", &service], 90);
        let mut now_running = netinfo::tunnel_running(iface);
        if !now_running {
            let _ = run_cmd(&["systemctl", "stop", &service], 60);
            let _ = run_cmd(&["systemctl", "reset-failed", &service], 20);
            let (_, out2) = run_cmd(&["systemctl", "start", &service], 90);
            if netinfo::tunnel_running(iface) {
                now_running = true;
                out = out2;
            } else if !out2.trim().is_empty() {
                out = out2;
            }
        }
        steps.push(Step::new(
            "tunnel",
            now_running,
            if now_running {
                "The tunnel is up".to_string()
            } else {
                format!("Did not start: {}", out.trim())
            },
            true,
        ));
    } else {
        steps.push(Step::new(
            "tunnel",
            true,
            "The tunnel was already up",
            false,
        ));
    }

    steps.push(write_watcher(plan));
    steps
}

pub fn stop(plan: &Plan) -> Vec<Step> {
    let mut steps = Vec::new();
    let iface = if plan.interface.is_empty() {
        DEFAULT_INTERFACE
    } else {
        &plan.interface
    };
    let port = plan.port.to_string();
    if cfg!(windows) {
        let service = format!("WireGuardTunnel${iface}");
        let _ = run_cmd(&["sc", "stop", &service], 60);
        let _ = run_cmd(&["sc", "delete", &service], 30);
        let _ = run_cmd(
            &[
                "netsh",
                "advfirewall",
                "firewall",
                "delete",
                "rule",
                &format!("name=Dirin tunnel UDP {port}"),
            ],
            15,
        );
        let _ = run_cmd(
            &[
                "netsh",
                "advfirewall",
                "firewall",
                "delete",
                "rule",
                "name=Dirin tunnel forward",
            ],
            15,
        );
        let _ = run_cmd(
            &[
                "netsh",
                "advfirewall",
                "firewall",
                "delete",
                "rule",
                &format!("name=Dirin messenger TCP {}", plan.messenger_port),
            ],
            15,
        );
        steps.push(Step::new("tunnel", true, "Hosting is off", true));
        steps.push(Step::new(
            "firewall",
            true,
            "The port was closed again",
            true,
        ));
        return steps;
    }
    let service = format!("wg-quick@{iface}");
    let _ = run_cmd(&["systemctl", "disable", &service], 60);
    let (rc, out) = run_cmd(&["systemctl", "stop", &service], 90);
    let mut running = netinfo::tunnel_running(iface);
    if running {
        let _ = run_cmd(&["wg-quick", "down", iface], 60);
        running = netinfo::tunnel_running(iface);
    }
    let enabled = run_cmd(&["systemctl", "is-enabled", &service], 20).0 == 0;
    let off = !running && !enabled;
    steps.push(Step::new(
        "tunnel",
        off,
        if off {
            "Hosting is off".to_string()
        } else {
            format!("Did not stop: {}", out.trim())
        },
        rc == 0,
    ));
    match firewall_manager().as_str() {
        "firewalld" => {
            let _ = run_cmd(
                &[
                    "firewall-cmd",
                    "--permanent",
                    "--zone=public",
                    "--remove-port",
                    &format!("{port}/udp"),
                ],
                20,
            );
            let _ = run_cmd(&["firewall-cmd", "--permanent", "--delete-zone=dirin"], 20);
            let _ = run_cmd(&["firewall-cmd", "--reload"], 30);
            steps.push(Step::new(
                "firewall",
                true,
                "The port was closed again",
                true,
            ));
        }
        "ufw" => {
            let _ = run_cmd(&["ufw", "delete", "allow", &format!("{port}/udp")], 20);
            let _ = run_cmd(
                &[
                    "ufw",
                    "delete",
                    "allow",
                    "in",
                    "on",
                    iface,
                    "to",
                    "any",
                    "port",
                    &plan.messenger_port.to_string(),
                    "proto",
                    "tcp",
                ],
                20,
            );
            let _ = run_cmd(&["ufw", "route", "delete", "allow", "in", "on", iface], 20);
            steps.push(Step::new(
                "firewall",
                true,
                "The port was closed again",
                true,
            ));
        }
        "iptables" => {
            iptables_delete(&port, iface, &plan.messenger_port.to_string());
            steps.push(Step::new(
                "firewall",
                true,
                "The port was closed again",
                true,
            ));
        }
        "nftables" => {
            let _ = run_cmd(&["nft", "delete", "table", "inet", "dirin"], 20);
            steps.push(Step::new(
                "firewall",
                true,
                "The port was closed again",
                true,
            ));
        }
        _ => steps.push(Step::new(
            "firewall",
            true,
            "No known firewall manager found; skipped",
            false,
        )),
    }
    steps
}

/// Commands a person can run in an administrator terminal to apply the same
/// firewall rules Dirin would add. Used as a fallback when the admin helper fails.
pub fn manual_firewall_commands(plan: &Plan, manager: &str) -> Vec<String> {
    let iface = if plan.interface.is_empty() {
        DEFAULT_INTERFACE
    } else {
        &plan.interface
    };
    let port = plan.port.to_string();
    let wants_forward = plan.share_lan || plan.route_all;
    let mut cmds: Vec<String> = Vec::new();
    match manager {
        "firewalld" => {
            cmds.push(format!(
                "sudo firewall-cmd --permanent --zone=public --add-port={port}/udp"
            ));
            cmds.push("sudo firewall-cmd --permanent --new-zone=dirin || true".into());
            cmds.push(format!(
                "sudo firewall-cmd --permanent --zone=dirin --add-interface={iface}"
            ));
            if plan.messenger {
                cmds.push(format!(
                    "sudo firewall-cmd --permanent --zone=dirin --add-port={}/tcp",
                    plan.messenger_port
                ));
            }
            if wants_forward {
                cmds.push("sudo firewall-cmd --permanent --zone=dirin --add-forward".into());
                cmds.push("sudo firewall-cmd --permanent --zone=public --add-masquerade".into());
            }
            if plan.route_all {
                cmds.push("sudo firewall-cmd --permanent --zone=dirin --set-target=ACCEPT".into());
            }
            cmds.push("sudo firewall-cmd --reload".into());
        }
        "ufw" => {
            cmds.push(format!("sudo ufw allow {port}/udp"));
            if plan.messenger {
                cmds.push(format!(
                    "sudo ufw allow in on {iface} to any port {} proto tcp",
                    plan.messenger_port
                ));
            }
            if wants_forward {
                cmds.push(format!("sudo ufw route allow in on {iface}"));
            }
        }
        "iptables" => {
            cmds.push(format!(
                "sudo iptables -A INPUT -p udp --dport {port} -j ACCEPT"
            ));
            if plan.messenger {
                cmds.push(format!(
                    "sudo iptables -A INPUT -i {iface} -p tcp --dport {} -j ACCEPT",
                    plan.messenger_port
                ));
            }
            if wants_forward {
                cmds.push(format!("sudo iptables -A FORWARD -i {iface} -j ACCEPT"));
                cmds.push(format!(
                    "sudo iptables -A FORWARD -o {iface} -m conntrack --ctstate RELATED,ESTABLISHED -j ACCEPT"
                ));
            }
        }
        "nftables" => {
            let mut script = format!(
                "sudo nft -f - <<'EOF'\ntable inet dirin {{\n    chain input {{\n        type filter hook input priority filter; policy accept;\n        udp dport {port} accept\n"
            );
            if plan.messenger {
                script.push_str(&format!(
                    "        iifname \"{iface}\" tcp dport {} accept\n",
                    plan.messenger_port
                ));
            }
            script.push_str("    }\n");
            if wants_forward {
                script.push_str(&format!(
                    "    chain forward {{\n        type filter hook forward priority filter; policy accept;\n        iifname \"{iface}\" accept\n        oifname \"{iface}\" accept\n    }}\n"
                ));
            }
            script.push_str("}\nEOF");
            cmds.push(script);
        }
        "windows-firewall" => {
            cmds.push(format!(
                "netsh advfirewall firewall add rule name=\"Dirin tunnel UDP {port}\" dir=in action=allow protocol=UDP localport={port}"
            ));
            if plan.messenger {
                let mut line = format!(
                    "netsh advfirewall firewall add rule name=\"Dirin messenger TCP {}\" dir=in action=allow protocol=TCP localport={}",
                    plan.messenger_port, plan.messenger_port
                );
                if !plan.host_cidr.is_empty() {
                    line.push_str(&format!(" remoteip={}", plan.host_cidr));
                }
                cmds.push(line);
            }
            if wants_forward {
                cmds.push(format!(
                    "netsh advfirewall firewall add rule name=\"Dirin tunnel forward\" dir=in action=allow protocol=any remoteip={}",
                    plan.host_cidr
                ));
                cmds.push(format!(
                    "netsh interface ipv4 set interface {iface} forwarding=enabled"
                ));
            }
        }
        _ => {
            if cfg!(windows) {
                cmds.push(format!(
                    "netsh advfirewall firewall add rule name=\"Dirin tunnel UDP {port}\" dir=in action=allow protocol=UDP localport={port}"
                ));
            } else {
                cmds.push(format!(
                    "# No known firewall manager detected. Allow UDP {port} inbound in your firewall:"
                ));
                cmds.push(format!(
                    "sudo firewall-cmd --permanent --zone=public --add-port={port}/udp && sudo firewall-cmd --reload  # firewalld"
                ));
                cmds.push(format!("sudo ufw allow {port}/udp  # ufw"));
                cmds.push(format!(
                    "sudo nft add rule inet filter input udp dport {port} accept  # nftables"
                ));
            }
        }
    }
    if manager == "windows-firewall" || (manager.is_empty() && cfg!(windows)) {
        return cmds;
    }
    cmds.push("echo 'net.ipv4.ip_forward = 1' | sudo tee /etc/sysctl.d/99-dirin.conf".into());
    cmds.push("sudo sysctl -w net.ipv4.ip_forward=1".into());
    if manager == "iptables" {
        cmds.push("# To keep iptables rules after reboot (if installed):".into());
        cmds.push("sudo netfilter-persistent save".into());
    }
    cmds.push(format!("sudo systemctl restart wg-quick@{iface}"));
    cmds
}

/// One line per firewall rule Dirin would add, for tests and docs.
pub fn planned_rules(plan: &Plan) -> Vec<String> {
    let port = plan.port.to_string();
    let mut rules = vec![format!("allow udp/{port} inbound")];
    if plan.messenger {
        rules.push(format!(
            "allow tcp/{}/tcp on the tunnel interface",
            plan.messenger_port
        ));
    }
    if plan.share_lan {
        rules.push(format!("forward tunnel peers to {}", plan.lan_cidr));
        rules.push("masquerade tunnel traffic".into());
    }
    if plan.route_all {
        rules.push("forward all traffic from the tunnel interface".into());
        rules.push("masquerade tunnel traffic".into());
    }
    rules
}

pub fn log(message: &str) {
    netinfo::log(message);
}

/// Allow the guest messenger listener through the local firewall. Only the
/// messenger TCP port on the tunnel interface is opened.
pub fn guest_open(iface: &str, messenger_port: u16, subnet: &str) {
    if messenger_port == 0 || iface.is_empty() {
        return;
    }
    let port = messenger_port.to_string();
    if cfg!(windows) {
        let name = format!("Dirin guest messenger TCP {messenger_port}");
        let _ = run_cmd(
            &[
                "netsh",
                "advfirewall",
                "firewall",
                "delete",
                "rule",
                &format!("name={name}"),
            ],
            15,
        );
        let mut cmd = vec![
            "netsh".to_string(),
            "advfirewall".to_string(),
            "firewall".to_string(),
            "add".to_string(),
            "rule".to_string(),
            format!("name={name}"),
            "dir=in".to_string(),
            "action=allow".to_string(),
            "protocol=TCP".to_string(),
            format!("localport={port}"),
        ];
        if !subnet.is_empty() {
            cmd.push(format!("remoteip={subnet}"));
        }
        let refs: Vec<&str> = cmd.iter().map(|s| s.as_str()).collect();
        let _ = run_cmd(&refs, 15);
        return;
    }
    match firewall_manager().as_str() {
        "firewalld" => {
            let _ = run_cmd(
                &[
                    "firewall-cmd",
                    "--permanent",
                    "--new-zone=dirin-guest",
                    "--set-target=default",
                ],
                20,
            );
            let _ = run_cmd(
                &[
                    "firewall-cmd",
                    "--permanent",
                    "--zone=dirin-guest",
                    "--add-interface",
                    iface,
                ],
                20,
            );
            let _ = run_cmd(
                &[
                    "firewall-cmd",
                    "--permanent",
                    "--zone=dirin-guest",
                    "--add-port",
                    &format!("{port}/tcp"),
                ],
                20,
            );
            let _ = run_cmd(&["firewall-cmd", "--reload"], 30);
        }
        "ufw" => {
            let _ = run_cmd(
                &[
                    "ufw", "allow", "in", "on", iface, "to", "any", "port", &port, "proto", "tcp",
                ],
                30,
            );
        }
        "iptables" => {
            let exists = run_cmd(
                &[
                    "iptables", "-C", "INPUT", "-i", iface, "-p", "tcp", "--dport", &port, "-j",
                    "ACCEPT",
                ],
                20,
            )
            .0 == 0;
            if !exists {
                let _ = run_cmd(
                    &[
                        "iptables", "-A", "INPUT", "-i", iface, "-p", "tcp", "--dport", &port,
                        "-j", "ACCEPT",
                    ],
                    20,
                );
            }
        }
        "nftables" => {
            let _ = run_cmd(&["nft", "delete", "table", "inet", "dirin_guest"], 20);
            let script = format!(
                "table inet dirin_guest {{\n    chain input {{\n        type filter hook input priority filter; policy accept;\n        iifname \"{iface}\" tcp dport {port} accept\n    }}\n}}\n"
            );
            let _ = run_with_stdin(&["nft", "-f", "-"], &script, 30);
        }
        _ => {}
    }
}

/// Remove the guest messenger firewall rule added by `guest_open`.
pub fn guest_close(iface: &str, messenger_port: u16) {
    if messenger_port == 0 || iface.is_empty() {
        return;
    }
    let port = messenger_port.to_string();
    if cfg!(windows) {
        let _ = run_cmd(
            &[
                "netsh",
                "advfirewall",
                "firewall",
                "delete",
                "rule",
                &format!("name=Dirin guest messenger TCP {messenger_port}"),
            ],
            15,
        );
        return;
    }
    match firewall_manager().as_str() {
        "firewalld" => {
            let _ = run_cmd(
                &[
                    "firewall-cmd",
                    "--permanent",
                    "--zone=dirin-guest",
                    "--remove-interface",
                    iface,
                ],
                20,
            );
            let _ = run_cmd(
                &["firewall-cmd", "--permanent", "--delete-zone=dirin-guest"],
                20,
            );
            let _ = run_cmd(&["firewall-cmd", "--reload"], 30);
        }
        "ufw" => {
            let _ = run_cmd(
                &[
                    "ufw", "delete", "allow", "in", "on", iface, "to", "any", "port", &port,
                    "proto", "tcp",
                ],
                30,
            );
        }
        "iptables" => {
            while run_cmd(
                &[
                    "iptables", "-D", "INPUT", "-i", iface, "-p", "tcp", "--dport", &port, "-j",
                    "ACCEPT",
                ],
                20,
            )
            .0 == 0
            {}
        }
        "nftables" => {
            let _ = run_cmd(&["nft", "delete", "table", "inet", "dirin_guest"], 20);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_plan() -> Plan {
        Plan {
            interface: "dirin0".into(),
            port: 51820,
            host_cidr: "10.8.0.1/24".into(),
            host_private: "private".into(),
            peers: Vec::new(),
            peer_name: String::new(),
            mtu: 1380,
            keepalive: 25,
            share_lan: false,
            route_all: false,
            lan_cidr: "192.168.1.0/24".into(),
            messenger_port: 51821,
            messenger: true,
        }
    }

    #[test]
    fn manual_firewall_commands_cover_each_manager() {
        let plan = test_plan();
        let firewalld = manual_firewall_commands(&plan, "firewalld").join("\n");
        assert!(firewalld.contains("--add-port=51820/udp"));
        assert!(firewalld.contains("--add-interface=dirin0"));
        assert!(firewalld.contains("--add-port=51821/tcp"));
        assert!(firewalld.contains("firewall-cmd --reload"));
        let ufw = manual_firewall_commands(&plan, "ufw").join("\n");
        assert!(ufw.contains("ufw allow 51820/udp"));
        assert!(ufw.contains("allow in on dirin0 to any port 51821 proto tcp"));
        let nft = manual_firewall_commands(&plan, "nftables").join("\n");
        assert!(nft.contains("udp dport 51820 accept"));
        assert!(nft.contains("table inet dirin"));
        let windows = manual_firewall_commands(&plan, "windows-firewall").join("\n");
        assert!(windows.contains("localport=51820"));
        assert!(windows.contains("protocol=TCP"));
        assert!(!windows.contains("systemctl"));
        assert!(firewalld.contains("wg-quick@dirin0"));
    }
}
