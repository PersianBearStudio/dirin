//! WireGuard keys, pure Rust (Curve25519).

use base64::engine::general_purpose::STANDARD as B64;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::rngs::OsRng;
use rand::RngCore;
use x25519_dalek::{PublicKey, StaticSecret};

pub const KEY_LEN: usize = 32;

pub fn is_valid_key(value: &str) -> bool {
    B64.decode(value.trim())
        .map(|raw| raw.len() == KEY_LEN)
        .unwrap_or(false)
}

pub fn gen_keypair() -> (String, String) {
    let mut raw = [0u8; KEY_LEN];
    OsRng.fill_bytes(&mut raw);
    // A WireGuard private key is clamped; keep the stored bytes clamped too.
    raw[0] &= 248;
    raw[31] &= 127;
    raw[31] |= 64;
    let secret = StaticSecret::from(raw);
    let public = PublicKey::from(&secret);
    (B64.encode(raw), B64.encode(public.to_bytes()))
}

pub fn public_from_private(private: &str) -> Result<String, String> {
    let raw = B64
        .decode(private.trim())
        .map_err(|_| "That is not a WireGuard key".to_string())?;
    if raw.len() != KEY_LEN {
        return Err("That is not a WireGuard key".into());
    }
    let mut bytes = [0u8; KEY_LEN];
    bytes.copy_from_slice(&raw);
    let secret = StaticSecret::from(bytes);
    let public = PublicKey::from(&secret);
    Ok(B64.encode(public.to_bytes()))
}

pub fn random_secret(size: usize) -> String {
    let mut buf = vec![0u8; size];
    OsRng.fill_bytes(&mut buf);
    URL_SAFE_NO_PAD.encode(buf)
}

pub fn random_hex(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    OsRng.fill_bytes(&mut buf);
    hex::encode(buf)
}
