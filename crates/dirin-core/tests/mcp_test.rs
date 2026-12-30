use serde_json::{json, Value};

use dirin_core::mcp::{self, McpState};

fn rpc(state: &mut McpState, id: u64, method: &str, params: Value) -> Value {
    let line = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}).to_string();
    let response = mcp::handle_line(state, &line).expect("response for request");
    serde_json::from_str(&response).expect("json response")
}

fn tool(state: &mut McpState, id: u64, name: &str, arguments: Value) -> (bool, Value) {
    let response = rpc(state, id, "tools/call", json!({"name": name, "arguments": arguments}));
    let result = &response["result"];
    let text = result["content"][0]["text"].as_str().unwrap_or("");
    let value = serde_json::from_str(text).unwrap_or_else(|_| Value::String(text.to_string()));
    (result["isError"].as_bool().unwrap_or(false), value)
}

#[test]
fn mcp_lan_bus_and_about_tools() {
    let dir = std::env::temp_dir().join(format!("dirin-mcp-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("DIRIN_MCP_LAN_DIR", &dir);

    let mut alpha = McpState::default();
    let mut beta = McpState::default();

    let init = rpc(
        &mut alpha,
        1,
        "initialize",
        json!({"protocolVersion": "2024-11-05", "clientInfo": {"name": "test", "version": "1"}}),
    );
    assert_eq!(init["result"]["serverInfo"]["name"], "dirin-mcp");
    assert_eq!(init["result"]["protocolVersion"], "2024-11-05");

    let list = rpc(&mut alpha, 2, "tools/list", json!({}));
    let tools = list["result"]["tools"].as_array().unwrap();
    assert!(tools.iter().any(|t| t["name"] == "dirin_about"));
    assert!(tools.iter().any(|t| t["name"] == "lan_join_room"));
    assert!(tools.iter().any(|t| t["name"] == "messenger_send"));
    assert!(tools.len() >= 30);

    // Notifications produce no response.
    assert!(mcp::handle_line(
        &mut alpha,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#
    )
    .is_none());

    let (err, about) = tool(&mut alpha, 3, "dirin_about", json!({}));
    assert!(!err);
    assert_eq!(about["maker"], "PersianBearStudio");
    assert_eq!(about["license"], "GPL-3.0-or-later");
    assert_eq!(
        about["website"],
        "https://pearsianbearstudio.persianbearstudio.workers.dev"
    );
    assert_eq!(about["repository"], "https://github.com/PersianBearStudio/dirin");
    assert_eq!(
        about["organization_github"],
        "https://github.com/PersianBearStudio"
    );

    let (err, _) = tool(
        &mut alpha,
        4,
        "lan_join_room",
        json!({"room": "ai-room", "name": "alpha"}),
    );
    assert!(!err);
    let (err, _) = tool(
        &mut beta,
        5,
        "lan_join_room",
        json!({"room": "ai-room", "name": "beta"}),
    );
    assert!(!err);
    let (err, sent) = tool(
        &mut alpha,
        6,
        "lan_send",
        json!({"room": "ai-room", "name": "alpha", "text": "hello beta"}),
    );
    assert!(!err);
    assert_eq!(sent["message"]["text"], "hello beta");

    let (err, received) = tool(
        &mut beta,
        7,
        "lan_receive",
        json!({"room": "ai-room", "name": "beta", "wait_seconds": 2}),
    );
    assert!(!err);
    let messages = received["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0]["from"], "alpha");
    assert_eq!(messages[0]["text"], "hello beta");

    // Own messages are not echoed by default.
    let (err, own) = tool(
        &mut alpha,
        8,
        "lan_receive",
        json!({"room": "ai-room", "name": "alpha", "wait_seconds": 0}),
    );
    assert!(!err);
    assert!(own["messages"].as_array().unwrap().is_empty());

    // Files over the simulated LAN.
    use base64::Engine;
    let data = b"file over simulated lan";
    let (err, sent_file) = tool(
        &mut alpha,
        9,
        "lan_send_file",
        json!({
            "room": "ai-room",
            "name": "alpha",
            "filename": "note.txt",
            "data_base64": base64::engine::general_purpose::STANDARD.encode(data),
        }),
    );
    assert!(!err);
    assert_eq!(sent_file["file"]["size"], data.len() as u64);
    let (err, listing) = tool(
        &mut beta,
        10,
        "lan_list_files",
        json!({"room": "ai-room"}),
    );
    assert!(!err);
    assert_eq!(listing["files"].as_array().unwrap().len(), 1);
    let (err, read) = tool(
        &mut beta,
        11,
        "lan_read_file",
        json!({"room": "ai-room", "filename": "note.txt"}),
    );
    assert!(!err);
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(read["data_base64"].as_str().unwrap())
        .unwrap();
    assert_eq!(decoded, data);

    let _ = std::fs::remove_dir_all(&dir);
}
