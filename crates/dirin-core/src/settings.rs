//! User settings: a safe-to-share ini plus a private secrets file.

use serde::{Deserialize, Serialize};

use crate::ini::Ini;
use crate::paths;

pub const DEFAULT_INTERFACE: &str = "dirin0";

pub fn interface_is_owned(name: &str) -> bool {
    let candidate = name.trim();
    !candidate.is_empty()
        && candidate.len() <= 15
        && candidate
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !candidate.eq_ignore_ascii_case("wg0")
}

pub fn safe_interface(name: &str) -> String {
    if interface_is_owned(name) {
        name.trim().to_string()
    } else {
        DEFAULT_INTERFACE.to_string()
    }
}

pub fn require_owned_interface(name: &str) -> Result<String, String> {
    let candidate = name.trim();
    if interface_is_owned(candidate) {
        Ok(candidate.to_string())
    } else {
        Err(format!(
            "“{}” is not an interface Dirin created. Dirin only touches its own tunnel and never wg0.",
            if candidate.is_empty() { "—" } else { candidate }
        ))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub interface: String,
    pub port: u16,
    pub subnet: String,
    pub host_ip: String,
    pub mtu: u16,
    pub keepalive: u16,
    pub share_lan: bool,
    pub route_all: bool,
    pub dns: String,
    pub host_enabled: bool,
    pub router_address: String,
    pub router_username: String,
    pub router_wan_interface: String,
    pub manage_router: bool,
    pub interval: u32,
    pub peer_name: String,
    pub messenger_enabled: bool,
    pub messenger_port: u16,
    pub messenger_notify: bool,
    pub language: String,
    pub theme: String,
    #[serde(skip)]
    pub router_password: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            interface: DEFAULT_INTERFACE.into(),
            port: 51820,
            subnet: "10.8.0.0/24".into(),
            host_ip: "10.8.0.1".into(),
            mtu: 1380,
            keepalive: 25,
            share_lan: true,
            route_all: false,
            dns: String::new(),
            host_enabled: false,
            router_address: "192.168.1.1".into(),
            router_username: "admin".into(),
            router_wan_interface: "auto".into(),
            manage_router: true,
            interval: 60,
            peer_name: String::new(),
            messenger_enabled: true,
            messenger_port: 51821,
            messenger_notify: true,
            language: "en".into(),
            theme: "system".into(),
            router_password: String::new(),
        }
    }
}

fn flag(value: &str) -> bool {
    matches!(
        value.trim().to_lowercase().as_str(),
        "1" | "yes" | "true" | "on" | "بله"
    )
}

impl Settings {
    pub fn load() -> Self {
        let ini = Ini::load(&paths::settings_file());
        let mut s = Settings::default();
        s.interface = safe_interface(&ini.get("tunnel", "interface", DEFAULT_INTERFACE));
        s.port = ini.get_int("tunnel", "port", 51820).clamp(1, 65535) as u16;
        s.subnet = ini.get("tunnel", "subnet", &s.subnet);
        s.host_ip = ini.get("tunnel", "host_ip", &s.host_ip);
        s.mtu = ini.get_int("tunnel", "mtu", 1380).clamp(576, 65535) as u16;
        s.keepalive = ini.get_int("tunnel", "keepalive", 25).clamp(0, 65535) as u16;
        s.share_lan = flag(&ini.get("access", "share_lan", "yes"));
        s.route_all = flag(&ini.get("access", "route_all", "no"));
        s.dns = ini.get("access", "dns", "");
        s.host_enabled = flag(&ini.get("host", "enabled", "no"));
        s.router_address = ini.get("router", "address", &s.router_address);
        s.router_username = ini.get("router", "username", &s.router_username);
        s.router_wan_interface = ini.get("router", "wan_interface", &s.router_wan_interface);
        s.manage_router = flag(&ini.get("router", "manage", "yes"));
        s.interval = ini.get_int("watch", "interval", 60).max(15) as u32;
        s.peer_name = ini.get("peer", "name", "");
        s.messenger_enabled = flag(&ini.get("messenger", "enabled", "yes"));
        s.messenger_port = ini
            .get_int("messenger", "port", 51821)
            .clamp(1024, 65535) as u16;
        s.messenger_notify = flag(&ini.get("messenger", "notify", "yes"));
        s.language = ini.get("ui", "language", "en");
        s.theme = ini.get("ui", "theme", "system");
        s.router_password = Ini::load(&paths::secrets_file()).get("router", "password", "");
        s
    }

    pub fn save(&self) {
        let mut ini = Ini::load(&paths::settings_file());
        ini.update(
            "tunnel",
            &[
                ("interface", self.interface.clone()),
                ("port", self.port.to_string()),
                ("subnet", self.subnet.clone()),
                ("host_ip", self.host_ip.clone()),
                ("mtu", self.mtu.to_string()),
                ("keepalive", self.keepalive.to_string()),
            ],
        );
        ini.update(
            "access",
            &[
                ("share_lan", if self.share_lan { "yes" } else { "no" }.into()),
                ("route_all", if self.route_all { "yes" } else { "no" }.into()),
                ("dns", self.dns.clone()),
            ],
        );
        ini.update(
            "host",
            &[("enabled", if self.host_enabled { "yes" } else { "no" }.into())],
        );
        ini.update(
            "router",
            &[
                ("address", self.router_address.clone()),
                ("username", self.router_username.clone()),
                ("wan_interface", self.router_wan_interface.clone()),
                ("manage", if self.manage_router { "yes" } else { "no" }.into()),
            ],
        );
        ini.update("watch", &[("interval", self.interval.to_string())]);
        ini.update("peer", &[("name", self.peer_name.clone())]);
        ini.update(
            "messenger",
            &[
                (
                    "enabled",
                    if self.messenger_enabled { "yes" } else { "no" }.into(),
                ),
                ("port", self.messenger_port.to_string()),
                (
                    "notify",
                    if self.messenger_notify { "yes" } else { "no" }.into(),
                ),
            ],
        );
        ini.update(
            "ui",
            &[
                ("language", self.language.clone()),
                ("theme", self.theme.clone()),
            ],
        );
        let _ = paths::ensure_config_dir();
        let _ = ini.save(&paths::settings_file());

        let mut secrets = Ini::load(&paths::secrets_file());
        if !self.router_password.is_empty() {
            secrets.set("router", "password", &self.router_password);
            let _ = secrets.save(&paths::secrets_file());
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(
                    paths::secrets_file(),
                    std::fs::Permissions::from_mode(0o600),
                );
            }
        } else if !secrets.get("router", "password", "").is_empty() {
            secrets.set("router", "password", "");
            let _ = secrets.save(&paths::secrets_file());
        }
    }

    pub fn prefix(&self) -> u8 {
        self.subnet
            .split_once('/')
            .and_then(|(_, tail)| tail.trim().parse::<u8>().ok())
            .unwrap_or(24)
    }

    pub fn host_cidr(&self) -> String {
        format!("{}/{}", self.host_ip, self.prefix())
    }

    pub fn lan_cidr(&self) -> String {
        let local = crate::netinfo::local_net_cached();
        if local.ip.is_empty() {
            return String::new();
        }
        let parts: Vec<&str> = local.ip.split('.').collect();
        if parts.len() == 4 {
            format!("{}.{}.{}.0/24", parts[0], parts[1], parts[2])
        } else {
            String::new()
        }
    }
}
