//! Automatic modem setup: open the port and keep the reservation.
//!
//! Two independent routes, tried in this order:
//! 1. UPnP IGD (and NAT-PMP as its small sibling).
//! 2. Router identification for a plain human-readable guide.
//!
//! Every function is read-only unless it says `open_port` / `open_upnp`.

use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::netinfo;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PortResult {
    pub ok: bool,
    pub method: String,
    pub router: String,
    #[serde(default)]
    pub brand: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub login: String,
    pub external_ip: String,
    pub reason: String,
    pub detail: String,
    pub steps: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct IgdDevice {
    pub location: String,
    pub service: String,
    pub control: String,
    pub model: String,
}

impl IgdDevice {
    pub fn summary(&self) -> String {
        if !self.model.is_empty() {
            return self.model.clone();
        }
        url_host(&self.location).unwrap_or_else(|| "?".into())
    }
    pub fn host(&self) -> String {
        url_host(&self.location).unwrap_or_default()
    }
}

fn url_host(url: &str) -> Option<String> {
    let rest = url.split_once("://")?.1;
    let authority = rest.split('/').next().unwrap_or("");
    let host = authority.split(':').next().unwrap_or("");
    if host.is_empty() {
        None
    } else {
        Some(host.to_string())
    }
}

fn url_authority(url: &str) -> Option<String> {
    let rest = url.split_once("://")?.1;
    Some(rest.split('/').next().unwrap_or("").to_string())
}

fn resolve_url(base: &str, control: &str) -> String {
    if control.starts_with("http://") || control.starts_with("https://") {
        return control.to_string();
    }
    let Some(scheme) = base.split_once("://").map(|(s, _)| s) else {
        return control.to_string();
    };
    let Some(authority) = url_authority(base) else {
        return control.to_string();
    };
    if control.starts_with('/') {
        return format!("{scheme}://{authority}{control}");
    }
    let base_path = base.split_once("://").map(|(_, r)| r).unwrap_or("");
    let dir = base_path.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
    format!("{scheme}://{authority}{dir}/{control}")
}

const IGD_SEARCH: &str = "M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 3\r\nST: urn:schemas-upnp-org:device:InternetGatewayDevice:1\r\n\r\n";

fn ssdp(timeout: f64) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let Ok(sock) = UdpSocket::bind("0.0.0.0:0") else {
        return found;
    };
    let _ = sock.set_multicast_ttl_v4(2);
    let _ = sock.set_read_timeout(Some(Duration::from_millis(400)));
    let _ = sock.send_to(IGD_SEARCH.as_bytes(), "239.255.255.250:1900");
    let deadline = Instant::now() + Duration::from_secs_f64(timeout);
    let mut buf = [0u8; 65535];
    while Instant::now() < deadline {
        match sock.recv_from(&mut buf) {
            Ok((size, _)) => {
                let text = String::from_utf8_lossy(&buf[..size]);
                for line in text.lines() {
                    let lower = line.to_lowercase();
                    if lower.starts_with("location:") {
                        let url = line.split_once(':').map(|(_, v)| v.trim()).unwrap_or("");
                        if !url.is_empty() && !found.iter().any(|x| x == url) {
                            found.push(url.to_string());
                        }
                    }
                }
            }
            Err(_) => {
                // Keep trying until the deadline; timeout errors are expected.
                if Instant::now() >= deadline {
                    break;
                }
            }
        }
    }
    found
}

fn tag(text: &str, name: &str) -> String {
    let lower = text.to_lowercase();
    let needle = name.to_lowercase();
    let mut search_from = 0usize;
    while let Some(pos) = lower[search_from..].find(&format!("<{needle}")) {
        let start = search_from + pos;
        let after = &text[start..];
        let Some(open_end) = after.find('>') else {
            break;
        };
        let content_start = start + open_end + 1;
        let closing = format!("</{}>", needle);
        if let Some(end_rel) = lower[content_start..].find(&closing) {
            return text[content_start..content_start + end_rel]
                .trim()
                .to_string();
        }
        search_from = content_start;
    }
    // Namespaced tag like <u:NewExternalIPAddress>
    let mut search_from = 0usize;
    while let Some(rel) = lower[search_from..].find(&format!(":{needle}")) {
        let start = search_from + rel;
        let Some(open_end) = lower[start..].find('>') else {
            break;
        };
        let content_start = start + open_end + 1;
        let closing = format!(":{needle}>");
        if let Some(end_rel) = lower[content_start..].find(&closing) {
            let chunk = &text[content_start..content_start + end_rel];
            if let Some(stripped) = chunk.strip_suffix("</u") {
                return stripped.trim().to_string();
            }
            // Find the last '<' before closing tag
            if let Some(tag_start) = chunk.rfind("</") {
                return chunk[..tag_start].trim().to_string();
            }
        }
        search_from = content_start;
    }
    String::new()
}

fn describe(location: &str, timeout: u64) -> Option<IgdDevice> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(timeout))
        .try_proxy_from_env(false)
        .build();
    let text = agent.get(location).call().ok()?.into_string().ok()?;
    let mut model = String::new();
    for line in text.lines() {
        if line.contains("modelName") {
            let chunk = line.split_once("modelName").map(|(_, v)| v).unwrap_or("");
            let value = chunk
                .trim_start_matches(['>', ':'])
                .split('<')
                .next()
                .unwrap_or("")
                .trim();
            if !value.is_empty() {
                model = value.to_string();
                break;
            }
        }
    }
    // Look at every <service>...</service> block.
    let mut rest = text.as_str();
    while let Some(start) = rest.find("<service") {
        let block = &rest[start..];
        let Some(end) = block.find("</service>") else {
            break;
        };
        let service = &block[..end];
        let stype = extract_xml_tag(service, "serviceType");
        let control = extract_xml_tag(service, "controlURL");
        if (stype.contains("WANIPConnection") || stype.contains("WANPPPConnection"))
            && !control.is_empty()
        {
            return Some(IgdDevice {
                location: location.to_string(),
                service: stype,
                control: resolve_url(location, &control),
                model,
            });
        }
        rest = &block[end + "</service>".len()..];
    }
    None
}

fn extract_xml_tag(text: &str, name: &str) -> String {
    let mut search = 0usize;
    let lower = text.to_lowercase();
    let needle = name.to_lowercase();
    while let Some(pos) = lower[search..].find(&format!("<{needle}")) {
        let start = search + pos;
        let Some(open_end) = text[start..].find('>') else {
            break;
        };
        let content_start = start + open_end + 1;
        let closing = format!("</{needle}>");
        if let Some(end_rel) = lower[content_start..].find(&closing) {
            return text[content_start..content_start + end_rel]
                .trim()
                .to_string();
        }
        search = content_start;
    }
    // Namespaced tag
    let mut search = 0usize;
    while let Some(pos) = lower[search..].find(&format!(":{needle}")) {
        let start = search + pos;
        let Some(open_end) = text[start..].find('>') else {
            break;
        };
        let content_start = start + open_end + 1;
        let closing = format!(":{needle}>");
        if let Some(end_rel) = lower[content_start..].find(&closing) {
            let chunk = &text[content_start..content_start + end_rel];
            if let Some(tag_start) = chunk.rfind("</") {
                return chunk[..tag_start].trim().to_string();
            }
            return chunk.trim().to_string();
        }
        search = content_start;
    }
    String::new()
}

pub fn discover_igd(timeout: f64) -> Option<IgdDevice> {
    for location in ssdp(timeout) {
        if let Some(device) = describe(&location, 4) {
            return Some(device);
        }
    }
    None
}

fn soap(device: &IgdDevice, action: &str, body: &str, timeout: u64) -> (bool, String) {
    let envelope = format!(
        "<?xml version=\"1.0\"?><s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body><u:{action} xmlns:u=\"{service}\">{body}</u:{action}></s:Body></s:Envelope>",
        action = action,
        service = device.service,
        body = body
    );
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(timeout))
        .try_proxy_from_env(false)
        .build();
    match agent
        .post(&device.control)
        .set("Content-Type", "text/xml; charset=\"utf-8\"")
        .set("SOAPAction", &format!("\"{}#{}\"", device.service, action))
        .set("Connection", "close")
        .send_string(&envelope)
    {
        Ok(response) => {
            let text = response.into_string().unwrap_or_default();
            (true, text)
        }
        Err(ureq::Error::Status(_, response)) => {
            let text = response.into_string().unwrap_or_default();
            (false, text)
        }
        Err(err) => (false, err.to_string()),
    }
}

pub fn open_upnp(
    device: &IgdDevice,
    internal_ip: &str,
    port: u16,
    description: &str,
    lease: u32,
) -> PortResult {
    let mut result = PortResult {
        method: "upnp".into(),
        router: device.summary(),
        ..Default::default()
    };
    let (ok, text) = soap(device, "GetExternalIPAddress", "", 6);
    if ok {
        result.external_ip = tag(&text, "NewExternalIPAddress");
        result.steps.push(format!(
            "UPnP: router {}, external IP {}",
            device.summary(),
            if result.external_ip.is_empty() {
                "unknown"
            } else {
                &result.external_ip
            }
        ));
    }
    let body = format!(
        "<NewRemoteHost></NewRemoteHost><NewExternalPort>{port}</NewExternalPort><NewProtocol>UDP</NewProtocol><NewInternalPort>{port}</NewInternalPort><NewInternalClient>{internal_ip}</NewInternalClient><NewEnabled>1</NewEnabled><NewPortDescription>{description}</NewPortDescription><NewLeaseDuration>{lease}</NewLeaseDuration>"
    );
    let (ok, text) = soap(device, "AddPortMapping", &body, 6);
    if !ok {
        result.detail = text.chars().take(300).collect();
        result.reason = if text.contains("ConflictInMappingEntry") || text.contains("718") {
            "The router already gave this port to another device".into()
        } else if text.contains("OnlyPermanentLeasesSupported") || text.contains("725") {
            "The router only accepts a permanent mapping".into()
        } else if text.contains("Authorization") || text.contains("401") {
            "The router wants a username for UPnP".into()
        } else {
            "The router refused UPnP".into()
        };
        return result;
    }
    let check = format!(
        "<NewRemoteHost></NewRemoteHost><NewExternalPort>{port}</NewExternalPort><NewProtocol>UDP</NewProtocol>"
    );
    let (verified, verify_text) = soap(device, "GetSpecificPortMappingEntry", &check, 6);
    if verified {
        let internal = tag(&verify_text, "NewInternalClient");
        if !internal.is_empty() && internal != internal_ip {
            result.reason = "The router mapped this port to a different device".into();
            result.detail = verify_text.chars().take(300).collect();
            return result;
        }
    }
    result.ok = true;
    result.steps.push(format!(
        "Port {port}/udp was opened with UPnP on {}",
        device.summary()
    ));
    result
}

pub fn close_upnp(device: &IgdDevice, port: u16) -> bool {
    let body = format!(
        "<NewRemoteHost></NewRemoteHost><NewExternalPort>{port}</NewExternalPort><NewProtocol>UDP</NewProtocol>"
    );
    let (ok, _) = soap(device, "DeletePortMapping", &body, 6);
    ok
}

fn natpmp_request(payload: &[u8], gateway: &str, timeout: f64) -> Option<Vec<u8>> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.set_read_timeout(Some(Duration::from_secs_f64(timeout)))
        .ok()?;
    let addr: SocketAddr = format!("{gateway}:5351").parse().ok()?;
    sock.send_to(payload, addr).ok()?;
    let mut buf = [0u8; 512];
    let (size, _) = sock.recv_from(&mut buf).ok()?;
    Some(buf[..size].to_vec())
}

pub fn open_natpmp(port: u16, gateway: &str) -> PortResult {
    let mut result = PortResult {
        method: "natpmp".into(),
        router: gateway.to_string(),
        ..Default::default()
    };
    let Some(external) = natpmp_request(&[0, 0], gateway, 2.0) else {
        result.reason = "The router has no NAT-PMP".into();
        return result;
    };
    if external.len() < 12 || external[1] != 128 {
        result.reason = "The router has no NAT-PMP".into();
        return result;
    }
    result.external_ip = format!(
        "{}.{}.{}.{}",
        external[8], external[9], external[10], external[11]
    );
    let mut request = vec![0u8, 2, 0, 0];
    request.extend_from_slice(&port.to_be_bytes());
    request.extend_from_slice(&port.to_be_bytes());
    request.extend_from_slice(&7200u32.to_be_bytes());
    let Some(reply) = natpmp_request(&request, gateway, 2.0) else {
        result.reason = "The router rejected the NAT-PMP request".into();
        return result;
    };
    if reply.len() < 16 || reply[1] != 130 {
        result.reason = "The router rejected the NAT-PMP request".into();
        return result;
    }
    let returned = u16::from_be_bytes([reply[8], reply[9]]);
    if returned != port {
        result.reason = "The router gave a different port".into();
        return result;
    }
    result.ok = true;
    result
        .steps
        .push(format!("Port {port}/udp was opened with NAT-PMP"));
    result
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RouterGuess {
    pub address: String,
    pub brand: String,
    pub model: String,
    pub login: String,
}

const VENDORS: &[&str] = &[
    "tplink", "asus", "netgear", "mikrotik", "huawei", "tp-link", "dlink", "linksys", "fritz",
    "archer", "deco", "xmi", "realtron",
];

fn auth_hint(html: &str) -> String {
    let blob = html.to_lowercase();
    if blob.contains("referer") && blob.contains("login") {
        return "referer-cookie".into();
    }
    if blob.contains("luci") || blob.contains("openwrt") {
        return "openwrt".into();
    }
    if blob.contains("basic-auth")
        || blob.contains("www-authenticate")
        || blob.contains("basic realm")
    {
        return "basic".into();
    }
    if blob.contains("weblogin") || blob.contains("form") {
        return "form".into();
    }
    "unknown".into()
}

pub fn probe_router(address: &str, timeout: u64) -> RouterGuess {
    let mut guess = RouterGuess {
        address: address.to_string(),
        ..Default::default()
    };
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(timeout))
        .try_proxy_from_env(false)
        .build();
    for scheme in ["http", "https"] {
        let url = format!("{scheme}://{address}/");
        let (server, www_auth, html) = match agent.get(&url).call() {
            Ok(response) => (
                response.header("Server").unwrap_or("").to_string(),
                response
                    .header("WWW-Authenticate")
                    .unwrap_or("")
                    .to_string(),
                response.into_string().unwrap_or_default(),
            ),
            Err(ureq::Error::Status(_, response)) => (
                response.header("Server").unwrap_or("").to_string(),
                response
                    .header("WWW-Authenticate")
                    .unwrap_or("")
                    .to_string(),
                response.into_string().unwrap_or_default(),
            ),
            Err(_) => continue,
        };
        let blob = format!("{html} {server} {www_auth}").to_lowercase();
        for brand in VENDORS {
            if blob.contains(brand) {
                guess.brand = brand.replace("tp-link", "tplink");
                break;
            }
        }
        let lower = html.to_lowercase();
        if let Some(start) = lower.find("<title>") {
            let after = &html[start + 7..];
            if let Some(end) = after.to_lowercase().find("</title>") {
                let title = after[..end].trim().chars().take(40).collect::<String>();
                let title_lower = title.to_lowercase();
                if !title_lower.contains("authorization")
                    && !title_lower.contains("login")
                    && !title_lower.contains("error")
                    && !title_lower.contains("401")
                {
                    guess.model = title;
                }
            }
        }
        if guess.model.is_empty() && !server.is_empty() {
            guess.model = server.chars().take(40).collect();
        }
        guess.login = auth_hint(&format!("{html} {www_auth}"));
        if !guess.brand.is_empty() || !html.is_empty() || !server.is_empty() {
            return guess;
        }
    }
    guess
}

/// The one-click "Open the port automatically" action.
pub fn open_port(port: u16) -> PortResult {
    let local = netinfo::local_net();
    if let Some(device) = discover_igd(2.5) {
        return open_upnp(&device, &local.ip, port, "Dirin tunnel", 0);
    }
    if !local.gateway.is_empty() {
        let opened = open_natpmp(port, &local.gateway);
        if opened.ok {
            return opened;
        }
        let guess = probe_router(&local.gateway, 4);
        let name = if !guess.model.is_empty() {
            guess.model.clone()
        } else if !guess.brand.is_empty() {
            guess.brand.clone()
        } else {
            local.gateway.clone()
        };
        let mut result = opened;
        result.router = name.clone();
        result.brand = guess.brand.clone();
        result.model = guess.model.clone();
        result.login = guess.login.clone();
        result.reason =
            format!("The router {name} has neither UPnP nor NAT-PMP; forward the port by hand");
        return result;
    }
    PortResult {
        reason: "No network gateway found".into(),
        ..Default::default()
    }
}

/// Keep an UPnP mapping alive (routers drop leases). Returns the mapping result.
pub fn renew_mapping(port: u16) -> PortResult {
    open_port(port)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RouterCheck {
    pub checked: bool,
    pub upnp: bool,
    pub natpmp: bool,
    pub mapped: Option<bool>,
    pub mapped_to: String,
    pub external_ip: String,
    pub public_ip: String,
    pub double_nat: bool,
    pub message: String,
}

fn natpmp_external_ip(gateway: &str) -> String {
    if gateway.is_empty() {
        return String::new();
    }
    let Some(reply) = natpmp_request(&[0, 0], gateway, 1.5) else {
        return String::new();
    };
    if reply.len() < 12 || reply[1] != 128 {
        return String::new();
    }
    format!("{}.{}.{}.{}", reply[8], reply[9], reply[10], reply[11])
}

/// Verify the router configuration without changing it. UPnP can report
/// whether the UDP port is already mapped to this computer and whether the
/// router's WAN address matches the public IP; NAT-PMP only exposes the WAN IP.
pub fn check_router_config(port: u16, public_ip: &str) -> RouterCheck {
    let local = netinfo::local_net();
    let mut out = RouterCheck {
        public_ip: public_ip.to_string(),
        ..Default::default()
    };
    if let Some(device) = discover_igd(2.0) {
        out.checked = true;
        out.upnp = true;
        let (ok_ip, ip_text) = soap(&device, "GetExternalIPAddress", "", 5);
        if ok_ip {
            out.external_ip = tag(&ip_text, "NewExternalIPAddress");
        }
        let body = format!(
            "<NewRemoteHost></NewRemoteHost><NewExternalPort>{port}</NewExternalPort><NewProtocol>UDP</NewProtocol>"
        );
        let (ok, text) = soap(&device, "GetSpecificPortMappingEntry", &body, 5);
        if ok {
            let internal = tag(&text, "NewInternalClient");
            out.mapped_to = internal.clone();
            out.mapped = Some(!internal.is_empty() && internal == local.ip);
        } else if text.contains("714") || text.contains("NoSuchEntryInArray") {
            out.mapped = Some(false);
        } else {
            out.mapped = None;
        }
    } else if !local.gateway.is_empty() {
        let ext = natpmp_external_ip(&local.gateway);
        if !ext.is_empty() {
            out.natpmp = true;
            out.external_ip = ext;
        }
    }
    if !out.external_ip.is_empty() && !public_ip.is_empty() && out.external_ip != public_ip {
        out.double_nat = true;
    }
    out.message = if out.upnp {
        match out.mapped {
            Some(true) => format!("UPnP reports UDP {port} is forwarded to this computer"),
            Some(false) if !out.mapped_to.is_empty() => {
                format!(
                    "UPnP reports UDP {port} is mapped to {ip}, not this computer",
                    ip = out.mapped_to
                )
            }
            Some(false) => format!("UPnP reports UDP {port} is not forwarded yet"),
            None => "UPnP answered, but the port mapping could not be read".into(),
        }
    } else if out.natpmp {
        "NAT-PMP is available, but it cannot read the existing mapping. Test with a guest connection.".into()
    } else {
        "This router does not expose UPnP or NAT-PMP, so Dirin cannot verify the rule automatically. Use the router status page and a guest connection test.".into()
    };
    if out.double_nat {
        out.message.push_str(&format!(
            " Also, the router's external address ({}) differs from the public IP ({}): this is double NAT/CGNAT, so forwarding on this router alone may not be enough.",
            out.external_ip, out.public_ip
        ));
    }
    out
}

/// Official vendor documentation used by the manual guide. Only verified
/// sources are listed; unknown brands fall back to a generic guide.
pub fn guide_sources(brand: &str) -> Vec<(&'static str, &'static str)> {
    match brand.to_lowercase().as_str() {
        "tplink" => vec![(
            "TP-Link: How to set up port forwarding",
            "https://www.tp-link.com/us/support/faq/1379/",
        )],
        "asus" => vec![(
            "ASUS: Virtual Server / Port Forwarding",
            "https://www.asus.com/support/faq/1037906/",
        )],
        "huawei" => vec![(
            "Huawei: How do I configure port mapping rules",
            "https://consumer.huawei.com/en/support/content/en-us15806329/",
        )],
        "netgear" => vec![(
            "NETGEAR: Port forwarding to a local server",
            "https://kb.netgear.com/24289/How-do-I-set-up-port-forwarding-to-a-local-server-on-my-NETGEAR-router",
        )],
        "dlink" => vec![(
            "D-Link: Port Forwarding / Virtual Server",
            "https://www.dlink.com/en/support/faq/modems/dsl-modems/dsl-series/how-do-i-setup-port-forwarding-or-virtual-server-on-the-dsl-g624t",
        )],
        "mikrotik" => vec![(
            "MikroTik RouterOS: NAT / destination NAT",
            "https://manual.mikrotik.com/docs/firewall-and-quality-of-service/firewall/nat/",
        )],
        "fritz" => vec![(
            "FRITZ!Box: Setting up port sharing",
            "https://fritz.com/en/apps/knowledge-base/fritz-box-7530/34_setting-up-port-sharing-in-the-fritz-box",
        )],
        _ => vec![(
            "Port forwarding guide (generic)",
            "https://portforward.com/how-to-port-forward/",
        )],
    }
}

/// Human-readable router guide steps for a given port and local address.
pub fn guide_steps(address: &str, port: u16, ip: &str) -> Vec<String> {
    vec![
        format!("Open {address} in a browser and sign in."),
        "Find the Port Forwarding or Virtual Server page.".into(),
        format!("Add a rule: external port {port}, internal port {port}, protocol UDP."),
        format!("Point it at {ip}, this computer."),
        "Save, then press Refresh here.".into(),
    ]
}

pub fn local_ipv4_or_empty() -> Ipv4Addr {
    netinfo::local_net()
        .ip
        .parse()
        .unwrap_or(Ipv4Addr::UNSPECIFIED)
}
