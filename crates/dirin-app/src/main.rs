#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::fs;
use std::process::Command;
use std::sync::{mpsc, Arc, Mutex};

use base64::Engine;
use serde_json::{json, Value};
use tauri::{Emitter, Manager};

use dirin_core::diagnose::{self, PortInfo};
use dirin_core::engine;
use dirin_core::guest::{self, GuestProfile, GUEST_IFACE};
use dirin_core::hostops;
use dirin_core::messenger::{self, Messenger, MessengerEvent};
use dirin_core::router;
use dirin_core::settings::{self, Settings};
use dirin_core::state::State;
use dirin_core::{
    netinfo, paths, APP_NAME, APP_TAGLINE_FA, LICENSE_NAME, ORG_GITHUB_URL, ORG_NAME,
    ORG_WEBSITE_URL, REPO_URL, VERSION,
};

struct AppState {
    messenger: Mutex<Option<Arc<Messenger>>>,
    port_info: Mutex<PortInfo>,
    root_probe: Mutex<Option<Value>>,
    root_error: Mutex<String>,
}

impl Default for AppState {
    fn default() -> Self {
        AppState {
            messenger: Mutex::new(None),
            port_info: Mutex::new(PortInfo::default()),
            root_probe: Mutex::new(None),
            root_error: Mutex::new(String::new()),
        }
    }
}

fn now_secs() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

fn settings_json(s: &Settings) -> Value {
    json!({
        "interface": s.interface,
        "port": s.port,
        "subnet": s.subnet,
        "host_ip": s.host_ip,
        "mtu": s.mtu,
        "keepalive": s.keepalive,
        "share_lan": s.share_lan,
        "route_all": s.route_all,
        "dns": s.dns,
        "host_enabled": s.host_enabled,
        "router_address": s.router_address,
        "router_username": s.router_username,
        "router_wan_interface": s.router_wan_interface,
        "manage_router": s.manage_router,
        "interval": s.interval,
        "peer_name": s.peer_name,
        "messenger_enabled": s.messenger_enabled,
        "messenger_port": s.messenger_port,
        "messenger_notify": s.messenger_notify,
        "language": s.language,
        "theme": s.theme,
        "has_router_password": !s.router_password.is_empty(),
    })
}

fn guest_json(profile: &GuestProfile) -> Value {
    let tunnel = guest::tunnel_state(profile);
    json!({
        "ready": profile.ready(),
        "endpoint": profile.endpoint,
        "port": profile.port,
        "host_public": profile.host_public,
        "allowed": profile.allowed,
        "subnet": profile.subnet,
        "host_name": profile.host_name,
        "interface": profile.interface,
        "source": profile.source,
        "saved_config": !guest::load_saved_config().trim().is_empty(),
        "tunnel": tunnel,
    })
}

fn messenger_status_json(state: &AppState, limit: usize) -> Value {
    let messenger = state
        .messenger
        .lock()
        .ok()
        .and_then(|g| g.clone());
    match messenger {
        Some(messenger) => {
            let mut history = messenger.history();
            if history.len() > limit {
                history = history.split_off(history.len() - limit);
            }
            json!({
                "running": true,
                "role": messenger.role(),
                "self_public": messenger.self_public(),
                "contacts": messenger.contacts(),
                "history": history,
            })
        }
        None => json!({"running": false, "contacts": [], "history": []}),
    }
}

fn build_dashboard(state: &AppState) -> Result<Value, String> {
    let mut settings = Settings::load();
    let mut host_state = State::load();
    let snap = engine::snapshot(&mut settings, &mut host_state, false);
    let firewall_manager = hostops::firewall_manager_cached();
    let port_info = state
        .port_info
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    let checks = diagnose::checks(&settings, &host_state, &snap, &port_info);
    let (headline, detail) = diagnose::headline(&checks);
    let peers: Vec<Value> = snap
        .peers
        .iter()
        .map(|peer| {
            let full = host_state.peer(&peer.id);
            json!({
                "id": peer.id,
                "name": peer.name,
                "ip": peer.ip,
                "enabled": peer.enabled,
                "online": peer.online,
                "seconds_ago": peer.seconds_ago,
                "state": peer.state(),
                "bundled": peer.bundled,
                "public": full.map(|p| p.public.clone()).unwrap_or_default(),
                "note": full.map(|p| p.note.clone()).unwrap_or_default(),
            })
        })
        .collect();
    let profile = guest::load_profile();
    let root_probe = state.root_probe.lock().ok().and_then(|g| g.clone());
    let root_error = state
        .root_error
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    let messenger = messenger_status_json(state, 120);
    Ok(json!({
        "version": VERSION,
        "platform": if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "macos" } else { "linux" },
        "settings": settings_json(&settings),
        "host": {
            "enabled": settings.host_enabled,
            "tunnel_up": snap.tunnel_up,
            "interface": settings.interface,
            "port": settings.port,
            "subnet": settings.subnet,
            "host_ip": settings.host_ip,
            "endpoint": host_state.endpoint,
            "endpoint_changed": snap.endpoint_changed,
            "keys_ready": host_state.complete(),
            "code": snap.code,
            "public_key": host_state.host_public,
            "lan_cidr": snap.lan_cidr,
            "cgnat": snap.cgnat,
            "public_ip": snap.public.ip,
            "public_error": snap.public.error,
            "local": snap.local,
            "peers": peers,
            "online_count": snap.online_count(),
        },
        "guest": guest_json(&profile),
        "diagnose": {
            "headline": headline,
            "detail": detail,
            "checks": checks,
            "port_info": port_info,
        },
        "router": {
            "address": settings.router_address,
            "manage": settings.manage_router,
            "gateway": snap.local.gateway,
            "local_ip": snap.local.ip,
            "mac": snap.local.mac,
            "protocol": "UDP",
            "steps": router::guide_steps(
                if snap.local.gateway.is_empty() { &settings.router_address } else { &snap.local.gateway },
                settings.port,
                if snap.local.ip.is_empty() { "192.168.1.100" } else { &snap.local.ip },
            ),
        },
        "firewall": {
            "manager": firewall_manager,
            "probe": root_probe,
            "error": root_error,
            "planned_rules": hostops::planned_rules(&engine::plan_for(&settings, &host_state, &snap.lan_cidr)),
        },
        "messenger": messenger,
    }))
}

fn parse_settings_payload(payload: &Value) -> Result<Settings, String> {
    let mut s = Settings::load();
    let text = |key: &str| payload.get(key).and_then(|v| v.as_str()).map(|v| v.trim().to_string());
    let flag = |key: &str| payload.get(key).and_then(|v| v.as_bool());
    let number = |key: &str| payload.get(key).and_then(|v| v.as_u64());
    if let Some(v) = text("interface") {
        if !v.is_empty() {
            s.interface = settings::safe_interface(&v);
        }
    }
    if let Some(v) = number("port") {
        if v == 0 || v > 65535 {
            return Err("Tunnel port must be between 1 and 65535".into());
        }
        s.port = v as u16;
    }
    if let Some(v) = text("subnet") {
        if !v.is_empty() {
            let _ = dirin_core::sharecode::parse_cidr(&v)
                .map_err(|_| "Subnet must look like 10.8.0.0/24".to_string())?;
            s.subnet = v;
        }
    }
    if let Some(v) = text("host_ip") {
        if !v.is_empty() {
            if v.parse::<std::net::Ipv4Addr>().is_err() {
                return Err("Host tunnel address must be an IPv4 address".into());
            }
            s.host_ip = v;
        }
    }
    if let Some(v) = number("mtu") {
        s.mtu = v.clamp(576, 9000) as u16;
    }
    if let Some(v) = number("keepalive") {
        s.keepalive = v.clamp(0, 65535) as u16;
    }
    if let Some(v) = flag("share_lan") {
        s.share_lan = v;
    }
    if let Some(v) = flag("route_all") {
        s.route_all = v;
    }
    if let Some(v) = text("dns") {
        s.dns = v;
    }
    if let Some(v) = text("router_address") {
        s.router_address = v;
    }
    if let Some(v) = text("router_username") {
        s.router_username = v;
    }
    if let Some(v) = text("router_wan_interface") {
        s.router_wan_interface = if v.is_empty() { "auto".into() } else { v };
    }
    if let Some(v) = flag("manage_router") {
        s.manage_router = v;
    }
    if let Some(v) = number("interval") {
        s.interval = v.max(15) as u32;
    }
    if let Some(v) = text("peer_name") {
        s.peer_name = v;
    }
    if let Some(v) = flag("messenger_enabled") {
        s.messenger_enabled = v;
    }
    if let Some(v) = number("messenger_port") {
        if v < 1024 || v > 65535 {
            return Err("Messenger port must be between 1024 and 65535".into());
        }
        s.messenger_port = v as u16;
    }
    if let Some(v) = flag("messenger_notify") {
        s.messenger_notify = v;
    }
    if let Some(v) = text("language") {
        s.language = if v == "fa" { "fa".into() } else { "en".into() };
    }
    if let Some(v) = text("theme") {
        s.theme = match v.as_str() {
            "light" | "dark" => v,
            _ => "system".into(),
        };
    }
    if let Some(v) = payload.get("router_password").and_then(|v| v.as_str()) {
        if !v.is_empty() {
            s.router_password = v.to_string();
        }
    }
    if payload
        .get("clear_router_password")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
    {
        s.router_password.clear();
    }
    Ok(s)
}

fn stop_messenger_state(state: &AppState) {
    if let Ok(mut guard) = state.messenger.lock() {
        if let Some(messenger) = guard.take() {
            messenger.stop();
        }
    }
}

fn start_messenger_internal(app: &tauri::AppHandle, state: &AppState) -> Result<Value, String> {
    if let Ok(guard) = state.messenger.lock() {
        if guard.is_some() {
            return Ok(messenger_status_json(state, 200));
        }
    }
    let settings = Settings::load();
    if !settings.messenger_enabled {
        return Err("Messenger is turned off in Settings".into());
    }
    let host_state = State::load();
    let identity = messenger::active_identity(&settings, &host_state)?;
    let (tx, rx) = mpsc::channel::<MessengerEvent>();
    let messenger = Messenger::start(identity.clone(), tx)?;
    let app_handle = app.clone();
    std::thread::spawn(move || {
        while let Ok(event) = rx.recv() {
            let _ = app_handle.emit("messenger-event", &event);
        }
    });
    let arc = Arc::new(messenger);
    if let Ok(mut guard) = state.messenger.lock() {
        *guard = Some(arc);
    }
    Ok(messenger_status_json(state, 200))
}

fn open_with_system(target: &str) -> Result<(), String> {
    let status = if cfg!(windows) {
        Command::new("cmd")
            .args(["/C", "start", "", target])
            .status()
            .map_err(|e| e.to_string())?
    } else if cfg!(target_os = "macos") {
        Command::new("open").arg(target).status().map_err(|e| e.to_string())?
    } else {
        Command::new("xdg-open").arg(target).status().map_err(|e| e.to_string())?
    };
    if status.success() {
        Ok(())
    } else {
        Err("The system could not open it".into())
    }
}

#[tauri::command]
fn app_info() -> Value {
    json!({
        "name": APP_NAME,
        "version": VERSION,
        "tagline_fa": APP_TAGLINE_FA,
        "maker": ORG_NAME,
        "repository": REPO_URL,
        "organization_github": ORG_GITHUB_URL,
        "website": ORG_WEBSITE_URL,
        "license": LICENSE_NAME,
        "platform": if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "macos" } else { "linux" },
        "windows_beta": true,
    })
}

#[tauri::command]
async fn load_dashboard(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let port_info = state.port_info.lock().map(|g| g.clone()).unwrap_or_default();
    let root_probe = state.root_probe.lock().ok().and_then(|g| g.clone());
    let root_error = state.root_error.lock().map(|g| g.clone()).unwrap_or_default();
    let messenger_running = state.messenger.lock().map(|g| g.is_some()).unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        let temp_state = AppState {
            messenger: Mutex::new(None),
            port_info: Mutex::new(port_info),
            root_probe: Mutex::new(root_probe),
            root_error: Mutex::new(root_error),
        };
        let mut value = build_dashboard(&temp_state)?;
        value["messenger"]["running"] = json!(messenger_running);
        Ok(value)
    })
    .await
    .map_err(|e| format!("dashboard task failed: {e}"))?
}

#[tauri::command]
fn save_settings(state: tauri::State<'_, AppState>, settings: Value) -> Result<Value, String> {
    let parsed = parse_settings_payload(&settings)?;
    parsed.save();
    stop_messenger_state(&state);
    Ok(json!({"ok": true, "settings": settings_json(&parsed), "messenger_stopped": true}))
}

#[tauri::command]
async fn host_start() -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let mut settings = Settings::load();
        let mut host_state = State::load();
        if !host_state.complete() {
            host_state = State::generate();
            host_state.save();
        }
        if host_state.enabled_peers().is_empty() {
            return Err("Add at least one person first".into());
        }
        let _ = engine::snapshot(&mut settings, &mut host_state, false);
        settings.host_enabled = true;
        settings.save();
        let result = engine::apply(&mut settings, &mut host_state, true);
        let mut value = serde_json::to_value(&result).map_err(|e| e.to_string())?;
        value["ok"] = json!(result.ok);
        Ok(value)
    })
    .await
    .map_err(|e| format!("host start task failed: {e}"))?
}

#[tauri::command]
async fn host_stop(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    stop_messenger_state(&state);
    tauri::async_runtime::spawn_blocking(|| {
        let mut settings = Settings::load();
        let host_state = State::load();
        let result = engine::stop_hosting(&mut settings, &host_state);
        serde_json::to_value(&result).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("host stop task failed: {e}"))?
}

#[tauri::command]
fn peer_add(name: String, ip: Option<String>) -> Result<Value, String> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err("Enter a name for the person".into());
    }
    let settings = Settings::load();
    let mut host_state = State::load();
    if !host_state.complete() {
        host_state = State::generate();
    }
    let peer = host_state
        .add_peer(&name, &settings.subnet, &settings.host_ip, &ip.unwrap_or_default())
        .ok_or_else(|| "No free tunnel address left in this subnet".to_string())?
        .clone();
    host_state.save();
    Ok(json!({
        "ok": true,
        "id": peer.id,
        "name": peer.name,
        "ip": peer.ip,
        "public": peer.public,
    }))
}

#[tauri::command]
fn peer_remove(peer_id: String) -> Result<Value, String> {
    let mut host_state = State::load();
    let removed = host_state.remove_peer(&peer_id);
    if removed {
        host_state.save();
    }
    Ok(json!({"ok": removed, "removed": removed}))
}

#[tauri::command]
fn peer_toggle(peer_id: String, enabled: bool) -> Result<Value, String> {
    let mut host_state = State::load();
    let Some(peer) = host_state.peer_mut(&peer_id) else {
        return Err("Peer not found".into());
    };
    peer.enabled = enabled;
    let value = json!({"ok": true, "id": peer.id, "enabled": peer.enabled});
    host_state.save();
    Ok(value)
}

#[tauri::command]
fn peer_code(peer_id: String, endpoint: Option<String>) -> Result<Value, String> {
    let settings = Settings::load();
    let host_state = State::load();
    let peer = host_state
        .peer(&peer_id)
        .ok_or_else(|| "Peer not found".to_string())?;
    let code = engine::profile_code(&settings, &host_state, peer, &endpoint.unwrap_or_default())?;
    Ok(json!({
        "ok": true,
        "id": peer.id,
        "name": peer.name,
        "ip": peer.ip,
        "code": code,
    }))
}

#[tauri::command]
fn open_client_bundle() -> Result<Value, String> {
    let settings = Settings::load();
    let host_state = State::load();
    let path = engine::build_client_bundle(&settings, &host_state)?;
    let parent = path.parent().unwrap_or(&path);
    let _ = engine::open_folder(parent);
    Ok(json!({"ok": true, "path": parent.to_string_lossy()}))
}

#[tauri::command]
async fn guest_join(
    state: tauri::State<'_, AppState>,
    code: String,
) -> Result<Value, String> {
    stop_messenger_state(&state);
    tauri::async_runtime::spawn_blocking(move || {
        let input = code.trim().to_string();
        let text = if input.is_empty() {
            let saved = guest::load_saved_config();
            if saved.trim().is_empty() {
                return Err("Paste a D2 code or dirin.conf first".into());
            }
            saved
        } else {
            let parsed = guest::parse_input(&input, "", 0);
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
            parsed.text
        };
        let info = guest::inspect_config(&text);
        if !info.ok {
            return Err(if info.error.is_empty() {
                "The config is missing a key or address".into()
            } else {
                info.error
            });
        }
        let values = guest::read_config(&text);
        let profile = GuestProfile {
            endpoint: info.endpoint.clone(),
            port: info.port,
            host_public: values.get("public_key").cloned().unwrap_or_default(),
            allowed: values.get("allowed_ips").cloned().unwrap_or_default(),
            subnet: guest::subnet_of(values.get("address").map(|s| s.as_str()).unwrap_or("")),
            host_name: values.get("comment").cloned().unwrap_or_default(),
            interface: GUEST_IFACE.into(),
            code: input.clone(),
            saved_at: now_secs(),
            source: if input.is_empty() { "saved".into() } else { info.source.clone() },
        };
        guest::save_profile(&profile)?;
        guest::save_saved_config(&text)?;
        guest::install_config(&text)?;
        Ok(json!({
            "ok": true,
            "endpoint": profile.endpoint,
            "port": profile.port,
            "address": values.get("address").cloned().unwrap_or_default(),
            "allowed": profile.allowed,
            "subnet": profile.subnet,
            "guest": guest_json(&profile),
        }))
    })
    .await
    .map_err(|e| format!("join task failed: {e}"))?
}

#[tauri::command]
async fn guest_leave(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    stop_messenger_state(&state);
    tauri::async_runtime::spawn_blocking(|| {
        guest::stop_tunnel()?;
        Ok(json!({"ok": true}))
    })
    .await
    .map_err(|e| format!("leave task failed: {e}"))?
}

#[tauri::command]
async fn guest_change_address(
    state: tauri::State<'_, AppState>,
    code: String,
) -> Result<Value, String> {
    stop_messenger_state(&state);
    tauri::async_runtime::spawn_blocking(move || {
        let saved = guest::load_saved_config();
        if saved.trim().is_empty() {
            return Err("There is no saved guest config yet".into());
        }
        let mut profile = guest::load_profile();
        let input = code.trim();
        if input.is_empty() {
            return Err("Enter the new D1/D2 code or address".into());
        }
        let parsed = guest::parse_input(input, &profile.host_public, 0);
        if !parsed.ok {
            return Err(if parsed.error.is_empty() {
                "Could not read that code".into()
            } else {
                parsed.error
            });
        }
        if parsed.endpoint.trim().is_empty() {
            return Err("The new address is empty".into());
        }
        let updated = guest::update_endpoint(&saved, &parsed.endpoint, parsed.port);
        let info = guest::inspect_config(&updated);
        if !info.ok {
            return Err(info.error);
        }
        profile.endpoint = info.endpoint.clone();
        profile.port = info.port;
        profile.code = input.to_string();
        profile.saved_at = now_secs();
        guest::save_profile(&profile)?;
        guest::save_saved_config(&updated)?;
        guest::install_config(&updated)?;
        Ok(json!({
            "ok": true,
            "endpoint": profile.endpoint,
            "port": profile.port,
            "guest": guest_json(&profile),
        }))
    })
    .await
    .map_err(|e| format!("address task failed: {e}"))?
}

#[tauri::command]
async fn diagnose(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let port_info = state.port_info.lock().map(|g| g.clone()).unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || {
        let mut settings = Settings::load();
        let mut host_state = State::load();
        let snap = engine::snapshot(&mut settings, &mut host_state, false);
        let checks = diagnose::checks(&settings, &host_state, &snap, &port_info);
        let (headline, detail) = diagnose::headline(&checks);
        Ok(json!({
            "headline": headline,
            "detail": detail,
            "checks": checks,
            "tunnel_up": snap.tunnel_up,
            "public_ip": snap.public.ip,
            "cgnat": snap.cgnat,
            "local": snap.local,
            "code": snap.code,
        }))
    })
    .await
    .map_err(|e| format!("diagnose task failed: {e}"))?
}

#[tauri::command]
async fn probe_firewall(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let (probe, error, manager) = tauri::async_runtime::spawn_blocking(|| {
        let mut settings = Settings::load();
        let mut host_state = State::load();
        let snap = engine::snapshot(&mut settings, &mut host_state, true);
        let probe = snap.root.and_then(|p| serde_json::to_value(p).ok());
        (probe, snap.root_error, hostops::firewall_manager())
    })
    .await
    .map_err(|e| format!("firewall task failed: {e}"))?;
    if let Ok(mut guard) = state.root_probe.lock() {
        *guard = probe.clone();
    }
    if let Ok(mut guard) = state.root_error.lock() {
        *guard = error.clone();
    }
    Ok(json!({
        "probe": probe,
        "error": error,
        "manager": manager,
    }))
}

fn router_guide_json(
    address: &str,
    port: u16,
    local: &netinfo::LocalNet,
    guess: &router::RouterGuess,
) -> Value {
    let ip = if local.ip.is_empty() || local.ip == "0.0.0.0" {
        "192.168.1.100".to_string()
    } else {
        local.ip.clone()
    };
    json!({
        "address": address,
        "port": port,
        "protocol": "UDP",
        "local_ip": ip,
        "mac": local.mac,
        "gateway": local.gateway,
        "brand": guess.brand,
        "model": guess.model,
        "login": guess.login,
        "page_url": format!("http://{address}/"),
        "steps": router::guide_steps(address, port, &ip),
    })
}

#[tauri::command]
async fn router_open_port(
    state: tauri::State<'_, AppState>,
    port: Option<u16>,
) -> Result<Value, String> {
    let settings = Settings::load();
    let target_port = port.unwrap_or(settings.port);
    let result = tauri::async_runtime::spawn_blocking(move || router::open_port(target_port))
        .await
        .map_err(|e| format!("router task failed: {e}"))?;
    let info = PortInfo {
        tried: true,
        opened: result.ok,
        method: result.method.clone(),
        router: result.router.clone(),
        reason: result.reason.clone(),
        detail: result.detail.clone(),
        steps: result.steps.clone(),
    };
    if let Ok(mut guard) = state.port_info.lock() {
        *guard = info;
    }
    let local = netinfo::local_net();
    let addr = if local.gateway.is_empty() {
        settings.router_address.clone()
    } else {
        local.gateway.clone()
    };
    let guess = router::RouterGuess {
        address: addr.clone(),
        brand: result.brand.clone(),
        model: result.model.clone(),
        login: result.login.clone(),
    };
    let guide = router_guide_json(&addr, target_port, &local, &guess);
    let steps = if result.steps.is_empty() {
        guide
            .get("steps")
            .cloned()
            .unwrap_or_else(|| json!([]))
    } else {
        json!(result.steps.clone())
    };
    Ok(json!({
        "ok": result.ok,
        "method": result.method,
        "router": result.router,
        "brand": result.brand,
        "model": result.model,
        "login": result.login,
        "external_ip": result.external_ip,
        "reason": result.reason,
        "detail": result.detail,
        "steps": steps,
        "port": target_port,
        "guide": guide,
    }))
}

#[tauri::command]
async fn router_guide(address: Option<String>, port: Option<u16>) -> Result<Value, String> {
    let settings = Settings::load();
    let local = netinfo::local_net();
    let addr = address
        .filter(|a| !a.trim().is_empty())
        .unwrap_or_else(|| {
            if local.gateway.is_empty() {
                settings.router_address.clone()
            } else {
                local.gateway.clone()
            }
        });
    let target_port = port.unwrap_or(settings.port);
    let guess = if addr.trim().is_empty() {
        router::RouterGuess::default()
    } else {
        let probe_addr = addr.clone();
        tauri::async_runtime::spawn_blocking(move || router::probe_router(&probe_addr, 3))
            .await
            .map_err(|e| format!("router probe failed: {e}"))?
    };
    Ok(router_guide_json(&addr, target_port, &local, &guess))
}

#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    let trimmed = url.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        return Err("Only web links can be opened".into());
    }
    open_with_system(trimmed)
}

#[tauri::command]
fn open_received_folder() -> Result<Value, String> {
    let dir = paths::received_files_dir();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let _ = engine::open_folder(&dir);
    Ok(json!({"ok": true, "path": dir.to_string_lossy()}))
}

#[tauri::command]
fn copy_text(text: String) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::io::Write;
        let mut child = Command::new("clip")
            .stdin(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        if let Some(stdin) = child.stdin.as_mut() {
            stdin.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
        }
        let status = child.wait().map_err(|e| e.to_string())?;
        if status.success() {
            return Ok(());
        }
        return Err("clipboard copy failed".into());
    }
    #[cfg(not(windows))]
    {
        use std::io::Write;
        let candidates: Vec<(&str, Vec<&str>)> = if std::env::var("WAYLAND_DISPLAY")
            .map(|v| !v.is_empty())
            .unwrap_or(false)
        {
            vec![("wl-copy", vec![]), ("xclip", vec!["-selection", "clipboard"]), ("xsel", vec!["-ib"])]
        } else {
            vec![("xclip", vec!["-selection", "clipboard"]), ("xsel", vec!["-ib"]), ("wl-copy", vec![])]
        };
        for (cmd, args) in candidates {
            let Ok(mut child) = Command::new(cmd)
                .args(&args)
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
            else {
                continue;
            };
            if let Some(stdin) = child.stdin.as_mut() {
                let _ = stdin.write_all(text.as_bytes());
            }
            if let Ok(status) = child.wait() {
                if status.success() {
                    return Ok(());
                }
            }
        }
        Err("No clipboard tool found (install wl-clipboard or xclip)".into())
    }
}

#[tauri::command]
fn messenger_start(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<Value, String> {
    start_messenger_internal(&app, &state)
}

#[tauri::command]
fn messenger_stop(state: tauri::State<'_, AppState>) -> Value {
    stop_messenger_state(&state);
    json!({"ok": true})
}

#[tauri::command]
fn messenger_status(state: tauri::State<'_, AppState>, limit: Option<usize>) -> Value {
    messenger_status_json(&state, limit.unwrap_or(200))
}

#[tauri::command]
fn messenger_send(state: tauri::State<'_, AppState>, text: String) -> Result<Value, String> {
    let messenger = state
        .messenger
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .ok_or_else(|| "Messenger is not running".to_string())?;
    let message = messenger.send_text(&text)?;
    Ok(json!({"ok": true, "message": message}))
}

#[tauri::command]
fn messenger_send_file(
    state: tauri::State<'_, AppState>,
    name: String,
    data_base64: String,
    to: Option<String>,
) -> Result<Value, String> {
    let messenger = state
        .messenger
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .ok_or_else(|| "Messenger is not running".to_string())?;
    let cleaned: String = data_base64
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    let data = base64::engine::general_purpose::STANDARD
        .decode(cleaned.as_bytes())
        .map_err(|e| format!("bad file data: {e}"))?;
    if data.len() > 150 * 1024 * 1024 {
        return Err("Files are limited to 150 MB".into());
    }
    let id = messenger.send_file(to, name, data)?;
    Ok(json!({"ok": true, "id": id}))
}

#[tauri::command]
fn messenger_history(state: tauri::State<'_, AppState>, limit: Option<usize>) -> Value {
    let limit = limit.unwrap_or(200);
    let history = state
        .messenger
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .map(|m| {
            let mut h = m.history();
            if h.len() > limit {
                h = h.split_off(h.len() - limit);
            }
            h
        })
        .unwrap_or_default();
    json!({"history": history})
}

#[tauri::command]
fn messenger_start_call(
    state: tauri::State<'_, AppState>,
    to: String,
) -> Result<Value, String> {
    let messenger = state
        .messenger
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .ok_or_else(|| "Messenger is not running".to_string())?;
    let id = messenger.start_call(to)?;
    Ok(json!({"ok": true, "id": id}))
}

#[tauri::command]
fn messenger_call_accept(state: tauri::State<'_, AppState>, id: String) -> Result<Value, String> {
    let messenger = state
        .messenger
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .ok_or_else(|| "Messenger is not running".to_string())?;
    messenger.accept_call(&id)?;
    Ok(json!({"ok": true}))
}

#[tauri::command]
fn messenger_call_decline(
    state: tauri::State<'_, AppState>,
    id: String,
    reason: Option<String>,
) -> Result<Value, String> {
    let messenger = state
        .messenger
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .ok_or_else(|| "Messenger is not running".to_string())?;
    messenger.decline_call(&id, &reason.unwrap_or_else(|| "declined".into()))?;
    Ok(json!({"ok": true}))
}

#[tauri::command]
fn messenger_call_end(
    state: tauri::State<'_, AppState>,
    id: String,
    reason: Option<String>,
) -> Result<Value, String> {
    let messenger = state
        .messenger
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .ok_or_else(|| "Messenger is not running".to_string())?;
    messenger.end_call(&id, &reason.unwrap_or_else(|| "ended".into()))?;
    Ok(json!({"ok": true}))
}

#[tauri::command]
fn messenger_start_screen(
    state: tauri::State<'_, AppState>,
    to: String,
) -> Result<Value, String> {
    let messenger = state
        .messenger
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .ok_or_else(|| "Messenger is not running".to_string())?;
    let id = messenger.start_screen(to)?;
    Ok(json!({"ok": true, "id": id}))
}

#[tauri::command]
fn messenger_screen_accept(state: tauri::State<'_, AppState>, id: String) -> Result<Value, String> {
    let messenger = state
        .messenger
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .ok_or_else(|| "Messenger is not running".to_string())?;
    messenger.accept_screen(&id)?;
    Ok(json!({"ok": true}))
}

#[tauri::command]
fn messenger_screen_stop(
    state: tauri::State<'_, AppState>,
    id: String,
    reason: Option<String>,
) -> Result<Value, String> {
    let messenger = state
        .messenger
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .ok_or_else(|| "Messenger is not running".to_string())?;
    let reason = reason.unwrap_or_else(|| "stopped".into());
    if messenger.stop_screen(&id, &reason).is_err() {
        messenger.decline_screen(&id, &reason)?;
    }
    Ok(json!({"ok": true}))
}

fn main() {
    tauri::Builder::default()
        .manage(AppState::default())
        .setup(|app| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_title("Dirin — شبکه‌ی خودت، از هر جا");
            }
            std::thread::spawn(|| {
                let _ = hostops::firewall_manager();
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app_info,
            load_dashboard,
            save_settings,
            host_start,
            host_stop,
            peer_add,
            peer_remove,
            peer_toggle,
            peer_code,
            open_client_bundle,
            guest_join,
            guest_leave,
            guest_change_address,
            diagnose,
            probe_firewall,
            router_open_port,
            router_guide,
            open_url,
            open_received_folder,
            copy_text,
            messenger_start,
            messenger_stop,
            messenger_status,
            messenger_send,
            messenger_send_file,
            messenger_history,
            messenger_start_call,
            messenger_call_accept,
            messenger_call_decline,
            messenger_call_end,
            messenger_start_screen,
            messenger_screen_accept,
            messenger_screen_stop,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Dirin");
}
