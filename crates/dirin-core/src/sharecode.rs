//! Share codes: D1 (address only) and D2 (whole profile).
//!
//! The byte layout and signature match `dirin/sharecode.py` from 1.0.x so
//! existing codes keep working.

use std::fmt;
use std::net::Ipv4Addr;
use std::str::FromStr;

use base64::engine::general_purpose::STANDARD as B64;
use base64::engine::general_purpose::STANDARD_NO_PAD;
use base64::Engine;
use hmac::{Hmac, Mac};
use num_bigint::BigUint;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

type HmacSha256 = Hmac<Sha256>;

const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
pub const PREFIX: &str = "D1";
pub const PROFILE_PREFIX: &str = "D2";
pub const PROFILE_VERSION: u8 = 2;
pub const PROFILE_BODY: usize = 86;
const PROFILE_BYTES: usize = PROFILE_BODY + 5;
const PROFILE_CHARS: usize = (PROFILE_BYTES * 8 + 4) / 5;

#[derive(Debug, Clone)]
pub struct ShareCodeError(pub String);

impl fmt::Display for ShareCodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for ShareCodeError {}

impl From<ShareCodeError> for String {
    fn from(value: ShareCodeError) -> Self {
        value.0
    }
}

fn err(message: impl Into<String>) -> ShareCodeError {
    ShareCodeError(message.into())
}

fn mac_key(host_public_key: &str) -> Result<[u8; 32], ShareCodeError> {
    let key = host_public_key.trim();
    if key.is_empty() {
        return Err(err("The host public key is needed to build a code"));
    }
    let mut hasher = Sha256::new();
    hasher.update(b"dirin-share-v1|");
    hasher.update(key.as_bytes());
    Ok(hasher.finalize().into())
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut mac = HmacSha256::new_from_slice(key).expect("hmac accepts any key size");
    mac.update(data);
    mac.finalize().into_bytes().to_vec()
}

fn b32_value(ch: char) -> Option<u8> {
    let upper = ch.to_ascii_uppercase();
    match upper {
        'O' => Some(0),
        'I' => Some(1),
        'L' => Some(1),
        _ => ALPHABET.iter().position(|&b| b as char == upper).map(|i| i as u8),
    }
}

fn b32_encode(data: &[u8]) -> String {
    let chars = (data.len() * 8 + 4) / 5;
    let mut number = BigUint::from_bytes_be(data);
    let mask = BigUint::from(31u8);
    let mut out = Vec::with_capacity(chars);
    for _ in 0..chars {
        let index = (&number & &mask).to_bytes_be();
        let digit = *index.last().unwrap_or(&0) as usize;
        out.push(ALPHABET[digit.min(31)] as char);
        number >>= 5;
    }
    out.iter().rev().collect()
}

fn b32_decode(text: &str, size: usize) -> Result<Vec<u8>, ShareCodeError> {
    let mut number = BigUint::from(0u8);
    for ch in text.chars() {
        let Some(value) = b32_value(ch) else {
            return Err(err(format!("A wrong character was caught: {ch}")));
        };
        number = (number << 5) | BigUint::from(value);
    }
    let bytes = number.to_bytes_be();
    if bytes.len() > size {
        return Err(err("The code is too long; copy it again"));
    }
    let mut out = vec![0u8; size];
    out[size - bytes.len()..].copy_from_slice(&bytes);
    Ok(out)
}

fn parse_ipv4(text: &str) -> Result<Ipv4Addr, ShareCodeError> {
    Ipv4Addr::from_str(text.trim())
        .map_err(|_| err(format!("«{}» is not a valid IPv4 address", text)))
}

fn d1_body(endpoint: &str, port: u16) -> Result<[u8; 6], ShareCodeError> {
    if port == 0 {
        return Err(err("port out of range"));
    }
    let ip = parse_ipv4(endpoint)?;
    let mut body = [0u8; 6];
    body[..4].copy_from_slice(&ip.octets());
    body[4..].copy_from_slice(&port.to_be_bytes());
    Ok(body)
}

fn d1_sign(host_public_key: &str, body: &[u8], peers: usize) -> Result<[u8; 4], ShareCodeError> {
    let key = mac_key(host_public_key)?;
    let mut message = body.to_vec();
    message.push(peers.min(255) as u8);
    let mac = hmac_sha256(&key, &message);
    let mut out = [0u8; 4];
    out.copy_from_slice(&mac[..4]);
    Ok(out)
}

fn translate_digits(ch: char) -> char {
    match ch {
        '۰'..='۹' => char::from_u32(ch as u32 - 0x06F0 + b'0' as u32).unwrap_or(ch),
        '٠'..='٩' => char::from_u32(ch as u32 - 0x0660 + b'0' as u32).unwrap_or(ch),
        _ => ch,
    }
}

/// Upper case, Latin digits, no spaces or punctuation.
pub fn normalise(text: &str) -> String {
    text.chars()
        .map(translate_digits)
        .collect::<String>()
        .to_uppercase()
        .chars()
        .filter(|ch| !matches!(ch, '-' | '٪' | ' ' | '\n' | '\r' | '\t'))
        .collect::<String>()
        .trim()
        .to_string()
}

/// Turn `ip` (or `ip:port`) plus the tunnel port into an address-only code.
pub fn encode(endpoint: &str, port: u16, host_public_key: &str, peers: usize) -> Result<String, ShareCodeError> {
    let mut host = endpoint.trim().to_string();
    let mut port = port;
    if let Some((head, tail)) = host.rsplit_once(':') {
        if !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit()) {
            if let Ok(value) = tail.parse::<u16>() {
                if value > 0 {
                    host = head.to_string();
                    port = value;
                }
            }
        }
    }
    let body = d1_body(&host, port)?;
    let mac = d1_sign(host_public_key, &body, peers)?;
    let mut all = body.to_vec();
    all.extend_from_slice(&mac);
    let text = b32_encode(&all);
    let grouped = text
        .as_bytes()
        .chunks(4)
        .map(|chunk| std::str::from_utf8(chunk).unwrap_or(""))
        .collect::<Vec<_>>()
        .join("-");
    Ok(format!("{PREFIX}-{grouped}"))
}

/// Return (ip, port). Raises ShareCodeError with a reason a human can act on.
pub fn decode(code: &str, host_public_key: &str, peers: usize) -> Result<(String, u16), ShareCodeError> {
    let raw = normalise(code);
    if !raw.starts_with(PREFIX) {
        return Err(err("The code must start with D1"));
    }
    let payload = &raw[PREFIX.len()..];
    if payload.chars().count() != 16 {
        return Err(err(format!(
            "The code must be 16 characters (it has {})",
            payload.chars().count()
        )));
    }
    let data = b32_decode(payload, 10)?;
    let body = &data[..6];
    let mac = &data[6..];
    let expected = d1_sign(host_public_key, body, peers)?;
    if !constant_time_eq(mac, &expected) {
        return Err(err(
            "The code does not match this tunnel: mistyped or from another machine",
        ));
    }
    let ip = Ipv4Addr::new(body[0], body[1], body[2], body[3]);
    let port = u16::from_be_bytes([body[4], body[5]]);
    Ok((ip.to_string(), port))
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Everything a guest needs, carried inside one D2 code.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Profile {
    pub endpoint: String,
    pub port: u16,
    pub host_public: String,
    pub private: String,
    pub address: String,
    pub mtu: u16,
    pub lan: String,
    pub share_lan: bool,
    pub route_all: bool,
}

fn ipv4_u32(ip: Ipv4Addr) -> u32 {
    u32::from(ip)
}

fn mask_u32(prefix: u8) -> u32 {
    if prefix == 0 {
        0
    } else if prefix >= 32 {
        u32::MAX
    } else {
        u32::MAX << (32 - prefix)
    }
}

pub fn parse_cidr(value: &str) -> Result<(Ipv4Addr, u8), ShareCodeError> {
    let (head, tail) = value
        .trim()
        .split_once('/')
        .ok_or_else(|| err(format!("«{value}» is not a valid IPv4 network")))?;
    let ip = parse_ipv4(head)?;
    let prefix: u8 = tail
        .trim()
        .parse()
        .map_err(|_| err(format!("«{value}» is not a valid IPv4 network")))?;
    if prefix > 32 {
        return Err(err(format!("«{value}» is not a valid IPv4 network")));
    }
    Ok((ip, prefix))
}

fn network_address(ip: Ipv4Addr, prefix: u8) -> Ipv4Addr {
    Ipv4Addr::from(ipv4_u32(ip) & mask_u32(prefix))
}

fn format_network(ip: Ipv4Addr, prefix: u8) -> String {
    format!("{}/{}", network_address(ip, prefix), prefix)
}

fn network_or_zero(value: &str) -> ([u8; 4], u8) {
    if value.trim().is_empty() {
        return ([0, 0, 0, 0], 0);
    }
    let Ok((ip, prefix)) = parse_cidr(value) else {
        return ([0, 0, 0, 0], 0);
    };
    (network_address(ip, prefix).octets(), prefix)
}

impl Profile {
    pub fn allowed_ips(&self) -> String {
        if self.route_all {
            return "0.0.0.0/0".into();
        }
        let Ok((ip, prefix)) = parse_cidr(&self.address) else {
            return String::new();
        };
        let mut items = vec![format_network(ip, prefix)];
        if self.share_lan && !self.lan.trim().is_empty() && !items.contains(&self.lan) {
            items.push(self.lan.trim().to_string());
        }
        items.join(", ")
    }

    /// The wg-quick file built locally, never received from the host.
    pub fn conf_text(&self) -> String {
        let (ip, prefix) = parse_cidr(&self.address).unwrap_or((Ipv4Addr::UNSPECIFIED, 24));
        let network = network_address(ip, prefix);
        let host_ip = Ipv4Addr::from(ipv4_u32(network).wrapping_add(1));
        let lines = [
            "[Interface]".to_string(),
            "# Dirin: built from a code, no file needed".to_string(),
            format!("PrivateKey = {}", self.private),
            format!("Address = {}", self.address),
            format!("MTU = {}", self.mtu),
            String::new(),
            "[Peer]".to_string(),
            format!("# Dirin host {host_ip}"),
            format!("PublicKey = {}", self.host_public),
            format!("Endpoint = {}:{}", self.endpoint, self.port),
            format!("AllowedIPs = {}", self.allowed_ips()),
            "PersistentKeepalive = 25".to_string(),
        ];
        lines.join("\n") + "\n"
    }
}

fn raw_key(key: &str) -> Result<[u8; 32], ShareCodeError> {
    let raw = B64
        .decode(key.trim())
        .map_err(|_| err("That is not a WireGuard key"))?;
    if raw.len() != 32 {
        return Err(err("That is not a WireGuard key"));
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(&raw);
    Ok(out)
}

/// The whole-profile code, one string.
pub fn encode_profile(profile: &Profile) -> Result<String, ShareCodeError> {
    let endpoint = parse_ipv4(&profile.endpoint)?;
    if profile.port == 0 {
        return Err(err("port out of range"));
    }
    let (address_ip, address_prefix) = parse_cidr(&profile.address)?;
    let (lan_raw, lan_prefix) = network_or_zero(&profile.lan);
    let flags = (if profile.share_lan { 1u8 } else { 0 }) | (if profile.route_all { 2u8 } else { 0 });
    let host_raw = raw_key(&profile.host_public)?;
    let private_raw = raw_key(&profile.private)?;
    let mtu = profile.mtu.max(1280);
    let mut body = Vec::with_capacity(PROFILE_BODY);
    body.push(b'D');
    body.push(PROFILE_VERSION);
    body.extend_from_slice(&endpoint.octets());
    body.extend_from_slice(&profile.port.to_be_bytes());
    body.extend_from_slice(&address_ip.octets());
    body.push(address_prefix);
    body.extend_from_slice(&mtu.to_be_bytes());
    body.extend_from_slice(&host_raw);
    body.extend_from_slice(&private_raw);
    body.extend_from_slice(&lan_raw);
    body.push(lan_prefix);
    body.push(flags);
    body.push(0);
    if body.len() != PROFILE_BODY {
        return Err(err("The code could not be built"));
    }
    let mac = hmac_sha256(&host_raw, &body);
    let mut all = body;
    all.extend_from_slice(&mac[..5]);
    Ok(format!("{PROFILE_PREFIX}{}", b32_encode(&all)))
}

/// Read a whole-profile code and return the profile it carries.
pub fn decode_profile(code: &str) -> Result<Profile, ShareCodeError> {
    let raw = normalise(code);
    if !raw.starts_with(PROFILE_PREFIX) {
        return Err(err("This is not a profile code"));
    }
    let payload = &raw[PROFILE_PREFIX.len()..];
    if payload.chars().count() != PROFILE_CHARS {
        return Err(err(
            "The code is incomplete: copy the whole thing without a line break",
        ));
    }
    let data = b32_decode(payload, PROFILE_BYTES)?;
    let body = &data[..PROFILE_BODY];
    let mac = &data[PROFILE_BODY..];
    if body[0] != b'D' || body[1] != PROFILE_VERSION {
        return Err(err("This code was made by a different Dirin version"));
    }
    let host_raw = &body[15..47];
    let expected = hmac_sha256(host_raw, body);
    if !constant_time_eq(mac, &expected[..5]) {
        return Err(err(
            "The code does not match: mistyped, shortened or from another machine",
        ));
    }
    let endpoint = Ipv4Addr::new(body[2], body[3], body[4], body[5]).to_string();
    let port = u16::from_be_bytes([body[6], body[7]]);
    let address_ip = Ipv4Addr::new(body[8], body[9], body[10], body[11]);
    let address = format!("{address_ip}/{}", body[12]);
    let mtu_raw = u16::from_be_bytes([body[13], body[14]]);
    let mtu = if mtu_raw == 0 { 1380 } else { mtu_raw };
    let private = B64.encode(&body[47..79]);
    let lan_raw = [body[79], body[80], body[81], body[82]];
    let lan_prefix = body[83];
    let flags = body[84];
    let lan = if lan_prefix > 0 {
        format_network(Ipv4Addr::from(lan_raw), lan_prefix)
    } else {
        String::new()
    };
    Ok(Profile {
        endpoint,
        port,
        host_public: B64.encode(host_raw),
        private,
        address,
        mtu,
        lan,
        share_lan: flags & 1 != 0,
        route_all: flags & 2 != 0,
    })
}

pub fn looks_like_code(text: &str) -> bool {
    let value = text.trim().to_uppercase();
    let Some(rest) = value.strip_prefix(PREFIX) else {
        return false;
    };
    let mut count = 0usize;
    let mut last_was_sep = false;
    for ch in rest.chars() {
        if ch == '-' || ch.is_whitespace() {
            if last_was_sep {
                return false;
            }
            last_was_sep = true;
            continue;
        }
        if !ch.is_ascii_alphanumeric() {
            return false;
        }
        count += 1;
        last_was_sep = false;
    }
    count == 16
}

pub fn looks_like_profile(text: &str) -> bool {
    normalise(text).starts_with(PROFILE_PREFIX)
}

/// Accept a share code, a bare IP or `ip:port` and return (ip, port|None).
pub fn parse_endpoint(text: &str, host_public_key: &str, peers: usize) -> Result<(String, Option<u16>), ShareCodeError> {
    let value = text.trim();
    if value.is_empty() {
        return Err(err("Nothing was entered"));
    }
    if looks_like_code(value) || normalise(value).starts_with(PREFIX) {
        let (ip, port) = decode(value, host_public_key, peers)?;
        return Ok((ip, Some(port)));
    }
    let (host, tail) = match value.split_once(':') {
        Some((h, t)) => (h, Some(t)),
        None => (value, None),
    };
    let _ = parse_ipv4(host)?;
    let port = tail
        .and_then(|t| t.trim().parse::<u16>().ok())
        .filter(|p| *p > 0);
    Ok((host.trim().to_string(), port))
}

pub fn as_base64_payload(code: &str) -> String {
    STANDARD_NO_PAD.encode(normalise(code).as_bytes())
}
