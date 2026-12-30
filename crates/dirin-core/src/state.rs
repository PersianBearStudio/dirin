//! Keys, peers and remembered facts, in one private json file.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::keys;
use crate::netinfo;
use crate::paths;
use crate::settings::Settings;

pub const DEFAULT_SUBNET: &str = "10.8.0.0/24";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Peer {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub private: String,
    #[serde(default)]
    pub public: String,
    #[serde(default)]
    pub ip: String,
    #[serde(default)]
    pub created: f64,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub note: String,
}

fn default_true() -> bool {
    true
}

impl Peer {
    pub fn ready(&self) -> bool {
        keys::is_valid_key(&self.public) && !self.ip.is_empty()
    }

    pub fn create(name: &str, ip: &str) -> Self {
        let (private, public) = keys::gen_keypair();
        Peer {
            id: keys::random_secret(6),
            name: if name.trim().is_empty() {
                "Guest".into()
            } else {
                name.trim().to_string()
            },
            private,
            public,
            ip: ip.to_string(),
            created: now_secs(),
            enabled: true,
            note: String::new(),
        }
    }

    pub fn rotate(&mut self) {
        let (private, public) = keys::gen_keypair();
        self.private = private;
        self.public = public;
    }

    pub fn as_public(&self) -> PeerPublic {
        PeerPublic {
            id: self.id.clone(),
            name: self.name.clone(),
            public: self.public.clone(),
            ip: self.ip.clone(),
            created: self.created,
            enabled: self.enabled,
            note: self.note.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PeerPublic {
    pub id: String,
    pub name: String,
    pub public: String,
    pub ip: String,
    pub created: f64,
    pub enabled: bool,
    pub note: String,
}

pub fn now_secs() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

pub fn parse_network(subnet: &str) -> (u32, u8) {
    let (ip, prefix) = crate::sharecode::parse_cidr(subnet).unwrap_or_else(|_| {
        (std::net::Ipv4Addr::new(10, 8, 0, 0), 24)
    });
    (u32::from(ip), prefix)
}

pub fn network_bounds(subnet: &str) -> (u32, u32, u8) {
    let (ip, prefix) = parse_network(subnet);
    let mask = if prefix == 0 {
        0
    } else if prefix >= 32 {
        u32::MAX
    } else {
        u32::MAX << (32 - prefix)
    };
    let base = ip & mask;
    let broadcast = base | !mask;
    (base, broadcast, prefix)
}

pub fn host_address(subnet: &str, host_ip: &str) -> u32 {
    let (base, broadcast, _) = network_bounds(subnet);
    let parsed = host_ip.parse::<std::net::Ipv4Addr>().map(u32::from);
    match parsed {
        Ok(value) if value > base && value < broadcast => value,
        _ => base.saturating_add(1),
    }
}

pub fn next_peer_ip(subnet: &str, host_ip: &str, used: &std::collections::HashSet<String>) -> Option<String> {
    let (base, broadcast, _) = network_bounds(subnet);
    let host = host_address(subnet, host_ip);
    for value in (base + 1)..broadcast {
        if value == host {
            continue;
        }
        let ip = std::net::Ipv4Addr::from(value).to_string();
        if !used.contains(&ip) {
            return Some(ip);
        }
    }
    None
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct State {
    #[serde(default)]
    pub host_private: String,
    #[serde(default)]
    pub host_public: String,
    #[serde(default)]
    pub peers: Vec<Peer>,
    #[serde(default)]
    pub created: f64,
    #[serde(default)]
    pub endpoint: String,
    #[serde(default)]
    pub endpoint_changed_at: f64,
    #[serde(default)]
    pub migrated_from: String,
}

impl Default for State {
    fn default() -> Self {
        State {
            host_private: String::new(),
            host_public: String::new(),
            peers: Vec::new(),
            created: 0.0,
            endpoint: String::new(),
            endpoint_changed_at: 0.0,
            migrated_from: String::new(),
        }
    }
}

impl State {
    pub fn complete(&self) -> bool {
        keys::is_valid_key(&self.host_private) && keys::is_valid_key(&self.host_public)
    }

    pub fn shared(&self) -> bool {
        self.enabled_peers().iter().any(|peer| peer.ready())
    }

    pub fn enabled_peers(&self) -> Vec<&Peer> {
        self.peers
            .iter()
            .filter(|peer| peer.enabled && peer.ready())
            .collect()
    }

    pub fn load() -> Self {
        let data = fs::read_to_string(paths::state_file())
            .ok()
            .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok());
        let mut state = data
            .and_then(|value| serde_json::from_value::<State>(value).ok())
            .filter(|s| s.complete())
            .unwrap_or_else(|| {
                let mut s = State::generate();
                s.created = now_secs();
                s
            });
        if !state.complete() {
            state = State::generate();
            state.created = now_secs();
        }
        // Merge a legacy single-peer file if present.
        if let Ok(text) = fs::read_to_string(paths::state_file()) {
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
                let legacy_public = value
                    .get("peer_public")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                if !legacy_public.is_empty()
                    && !state.peers.iter().any(|p| p.public == legacy_public)
                {
                    let used: std::collections::HashSet<String> =
                        state.peers.iter().map(|p| p.ip.clone()).collect();
                    let ip = value
                        .get("peer_ip")
                        .and_then(|v| v.as_str())
                        .filter(|v| !v.is_empty())
                        .map(|v| v.to_string())
                        .or_else(|| next_peer_ip(DEFAULT_SUBNET, "", &used))
                        .unwrap_or_else(|| "10.8.0.2".into());
                    state.peers.push(Peer {
                        id: keys::random_secret(6),
                        name: value
                            .get("peer_name")
                            .and_then(|v| v.as_str())
                            .unwrap_or("Friend")
                            .to_string(),
                        private: value
                            .get("peer_private")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                        public: legacy_public,
                        ip,
                        created: value
                            .get("created")
                            .and_then(|v| v.as_f64())
                            .unwrap_or_else(now_secs),
                        enabled: true,
                        note: String::new(),
                    });
                }
            }
        }
        state.save();
        state
    }

    pub fn save(&self) {
        let payload = serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".into()) + "\n";
        let _ = paths::ensure_config_dir();
        let _ = paths::secure_write(&paths::state_file(), &payload);
    }

    pub fn generate() -> Self {
        let (host_private, host_public) = keys::gen_keypair();
        State {
            host_private,
            host_public,
            peers: Vec::new(),
            created: now_secs(),
            endpoint: String::new(),
            endpoint_changed_at: 0.0,
            migrated_from: String::new(),
        }
    }

    pub fn note_endpoint(&mut self, ip: &str) -> bool {
        if self.endpoint == ip {
            return false;
        }
        self.endpoint = ip.to_string();
        self.endpoint_changed_at = now_secs();
        true
    }

    pub fn used_ips(&self) -> std::collections::HashSet<String> {
        self.peers
            .iter()
            .filter(|peer| !peer.ip.is_empty())
            .map(|peer| peer.ip.clone())
            .collect()
    }

    pub fn add_peer(&mut self, name: &str, subnet: &str, host_ip: &str, ip: &str) -> Option<&Peer> {
        let address = if ip.is_empty() {
            next_peer_ip(subnet, host_ip, &self.used_ips())?
        } else {
            ip.to_string()
        };
        let peer = Peer::create(name, &address);
        self.peers.push(peer);
        self.peers.last()
    }

    pub fn remove_peer(&mut self, peer_id: &str) -> bool {
        let before = self.peers.len();
        self.peers.retain(|peer| peer.id != peer_id);
        self.peers.len() != before
    }

    pub fn peer(&self, peer_id: &str) -> Option<&Peer> {
        self.peers.iter().find(|peer| peer.id == peer_id)
    }

    pub fn peer_mut(&mut self, peer_id: &str) -> Option<&mut Peer> {
        self.peers.iter_mut().find(|peer| peer.id == peer_id)
    }

    pub fn peer_by_ip(&self, ip: &str) -> Option<&Peer> {
        self.peers.iter().find(|peer| peer.ip == ip)
    }

    pub fn peer_by_public(&self, public: &str) -> Option<&Peer> {
        self.peers.iter().find(|peer| peer.public == public)
    }

    pub fn renumber(&mut self, subnet: &str, host_ip: &str) {
        let mut used = std::collections::HashSet::new();
        for peer in &mut self.peers {
            if peer.ip.is_empty() || used.contains(&peer.ip) {
                if let Some(next) = next_peer_ip(subnet, host_ip, &used) {
                    peer.ip = next;
                }
            }
            used.insert(peer.ip.clone());
        }
    }

    /// The file /etc/wireguard/<iface>.conf gets on the host.
    pub fn host_conf_text(&self, settings: &Settings) -> String {
        let mut lines = vec![
            "[Interface]".to_string(),
            "# Managed by Dirin. Local edits are overwritten.".to_string(),
            format!("Address = {}", settings.host_cidr()),
            format!("ListenPort = {}", settings.port),
            format!("MTU = {}", settings.mtu),
            format!("PrivateKey = {}", self.host_private),
        ];
        for peer in self.enabled_peers() {
            lines.push(String::new());
            lines.push("[Peer]".to_string());
            lines.push(format!("# {} ({})", peer.name, peer.ip));
            lines.push(format!("PublicKey = {}", peer.public));
            lines.push(format!("AllowedIPs = {}/32", peer.ip));
            lines.push(format!("PersistentKeepalive = {}", settings.keepalive));
        }
        lines.join("\n") + "\n"
    }

    /// The file one person imports on their side.
    pub fn peer_conf_text(
        &self,
        settings: &Settings,
        peer: &Peer,
        endpoint: &str,
        route_all: Option<bool>,
    ) -> String {
        let host = if endpoint.is_empty() {
            self.endpoint.as_str()
        } else {
            endpoint
        };
        let allowed = peer_allowed_ips(settings, peer, route_all);
        let mut lines = vec![
            "[Interface]".to_string(),
            "# Dirin".to_string(),
            format!("PrivateKey = {}", peer.private),
            format!("Address = {}/{}", peer.ip, settings.prefix()),
            format!("MTU = {}", settings.mtu),
        ];
        if !settings.dns.trim().is_empty() {
            lines.push(format!("DNS = {}", settings.dns));
        }
        lines.push(String::new());
        lines.push("[Peer]".to_string());
        lines.push(format!(
            "# Dirin host ({})",
            if settings.peer_name.is_empty() {
                "host"
            } else {
                &settings.peer_name
            }
        ));
        lines.push(format!("PublicKey = {}", self.host_public));
        if host.is_empty() {
            lines.push("Endpoint =".into());
        } else {
            lines.push(format!("Endpoint = {host}:{}", settings.port));
        }
        lines.push(format!("AllowedIPs = {allowed}"));
        lines.push(format!("PersistentKeepalive = {}", settings.keepalive));
        lines.join("\n") + "\n"
    }

    /// Write the host file plus one `peer-<name>.conf` per person.
    pub fn write_configs(&self, settings: &Settings, endpoint: &str) -> Vec<(Peer, PathBuf)> {
        let dir = paths::config_dir();
        let _ = paths::ensure_config_dir();
        let mut out = Vec::new();
        let host_path = dir.join(format!("{}.conf", settings.interface));
        let _ = paths::secure_write(&host_path, &self.host_conf_text(settings));
        for peer in self.enabled_peers() {
            let safe: String = peer
                .name
                .chars()
                .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_')
                .collect();
            let safe = if safe.is_empty() {
                peer.id.clone()
            } else {
                safe
            };
            let peer_path = dir.join(format!("peer-{safe}.conf"));
            let _ = paths::secure_write(
                &peer_path,
                &self.peer_conf_text(settings, peer, endpoint, None),
            );
            out.push((peer.clone(), peer_path));
        }
        out
    }
}

/// What one person's app puts in AllowedIPs.
pub fn peer_allowed_ips(settings: &Settings, _peer: &Peer, route_all: Option<bool>) -> String {
    let route_all = route_all.unwrap_or(settings.route_all);
    if route_all {
        return "0.0.0.0/0".into();
    }
    let mut items = vec![settings.subnet.clone()];
    if settings.share_lan {
        let lan = settings.lan_cidr();
        if !lan.is_empty() && !items.contains(&lan) {
            items.push(lan);
        }
    }
    items.join(", ")
}

pub fn refresh_endpoint(settings: &Settings, state: &mut State, log: impl Fn(&str)) -> bool {
    let _ = settings;
    let public = netinfo::public_address("", 6);
    if !public.ip.is_empty() && public.error.is_empty() {
        let changed = state.note_endpoint(&public.ip);
        if changed {
            state.save();
            log(&format!("Public address is now {}", public.ip));
        }
        changed
    } else {
        false
    }
}
