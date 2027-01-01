//! The small privileged helper. It is invoked through pkexec/sudo (Linux) or
//! elevated from the app (Windows) and only performs the actions Dirin needs.

use std::fs;
use std::path::Path;

use dirin_core::hostops::{self, Plan};
use dirin_core::{engine, paths};

fn emit(payload: serde_json::Value) {
    println!("@@JSON@@{}", payload);
}

fn fail(message: impl Into<String>) -> ! {
    emit(serde_json::json!({"ok": false, "error": message.into()}));
    std::process::exit(1);
}

fn valid_iface(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 15
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !name.starts_with('-')
}

fn read_plan(path: &str) -> Plan {
    let text = fs::read_to_string(path).unwrap_or_else(|e| fail(format!("cannot read plan: {e}")));
    serde_json::from_str::<Plan>(&text).unwrap_or_else(|e| fail(format!("bad plan: {e}")))
}

fn guest_up(conf_path: &str, iface: &str, messenger_port: u16, subnet: &str) {
    if !valid_iface(iface) {
        fail(format!("interface name refused: {iface}"));
    }
    let text = fs::read_to_string(conf_path).unwrap_or_else(|e| fail(format!("cannot read config: {e}")));
    if cfg!(windows) {
        let dir = paths::program_data_dir();
        let _ = fs::create_dir_all(&dir);
        let target = dir.join(format!("{iface}.conf"));
        if let Err(e) = paths::secure_write(&target, &text) {
            fail(format!("cannot write config: {e}"));
        }
        let wg = if Path::new("C:\\Program Files\\WireGuard\\wireguard.exe").is_file() {
            "C:\\Program Files\\WireGuard\\wireguard.exe".to_string()
        } else {
            "wireguard.exe".to_string()
        };
        let _ = hostops::run_cmd(&["sc", "stop", &format!("WireGuardTunnel${iface}")], 30);
        let _ = hostops::run_cmd(&[&wg, "/uninstalltunnelservice", iface], 60);
        let (code, out) = hostops::run_cmd(&[&wg, "/installtunnelservice", &target.to_string_lossy()], 60);
        if code != 0 {
            fail(out.trim().to_string());
        }
        hostops::guest_open(iface, messenger_port, subnet);
        emit(serde_json::json!({"ok": true}));
        return;
    }
    let wg_dir = paths::wg_dir();
    if let Err(e) = fs::create_dir_all(&wg_dir) {
        fail(format!("cannot create {}: {e}", wg_dir.display()));
    }
    let target = wg_dir.join(format!("{iface}.conf"));
    if let Err(e) = paths::secure_write(&target, &text) {
        fail(format!("cannot write config: {e}"));
    }
    let service = format!("wg-quick@{iface}");
    let _ = hostops::run_cmd(&["systemctl", "enable", &service], 60);
    let (code, out) = hostops::run_cmd(&["systemctl", "restart", &service], 90);
    if code != 0 {
        fail(out.trim().to_string());
    }
    hostops::guest_open(iface, messenger_port, subnet);
    emit(serde_json::json!({"ok": true}));
}

fn guest_down(iface: &str, messenger_port: u16) {
    if !valid_iface(iface) {
        fail(format!("interface name refused: {iface}"));
    }
    if cfg!(windows) {
        let wg = if Path::new("C:\\Program Files\\WireGuard\\wireguard.exe").is_file() {
            "C:\\Program Files\\WireGuard\\wireguard.exe".to_string()
        } else {
            "wireguard.exe".to_string()
        };
        let _ = hostops::run_cmd(&["sc", "stop", &format!("WireGuardTunnel${iface}")], 60);
        let _ = hostops::run_cmd(&[&wg, "/uninstalltunnelservice", iface], 60);
        hostops::guest_close(iface, messenger_port);
        emit(serde_json::json!({"ok": true}));
        return;
    }
    let service = format!("wg-quick@{iface}");
    let _ = hostops::run_cmd(&["systemctl", "disable", "--now", &service], 90);
    let _ = fs::remove_file(paths::wg_dir().join(format!("{iface}.conf")));
    hostops::guest_close(iface, messenger_port);
    emit(serde_json::json!({"ok": true}));
}

fn watch() {
    let mut settings = dirin_core::settings::Settings::load();
    let mut state = dirin_core::state::State::load();
    if engine::refresh_endpoint(&settings, &mut state) {
        state.write_configs(&settings, "");
        let _ = engine::build_client_bundle(&settings, &state);
    }
    if settings.host_enabled && !dirin_core::netinfo::tunnel_running(&settings.interface) {
        let _ = engine::apply(&mut settings, &mut state, false);
    }
    emit(serde_json::json!({"ok": true}));
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(action) = args.first().map(|s| s.as_str()) else {
        fail("usage: dirin-helper <probe|fix|down|guest-up|guest-down|watch> ...");
    };
    match action {
        "probe" => {
            let Some(path) = args.get(1) else { fail("missing plan") };
            let plan = read_plan(path);
            let probe = hostops::probe(&plan);
            emit(serde_json::json!({"ok": true, "probe": probe}));
        }
        "fix" => {
            let Some(path) = args.get(1) else { fail("missing plan") };
            let plan = read_plan(path);
            let steps = hostops::fix(&plan);
            let ok = steps.iter().all(|s| s.ok);
            let changed = steps.iter().any(|s| s.changed);
            let probe = hostops::probe(&plan);
            let error = steps
                .iter()
                .find(|s| !s.ok)
                .map(|s| format!("{}: {}", s.name, s.message))
                .unwrap_or_default();
            emit(serde_json::json!({"ok": ok, "changed": changed, "steps": steps, "probe": probe, "error": error}));
        }
        "down" => {
            let Some(path) = args.get(1) else { fail("missing plan") };
            let plan = read_plan(path);
            let steps = hostops::stop(&plan);
            let ok = steps.iter().all(|s| s.ok);
            let probe = hostops::probe(&plan);
            let error = steps
                .iter()
                .find(|s| !s.ok)
                .map(|s| format!("{}: {}", s.name, s.message))
                .unwrap_or_default();
            emit(serde_json::json!({"ok": ok, "steps": steps, "probe": probe, "error": error}));
        }
        "guest-up" => {
            let Some(path) = args.get(1) else { fail("missing config path") };
            let Some(iface) = args.get(2) else { fail("missing interface") };
            let port = args.get(3).and_then(|p| p.parse::<u16>().ok()).unwrap_or(0);
            let subnet = args.get(4).map(|s| s.as_str()).unwrap_or("");
            guest_up(path, iface, port, subnet);
        }
        "guest-down" => {
            let Some(iface) = args.get(1) else { fail("missing interface") };
            let port = args.get(2).and_then(|p| p.parse::<u16>().ok()).unwrap_or(0);
            guest_down(iface, port);
        }
        "watch" => watch(),
        _ => fail(format!("unknown action: {action}")),
    }
}
