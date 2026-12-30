//! Why can (or can't) the other person reach this machine?

use serde::{Deserialize, Serialize};

use crate::engine::Snapshot;
use crate::settings::Settings;
use crate::state::State;

pub const OK: &str = "ok";
pub const WARN: &str = "warn";
pub const BAD: &str = "bad";
pub const UNKNOWN: &str = "unknown";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Check {
    pub key: String,
    pub title: String,
    pub detail: String,
    pub level: String,
    pub hint: String,
    pub state: String,
}

impl Check {
    fn new(key: &str, title: &str, detail: impl Into<String>, level: &str, hint: &str) -> Self {
        Check {
            key: key.into(),
            title: title.into(),
            detail: detail.into(),
            level: level.into(),
            hint: hint.into(),
            state: String::new(),
        }
    }
    pub fn ok(&self) -> bool {
        self.level == OK
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PortInfo {
    pub tried: bool,
    pub opened: bool,
    pub method: String,
    pub router: String,
    pub reason: String,
    pub detail: String,
    pub steps: Vec<String>,
}

fn port_check(info: &PortInfo) -> Check {
    if !info.tried {
        return Check::new(
            "port",
            "Port on the router",
            "not checked yet",
            UNKNOWN,
            "Press “Open the port” below",
        );
    }
    if info.opened {
        return Check::new(
            "port",
            "Port on the router",
            format!(
                "opened ({})",
                if info.method.is_empty() {
                    "Automatic"
                } else {
                    &info.method
                }
            ),
            OK,
            "",
        );
    }
    let mut check = Check::new(
        "port",
        "Port on the router",
        if info.reason.is_empty() {
            "The router refused".to_string()
        } else {
            info.reason.clone()
        },
        BAD,
        "See the guide below, or forward the port in the router panel yourself",
    );
    check.state = info.router.clone();
    check
}

pub fn checks(
    settings: &Settings,
    state: &State,
    snap: &Snapshot,
    port: &PortInfo,
) -> Vec<Check> {
    let mut items: Vec<Check> = Vec::new();
    if !state.complete() {
        items.push(Check::new(
            "keys",
            "Tunnel keys",
            "are not created yet",
            BAD,
            "Press Start hosting once",
        ));
    } else {
        items.push(Check::new("keys", "Tunnel keys", "are ready", OK, ""));
    }
    if snap.tunnel_up {
        if snap.peer_online() {
            let mut c = Check::new(
                "tunnel",
                "Tunnel",
                "is up and your friend is connected",
                OK,
                "",
            );
            c.state = "peer_online".into();
            items.push(c);
        } else {
            let mut c = Check::new("tunnel", "Tunnel", "is up, waiting for your friend", OK, "");
            c.state = "waiting".into();
            items.push(c);
        }
    } else {
        let mut c = Check::new(
            "tunnel",
            "Tunnel",
            "Tunnel is not running",
            WARN,
            "Start hosting turns the tunnel on",
        );
        c.state = "down".into();
        items.push(c);
    }

    let public = &snap.public;
    if !public.error.is_empty() && public.ip.is_empty() {
        items.push(Check::new(
            "public",
            "Internet address",
            "was not found",
            BAD,
            "Check your internet; without a public IP there is no way in for your friend",
        ));
    } else if snap.cgnat {
        items.push(Check::new(
            "public",
            "Internet address",
            format!("{} belongs to your provider, not to your home", public.ip),
            BAD,
            "This kind of connection (CGNAT) does not allow incoming connections",
        ));
    } else if !public.ip.is_empty() {
        let extra = if public.agree() >= 2 {
            ""
        } else {
            " (sources disagree)"
        };
        items.push(Check::new(
            "public",
            "Internet address",
            format!("{}{}", public.ip, extra),
            if public.agree() >= 2 { OK } else { WARN },
            "",
        ));
    } else {
        items.push(Check::new(
            "public",
            "Internet address",
            "still checking",
            UNKNOWN,
            "",
        ));
    }

    items.push(port_check(port));

    match &snap.root {
        None => items.push(Check::new(
            "firewall",
            "System firewall",
            "not checked without administrator access",
            UNKNOWN,
            "Start hosting sets it up",
        )),
        Some(root) => {
            if root.firewall.is_empty() {
                items.push(Check::new(
                    "firewall",
                    "System firewall",
                    "no firewall manager found",
                    WARN,
                    "",
                ));
            } else if root.firewall_ttl {
                items.push(Check::new(
                    "firewall",
                    "System firewall",
                    format!("{}: port is open", root.firewall),
                    OK,
                    "",
                ));
            } else {
                items.push(Check::new(
                    "firewall",
                    "System firewall",
                    format!("{}: port is closed", root.firewall),
                    WARN,
                    "Start hosting opens it",
                ));
            }
        }
    }

    if settings.share_lan {
        if !snap.lan_cidr.is_empty() {
            items.push(Check::new(
                "lan",
                "Home network",
                format!("shared with your friend: {}", snap.lan_cidr),
                OK,
                "",
            ));
        } else {
            items.push(Check::new(
                "lan",
                "Home network",
                "network address not found",
                WARN,
                "Check the Wi-Fi or cable connection",
            ));
        }
    }

    items.sort_by_key(|item| match item.level.as_str() {
        BAD => 0,
        WARN => 1,
        UNKNOWN => 2,
        _ => 3,
    });
    items
}

pub fn headline(items: &[Check]) -> (String, String) {
    if let Some(bad) = items.iter().find(|c| c.level == BAD) {
        return (
            "Hosting is not possible right now".into(),
            bad.detail.clone(),
        );
    }
    if items.iter().any(|c| c.level == UNKNOWN) {
        return (
            "A few things were not checked".into(),
            "Run the check once to be sure".into(),
        );
    }
    let Some(tunnel) = items.iter().find(|c| c.key == "tunnel") else {
        return ("Preparing…".into(), String::new());
    };
    if tunnel.state == "peer_online" {
        return ("Your friend is connected".into(), "The tunnel is up".into());
    }
    (
        "Everything is ready".into(),
        "Send the share code to your friend".into(),
    )
}

pub fn summary(items: &[Check]) -> (usize, usize, usize) {
    let ok = items.iter().filter(|c| c.level == OK).count();
    let warn = items.iter().filter(|c| c.level == WARN).count();
    let bad = items.iter().filter(|c| c.level == BAD).count();
    (ok, warn, bad)
}
