use std::path::PathBuf;

use dirin_core::sharecode;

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
        assert_eq!(
            profile.allowed_ips(),
            case["allowed_ips"].as_str().unwrap()
        );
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
