//! The workflow both the window and the MCP server use.
//!
//! The two roles are symmetric: Linux and Windows can each host, each join,
//! and each host for several people at the same time.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::hostops::{self, Plan, PlanPeer, Probe, Step};
use crate::netinfo;
use crate::paths;
use crate::settings::Settings;
use crate::sharecode::{self, Profile};
use crate::state::{Peer, State};

pub struct RootResult {
    pub returncode: i32,
    pub payload: serde_json::Value,
    pub log: Vec<String>,
}

impl RootResult {
    pub fn ok(&self) -> bool {
        self.returncode == 0
            && self
                .payload
                .get("ok")
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
    }
    pub fn error(&self) -> String {
        if let Some(err) = self.payload.get("error").and_then(|v| v.as_str()) {
            if !err.is_empty() {
                return err.to_string();
            }
        }
        self.log.last().cloned().unwrap_or_else(|| "failed".into())
    }
}

pub fn plan_for(settings: &Settings, state: &State, lan_cidr: &str) -> Plan {
    Plan {
        interface: settings.interface.clone(),
        port: settings.port,
        host_cidr: settings.host_cidr(),
        host_private: state.host_private.clone(),
        peers: state
            .enabled_peers()
            .into_iter()
            .map(|peer| PlanPeer {
                id: peer.id.clone(),
                name: peer.name.clone(),
                public: peer.public.clone(),
                ip: peer.ip.clone(),
            })
            .collect(),
        peer_name: settings.peer_name.clone(),
        mtu: settings.mtu,
        keepalive: settings.keepalive,
        share_lan: settings.share_lan,
        route_all: settings.route_all,
        lan_cidr: lan_cidr.to_string(),
        messenger_port: settings.messenger_port,
        messenger: settings.messenger_enabled,
    }
}

fn command_exists(name: &str) -> bool {
    if cfg!(windows) {
        hostops::run_cmd(&["where", name], 5).0 == 0
    } else {
        hostops::run_cmd(&["sh", "-c", &format!("command -v {name}")], 5).0 == 0
    }
}

fn is_root() -> bool {
    if cfg!(windows) {
        hostops::run_cmd(&["net", "session"], 5).0 == 0
    } else {
        hostops::run_cmd(&["id", "-u"], 5).1.trim() == "0"
    }
}

pub fn escalation_method() -> String {
    if is_root() {
        return "root".into();
    }
    // Prefer pkexec whenever it exists. GNOME/KDE integrate the polkit agent
    // into the shell, so `pgrep polkit.*agent` gives false negatives on the
    // very desktops where pkexec works and `sudo -n` cannot prompt.
    if command_exists("pkexec") {
        return "pkexec".into();
    }
    if command_exists("sudo") {
        return "sudo".into();
    }
    String::new()
}

pub fn helper_path() -> Result<PathBuf, String> {
    if let Ok(explicit) = std::env::var("DIRIN_HELPER") {
        let path = PathBuf::from(explicit);
        if path.is_file() {
            return Ok(path);
        }
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = exe.parent().unwrap_or_else(|| std::path::Path::new("."));
    let names = if cfg!(windows) {
        vec!["dirin-helper.exe", "dirin-helper"]
    } else {
        vec!["dirin-helper", "dirin"]
    };
    for name in names {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Ok(candidate);
        }
    }
    Err(format!(
        "the root helper is missing next to {}",
        exe.display()
    ))
}

fn run_root_command(method: &str, base: &[String], timeout: u64) -> (i32, String) {
    if method == "root" {
        let refs: Vec<&str> = base.iter().map(|s| s.as_str()).collect();
        hostops::run_cmd(&refs, timeout)
    } else if method == "pkexec" {
        let mut cmd = vec!["pkexec"];
        cmd.extend(base.iter().map(|s| s.as_str()));
        hostops::run_cmd(&cmd, timeout)
    } else {
        let mut cmd = vec!["sudo", "-n"];
        cmd.extend(base.iter().map(|s| s.as_str()));
        hostops::run_cmd(&cmd, timeout)
    }
}

fn escalation_error_hint(method: &str, output: &str) -> String {
    let lower = output.to_lowercase();
    if method == "pkexec"
        && (lower.contains("no authentication agent")
            || lower.contains("not authorized")
            || lower.contains("dismissed")
            || lower.contains("error executing command"))
    {
        return "Administrator authentication was cancelled or no polkit agent is available. Approve the password prompt, or run `pkexec` from a desktop session.".into();
    }
    if method == "sudo" && lower.contains("password is required") {
        return "Passwordless sudo is not available. Install polkit/pkexec so Dirin can ask for administrator approval in a graphical prompt.".into();
    }
    let trimmed = output.trim();
    if trimmed.is_empty() {
        "The administrator helper did not run".into()
    } else {
        trimmed.lines().last().unwrap_or(trimmed).to_string()
    }
}

/// Run `dirin-helper <action> <plan-file>` and parse its @@JSON@@ output.
pub fn run_root(action: &str, plan: &Plan) -> Result<RootResult, String> {
    let helper = helper_path()?;
    let method = escalation_method();
    if method.is_empty() {
        return Err("Neither pkexec nor sudo is available".into());
    }
    let plan_path =
        std::env::temp_dir().join(format!("dirin-plan-{}.json", crate::keys::random_hex(8)));
    let text = serde_json::to_string(plan).map_err(|e| e.to_string())?;
    paths::secure_write(&plan_path, &text).map_err(|e| e.to_string())?;
    let helper_str = helper.to_string_lossy().to_string();
    let plan_str = plan_path.to_string_lossy().to_string();
    let base = vec![helper_str, action.to_string(), plan_str];
    let timeout = if action == "probe" { 60 } else { 180 };
    let (mut code, mut out) = run_root_command(&method, &base, timeout);
    // If pkexec failed before reaching the helper (missing agent, cancelled
    // prompt, polkit unavailable), try passwordless sudo as a last resort.
    let mut used_method = method.clone();
    if method == "pkexec" && code != 0 && !out.contains("@@JSON@@") && command_exists("sudo") {
        let (sudo_code, sudo_out) = run_root_command("sudo", &base, timeout);
        if sudo_code == 0 || sudo_out.contains("@@JSON@@") {
            code = sudo_code;
            out = sudo_out;
            used_method = "sudo".into();
        }
    }
    let _ = fs::remove_file(&plan_path);
    let mut lines = Vec::new();
    let mut payload = serde_json::Value::Null;
    for line in out.lines() {
        if let Some(rest) = line.strip_prefix("@@LOG@@") {
            lines.push(rest.to_string());
        } else if let Some(rest) = line.strip_prefix("@@JSON@@") {
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(rest) {
                payload = value;
            }
        } else if !line.trim().is_empty() {
            lines.push(line.to_string());
        }
    }
    if !payload.is_object() {
        payload = serde_json::json!({
            "ok": code == 0,
            "error": escalation_error_hint(&used_method, &out)
        });
    }
    Ok(RootResult {
        returncode: code,
        payload,
        log: lines,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PeerStatus {
    pub id: String,
    pub name: String,
    pub ip: String,
    pub enabled: bool,
    pub seconds_ago: Option<i64>,
    pub online: bool,
    pub bundled: bool,
}

impl PeerStatus {
    pub fn state(&self) -> &'static str {
        if !self.enabled {
            "disabled"
        } else if self.seconds_ago.is_none() {
            "never"
        } else if self.online {
            "online"
        } else {
            "away"
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub local: netinfo::LocalNet,
    pub public: netinfo::PublicAddress,
    pub vpn: netinfo::VpnStatus,
    pub lan_cidr: String,
    pub cgnat: bool,
    pub tunnel_up: bool,
    pub peers: Vec<PeerStatus>,
    pub code: String,
    pub root: Option<Probe>,
    pub root_error: String,
    pub endpoint_changed: bool,
}

impl Default for Snapshot {
    fn default() -> Self {
        Snapshot {
            local: netinfo::LocalNet::default(),
            public: netinfo::PublicAddress::default(),
            vpn: netinfo::VpnStatus::default(),
            lan_cidr: String::new(),
            cgnat: false,
            tunnel_up: false,
            peers: Vec::new(),
            code: String::new(),
            root: None,
            root_error: String::new(),
            endpoint_changed: false,
        }
    }
}

impl Snapshot {
    pub fn online_count(&self) -> usize {
        self.peers.iter().filter(|peer| peer.online).count()
    }
    pub fn peer_online(&self) -> bool {
        self.online_count() > 0
    }
    pub fn peer_seen(&self) -> Option<i64> {
        self.peers.iter().filter_map(|peer| peer.seconds_ago).min()
    }
}

pub fn public_ip(iface: &str) -> netinfo::PublicAddress {
    netinfo::public_address(iface, 4)
}

pub fn peer_statuses(state: &State, ifaces: &[&str]) -> Vec<PeerStatus> {
    let handshakes = netinfo::peer_handshake_all(ifaces);
    let mut rows: Vec<PeerStatus> = state
        .peers
        .iter()
        .map(|peer| {
            let seconds = handshakes.get(&peer.public).copied().flatten();
            PeerStatus {
                id: peer.id.clone(),
                name: if peer.name.is_empty() {
                    peer.ip.clone()
                } else {
                    peer.name.clone()
                },
                ip: peer.ip.clone(),
                enabled: peer.enabled,
                seconds_ago: seconds,
                online: peer.enabled && seconds.map(|s| s < 180).unwrap_or(false),
                bundled: false,
            }
        })
        .collect();
    rows.sort_by(|a, b| {
        (!a.online, !a.enabled, a.name.to_lowercase()).cmp(&(
            !b.online,
            !b.enabled,
            b.name.to_lowercase(),
        ))
    });
    rows
}

pub fn refresh_endpoint(settings: &Settings, state: &mut State) -> bool {
    let local = netinfo::local_net();
    let result = public_ip(&local.iface);
    if result.ip.is_empty() {
        netinfo::log(&format!("Public IP not found: {}", result.error));
        return false;
    }
    if !result.error.is_empty() {
        netinfo::log(&format!("Warning: {}", result.error));
    }
    let vpn = netinfo::vpn_status(&settings.interface);
    if vpn.default_via_vpn && !state.endpoint.is_empty() && state.endpoint != result.ip {
        netinfo::log(&format!(
            "Public IP {} looks like a VPN exit address; keeping {}",
            result.ip, state.endpoint
        ));
        return false;
    }
    if state.note_endpoint(&result.ip) {
        state.save();
        netinfo::log(&format!("Public IP changed: {}", result.ip));
        return true;
    }
    false
}

pub fn snapshot(settings: &mut Settings, state: &mut State, want_root: bool) -> Snapshot {
    let mut snap = Snapshot::default();
    snap.local = netinfo::local_net_refresh();
    snap.vpn = netinfo::vpn_status(&settings.interface);
    snap.lan_cidr = settings.lan_cidr();
    snap.public = public_ip(&snap.local.iface);
    if !snap.public.ip.is_empty() {
        snap.cgnat = netinfo::is_private_wan(&snap.public.ip);
    }
    if !state.endpoint.is_empty() && !snap.public.ip.is_empty() && state.endpoint != snap.public.ip
    {
        if snap.vpn.default_via_vpn {
            // Never overwrite the real host address with a VPN/TUN exit address
            // automatically. The UI shows a VPN info banner; the user can
            // refresh manually after turning the VPN off.
        } else if !snap.public.error.is_empty() {
            snap.endpoint_changed = true;
            snap.public.ip = state.endpoint.clone();
        } else {
            snap.endpoint_changed = true;
            state.note_endpoint(&snap.public.ip);
            state.save();
        }
    } else if state.endpoint.is_empty() && !snap.public.ip.is_empty() {
        state.note_endpoint(&snap.public.ip);
        state.save();
    }
    let host = if state.endpoint.is_empty() {
        snap.public.ip.clone()
    } else {
        state.endpoint.clone()
    };
    if !host.is_empty() {
        if let Ok(code) = sharecode::encode(
            &host,
            settings.port,
            &state.host_public,
            state.enabled_peers().len(),
        ) {
            snap.code = code;
        }
    }
    snap.tunnel_up = netinfo::tunnel_running(&settings.interface);
    let ifaces = [settings.interface.as_str(), "dirin0"];
    snap.peers = peer_statuses(state, &ifaces);
    if want_root && !escalation_method().is_empty() {
        match run_root("probe", &plan_for(settings, state, &snap.lan_cidr)) {
            Ok(result) => {
                if result.ok() {
                    if let Some(probe) = result.payload.get("probe") {
                        snap.root = serde_json::from_value::<Probe>(probe.clone()).ok();
                    }
                } else {
                    snap.root_error = result.error();
                }
            }
            Err(err) => snap.root_error = err,
        }
    } else if want_root {
        snap.root_error = if escalation_method().is_empty() {
            "Neither pkexec nor sudo is available".into()
        } else {
            "not requested".into()
        };
    } else {
        snap.root_error = "not requested".into();
    }
    if snap.tunnel_up && !settings.host_enabled {
        settings.host_enabled = true;
    }
    snap
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApplyResult {
    pub ok: bool,
    pub error: String,
    pub steps: Vec<Step>,
    pub changed: bool,
    pub code: String,
    pub bundle: Option<String>,
    #[serde(default)]
    pub probe: Option<Probe>,
}

impl Default for ApplyResult {
    fn default() -> Self {
        ApplyResult {
            ok: true,
            error: String::new(),
            steps: Vec::new(),
            changed: false,
            code: String::new(),
            bundle: None,
            probe: None,
        }
    }
}

fn failure_message(root: &RootResult, steps: &[Step]) -> String {
    let mut message = root.error();
    if message.is_empty() || message == "failed" {
        if let Some(step) = steps.iter().find(|step| !step.ok) {
            message = format!("{}: {}", step.name, step.message);
        }
    }
    message
}

pub fn apply(settings: &mut Settings, state: &mut State, build_bundle: bool) -> ApplyResult {
    let mut result = ApplyResult::default();
    let lan_cidr = settings.lan_cidr();
    settings.save();
    state.save();
    if state.enabled_peers().is_empty() {
        result.ok = false;
        result.error = "Add at least one person first".into();
        return result;
    }
    if escalation_method().is_empty() {
        result.ok = false;
        result.error = "No way to run as root on this system".into();
        return result;
    }
    match run_root("fix", &plan_for(settings, state, &lan_cidr)) {
        Ok(root) => {
            result.ok = root.ok();
            result.changed = root
                .payload
                .get("changed")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if let Some(steps) = root.payload.get("steps") {
                if let Ok(parsed) = serde_json::from_value::<Vec<Step>>(steps.clone()) {
                    result.steps = parsed;
                }
            }
            if let Some(probe) = root.payload.get("probe") {
                if let Ok(parsed) = serde_json::from_value::<Probe>(probe.clone()) {
                    result.probe = Some(parsed);
                }
            }
            if !result.ok {
                result.error = failure_message(&root, &result.steps);
            }
        }
        Err(err) => {
            result.ok = false;
            result.error = err;
        }
    }
    for (peer, path) in state.write_configs(settings, "") {
        netinfo::log(&format!("Config for {}: {}", peer.name, path.display()));
    }
    if !state.endpoint.is_empty() {
        if let Ok(code) = sharecode::encode(
            &state.endpoint,
            settings.port,
            &state.host_public,
            state.enabled_peers().len(),
        ) {
            result.code = code;
        }
    }
    if build_bundle && !state.endpoint.is_empty() {
        if let Ok(path) = build_client_bundle(settings, state) {
            result.bundle = Some(path.to_string_lossy().to_string());
        }
    }
    result
}

pub fn stop_hosting(settings: &mut Settings, state: &State) -> ApplyResult {
    let mut result = ApplyResult::default();
    let was_enabled = settings.host_enabled;
    settings.host_enabled = false;
    settings.save();
    if escalation_method().is_empty() {
        result.ok = false;
        result.error = "No way to run as root on this system".into();
        settings.host_enabled = was_enabled;
        settings.save();
        return result;
    }
    match run_root("down", &plan_for(settings, state, &settings.lan_cidr())) {
        Ok(root) => {
            result.ok = root.ok();
            if let Some(steps) = root.payload.get("steps") {
                if let Ok(parsed) = serde_json::from_value::<Vec<Step>>(steps.clone()) {
                    result.steps = parsed;
                }
            }
            if let Some(probe) = root.payload.get("probe") {
                if let Ok(parsed) = serde_json::from_value::<Probe>(probe.clone()) {
                    result.probe = Some(parsed);
                }
            }
            if !result.ok {
                result.error = failure_message(&root, &result.steps);
            }
        }
        Err(err) => {
            result.ok = false;
            result.error = err;
        }
    }
    if !result.ok {
        settings.host_enabled = was_enabled;
        settings.save();
    }
    result
}

pub fn change_endpoint(
    settings: &Settings,
    state: &mut State,
    new_ip: &str,
) -> std::collections::BTreeMap<String, String> {
    if new_ip != state.endpoint {
        state.note_endpoint(new_ip);
        state.save();
    }
    state.write_configs(settings, "");
    state
        .enabled_peers()
        .into_iter()
        .map(|peer| {
            (
                peer.id.clone(),
                state.peer_conf_text(settings, peer, "", None),
            )
        })
        .collect()
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RefreshResult {
    pub ok: bool,
    pub old_ip: String,
    pub new_ip: String,
    pub changed: bool,
    pub error: String,
    pub agree: usize,
    pub total: usize,
    pub votes: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub vpn_detected: Vec<String>,
    #[serde(default)]
    pub vpn_default: bool,
    #[serde(default)]
    pub endpoint_skipped: bool,
}

fn rebuild_bundle_if_present(settings: &Settings, state: &State) {
    if paths::out_dir().join("Dirin-Client").is_dir() {
        let _ = build_client_bundle(settings, state);
    }
}

/// Force a fresh public-IP lookup and update the host endpoint, WireGuard
/// configs and (when present) the client bundle from the new address.
pub fn refresh_public_ip(settings: &mut Settings, state: &mut State) -> RefreshResult {
    let local = netinfo::local_net_refresh();
    let address = netinfo::public_address_forced(&local.iface, 4);
    let vpn = netinfo::vpn_status(&settings.interface);
    let mut out = RefreshResult {
        old_ip: state.endpoint.clone(),
        new_ip: address.ip.clone(),
        error: address.error.clone(),
        agree: address.agree(),
        total: address.total(),
        votes: address.votes.clone(),
        vpn_detected: vpn.interfaces.clone(),
        vpn_default: vpn.default_via_vpn,
        ..Default::default()
    };
    if address.ip.is_empty() {
        if out.error.is_empty() {
            out.error = "Public IP not found".into();
        }
        return out;
    }
    out.ok = true;
    let skip_endpoint =
        vpn.default_via_vpn && !state.endpoint.is_empty() && state.endpoint != address.ip;
    if skip_endpoint {
        out.endpoint_skipped = true;
    } else {
        out.changed = state.note_endpoint(&address.ip);
        if out.changed {
            state.save();
            netinfo::log(&format!("Public IP refreshed: {}", address.ip));
        }
    }
    state.write_configs(settings, "");
    rebuild_bundle_if_present(settings, state);
    out
}

fn valid_endpoint(value: &str) -> bool {
    let value = value.trim();
    if value.is_empty() || value.len() > 253 || value.contains(char::is_whitespace) {
        return false;
    }
    if value.parse::<std::net::Ipv4Addr>().is_ok() {
        return true;
    }
    value
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        && value.contains('.')
}

/// Set the host address/code endpoint by hand (when the IP is static or the
/// user uses DDNS), then rewrite configs and rebuild the bundle if present.
pub fn set_endpoint(
    settings: &mut Settings,
    state: &mut State,
    endpoint: &str,
) -> Result<RefreshResult, String> {
    let value = endpoint.trim().to_string();
    if !valid_endpoint(&value) {
        return Err("Enter a valid IPv4 address or hostname (for example 203.0.113.5 or myhome.example.com)".into());
    }
    let old = state.endpoint.clone();
    let changed = state.note_endpoint(&value);
    if changed {
        state.save();
        netinfo::log(&format!("Host endpoint set manually: {value}"));
    }
    state.write_configs(settings, "");
    rebuild_bundle_if_present(settings, state);
    Ok(RefreshResult {
        ok: true,
        old_ip: old,
        new_ip: value,
        changed,
        ..Default::default()
    })
}

/// The D2 code for one person: everything their side needs, in one text.
pub fn profile_code(
    settings: &Settings,
    state: &State,
    peer: &Peer,
    endpoint: &str,
) -> Result<String, String> {
    let host = if endpoint.is_empty() {
        state.endpoint.as_str()
    } else {
        endpoint
    };
    if host.is_empty() {
        return Err("There is no public IP yet".into());
    }
    let profile = Profile {
        endpoint: host.to_string(),
        port: settings.port,
        host_public: state.host_public.clone(),
        private: peer.private.clone(),
        address: format!("{}/{}", peer.ip, settings.prefix()),
        mtu: settings.mtu,
        lan: if settings.share_lan {
            settings.lan_cidr()
        } else {
            String::new()
        },
        share_lan: settings.share_lan,
        route_all: settings.route_all,
        dns: settings.dns.trim().to_string(),
        keepalive: settings.keepalive,
        messenger_enabled: settings.messenger_enabled,
        messenger_port: settings.messenger_port,
        host_name: settings.peer_name.trim().to_string(),
    };
    sharecode::encode_profile(&profile).map_err(|e| e.to_string())
}

fn safe_name(peer: &Peer) -> String {
    let safe: String = peer
        .name
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    if safe.is_empty() {
        peer.id.clone()
    } else {
        safe
    }
}

#[cfg(unix)]
fn path_owner(path: &std::path::Path) -> Option<(u32, u32)> {
    use std::os::unix::fs::MetadataExt;
    fs::metadata(path).ok().map(|meta| (meta.uid(), meta.gid()))
}

/// Create `~/Dirin/` with one config per person and a D2 code file.
pub fn build_client_bundle(settings: &Settings, state: &State) -> Result<PathBuf, String> {
    if state.endpoint.is_empty() {
        return Err("There is no public IP yet".into());
    }
    let out = paths::out_dir().join("Dirin-Client");
    #[cfg(unix)]
    let owner = path_owner(&out)
        .or_else(|| path_owner(&paths::out_dir()))
        .or_else(|| path_owner(&paths::config_dir()));
    let _ = fs::remove_dir_all(&out);
    fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    if let Some((uid, gid)) = owner {
        let _ = std::os::unix::fs::chown(paths::out_dir(), Some(uid), Some(gid));
        let _ = std::os::unix::fs::chown(&out, Some(uid), Some(gid));
    }
    paths::secure_write(
        &out.join("dirin-host.conf"),
        &state.host_conf_text(settings),
    )
    .map_err(|e| e.to_string())?;
    for peer in state.enabled_peers() {
        let name = safe_name(peer);
        paths::secure_write(
            &out.join(format!("dirin-{name}.conf")),
            &state.peer_conf_text(settings, peer, "", None),
        )
        .map_err(|e| e.to_string())?;
        let code = profile_code(settings, state, peer, "")?;
        paths::secure_write(&out.join(format!("{name}-share-code.txt")), &(code + "\n"))
            .map_err(|e| e.to_string())?;
    }
    if let Ok(code) = sharecode::encode(
        &state.endpoint,
        settings.port,
        &state.host_public,
        state.enabled_peers().len(),
    ) {
        let _ = paths::secure_write(&out.join("share-code.txt"), &(code + "\n"));
    }
    Ok(out)
}

pub fn build_peer_bundle(
    settings: &Settings,
    state: &State,
    peer: &Peer,
) -> Result<PathBuf, String> {
    if state.endpoint.is_empty() {
        return Err("There is no public IP yet".into());
    }
    let out = paths::out_dir();
    fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let name = safe_name(peer);
    let path = out.join(format!("Dirin-{name}.conf"));
    paths::secure_write(&path, &state.peer_conf_text(settings, peer, "", None))
        .map_err(|e| e.to_string())?;
    Ok(path)
}

pub fn open_folder(path: &std::path::Path) -> bool {
    let path_str = path.to_string_lossy().to_string();
    let (program, args): (&str, Vec<&str>) = if cfg!(windows) {
        ("explorer", vec![path_str.as_str()])
    } else if command_exists("xdg-open") {
        ("xdg-open", vec![path_str.as_str()])
    } else {
        return false;
    };
    let mut cmd = std::process::Command::new(program);
    cmd.args(args);
    cmd.stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    cmd.spawn().is_ok()
}
