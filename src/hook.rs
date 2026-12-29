//! Permission-safe hook handlers for Claude Code, Codex, and Gemini CLI.
//!
//! Security invariant: `ctxbuf hook` NEVER emits `permissionDecision: "allow"`,
//! never mutates tool inputs to bypass harness policies, and never suppresses
//! failing command output. It operates strictly in advisory, fail-open mode.

use crate::store::{ContextModeStore, IndexContentParams};
use chrono::Utc;
use serde_json::{Value, json};
use std::env;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// Maximum hook stdin payload read into memory (256 KiB).
pub const MAX_HOOK_STDIN_BYTES: usize = 256 * 1024;

/// Minimum tool output byte length before `post-tool-use` indexes it locally
/// and attaches a compact advisory pointer.
pub const HOOK_INDEX_THRESHOLD_BYTES: usize = 16 * 1024;

/// Supported hook lifecycle event names.
pub const HOOK_EVENTS: [&str; 4] = ["pre-tool-use", "post-tool-use", "session-start", "stop"];

fn extract_response_text(payload: &Value) -> Option<String> {
    let resp = payload
        .get("tool_response")
        .or_else(|| payload.get("toolResponse"))
        .or_else(|| payload.get("result"));
    match resp {
        Some(Value::String(s)) => Some(s.clone()),
        Some(Value::Object(map)) => {
            let mut parts = Vec::new();
            for key in ["stdout", "stderr", "output", "content", "text"] {
                if let Some(Value::String(s)) = map.get(key)
                    && !s.is_empty()
                {
                    parts.push(s.as_str());
                }
            }
            if parts.is_empty() {
                serde_json::to_string(resp?).ok()
            } else {
                Some(parts.join("\n"))
            }
        }
        _ => None,
    }
}

fn extract_cwd(payload: &Value) -> PathBuf {
    payload
        .get("cwd")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .or_else(|| env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."))
}

fn format_additional_context(event: &str, format: &str, context: &str) -> String {
    let hook_event_name = match (event, format) {
        ("session-start", _) => "SessionStart",
        ("post-tool-use", "gemini") => "AfterTool",
        ("post-tool-use", _) => "PostToolUse",
        ("pre-tool-use", "gemini") => "BeforeTool",
        ("pre-tool-use", _) => "PreToolUse",
        _ => "Stop",
    };
    json!({
        "hookSpecificOutput": {
            "hookEventName": hook_event_name,
            "additionalContext": context,
        }
    })
    .to_string()
}

/// Process one hook lifecycle event strictly without modifying permissions or
/// discarding tool output. Returns an empty string for passive no-ops.
pub fn handle_hook_event(
    event: &str,
    format: &str,
    stdin_json: &str,
    store: &mut ContextModeStore,
) -> String {
    let trimmed = stdin_json.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let Ok(payload) = serde_json::from_str::<Value>(trimmed) else {
        return String::new();
    };
    if !payload.is_object() {
        return String::new();
    }

    match event {
        // Strictly passive: never rewrite commands or emit permissionDecision.
        "pre-tool-use" | "stop" => String::new(),
        "session-start" => {
            let cwd = extract_cwd(&payload);
            let Some(cp) = store.get_checkpoint(&cwd.to_string_lossy()) else {
                return String::new();
            };
            let mut note = format!("ctxbuf checkpoint ({}): {}", cp.status, cp.goal);
            if !cp.next_step.is_empty() {
                note.push_str(&format!(" | next: {}", cp.next_step));
            }
            if note.len() > 1000 {
                let mut end = 1000;
                while !note.is_char_boundary(end) {
                    end -= 1;
                }
                note.truncate(end);
                note.push('…');
            }
            format_additional_context(event, format, &note)
        }
        "post-tool-use" => {
            let Some(text) = extract_response_text(&payload) else {
                return String::new();
            };
            if text.len() <= HOOK_INDEX_THRESHOLD_BYTES {
                return String::new();
            }
            let cwd = extract_cwd(&payload);
            let tool_name = payload
                .get("tool_name")
                .or_else(|| payload.get("toolName"))
                .and_then(|v| v.as_str())
                .unwrap_or("tool");
            let redacted = crate::redact::redact_secrets(&text).text;
            let path_key = format!("hook_{}_{}.log", tool_name, Utc::now().timestamp_millis());
            let _ = store.index_content(IndexContentParams {
                worktree: Some(&cwd.to_string_lossy()),
                agent: Some(format),
                kind: Some("hook_post_tool"),
                label: Some(tool_name),
                path: Some(&path_key),
                content: &redacted,
                ..Default::default()
            });
            let advisory = format!(
                "ctxbuf indexed {} B output from '{tool_name}' locally as \"{path_key}\" (secrets redacted; original output untouched). Query with ctx_search.",
                text.len()
            );
            format_additional_context(event, format, &advisory)
        }
        _ => String::new(),
    }
}

/// CLI entrypoint for `ctxbuf hook <event> [--format <claude|codex|gemini>]`.
/// Always exits 0 on valid invocation (fail-open) so agent sessions never stall.
pub fn dispatch(args: &[String], home: Option<&Path>) -> i32 {
    let Some(event) = args.first().map(String::as_str) else {
        eprintln!("error: hook requires an event ({})", HOOK_EVENTS.join("|"));
        return 2;
    };
    if !HOOK_EVENTS.contains(&event) {
        eprintln!(
            "error: unknown hook event '{event}' (expected {})",
            HOOK_EVENTS.join("|")
        );
        return 2;
    }

    let mut format = "claude".to_string();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--format" | "-f" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("error: --format requires a value (claude|codex|gemini)");
                    return 2;
                }
                format = args[i].clone();
            }
            other => {
                eprintln!("error: unknown hook option '{other}'");
                return 2;
            }
        }
        i += 1;
    }
    if !matches!(format.as_str(), "claude" | "codex" | "gemini") {
        eprintln!("error: unsupported hook format '{format}' (expected claude|codex|gemini)");
        return 2;
    }

    let mut buf = Vec::new();
    let _ = io::stdin()
        .take(MAX_HOOK_STDIN_BYTES as u64)
        .read_to_end(&mut buf);
    let stdin_text = String::from_utf8_lossy(&buf);

    // Passive events don't even need to touch SQLite.
    if matches!(event, "pre-tool-use" | "stop") {
        return 0;
    }

    let Ok(state_dir) = crate::cli::state_dir(home) else {
        return 0;
    };
    let mut store = ContextModeStore::new(Some(state_dir.join("store.db")));
    let output = handle_hook_event(event, &format, &stdin_text, &mut store);
    if !output.is_empty() {
        println!("{output}");
    }
    0
}
