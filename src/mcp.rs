use crate::format::format_tool_result_markdown;
use crate::markdown::truncate_utf8_bytes;
use crate::store::ContextModeStore;
use crate::tools::{call_tool, tool_definitions};
use serde_json::{Value, json};
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

/// Maximum UTF-8 byte length for any MCP tool reply before MCP clients spill it to a temp file.
pub const MAX_MCP_REPLY_BYTES: usize = 8800;

/// Security profile controlling which MCP tools are exposed and callable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McpProfile {
    /// Default profile: exposes all 8 tools.
    Full,
    /// Zero-execution, zero-SSRF, zero-destructive profile: exposes only
    /// `ctx_search`, `ctx_resume`, `ctx_stats`, and `ctx_doctor`.
    Readonly,
}

impl McpProfile {
    pub fn from_env() -> Self {
        match std::env::var("CTXBUF_PROFILE")
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "readonly" | "read-only" | "safe" => Self::Readonly,
            _ => Self::Full,
        }
    }

    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "full" | "default" => Ok(Self::Full),
            "readonly" | "read-only" | "safe" => Ok(Self::Readonly),
            other => Err(format!(
                "unsupported MCP profile '{other}' (expected full|readonly)"
            )),
        }
    }

    pub fn allows_tool(self, name: &str) -> bool {
        match self {
            Self::Full => true,
            Self::Readonly => matches!(
                name,
                "ctx_search" | "ctx_resume" | "ctx_stats" | "ctx_doctor"
            ),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Readonly => "readonly",
        }
    }
}

fn filtered_tool_definitions(profile: McpProfile) -> Value {
    let all = tool_definitions();
    if profile == McpProfile::Full {
        return all;
    }
    let filtered: Vec<Value> = all
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter(|t| {
                    t.get("name")
                        .and_then(|v| v.as_str())
                        .is_some_and(|n| profile.allows_tool(n))
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    Value::Array(filtered)
}

fn resolve_max_mcp_reply_bytes() -> usize {
    std::env::var("CTXBUF_MAX_MCP_BYTES")
        .ok()
        .and_then(|v| v.trim().parse::<usize>().ok())
        .unwrap_or(MAX_MCP_REPLY_BYTES)
}

/// Cap a formatted Markdown MCP reply to `max_bytes` while keeping code fences balanced and the
/// leading heading intact. Passing `0` disables capping.
pub fn cap_mcp_reply(md: &str, max_bytes: usize) -> String {
    if max_bytes == 0 || md.len() <= max_bytes {
        return md.to_string();
    }
    let notice = format!(
        "\n\n> **Spill Guard:** Output capped to stay within {max_bytes} B (was {} B, avoiding typical ~10 KB client spill limits). Narrow query with `ctx_search` or pagination.",
        md.len()
    );
    let fence_close = "\n```";
    if max_bytes <= notice.len() + fence_close.len() + 16 {
        return truncate_utf8_bytes(md, max_bytes).to_string();
    }

    let body_budget = max_bytes - notice.len() - fence_close.len();
    let sliced = truncate_utf8_bytes(md, body_budget);
    let head = if let Some(last_nl) = sliced.rfind('\n')
        && last_nl >= (body_budget / 2)
    {
        &sliced[..last_nl]
    } else {
        sliced
    };

    let fence_lines = head
        .lines()
        .filter(|line| line.trim_start().starts_with("```"))
        .count();
    let mut out = String::with_capacity(max_bytes);
    out.push_str(head);
    if fence_lines % 2 == 1 {
        out.push_str(fence_close);
    }
    out.push_str(&notice);
    out
}

fn send_json_rpc(out: &mut impl Write, obj: &Value) {
    if let Ok(line) = serde_json::to_string(obj) {
        let _ = writeln!(out, "{line}");
        let _ = out.flush();
    }
}

fn send_response(out: &mut impl Write, id: &Value, result: Value) {
    send_json_rpc(
        out,
        &json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": result,
        }),
    );
}

fn send_error(out: &mut impl Write, id: &Value, code: i64, message: &str, data: Option<Value>) {
    let mut err = json!({
        "code": code,
        "message": message,
    });
    if let Some(d) = data
        && let Value::Object(ref mut map) = err
    {
        map.insert("data".to_string(), d);
    }
    send_json_rpc(
        out,
        &json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": err,
        }),
    );
}

fn resolve_effective_session_id(fallback: &str) -> String {
    for var in ["CTXBUF_SESSION_ID", "CONVERSATION_ID"] {
        if let Ok(val) = std::env::var(var) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
    }
    if fallback.trim().is_empty() {
        "default".to_string()
    } else {
        fallback.trim().to_string()
    }
}

fn valid_run_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 96
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn resolve_workspace_runs_dir(state_dir: &Path, cwd: &Path) -> Option<PathBuf> {
    crate::diag::workspace_runs_dir(state_dir, cwd)
}

fn list_resources(
    store: &mut ContextModeStore,
    state_dir: Option<&Path>,
    cwd: &Path,
) -> Vec<Value> {
    let mut resources = Vec::new();
    if store.get_checkpoint(&cwd.to_string_lossy()).is_some() {
        resources.push(json!({
            "uri": "ctxbuf://worktree/checkpoint",
            "name": "Worktree resume checkpoint",
            "mimeType": "application/json",
            "description": "Current worktree goal, next step, and resume metadata",
            "_meta": { "ttlMs": 5000, "cacheScope": "private" }
        }));
    }

    if let Some(base) = state_dir
        && let Some(runs_dir) = resolve_workspace_runs_dir(base, cwd)
        && let Ok(entries) = fs::read_dir(runs_dir)
    {
        let mut ids: Vec<String> = entries
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                if valid_run_id(&name) && e.path().join("output.log").is_file() {
                    Some(name)
                } else {
                    None
                }
            })
            .collect();
        ids.sort();
        ids.reverse();
        for id in ids.into_iter().take(10) {
            resources.push(json!({
                "uri": format!("ctxbuf://runs/{id}/diagnostics"),
                "name": format!("Run {id} diagnostics"),
                "mimeType": "application/json",
                "description": "Structured parsed diagnostics and loss ledger for this captured run",
                "_meta": { "ttlMs": 3600000, "cacheScope": "private" }
            }));
            resources.push(json!({
                "uri": format!("ctxbuf://runs/{id}/log"),
                "name": format!("Run {id} log (bounded)"),
                "mimeType": "text/plain",
                "description": "Secret-redacted bounded preview of the captured raw log",
                "_meta": { "ttlMs": 3600000, "cacheScope": "private" }
            }));
        }
    }
    resources
}

fn resource_templates() -> Vec<Value> {
    vec![
        json!({
            "uriTemplate": "ctxbuf://runs/{run_id}/log",
            "name": "Captured run log",
            "mimeType": "text/plain",
            "description": "Read a secret-redacted bounded slice of a captured run log"
        }),
        json!({
            "uriTemplate": "ctxbuf://runs/{run_id}/diagnostics",
            "name": "Captured run diagnostics",
            "mimeType": "application/json",
            "description": "Read structured diagnostics and unparsed-failure tail for a captured run"
        }),
        json!({
            "uriTemplate": "ctxbuf://runs/{run_id}/lines/{start}-{end}",
            "name": "Captured run line range",
            "mimeType": "text/plain",
            "description": "Read a 1-based line range (max 100 lines) from a captured run log"
        }),
    ]
}

fn read_resource(
    uri: &str,
    store: &mut ContextModeStore,
    state_dir: Option<&Path>,
    cwd: &Path,
    max_reply_bytes: usize,
) -> Result<Value, (i64, String)> {
    if uri == "ctxbuf://worktree/checkpoint" {
        let cp = store.get_checkpoint(&cwd.to_string_lossy());
        let text = serde_json::to_string_pretty(&cp).unwrap_or_else(|_| "null".to_string());
        return Ok(json!({
            "contents": [{
                "uri": uri,
                "mimeType": "application/json",
                "text": text,
                "_meta": { "ttlMs": 5000, "cacheScope": "private" }
            }]
        }));
    }

    let Some(rest) = uri.strip_prefix("ctxbuf://runs/") else {
        return Err((-32002, format!("Resource not found: {uri}")));
    };
    let parts: Vec<&str> = rest.split('/').collect();
    if parts.len() < 2 || !valid_run_id(parts[0]) {
        return Err((-32602, format!("Invalid run resource URI: {uri}")));
    }
    let run_id = parts[0];
    let Some(base) = state_dir else {
        return Err((-32002, format!("State directory unavailable for {uri}")));
    };
    let Some(runs_dir) = resolve_workspace_runs_dir(base, cwd) else {
        return Err((
            -32002,
            format!("Run not found in current workspace: {run_id}"),
        ));
    };
    let run_dir = runs_dir.join(run_id);
    let log_path = run_dir.join("output.log");
    if !log_path.is_file() {
        return Err((-32002, format!("Run log not found: {run_id}")));
    }

    let exit_code = fs::read_to_string(run_dir.join("status.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.get("exit_code").and_then(|c| c.as_i64()))
        .map(|c| c as i32);

    match &parts[1..] {
        ["log"] => {
            let raw = fs::read_to_string(&log_path)
                .map_err(|e| (-32603, format!("Failed to read run log: {e}")))?;
            let redacted = crate::redact::redact_secrets(&raw).text;
            let bounded = cap_mcp_reply(&redacted, max_reply_bytes);
            Ok(json!({
                "contents": [{
                    "uri": uri,
                    "mimeType": "text/plain",
                    "text": bounded,
                    "_meta": { "ttlMs": 3600000, "cacheScope": "private" }
                }]
            }))
        }
        ["diagnostics"] => {
            let raw = fs::read_to_string(&log_path)
                .map_err(|e| (-32603, format!("Failed to read run log: {e}")))?;
            let redacted = crate::redact::redact_secrets(&raw).text;
            let report = crate::parsers::parse_log_text(&redacted, exit_code);
            let text = serde_json::to_string_pretty(&report).unwrap_or_else(|_| "{}".to_string());
            let bounded = cap_mcp_reply(&text, max_reply_bytes);
            Ok(json!({
                "contents": [{
                    "uri": uri,
                    "mimeType": "application/json",
                    "text": bounded,
                    "_meta": { "ttlMs": 3600000, "cacheScope": "private" }
                }]
            }))
        }
        ["lines", range] => {
            let Some((s_str, e_str)) = range.split_once('-') else {
                return Err((-32602, format!("Invalid line range in URI: {uri}")));
            };
            let start: u64 = s_str
                .parse()
                .map_err(|_| (-32602, format!("Invalid start line in URI: {uri}")))?;
            let end: u64 = e_str
                .parse()
                .map_err(|_| (-32602, format!("Invalid end line in URI: {uri}")))?;
            if start == 0 || end < start || end - start >= 100 {
                return Err((
                    -32602,
                    "Line range must be 1-based, forward, and span at most 100 lines".to_string(),
                ));
            }
            let raw = fs::read_to_string(&log_path)
                .map_err(|e| (-32603, format!("Failed to read run log: {e}")))?;
            let mut slice = String::new();
            for (idx, line) in raw.lines().enumerate() {
                let ln = (idx as u64) + 1;
                if ln < start {
                    continue;
                }
                if ln > end {
                    break;
                }
                slice.push_str(&format!("L{ln}: {line}\n"));
            }
            let redacted = crate::redact::redact_secrets(&slice).text;
            let bounded = cap_mcp_reply(&redacted, max_reply_bytes);
            Ok(json!({
                "contents": [{
                    "uri": uri,
                    "mimeType": "text/plain",
                    "text": bounded,
                    "_meta": { "ttlMs": 3600000, "cacheScope": "private" }
                }]
            }))
        }
        _ => Err((-32002, format!("Unknown run resource URI: {uri}"))),
    }
}

pub fn run_mcp_stdio(store: &mut ContextModeStore) {
    run_mcp_stdio_with_options(store, McpProfile::from_env(), None);
}

pub fn run_mcp_stdio_with_options(
    store: &mut ContextModeStore,
    profile: McpProfile,
    state_dir: Option<&Path>,
) {
    let mut current_cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut current_session_id = std::env::var("CTXBUF_SESSION_ID")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            std::env::var("CONVERSATION_ID")
                .ok()
                .filter(|s| !s.trim().is_empty())
        })
        .unwrap_or_else(|| "default".to_string());

    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());

    for line_res in stdin.lock().lines() {
        let Ok(line) = line_res else {
            break;
        };
        let trimmed = line.trim().trim_start_matches('\u{feff}').trim();
        if trimmed.is_empty() {
            continue;
        }

        let msg: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(err) => {
                send_error(
                    &mut out,
                    &Value::Null,
                    -32700,
                    "Parse error",
                    Some(json!(err.to_string())),
                );
                continue;
            }
        };

        let Some(msg_obj) = msg.as_object() else {
            send_error(
                &mut out,
                &Value::Null,
                -32600,
                "Invalid Request: expected JSON-RPC object",
                None,
            );
            continue;
        };

        let Some(id) = msg_obj.get("id").filter(|v| !v.is_null()) else {
            continue;
        };

        let Some(method) = msg_obj
            .get("method")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
        else {
            send_error(
                &mut out,
                id,
                -32600,
                "Invalid Request: method must be a non-empty string",
                None,
            );
            continue;
        };

        let params = msg_obj.get("params");

        match method {
            "initialize" => {
                if let Some(p) = params {
                    if !p.is_object() {
                        send_error(
                            &mut out,
                            id,
                            -32602,
                            "Invalid params: expected plain object",
                            None,
                        );
                        continue;
                    }
                    if let Some(rp) = p.get("rootPath") {
                        let Some(s) = rp.as_str().filter(|s| !s.trim().is_empty()) else {
                            send_error(
                                &mut out,
                                id,
                                -32602,
                                "Invalid params: rootPath must be a non-empty string",
                                None,
                            );
                            continue;
                        };
                        current_cwd = PathBuf::from(s);
                    }
                    if let Some(sid) = p.get("sessionId") {
                        let Some(s) = sid.as_str().filter(|s| !s.trim().is_empty()) else {
                            send_error(
                                &mut out,
                                id,
                                -32602,
                                "Invalid params: sessionId must be a non-empty string",
                                None,
                            );
                            continue;
                        };
                        current_session_id = s.trim().to_string();
                    }
                }

                let client_ver = params
                    .and_then(|p| p.get("protocolVersion"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("2025-11-25");
                let negotiated_ver = match client_ver {
                    "2025-11-25" | "2025-06-18" | "2025-03-26" | "2024-11-05" => client_ver,
                    _ => "2025-11-25",
                };

                let instructions = if profile == McpProfile::Readonly {
                    "Local indexed context buffer for coding agents (readonly profile: zero shell execution, zero outbound HTTP, zero destructive deletes). Use ctx_search and ctxbuf:// resources to inspect stored logs, diagnostics, and files."
                } else {
                    "Local indexed context buffer for coding agents. Use ctx_execute or ctx_batch for noisy commands so full logs stay in SQLite FTS5/zstd storage while replies stay bounded. Follow up with ctx_search or ctxbuf:// resources; use ctx_resume for worktree checkpoints."
                };

                send_response(
                    &mut out,
                    id,
                    json!({
                        "protocolVersion": negotiated_ver,
                        "capabilities": {
                            "tools": {},
                            "resources": {
                                "listChanged": false
                            }
                        },
                        "serverInfo": {
                            "name": "ctxbuf",
                            "version": env!("CARGO_PKG_VERSION")
                        },
                        "instructions": instructions,
                        "_meta": {
                            "profile": profile.as_str()
                        }
                    }),
                );
            }

            "ping" => {
                send_response(&mut out, id, json!({}));
            }

            "tools/list" => {
                send_response(
                    &mut out,
                    id,
                    json!({
                        "tools": filtered_tool_definitions(profile)
                    }),
                );
            }

            "resources/list" => {
                send_response(
                    &mut out,
                    id,
                    json!({
                        "resources": list_resources(store, state_dir, &current_cwd)
                    }),
                );
            }

            "resources/templates/list" => {
                send_response(
                    &mut out,
                    id,
                    json!({
                        "resourceTemplates": resource_templates()
                    }),
                );
            }

            "resources/read" => {
                let Some(uri) = params
                    .and_then(|p| p.get("uri"))
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.trim().is_empty())
                else {
                    send_error(
                        &mut out,
                        id,
                        -32602,
                        "Invalid params: uri must be a non-empty string",
                        None,
                    );
                    continue;
                };
                match read_resource(
                    uri,
                    store,
                    state_dir,
                    &current_cwd,
                    resolve_max_mcp_reply_bytes(),
                ) {
                    Ok(res) => send_response(&mut out, id, res),
                    Err((code, msg)) => send_error(&mut out, id, code, &msg, None),
                }
            }

            "tools/call" => {
                let Some(p_obj) = params.and_then(|v| v.as_object()) else {
                    send_error(
                        &mut out,
                        id,
                        -32602,
                        "Invalid params: expected object",
                        None,
                    );
                    continue;
                };

                let Some(tool_name) = p_obj
                    .get("name")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                else {
                    send_error(
                        &mut out,
                        id,
                        -32602,
                        "Invalid params: name must be a non-empty string",
                        None,
                    );
                    continue;
                };

                if !matches!(
                    tool_name,
                    "ctx_execute"
                        | "ctx_batch"
                        | "ctx_search"
                        | "ctx_resume"
                        | "ctx_stats"
                        | "ctx_doctor"
                        | "ctx_purge"
                        | "ctx_fetch_and_index"
                ) {
                    send_error(
                        &mut out,
                        id,
                        -32601,
                        &format!("Unknown tool: {tool_name}"),
                        None,
                    );
                    continue;
                }

                if !profile.allows_tool(tool_name) {
                    send_error(
                        &mut out,
                        id,
                        -32601,
                        &format!("Tool disabled in readonly profile: {tool_name}"),
                        None,
                    );
                    continue;
                }

                let tool_args = match p_obj.get("arguments") {
                    None => Value::Object(Default::default()),
                    Some(v) if v.is_object() => v.clone(),
                    Some(_) => {
                        send_error(
                            &mut out,
                            id,
                            -32602,
                            "Invalid params: arguments must be a plain object",
                            None,
                        );
                        continue;
                    }
                };

                let call_session_id = [
                    tool_args.get("sessionId"),
                    p_obj.get("_meta").and_then(|m| m.get("conversationId")),
                    p_obj.get("_meta").and_then(|m| m.get("sessionId")),
                    p_obj.get("sessionId"),
                ]
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str())
                .map(str::trim)
                .find(|s| !s.is_empty())
                .map(ToOwned::to_owned);

                if let Some(csid) = call_session_id {
                    current_session_id = csid;
                }

                let effective_sid = resolve_effective_session_id(&current_session_id);
                let max_reply_bytes = resolve_max_mcp_reply_bytes();
                match call_tool(store, tool_name, &tool_args, &current_cwd, &effective_sid) {
                    Ok(result) => match format_tool_result_markdown(tool_name, &result) {
                        Ok(md) => {
                            let bounded = cap_mcp_reply(&md, max_reply_bytes);
                            let mut resp_obj = json!({
                                "content": [
                                    {
                                        "type": "text",
                                        "text": bounded
                                    }
                                ],
                                "isError": false
                            });
                            if matches!(
                                tool_name,
                                "ctx_search"
                                    | "ctx_stats"
                                    | "ctx_doctor"
                                    | "ctx_resume"
                                    | "ctx_purge"
                            ) && serde_json::to_string(&result)
                                .map(|s| s.len() <= 4096)
                                .unwrap_or(false)
                                && let Some(map) = resp_obj.as_object_mut()
                            {
                                map.insert("structuredContent".to_string(), result);
                            }
                            send_response(&mut out, id, resp_obj);
                        }
                        Err(err) => {
                            send_response(
                                &mut out,
                                id,
                                json!({
                                    "content": [{ "type": "text", "text": format!("Error: {err}") }],
                                    "isError": true
                                }),
                            );
                        }
                    },
                    Err(tool_err) => {
                        send_response(
                            &mut out,
                            id,
                            json!({
                                "content": [
                                    {
                                        "type": "text",
                                        "text": format!("Tool error ({tool_name}): {tool_err}")
                                    }
                                ],
                                "isError": true
                            }),
                        );
                    }
                }
            }

            _ => {
                send_error(
                    &mut out,
                    id,
                    -32601,
                    &format!("Method not found: {method}"),
                    None,
                );
            }
        }
    }

    store.close();
}
