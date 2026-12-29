use serde_json::{Value, json};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use tempfile::TempDir;

struct McpHarness {
    _tmp: TempDir,
    child: Child,
    stdin: ChildStdin,
    reader: BufReader<ChildStdout>,
}

impl McpHarness {
    fn spawn() -> Self {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("mcp-test.db");
        let bin = env!("CARGO_BIN_EXE_ctxbuf");
        let mut child = Command::new(bin)
            .env("CONTEXT_MODE_DB_PATH", &db_path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("failed to spawn ctxbuf");
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        Self {
            _tmp: tmp,
            child,
            stdin,
            reader: BufReader::new(stdout),
        }
    }

    fn send_raw(&mut self, raw: &str) {
        writeln!(self.stdin, "{raw}").unwrap();
        self.stdin.flush().unwrap();
    }

    fn send(&mut self, msg: &Value) {
        self.send_raw(&serde_json::to_string(msg).unwrap());
    }

    fn read_response(&mut self) -> Value {
        let mut line = String::new();
        let n = self.reader.read_line(&mut line).unwrap();
        assert!(n > 0, "unexpected EOF from MCP server stdout");
        serde_json::from_str(line.trim()).expect("invalid JSON on MCP stdout")
    }
}

impl Drop for McpHarness {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn test_mcp_server_handshake_and_tools() {
    let mut h = McpHarness::spawn();
    let root_str = h._tmp.path().to_string_lossy().into_owned();

    // 1. initialize
    h.send(&json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": { "protocolVersion": "2024-11-05", "rootPath": root_str, "sessionId": "mcp-suite" }
    }));
    let init_res = h.read_response();
    assert_eq!(init_res["result"]["serverInfo"]["name"], "ctxbuf");

    // Notification must produce no response; verify ping follows directly with id=2
    h.send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
    h.send(&json!({ "jsonrpc": "2.0", "id": 2, "method": "ping" }));
    let ping_res = h.read_response();
    assert_eq!(ping_res["id"], 2);

    // 2. tools/list
    h.send(&json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/list", "params": {} }));
    let list_res = h.read_response();
    let tools = list_res["result"]["tools"].as_array().unwrap();
    let tool_names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(tool_names.len(), 8);
    assert!(tool_names.contains(&"ctx_execute"));
    assert!(tool_names.contains(&"ctx_search"));
    assert!(tool_names.contains(&"ctx_fetch_and_index"));
    assert!(!tool_names.contains(&"ctx_index"));

    // 3. ctx_doctor
    h.send(&json!({
        "jsonrpc": "2.0",
        "id": 4,
        "method": "tools/call",
        "params": { "name": "ctx_doctor", "arguments": {} }
    }));
    let doc_res = h.read_response();
    assert_eq!(doc_res["result"]["isError"], false);
    let doc_md = doc_res["result"]["content"][0]["text"].as_str().unwrap();
    assert!(doc_md.starts_with("## ctx_doctor"));
    assert!(doc_md.contains("HEALTHY"));
    assert!(serde_json::from_str::<Value>(doc_md).is_err());

    // 4. ctx_execute
    h.send(&json!({
        "jsonrpc": "2.0",
        "id": 5,
        "method": "tools/call",
        "params": {
            "name": "ctx_execute",
            "arguments": {
                "language": "javascript",
                "code": "console.log('MCP_EXEC_OUTPUT_789');",
                "intent": "Verify ctx_execute over MCP"
            }
        }
    }));
    let exec_res = h.read_response();
    assert_eq!(exec_res["result"]["isError"], false);
    let exec_md = exec_res["result"]["content"][0]["text"].as_str().unwrap();
    assert!(exec_md.starts_with("## ctx_execute"));
    assert!(exec_md.contains("- **Status:** OK (exit 0)"));
    assert!(exec_md.contains("MCP_EXEC_OUTPUT_789"));

    // 5. ctx_search 20-hit cap on 25 matching files
    let cap_dir = h._tmp.path().join("cap-dir");
    fs::create_dir_all(&cap_dir).unwrap();
    for i in 1..=25 {
        fs::write(
            cap_dir.join(format!("item-{i:02}.txt")),
            format!("UNIQUE_CAP_TOKEN_2026 entry_{i:02}\n"),
        )
        .unwrap();
    }

    h.send(&json!({
        "jsonrpc": "2.0",
        "id": 6,
        "method": "tools/call",
        "params": {
            "name": "ctx_search",
            "arguments": {
                "queries": ["UNIQUE_CAP_TOKEN_2026"],
                "path": "cap-dir/",
                "limit": 50
            }
        }
    }));
    let search_res = h.read_response();
    assert_eq!(search_res["result"]["isError"], false);
    let search_md = search_res["result"]["content"][0]["text"].as_str().unwrap();
    assert!(search_md.starts_with("## ctx_search"));
    assert!(search_md.contains("- **Matches:** 20 of 25 (offset 0)"));
    let hit_headings = search_md.matches("\n### ").count();
    assert_eq!(hit_headings, 20);
    assert!(!search_md.contains("### 21."));

    // 6. ctx_search 0-hit Markdown
    h.send(&json!({
        "jsonrpc": "2.0",
        "id": 7,
        "method": "tools/call",
        "params": {
            "name": "ctx_search",
            "arguments": {
                "queries": ["NONEXISTENT_QUERY_XYZ_999"],
                "path": "cap-dir/"
            }
        }
    }));
    let zero_res = h.read_response();
    let zero_md = zero_res["result"]["content"][0]["text"].as_str().unwrap();
    assert!(zero_md.contains("- **Matches:** 0 of 0 (offset 0)"));
    assert!(zero_md.contains("_No matching results found._"));
}

#[test]
fn test_mcp_server_negative_validation() {
    let mut h = McpHarness::spawn();

    // 1. Malformed JSON -> -32700
    h.send_raw("{not valid json");
    let parse_err = h.read_response();
    assert!(parse_err["id"].is_null());
    assert_eq!(parse_err["error"]["code"], -32700);
    assert_eq!(parse_err["error"]["message"], "Parse error");

    // 2. null / array / number -> -32600
    for raw in ["null", "[1, 2, 3]", "42"] {
        h.send_raw(raw);
        let invalid_req = h.read_response();
        assert!(invalid_req["id"].is_null());
        assert_eq!(invalid_req["error"]["code"], -32600);
    }

    // 3. Invalid method -> -32600
    for req in [
        json!({ "jsonrpc": "2.0", "id": 10 }),
        json!({ "jsonrpc": "2.0", "id": 11, "method": "" }),
        json!({ "jsonrpc": "2.0", "id": 12, "method": "   " }),
        json!({ "jsonrpc": "2.0", "id": 13, "method": 123 }),
    ] {
        h.send(&req);
        let res = h.read_response();
        assert_eq!(res["error"]["code"], -32600);
    }

    // 4. Invalid initialize params -> -32602
    for (id, params) in [
        (20, json!([])),
        (21, json!("bad")),
        (22, json!({ "rootPath": "" })),
        (23, json!({ "rootPath": 123 })),
        (24, json!({ "sessionId": "   " })),
    ] {
        h.send(&json!({ "jsonrpc": "2.0", "id": id, "method": "initialize", "params": params }));
        let res = h.read_response();
        assert_eq!(res["error"]["code"], -32602);
    }

    // 5. Invalid tools/call params -> -32602
    for (id, params) in [
        (30, json!(null)),
        (31, json!([])),
        (32, json!({ "arguments": {} })),
        (33, json!({ "name": "", "arguments": {} })),
        (34, json!({ "name": 99, "arguments": {} })),
        (35, json!({ "name": "ctx_doctor", "arguments": [] })),
        (36, json!({ "name": "ctx_doctor", "arguments": null })),
        (37, json!({ "name": "ctx_doctor", "arguments": "bad" })),
    ] {
        h.send(&json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": params }));
        let res = h.read_response();
        assert_eq!(res["error"]["code"], -32602);
    }

    // 6. Unknown tools and unknown method -> -32601
    for (id, name) in [
        (40, "ctx_nonexistent"),
        (41, "constructor"),
        (42, "toString"),
    ] {
        h.send(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "tools/call",
            "params": { "name": name, "arguments": {} }
        }));
        let res = h.read_response();
        assert_eq!(res["error"]["code"], -32601);
        assert_eq!(res["error"]["message"], format!("Unknown tool: {name}"));
    }

    h.send(&json!({ "jsonrpc": "2.0", "id": 43, "method": "unknown/method", "params": {} }));
    let res = h.read_response();
    assert_eq!(res["error"]["code"], -32601);
    assert_eq!(res["error"]["message"], "Method not found: unknown/method");
}

#[test]
fn test_mcp_spill_guard_cap_reply_and_fence_balance() {
    use ctxbuf::mcp::{MAX_MCP_REPLY_BYTES, cap_mcp_reply};

    assert_eq!(MAX_MCP_REPLY_BYTES, 8800);

    let short_md = "## ctx_stats\n\nAll good.";
    assert_eq!(cap_mcp_reply(short_md, MAX_MCP_REPLY_BYTES), short_md);

    let mut huge_md = String::from("## ctx_execute\n\n### Output\n\n```text\n");
    for i in 0..400 {
        huge_md.push_str(&format!("log line {i:04}: payload_item_{i:04}\n"));
    }
    huge_md.push_str("```\n");

    let capped = cap_mcp_reply(&huge_md, MAX_MCP_REPLY_BYTES);
    assert!(capped.len() <= MAX_MCP_REPLY_BYTES);
    assert!(capped.starts_with("## ctx_execute"));
    assert!(capped.contains("Spill Guard:"));
    let fence_count = capped
        .lines()
        .filter(|l| l.trim_start().starts_with("```"))
        .count();
    assert_eq!(fence_count % 2, 0, "unbalanced code fences: {capped}");
}

#[test]
fn test_mcp_readonly_profile_and_resources() {
    let tmp = TempDir::new().unwrap();
    let db_path = tmp.path().join("ro.db");
    let bin = env!("CARGO_BIN_EXE_ctxbuf");
    let mut child = Command::new(bin)
        .args([
            "--home",
            &tmp.path().to_string_lossy(),
            "mcp",
            "--profile",
            "readonly",
        ])
        .env("CONTEXT_MODE_DB_PATH", &db_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("failed to spawn ctxbuf readonly");
    let mut stdin = child.stdin.take().unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let send = |stdin: &mut ChildStdin, v: &Value| {
        writeln!(stdin, "{}", serde_json::to_string(v).unwrap()).unwrap();
        stdin.flush().unwrap();
    };
    let read = |reader: &mut BufReader<ChildStdout>| -> Value {
        let mut line = String::new();
        assert!(reader.read_line(&mut line).unwrap() > 0);
        serde_json::from_str(line.trim()).unwrap()
    };

    send(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": { "protocolVersion": "2025-11-25", "rootPath": tmp.path().to_string_lossy() }
        }),
    );
    let init = read(&mut reader);
    assert!(init["result"]["capabilities"]["resources"].is_object());
    assert_eq!(init["result"]["_meta"]["profile"], "readonly");

    send(
        &mut stdin,
        &json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {} }),
    );
    let tools = read(&mut reader)["result"]["tools"]
        .as_array()
        .unwrap()
        .clone();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert!(!names.contains(&"ctx_execute"));
    assert!(!names.contains(&"ctx_batch"));
    assert!(!names.contains(&"ctx_fetch_and_index"));
    assert!(!names.contains(&"ctx_purge"));
    assert!(names.contains(&"ctx_search"));
    assert!(names.contains(&"ctx_doctor"));

    send(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": { "name": "ctx_execute", "arguments": { "language": "shell", "code": "echo nope" } }
        }),
    );
    let blocked = read(&mut reader);
    assert_eq!(blocked["error"]["code"], -32601);
    assert!(
        blocked["error"]["message"]
            .as_str()
            .unwrap()
            .contains("readonly")
    );

    send(
        &mut stdin,
        &json!({ "jsonrpc": "2.0", "id": 4, "method": "resources/templates/list", "params": {} }),
    );
    let tmpl = read(&mut reader);
    assert!(
        tmpl["result"]["resourceTemplates"]
            .as_array()
            .unwrap()
            .len()
            >= 3
    );

    send(
        &mut stdin,
        &json!({ "jsonrpc": "2.0", "id": 5, "method": "resources/read", "params": { "uri": "ctxbuf://runs/../etc/passwd" } }),
    );
    let trav = read(&mut reader);
    assert_eq!(trav["error"]["code"], -32602);

    let _ = child.kill();
    let _ = child.wait();
}
