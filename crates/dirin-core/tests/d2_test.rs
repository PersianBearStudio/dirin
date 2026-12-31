use std::path::PathBuf;

use dirin_core::engine;
use dirin_core::guest;
use dirin_core::settings::Settings;
use dirin_core::sharecode;
use dirin_core::state::{Peer, State};

fn cases_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("tests")
        .join("d2")
        .join("cases.json")
}

#[test]
fn every_d2_fixture_matches_rust_codec() {
    let text = std::fs::read_to_string(cases_path()).expect("cases.json");
    let value: serde_json::Value = serde_json::from_str(&text).expect("valid json");
    let cases = value["cases"].as_array().expect("cases array");
    assert_eq!(cases.len(), 6);
    for case in cases {
        let code = case["code"].as_str().unwrap();
        let profile = sharecode::decode_profile(code).expect("decode D2");
        assert_eq!(profile.endpoint, case["endpoint"].as_str().unwrap());
        assert_eq!(profile.port as u64, case["port"].as_u64().unwrap());
        assert_eq!(profile.address, case["address"].as_str().unwrap());
        assert_eq!(profile.mtu as u64, case["mtu"].as_u64().unwrap());
        assert_eq!(profile.host_public, case["host_public"].as_str().unwrap());
        assert_eq!(profile.private, case["private"].as_str().unwrap());
        assert_eq!(profile.lan, case["lan"].as_str().unwrap());
        assert_eq!(profile.share_lan, case["share_lan"].as_bool().unwrap());
        assert_eq!(profile.route_all, case["route_all"].as_bool().unwrap());
        assert_eq!(profile.allowed_ips(), case["allowed_ips"].as_str().unwrap());
        assert_eq!(profile.conf_text(), case["conf"].as_str().unwrap());
        assert_eq!(
            sharecode::encode_profile(&profile).expect("encode D2"),
            code
        );
    }
}

#[test]
fn d1_roundtrip() {
    let host_public = "BwgJCgsMDQ4PEBESExQVFhcYGRobHB0eHyAhIiMkJSY=";
    let code = sharecode::encode("203.0.113.9", 51820, host_public, 2).expect("encode D1");
    let (endpoint, port) = sharecode::decode(&code, host_public, 2).expect("decode D1");
    assert_eq!(endpoint, "203.0.113.9");
    assert_eq!(port, 51820);
    assert!(sharecode::looks_like_code(&code));
    assert!(!sharecode::looks_like_profile(&code));
}

#[test]
fn d1_matches_the_legacy_layout_and_accepts_old_peer_signed_codes() {
    let host_public = "BwgJCgsMDQ4PEBESExQVFhcYGRobHB0eHyAhIiMkJSY=";
    let code = sharecode::encode("203.0.113.9", 51820, host_public, 2).expect("encode D1");
    assert_eq!(code, "D1-SC07-22EA-DGCN-AKMF");
    let (endpoint, port) =
        sharecode::decode(&code, host_public, 0).expect("decode without peer count");
    assert_eq!(endpoint, "203.0.113.9");
    assert_eq!(port, 51820);
    let old = "D1-SC07-22EA-DHSR-A2BV";
    let (endpoint, port) =
        sharecode::decode(old, host_public, 0).expect("decode old peer-signed D1");
    assert_eq!(endpoint, "203.0.113.9");
    assert_eq!(port, 51820);
}

#[test]
fn extended_d2_roundtrip_carries_dns_messenger_and_hostname() {
    let profile = sharecode::Profile {
        endpoint: "home.example.com".into(),
        port: 51820,
        host_public: "BwgJCgsMDQ4PEBESExQVFhcYGRobHB0eHyAhIiMkJSY=".into(),
        private: "TU5PUFFSU1RVVldYWVpbXF1eX2BhYmNkZWZnaGlqa2w=".into(),
        address: "10.8.0.5/24".into(),
        mtu: 1420,
        lan: "192.168.1.0/24".into(),
        share_lan: true,
        route_all: false,
        dns: "9.9.9.9, 1.1.1.1".into(),
        keepalive: 30,
        messenger_enabled: true,
        messenger_port: 51999,
        host_name: "Sajad Home".into(),
    };
    let code = sharecode::encode_profile(&profile).expect("encode extended D2");
    assert!(code.starts_with("D2"));
    assert!(code.len() > 148);
    let decoded = sharecode::decode_profile(&code).expect("decode extended D2");
    assert_eq!(decoded, profile);
    let conf = decoded.conf_text();
    assert!(conf.contains("DNS = 9.9.9.9, 1.1.1.1"));
    assert!(conf.contains("Endpoint = home.example.com:51820"));
    assert!(conf.contains("PersistentKeepalive = 30"));

    let parsed = guest::parse_input(&code, "", 0);
    assert!(parsed.ok, "{}", parsed.error);
    assert_eq!(parsed.endpoint, "home.example.com");
    assert_eq!(parsed.port, 51820);
    assert_eq!(parsed.host_name, "Sajad Home");
    assert_eq!(parsed.dns, "9.9.9.9, 1.1.1.1");
    assert_eq!(parsed.keepalive, 30);
    assert_eq!(parsed.messenger_port, 51999);
    assert!(parsed.messenger_enabled);
    assert!(parsed.text.contains("DNS = 9.9.9.9, 1.1.1.1"));
}

#[test]
fn extended_d2_can_disable_messenger_and_use_an_ipv4_endpoint() {
    let profile = sharecode::Profile {
        endpoint: "203.0.113.7".into(),
        port: 51821,
        host_public: "BwgJCgsMDQ4PEBESExQVFhcYGRobHB0eHyAhIiMkJSY=".into(),
        private: "TU5PUFFSU1RVVldYWVpbXF1eX2BhYmNkZWZnaGlqa2w=".into(),
        address: "10.8.0.6/24".into(),
        mtu: 1380,
        lan: String::new(),
        share_lan: false,
        route_all: true,
        dns: String::new(),
        keepalive: 25,
        messenger_enabled: false,
        messenger_port: 51821,
        host_name: String::new(),
    };
    let code = sharecode::encode_profile(&profile).expect("encode disabled-messenger D2");
    assert!(code.len() > 148);
    let decoded = sharecode::decode_profile(&code).expect("decode disabled-messenger D2");
    assert_eq!(decoded, profile);
    assert!(!decoded.messenger_enabled);
    assert_eq!(decoded.allowed_ips(), "0.0.0.0/0");
}

#[test]
fn engine_profile_code_exports_all_settings() {
    let mut settings = Settings::default();
    settings.port = 51820;
    settings.mtu = 1400;
    settings.share_lan = false;
    settings.route_all = false;
    settings.dns = "9.9.9.9".into();
    settings.keepalive = 35;
    settings.messenger_enabled = true;
    settings.messenger_port = 52000;
    settings.peer_name = "Home".into();
    let peer = Peer::create("Sara", "10.8.0.2");
    let state = State {
        host_public: "BwgJCgsMDQ4PEBESExQVFhcYGRobHB0eHyAhIiMkJSY=".into(),
        peers: vec![peer],
        ..Default::default()
    };
    let code = engine::profile_code(&settings, &state, &state.peers[0], "home.example.com")
        .expect("profile code");
    let profile = sharecode::decode_profile(&code).expect("decode engine profile code");
    assert_eq!(profile.endpoint, "home.example.com");
    assert_eq!(profile.dns, "9.9.9.9");
    assert_eq!(profile.keepalive, 35);
    assert_eq!(profile.messenger_port, 52000);
    assert!(profile.messenger_enabled);
    assert_eq!(profile.host_name, "Home");
    assert_eq!(profile.mtu, 1400);
}

#[test]
fn prepare_join_reads_everything_from_a_d2_code() {
    let profile = sharecode::Profile {
        endpoint: "home.example.com".into(),
        port: 51820,
        host_public: "BwgJCgsMDQ4PEBESExQVFhcYGRobHB0eHyAhIiMkJSY=".into(),
        private: "TU5PUFFSU1RVVldYWVpbXF1eX2BhYmNkZWZnaGlqa2w=".into(),
        address: "10.8.0.7/24".into(),
        mtu: 1380,
        lan: String::new(),
        share_lan: false,
        route_all: false,
        dns: "1.1.1.1".into(),
        keepalive: 40,
        messenger_enabled: true,
        messenger_port: 52001,
        host_name: "Home".into(),
    };
    let code = sharecode::encode_profile(&profile).expect("encode D2");
    let dir = std::env::temp_dir().join(format!("dirin-d2-test-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    std::env::set_var("DIRIN_CONFIG_DIR", &dir);
    let prepared = guest::prepare_join(&code).expect("prepare join");
    assert!(prepared.apply_settings);
    assert_eq!(prepared.profile.endpoint, "home.example.com");
    assert_eq!(prepared.profile.dns, "1.1.1.1");
    assert_eq!(prepared.profile.keepalive, 40);
    assert_eq!(prepared.profile.messenger_port, 52001);
    assert_eq!(prepared.profile.host_name, "Home");
    assert!(prepared.config.contains("DNS = 1.1.1.1"));
    assert!(prepared.config.contains("PersistentKeepalive = 40"));
    guest::apply_profile_settings(&prepared.profile).expect("apply settings");
    let saved = Settings::load();
    assert_eq!(saved.messenger_port, 52001);
    assert!(saved.messenger_enabled);
    let _ = std::fs::remove_dir_all(&dir);
}
