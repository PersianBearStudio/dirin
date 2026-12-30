//! Model Context Protocol (MCP) server logic for Dirin.
//!
//! Exposes Dirin's tunnel, peer, router, firewall and messenger controls as
//! MCP tools, plus a lightweight simulated-LAN message/file bus so two AI
//! agents can talk to each other through Dirin even when they are outside the
//! same physical network.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::diagnose::{self, PortInfo};
use crate::engine;
use crate::guest::{self, GuestProfile, GUEST_IFACE};
use crate::messenger::{self, Contact, Messenger, MessengerEvent};
use crate::paths;
use crate::router;
use crate::settings::Settings;
use crate::state::State;
use crate::{hostops, APP_NAME, LICENSE_NAME, ORG_GITHUB_URL, ORG_NAME, ORG_WEBSITE_URL, REPO_URL, VERSION};

const PROTOCOL_VERSION: &str = "2024-11-05";

fn now_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

pub struct McpState {
    messenger: Option<Arc<Messenger>>,
    messenger_events: Arc<Mutex<Vec<Value>>>,
    lan_cursor: std::collections::HashMap<String, usize>,
    lan_name: String,
}

impl Default for McpState {
    fn default() -> Self {
        McpState {
            messenger: None,
            messenger_events: Arc::new(Mutex::new(Vec::new())),
            lan_cursor: std::collections::HashMap::new(),
            lan_name: std::env::var("DIRIN_MCP_NAME").unwrap_or_else(|_| "ai".into()),
        }
    }
}

fn tool(name: &str, description: &str, schema: Value) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": schema,
    })
}

pub fn tools() -> Vec<Value> {
    vec![
        tool(
            "dirin_about",
            "Show Dirin version, maker, repository and license details.",
            json!({"type": "object", "properties": {}}),
        ),
        tool(
            "dirin_status",
            "Show host and guest tunnel status, peers, endpoint and messenger state.",
            json!({"type": "object", "properties": {"refresh": {"type": "boolean"}}}),
        ),
        tool(
            "dirin_host_start",
            "Start hosting the Dirin tunnel. May ask for administrator permission on the machine.",
            json!({"type": "object", "properties": {"build_bundle": {"type": "boolean"}}}),
        ),
        tool(
            "dirin_host_stop",
            "Stop hosting the Dirin tunnel.",
            json!({"type": "object", "properties": {}}),
        ),
        tool(
            "dirin_peer_add",
            "Create a new device/person profile on the host and return its peer id and IP.",
            json!({
                "type": "object",
                "properties": {
                    "name": {"type": "string", "description": "Display name for the person/device"},
                    "ip": {"type": "string", "description": "Optional fixed tunnel IPv4 address"}
                },
                "required": ["name"]
            }),
        ),
        tool(
            "dirin_peer_remove",
            "Remove a device/person from the host.",
            json!({
                "type": "object",
                "properties": {"peer_id": {"type": "string"}},
                "required": ["peer_id"]
            }),
        ),
        tool(
            "dirin_peer_code",
            "Return the D2 join code for one peer (contains their keys; share only with them).",
            json!({
                "type": "object",
                "properties": {
                    "peer_id": {"type": "string"},
                    "endpoint": {"type": "string", "description": "Optional public IP override"}
                },
                "required": ["peer_id"]
            }),
        ),
        tool(
            "dirin_peer_list",
            "List all peers configured on the host.",
            json!({"type": "object", "properties": {}}),
        ),
        tool(
            "dirin_guest_join",
            "Join a Dirin host using a D2 code or dirin.conf text.",
            json!({
                "type": "object",
                "properties": {"code": {"type": "string"}},
                "required": ["code"]
            }),
        ),
        tool(
            "dirin_guest_leave",
            "Disconnect and stop the guest tunnel.",
            json!({"type": "object", "properties": {}}),
        ),
        tool(
            "dirin_guest_status",
            "Show guest profile and tunnel connection state.",
            json!({"type": "object", "properties": {}}),
        ),
        tool(
            "dirin_diagnose",
            "Run Dirin's network/tunnel diagnostics and return checks and headline.",
            json!({"type": "object", "properties": {}}),
        ),
        tool(
            "dirin_firewall_status",
            "Probe the host firewall, forwarding and WireGuard state (may request admin rights).",
            json!({"type": "object", "properties": {}}),
        ),
        tool(
            "dirin_router_open_port",
            "Try to open the tunnel port on the router with UPnP/NAT-PMP and return a manual guide if needed.",
            json!({
                "type": "object",
                "properties": {"port": {"type": "integer", "description": "Defaults to the tunnel port"}}
            }),
        ),
        tool(
            "dirin_router_guide",
            "Return router port-forwarding instructions for this network.",
            json!({
                "type": "object",
                "properties": {
                    "address": {"type": "string"},
                    "port": {"type": "integer"}
                }
            }),
        ),
        tool(
            "messenger_start",
            "Start the Dirin messenger (host or guest identity from saved settings).",
            json!({"type": "object", "properties": {}}),
        ),
        tool(
            "messenger_stop",
            "Stop the Dirin messenger.",
            json!({"type": "object", "properties": {}}),
        ),
        tool(
            "messenger_status",
            "Show messenger role, contacts, self key and recent history.",
            json!({"type": "object", "properties": {"limit": {"type": "integer"}}}),
        ),
        tool(
            "messenger_send",
            "Send a text message to everyone on the Dirin messenger.",
            json!({
                "type": "object",
                "properties": {"text": {"type": "string"}},
                "required": ["text"]
            }),
        ),
        tool(
            "messenger_send_file",
            "Send a local file to one contact (or everyone when `to` is omitted).",
            json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string"},
                    "to": {"type": "string", "description": "Contact public key"}
                },
                "required": ["path"]
            }),
        ),
        tool(
            "messenger_inbox",
            "Read messenger events (messages, file progress, call/screen states).",
            json!({"type": "object", "properties": {"clear": {"type": "boolean"}}}),
        ),
        tool(
            "messenger_call",
            "Start a voice call to a contact.",
            json!({
                "type": "object",
                "properties": {"to": {"type": "string"}},
                "required": ["to"]
            }),
        ),
        tool(
            "messenger_call_accept",
            "Accept an incoming voice call.",
            json!({
                "type": "object",
                "properties": {"id": {"type": "string"}},
                "required": ["id"]
            }),
        ),
        tool(
            "messenger_call_decline",
            "Decline an incoming voice call.",
            json!({
                "type": "object",
                "properties": {"id": {"type": "string"}, "reason": {"type": "string"}},
                "required": ["id"]
            }),
        ),
        tool(
            "messenger_call_end",
            "End an active voice call.",
            json!({
                "type": "object",
                "properties": {"id": {"type": "string"}, "reason": {"type": "string"}},
                "required": ["id"]
            }),
        ),
        tool(
            "messenger_screen_start",
            "Offer to share this screen with a contact.",
            json!({
                "type": "object",
                "properties": {"to": {"type": "string"}},
                "required": ["to"]
            }),
        ),
        tool(
            "messenger_screen_accept",
            "Accept an incoming screen share.",
            json!({
                "type": "object",
                "properties": {"id": {"type": "string"}},
                "required": ["id"]
            }),
        ),
        tool(
            "messenger_screen_stop",
            "Stop sharing your screen (or decline an incoming share).",
            json!({
                "type": "object",
                "properties": {"id": {"type": "string"}, "reason": {"type": "string"}},
                "required": ["id"]
            }),
        ),
        tool(
            "lan_join_room",
            "Join a simulated LAN room shared by AI agents on this machine (works without a tunnel).",
            json!({
                "type": "object",
                "properties": {
                    "room": {"type": "string"},
                    "name": {"type": "string", "description": "Name for this AI agent"}
                }
            }),
        ),
        tool(
            "lan_list_rooms",
            "List simulated LAN rooms.",
            json!({"type": "object", "properties": {}}),
        ),
        tool(
            "lan_peers",
            "List AI agents currently present in a simulated LAN room.",
            json!({
                "type": "object",
                "properties": {
                    "room": {"type": "string"},
                    "name": {"type": "string"}
                }
            }),
        ),
        tool(
            "lan_send",
            "Send a text message into a simulated LAN room.",
            json!({
                "type": "object",
                "properties": {
                    "room": {"type": "string"},
                    "name": {"type": "string"},
                    "text": {"type": "string"},
                    "to": {"type": "string", "description": "Optional recipient agent name"}
                },
                "required": ["text"]
            }),
        ),
        tool(
            "lan_receive",
            "Read messages from a simulated LAN room, optionally waiting for a new one.",
            json!({
                "type": "object",
                "properties": {
                    "room": {"type": "string"},
                    "name": {"type": "string"},
                    "after": {"type": "integer", "description": "Message index to read from"},
                    "wait_seconds": {"type": "integer", "description": "Wait up to 30s for new messages"}
                }
            }),
        ),
        tool(
            "lan_send_file",
            "Share a file (path or base64 data) in a simulated LAN room.",
            json!({
                "type": "object",
                "properties": {
                    "room": {"type": "string"},
                    "name": {"type": "string"},
                    "filename": {"type": "string"},
                    "path": {"type": "string"},
                    "data_base64": {"type": "string"}
                }
            }),
        ),
        tool(
            "lan_list_files",
            "List files shared in a simulated LAN room.",
            json!({
                "type": "object",
                "properties": {"room": {"type": "string"}}
            }),
        ),
        tool(
            "lan_read_file",
            "Read a shared file from a simulated LAN room as base64.",
            json!({
                "type": "object",
                "properties": {
                    "room": {"type": "string"},
                    "filename": {"type": "string"}
                },
                "required": ["filename"]
            }),
        ),
    ]
}

pub fn handle_line(state: &mut McpState, line: &str) -> Option<String> {
    let value: Value = match serde_json::from_str(line) {
        Ok(value) => value,
        Err(error) => {
            return Some(
                json!({
                    "jsonrpc": "2.0",
                    "id": null,
                    "error": {"code": -32700, "message": format!("Parse error: {error}")}
                })
                .to_string(),
            );
        }
    };
    let id = value.get("id").cloned();
    let method = value.get("method").and_then(|m| m.as_str()).unwrap_or("");
    let params = value.get("params").cloned().unwrap_or(json!({}));
    if id.is_none() {
        // Notification: initialized, cancelled, etc.
        return None;
    }
    let result = match method {
        "initialize" => {
            let version = params
                .get("protocolVersion")
                .and_then(|v| v.as_str())
                .unwrap_or(PROTOCOL_VERSION);
            Ok(json!({
                "protocolVersion": version,
                "capabilities": {"tools": {"listChanged": false}},
                "serverInfo": {"name": "dirin-mcp", "version": VERSION},
                "instructions": "Dirin is a WireGuard mesh/messenger made by PersianBearStudio. Use dirin_* tools for the real tunnel, messenger_* for chat/files/calls/screen share over the tunnel, and lan_* tools to simulate a LAN between AI agents on this machine."
            }))
        }
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({"tools": tools()})),
        "tools/call" => {
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            match call_tool(state, name, &args) {
                Ok(value) => Ok(json!({
                    "content": [{"type": "text", "text": serde_json::to_string_pretty(&value).unwrap_or_else(|_| value.to_string())}],
                    "isError": false
                })),
                Err(error) => Ok(json!({
                    "content": [{"type": "text", "text": error}],
                    "isError": true
                })),
            }
        }
        other => Err((-32601, format!("Method not found: {other}"))),
    };
    let response = match result {
        Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
        Err((code, message)) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": {"code": code, "message": message}
        }),
    };
    Some(response.to_string())
}

fn arg_str(args: &Value, key: &str) -> Option<String> {
    args.get(key)
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn arg_u64(args: &Value, key: &str) -> Option<u64> {
    args.get(key).and_then(|v| v.as_u64())
}

fn arg_bool(args: &Value, key: &str) -> Option<bool> {
    args.get(key).and_then(|v| v.as_bool())
}

fn call_tool(state: &mut McpState, name: &str, args: &Value) -> Result<Value, String> {
    match name {
        "dirin_about" => Ok(json!({
            "name": APP_NAME,
            "version": VERSION,
            "maker": ORG_NAME,
            "repository": REPO_URL,
            "organization_github": ORG_GITHUB_URL,
            "website": ORG_WEBSITE_URL,
            "license": LICENSE_NAME,
            "license_summary": "Free software under the GNU GPL v3 or later: use, study, share and modify it freely; distributed without warranty."
        })),
        "dirin_status" => tool_status(args),
        "dirin_host_start" => tool_host_start(arg_bool(args, "build_bundle").unwrap_or(false)),
        "dirin_host_stop" => tool_host_stop(),
        "dirin_peer_add" => tool_peer_add(args),
        "dirin_peer_remove" => tool_peer_remove(args),
        "dirin_peer_code" => tool_peer_code(args),
        "dirin_peer_list" => tool_peer_list(),
        "dirin_guest_join" => tool_guest_join(args),
        "dirin_guest_leave" => {
            guest::stop_tunnel()?;
            Ok(json!({"ok": true, "stopped": true}))
        }
        "dirin_guest_status" => tool_guest_status(),
        "dirin_diagnose" => tool_diagnose(),
        "dirin_firewall_status" => tool_firewall_status(),
        "dirin_router_open_port" => tool_router_open(args),
        "dirin_router_guide" => tool_router_guide(args),
        "messenger_start" => tool_messenger_start(state),
        "messenger_stop" => {
            if let Some(messenger) = state.messenger.take() {
                messenger.stop();
            }
            Ok(json!({"ok": true}))
        }
        "messenger_status" => tool_messenger_status(state, args),
        "messenger_send" => tool_messenger_send(state, args),
        "messenger_send_file" => tool_messenger_send_file(state, args),
        "messenger_inbox" => tool_messenger_inbox(state, args),
        "messenger_call" => tool_messenger_call(state, args),
        "messenger_call_accept" => tool_messenger_call_accept(state, args),
        "messenger_call_decline" => tool_messenger_call_decline(state, args),
        "messenger_call_end" => tool_messenger_call_end(state, args),
        "messenger_screen_start" => tool_messenger_screen_start(state, args),
        "messenger_screen_accept" => tool_messenger_screen_accept(state, args),
        "messenger_screen_stop" => tool_messenger_screen_stop(state, args),
        "lan_join_room" => tool_lan_join(state, args),
        "lan_list_rooms" => tool_lan_list_rooms(),
        "lan_peers" => tool_lan_peers(state, args),
        "lan_send" => tool_lan_send(state, args),
        "lan_receive" => tool_lan_receive(state, args),
        "lan_send_file" => tool_lan_send_file(state, args),
        "lan_list_files" => tool_lan_list_files(args),
        "lan_read_file" => tool_lan_read_file(args),
        other => Err(format!("Unknown tool: {other}")),
    }
}

fn tool_status(_args: &Value) -> Result<Value, String> {
    let mut settings = Settings::load();
    let mut state = State::load();
    let snap = engine::snapshot(&mut settings, &mut state, false);
    let peers: Vec<Value> = snap
        .peers
        .iter()
        .map(|p| {
            json!({
                "id": p.id,
                "name": p.name,
                "ip": p.ip,
                "online": p.online,
                "state": p.state(),
                "seconds_ago": p.seconds_ago,
            })
        })
        .collect();
    let profile = guest::load_profile();
    let guest_state = guest::tunnel_state(&profile);
    Ok(json!({
        "host": {
            "enabled": settings.host_enabled,
            "tunnel_up": snap.tunnel_up,
            "interface": settings.interface,
            "port": settings.port,
            "subnet": settings.subnet,
            "host_ip": settings.host_ip,
            "endpoint": state.endpoint,
            "keys_ready": state.complete(),
            "code": snap.code,
            "peers": peers,
        },
        "guest": {
            "ready": profile.ready(),
            "endpoint": profile.endpoint,
            "port": profile.port,
            "tunnel": guest_state,
        },
        "messenger": {
            "running": settings.messenger_enabled && (settings.host_enabled || profile.ready()),
            "port": settings.messenger_port,
        },
        "settings": {
            "share_lan": settings.share_lan,
            "route_all": settings.route_all,
            "manage_router": settings.manage_router,
            "theme": settings.theme,
            "language": settings.language,
        },
        "version": VERSION,
    }))
}

fn tool_host_start(build_bundle: bool) -> Result<Value, String> {
    let mut settings = Settings::load();
    let mut state = State::load();
    if !state.complete() {
        state = State::generate();
        state.save();
    }
    if state.enabled_peers().is_empty() {
        return Err("Add at least one person/peer first (dirin_peer_add)".into());
    }
    settings.host_enabled = true;
    settings.save();
    let result = engine::apply(&mut settings, &mut state, build_bundle);
    let value = serde_json::to_value(&result).map_err(|e| e.to_string())?;
    if !result.ok {
        return Err(format!(
            "{}: {}",
            "Hosting did not start",
            if result.error.is_empty() {
                value.to_string()
            } else {
                result.error
            }
        ));
    }
    Ok(value)
}

fn tool_host_stop() -> Result<Value, String> {
    let mut settings = Settings::load();
    let state = State::load();
    let result = engine::stop_hosting(&mut settings, &state);
    serde_json::to_value(&result).map_err(|e| e.to_string())
}

fn tool_peer_add(args: &Value) -> Result<Value, String> {
    let name = arg_str(args, "name").unwrap_or_else(|| "Peer".into());
    let ip = arg_str(args, "ip").unwrap_or_default();
    let settings = Settings::load();
    let mut state = State::load();
    if !state.complete() {
        state = State::generate();
    }
    let peer = state
        .add_peer(&name, &settings.subnet, &settings.host_ip, &ip)
        .ok_or_else(|| "No free tunnel address left in this subnet".to_string())?
        .clone();
    state.save();
    Ok(json!({
        "ok": true,
        "id": peer.id,
        "name": peer.name,
        "ip": peer.ip,
        "public": peer.public,
    }))
}

fn tool_peer_remove(args: &Value) -> Result<Value, String> {
    let peer_id = arg_str(args, "peer_id").ok_or_else(|| "peer_id is required".to_string())?;
    let mut state = State::load();
    let removed = state.remove_peer(&peer_id);
    if removed {
        state.save();
    }
    Ok(json!({"ok": removed, "removed": removed, "peer_id": peer_id}))
}

fn tool_peer_code(args: &Value) -> Result<Value, String> {
    let peer_id = arg_str(args, "peer_id").ok_or_else(|| "peer_id is required".to_string())?;
    let endpoint = arg_str(args, "endpoint").unwrap_or_default();
    let settings = Settings::load();
    let state = State::load();
    let peer = state
        .peer(&peer_id)
        .ok_or_else(|| "Peer not found".to_string())?;
    let code = engine::profile_code(&settings, &state, peer, &endpoint)?;
    Ok(json!({"ok": true, "peer_id": peer_id, "name": peer.name, "ip": peer.ip, "code": code}))
}

fn tool_peer_list() -> Result<Value, String> {
    let state = State::load();
    let peers: Vec<Value> = state
        .peers
        .iter()
        .map(|p| {
            json!({
                "id": p.id,
                "name": p.name,
                "ip": p.ip,
                "enabled": p.enabled,
                "ready": p.ready(),
                "public": p.public,
            })
        })
        .collect();
    Ok(json!({"peers": peers}))
}

fn tool_guest_join(args: &Value) -> Result<Value, String> {
    let code = arg_str(args, "code").ok_or_else(|| "code is required".to_string())?;
    let parsed = guest::parse_input(&code, "", 0);
    if !parsed.ok {
        return Err(if parsed.error.is_empty() {
            "Could not read that code".into()
        } else {
            parsed.error
        });
    }
    if parsed.text.trim().is_empty() {
        return Err("That code only has an address; use a D2 code or dirin.conf".into());
    }
    let info = guest::inspect_config(&parsed.text);
    if !info.ok {
        return Err(info.error);
    }
    let values = guest::read_config(&parsed.text);
    let profile = GuestProfile {
        endpoint: info.endpoint.clone(),
        port: info.port,
        host_public: values.get("public_key").cloned().unwrap_or_default(),
        allowed: values.get("allowed_ips").cloned().unwrap_or_default(),
        subnet: guest::subnet_of(values.get("address").map(|s| s.as_str()).unwrap_or("")),
        host_name: values.get("comment").cloned().unwrap_or_default(),
        interface: GUEST_IFACE.into(),
        code: code.clone(),
        saved_at: now_secs(),
        source: parsed.source.clone(),
    };
    guest::save_profile(&profile)?;
    guest::save_saved_config(&parsed.text)?;
    guest::install_config(&parsed.text)?;
    Ok(json!({
        "ok": true,
        "endpoint": profile.endpoint,
        "port": profile.port,
        "address": values.get("address").cloned().unwrap_or_default(),
        "subnet": profile.subnet,
    }))
}

fn tool_guest_status() -> Result<Value, String> {
    let profile = guest::load_profile();
    let tunnel = guest::tunnel_state(&profile);
    Ok(json!({
        "ready": profile.ready(),
        "endpoint": profile.endpoint,
        "port": profile.port,
        "subnet": profile.subnet,
        "host_public": profile.host_public,
        "tunnel": tunnel,
    }))
}

fn tool_diagnose() -> Result<Value, String> {
    let mut settings = Settings::load();
    let mut state = State::load();
    let snap = engine::snapshot(&mut settings, &mut state, false);
    let port = PortInfo::default();
    let items = diagnose::checks(&settings, &state, &snap, &port);
    let (headline, detail) = diagnose::headline(&items);
    Ok(json!({
        "headline": headline,
        "detail": detail,
        "checks": items,
        "tunnel_up": snap.tunnel_up,
        "public_ip": snap.public.ip,
        "cgnat": snap.cgnat,
        "code": snap.code,
    }))
}

fn tool_firewall_status() -> Result<Value, String> {
    let mut settings = Settings::load();
    let mut state = State::load();
    let snap = engine::snapshot(&mut settings, &mut state, true);
    Ok(json!({
        "firewall_manager": hostops::firewall_manager(),
        "root_probe": snap.root,
        "root_error": snap.root_error,
        "tunnel_up": snap.tunnel_up,
    }))
}

fn tool_router_open(args: &Value) -> Result<Value, String> {
    let settings = Settings::load();
    let port = arg_u64(args, "port")
        .map(|p| p as u16)
        .unwrap_or(settings.port);
    let result = router::open_port(port);
    serde_json::to_value(&result).map_err(|e| e.to_string())
}

fn tool_router_guide(args: &Value) -> Result<Value, String> {
    let settings = Settings::load();
    let local = crate::netinfo::local_net();
    let address = arg_str(args, "address").unwrap_or_else(|| {
        if local.gateway.is_empty() {
            settings.router_address.clone()
        } else {
            local.gateway.clone()
        }
    });
    let port = arg_u64(args, "port")
        .map(|p| p as u16)
        .unwrap_or(settings.port);
    let ip = if local.ip.is_empty() || local.ip == "0.0.0.0" {
        "192.168.1.100".to_string()
    } else {
        local.ip.clone()
    };
    let guess = if address.trim().is_empty() {
        router::RouterGuess::default()
    } else {
        router::probe_router(&address, 3)
    };
    let steps = router::guide_steps(&address, port, &ip);
    Ok(json!({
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
        "manage_router": settings.manage_router,
        "steps": steps,
    }))
}

fn active_messenger(state: &McpState) -> Result<Arc<Messenger>, String> {
    state
        .messenger
        .clone()
        .ok_or_else(|| "Messenger is not running; call messenger_start first".to_string())
}

fn tool_messenger_start(state: &mut McpState) -> Result<Value, String> {
    if let Some(messenger) = state.messenger.as_ref() {
        return Ok(json!({
            "ok": true,
            "already_running": true,
            "role": messenger.role(),
            "self_public": messenger.self_public(),
            "contacts": messenger.contacts(),
        }));
    }
    let settings = Settings::load();
    let state_file = State::load();
    let identity = messenger::active_identity(&settings, &state_file)?;
    let (tx, rx) = mpsc::channel::<MessengerEvent>();
    let events = state.messenger_events.clone();
    let messenger = Messenger::start(identity.clone(), tx)?;
    std::thread::spawn(move || {
        while let Ok(event) = rx.recv() {
            if let Ok(value) = serde_json::to_value(&event) {
                if let Ok(mut list) = events.lock() {
                    list.push(value);
                    let len = list.len();
                    if len > 500 {
                        list.drain(..len - 500);
                    }
                }
            }
        }
    });
    let value = json!({
        "ok": true,
        "role": identity.role,
        "self_public": identity.self_public,
        "self_name": identity.self_name,
        "bind_ip": identity.bind_ip,
        "port": identity.port,
        "contacts": messenger.contacts(),
    });
    state.messenger = Some(Arc::new(messenger));
    Ok(value)
}

fn tool_messenger_status(state: &McpState, args: &Value) -> Result<Value, String> {
    let Some(messenger) = state.messenger.as_ref() else {
        return Ok(json!({"running": false}));
    };
    let limit = arg_u64(args, "limit").unwrap_or(50) as usize;
    let mut history = messenger.history();
    if history.len() > limit {
        history = history.split_off(history.len() - limit);
    }
    Ok(json!({
        "running": true,
        "role": messenger.role(),
        "self_public": messenger.self_public(),
        "contacts": messenger.contacts(),
        "history": history,
    }))
}

fn tool_messenger_send(state: &McpState, args: &Value) -> Result<Value, String> {
    let messenger = active_messenger(state)?;
    let text = arg_str(args, "text").ok_or_else(|| "text is required".to_string())?;
    let message = messenger.send_text(&text)?;
    Ok(json!({"ok": true, "message": message}))
}

fn tool_messenger_send_file(state: &McpState, args: &Value) -> Result<Value, String> {
    let messenger = active_messenger(state)?;
    let path = arg_str(args, "path").ok_or_else(|| "path is required".to_string())?;
    let data = fs::read(&path).map_err(|e| format!("cannot read {path}: {e}"))?;
    let name = PathBuf::from(&path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("file")
        .to_string();
    let to = arg_str(args, "to");
    let id = messenger.send_file(to, name, data)?;
    Ok(json!({"ok": true, "id": id}))
}

fn tool_messenger_inbox(state: &McpState, args: &Value) -> Result<Value, String> {
    let clear = arg_bool(args, "clear").unwrap_or(false);
    let mut guard = state
        .messenger_events
        .lock()
        .map_err(|_| "event lock poisoned".to_string())?;
    let events = guard.clone();
    if clear {
        guard.clear();
    }
    Ok(json!({"events": events, "count": events.len()}))
}

fn tool_messenger_call(state: &McpState, args: &Value) -> Result<Value, String> {
    let messenger = active_messenger(state)?;
    let to = arg_str(args, "to").ok_or_else(|| "to is required".to_string())?;
    let id = messenger.start_call(to)?;
    Ok(json!({"ok": true, "id": id}))
}

fn tool_messenger_call_accept(state: &McpState, args: &Value) -> Result<Value, String> {
    let messenger = active_messenger(state)?;
    let id = arg_str(args, "id").ok_or_else(|| "id is required".to_string())?;
    messenger.accept_call(&id)?;
    Ok(json!({"ok": true, "id": id}))
}

fn tool_messenger_call_decline(state: &McpState, args: &Value) -> Result<Value, String> {
    let messenger = active_messenger(state)?;
    let id = arg_str(args, "id").ok_or_else(|| "id is required".to_string())?;
    let reason = arg_str(args, "reason").unwrap_or_else(|| "declined".into());
    messenger.decline_call(&id, &reason)?;
    Ok(json!({"ok": true}))
}

fn tool_messenger_call_end(state: &McpState, args: &Value) -> Result<Value, String> {
    let messenger = active_messenger(state)?;
    let id = arg_str(args, "id").ok_or_else(|| "id is required".to_string())?;
    let reason = arg_str(args, "reason").unwrap_or_else(|| "ended".into());
    messenger.end_call(&id, &reason)?;
    Ok(json!({"ok": true}))
}

fn tool_messenger_screen_start(state: &McpState, args: &Value) -> Result<Value, String> {
    let messenger = active_messenger(state)?;
    let to = arg_str(args, "to").ok_or_else(|| "to is required".to_string())?;
    let id = messenger.start_screen(to)?;
    Ok(json!({"ok": true, "id": id}))
}

fn tool_messenger_screen_accept(state: &McpState, args: &Value) -> Result<Value, String> {
    let messenger = active_messenger(state)?;
    let id = arg_str(args, "id").ok_or_else(|| "id is required".to_string())?;
    messenger.accept_screen(&id)?;
    Ok(json!({"ok": true, "id": id}))
}

fn tool_messenger_screen_stop(state: &McpState, args: &Value) -> Result<Value, String> {
    let messenger = active_messenger(state)?;
    let id = arg_str(args, "id").ok_or_else(|| "id is required".to_string())?;
    let reason = arg_str(args, "reason").unwrap_or_else(|| "stopped".into());
    if messenger.stop_screen(&id, &reason).is_err() {
        messenger.decline_screen(&id, &reason)?;
    }
    Ok(json!({"ok": true}))
}

// ---------------------------------------------------------------------------
// Simulated LAN bus for AI agents
// ---------------------------------------------------------------------------

fn lan_root() -> PathBuf {
    if let Ok(dir) = std::env::var("DIRIN_MCP_LAN_DIR") {
        if !dir.trim().is_empty() {
            return PathBuf::from(dir);
        }
    }
    paths::config_dir().join("mcp_lan")
}

fn sanitize_token(value: &str, fallback: &str) -> String {
    let cleaned: String = value
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let cleaned = cleaned.trim_matches('.').to_string();
    if cleaned.is_empty() {
        fallback.to_string()
    } else {
        cleaned.chars().take(64).collect()
    }
}

fn room_name(args: &Value) -> String {
    sanitize_token(&arg_str(args, "room").unwrap_or_else(|| "lobby".into()), "lobby")
}

fn agent_name(state: &McpState, args: &Value) -> String {
    sanitize_token(
        &arg_str(args, "name").unwrap_or_else(|| state.lan_name.clone()),
        "ai",
    )
}

fn room_dir(room: &str) -> PathBuf {
    lan_root().join(room)
}

fn ensure_room(room: &str) -> Result<PathBuf, String> {
    let dir = room_dir(room);
    fs::create_dir_all(dir.join("members")).map_err(|e| format!("cannot create LAN room: {e}"))?;
    fs::create_dir_all(dir.join("files")).map_err(|e| format!("cannot create LAN room files: {e}"))?;
    Ok(dir)
}

fn touch_member(room: &str, name: &str) -> Result<(), String> {
    let dir = ensure_room(room)?;
    let path = dir.join("members").join(format!("{name}.json"));
    let body = json!({
        "name": name,
        "pid": std::process::id(),
        "last_seen": now_ms(),
    });
    fs::write(path, body.to_string()).map_err(|e| format!("cannot update presence: {e}"))
}

fn room_peers(room: &str) -> Vec<String> {
    let dir = room_dir(room).join("members");
    let now = now_ms();
    let mut names = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            if let Ok(text) = fs::read_to_string(&path) {
                if let Ok(value) = serde_json::from_str::<Value>(&text) {
                    let last = value.get("last_seen").and_then(|v| v.as_u64()).unwrap_or(0);
                    let name = value
                        .get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    if !name.is_empty() && now.saturating_sub(last as u128) < 300_000 {
                        names.push(name);
                    }
                }
            }
        }
    }
    names.sort();
    names.dedup();
    names
}

fn read_messages(room: &str) -> Vec<Value> {
    let path = room_dir(room).join("messages.jsonl");
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .collect()
}

fn tool_lan_join(state: &mut McpState, args: &Value) -> Result<Value, String> {
    let room = room_name(args);
    let name = agent_name(state, args);
    state.lan_name = name.clone();
    ensure_room(&room)?;
    touch_member(&room, &name)?;
    let peers = room_peers(&room);
    Ok(json!({
        "ok": true,
        "room": room,
        "name": name,
        "peers": peers,
        "dir": room_dir(&room).to_string_lossy(),
    }))
}

fn tool_lan_list_rooms() -> Result<Value, String> {
    let root = lan_root();
    let mut rooms = Vec::new();
    if let Ok(entries) = fs::read_dir(&root) {
        for entry in entries.flatten() {
            if entry.path().is_dir() {
                if let Some(name) = entry.file_name().to_str() {
                    rooms.push(name.to_string());
                }
            }
        }
    }
    rooms.sort();
    Ok(json!({"rooms": rooms}))
}

fn tool_lan_peers(state: &mut McpState, args: &Value) -> Result<Value, String> {
    let room = room_name(args);
    let name = agent_name(state, args);
    state.lan_name = name.clone();
    ensure_room(&room)?;
    touch_member(&room, &name)?;
    Ok(json!({"room": room, "peers": room_peers(&room)}))
}

fn tool_lan_send(state: &mut McpState, args: &Value) -> Result<Value, String> {
    let room = room_name(args);
    let name = agent_name(state, args);
    state.lan_name = name.clone();
    let text = arg_str(args, "text").ok_or_else(|| "text is required".to_string())?;
    let to = arg_str(args, "to");
    let dir = ensure_room(&room)?;
    touch_member(&room, &name)?;
    let id = format!("{:x}{:x}", now_ms(), std::process::id());
    let message = json!({
        "id": id,
        "at": now_secs(),
        "from": name,
        "to": to,
        "text": text,
        "kind": "text",
    });
    let path = dir.join("messages.jsonl");
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| format!("cannot open room log: {e}"))?;
    writeln!(file, "{}", message).map_err(|e| format!("cannot write message: {e}"))?;
    file.flush().ok();
    Ok(json!({"ok": true, "room": room, "message": message}))
}

fn tool_lan_receive(state: &mut McpState, args: &Value) -> Result<Value, String> {
    let room = room_name(args);
    let name = agent_name(state, args);
    state.lan_name = name.clone();
    ensure_room(&room)?;
    touch_member(&room, &name)?;
    let wait = arg_u64(args, "wait_seconds").unwrap_or(0).min(30);
    let include_own = arg_bool(args, "include_own").unwrap_or(false);
    let mut cursor = arg_u64(args, "after")
        .map(|v| v as usize)
        .or_else(|| state.lan_cursor.get(&room).copied())
        .unwrap_or(0);
    let started = std::time::Instant::now();
    loop {
        let all = read_messages(&room);
        let total = all.len();
        if cursor > total {
            cursor = total;
        }
        let new_messages: Vec<Value> = all[cursor..]
            .iter()
            .filter(|m| {
                let from = m.get("from").and_then(|v| v.as_str()).unwrap_or("");
                let to = m.get("to").and_then(|v| v.as_str());
                if from == name && !include_own {
                    return false;
                }
                match to {
                    Some(target) => target == name || target == "all",
                    None => true,
                }
            })
            .cloned()
            .collect();
        let has_for_me = !new_messages.is_empty();
        if has_for_me || wait == 0 || started.elapsed() >= Duration::from_secs(wait) {
            state.lan_cursor.insert(room.clone(), total);
            return Ok(json!({
                "room": room,
                "messages": new_messages,
                "next": total,
                "total": total,
                "peers": room_peers(&room),
            }));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn files_index_path(room: &str) -> PathBuf {
    room_dir(room).join("files.jsonl")
}

fn tool_lan_send_file(state: &mut McpState, args: &Value) -> Result<Value, String> {
    let room = room_name(args);
    let name = agent_name(state, args);
    state.lan_name = name.clone();
    let dir = ensure_room(&room)?;
    touch_member(&room, &name)?;
    let (bytes, default_name) = if let Some(path) = arg_str(args, "path") {
        let data = fs::read(&path).map_err(|e| format!("cannot read {path}: {e}"))?;
        let file_name = PathBuf::from(&path)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("file")
            .to_string();
        (data, file_name)
    } else if let Some(b64) = arg_str(args, "data_base64") {
        use base64::Engine;
        let data = base64::engine::general_purpose::STANDARD
            .decode(b64.as_bytes())
            .map_err(|e| format!("bad base64: {e}"))?;
        (data, "file.bin".to_string())
    } else {
        return Err("path or data_base64 is required".into());
    };
    let filename = sanitize_token(
        &arg_str(args, "filename").unwrap_or(default_name),
        "file.bin",
    );
    let stored = format!("{}-{}", sanitize_token(&name, "ai"), filename);
    let target = dir.join("files").join(&stored);
    fs::write(&target, &bytes).map_err(|e| format!("cannot save file: {e}"))?;
    let entry = json!({
        "id": format!("{:x}{:x}", now_ms(), std::process::id()),
        "at": now_secs(),
        "from": name,
        "filename": filename,
        "stored": stored,
        "size": bytes.len(),
    });
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(files_index_path(&room))
        .map_err(|e| format!("cannot open file index: {e}"))?;
    writeln!(file, "{}", entry).map_err(|e| format!("cannot write file index: {e}"))?;
    file.flush().ok();
    Ok(json!({"ok": true, "room": room, "file": entry}))
}

fn tool_lan_list_files(args: &Value) -> Result<Value, String> {
    let room = room_name(args);
    let path = files_index_path(&room);
    let mut files = Vec::new();
    if let Ok(text) = fs::read_to_string(path) {
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            if let Ok(value) = serde_json::from_str::<Value>(line) {
                files.push(value);
            }
        }
    }
    Ok(json!({"room": room, "files": files}))
}

fn tool_lan_read_file(args: &Value) -> Result<Value, String> {
    let room = room_name(args);
    let filename = sanitize_token(
        &arg_str(args, "filename").ok_or_else(|| "filename is required".to_string())?,
        "file.bin",
    );
    let dir = room_dir(&room).join("files");
    let mut candidates = Vec::new();
    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name == filename || name.ends_with(&format!("-{filename}")) {
                candidates.push(entry.path());
            }
        }
    }
    let path = candidates
        .into_iter()
        .next()
        .ok_or_else(|| format!("file not found in room {room}: {filename}"))?;
    let bytes = fs::read(&path).map_err(|e| format!("cannot read file: {e}"))?;
    use base64::Engine;
    Ok(json!({
        "room": room,
        "filename": filename,
        "size": bytes.len(),
        "data_base64": base64::engine::general_purpose::STANDARD.encode(&bytes),
    }))
}

/// Build a fresh contact list for a host after peer changes.
pub fn host_contacts(settings: &Settings, state: &State) -> Vec<Contact> {
    messenger::host_contacts_from(settings, state)
}

/// Stop a running messenger without touching the rest of the process state.
pub fn stop_messenger(state: &mut McpState) {
    if let Some(messenger) = state.messenger.take() {
        messenger.stop();
    }
    let _ = state.messenger_events.lock().map(|mut g| g.clear());
}

/// Helper for tests: true when the MCP messenger is running.
pub fn messenger_running(state: &McpState) -> bool {
    state
        .messenger
        .as_ref()
        .map(|m| !m.self_public().is_empty())
        .unwrap_or(false)
}

/// Check whether the tunnel appears to be up (used by tests/tools).
pub fn tunnel_active() -> bool {
    let settings = Settings::load();
    crate::netinfo::tunnel_running(&settings.interface)
}
