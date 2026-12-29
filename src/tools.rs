use crate::checkpoint::{WorktreeCheckpoint, normalize_worktree_display};
use crate::executor::{
    DEFAULT_TIMEOUT_MS, RunProcessOptions, execute_code_with_scrub, run_process,
};
use crate::markdown::{format_bytes, format_with_commas, truncate_utf8_bytes};
use crate::store::{ContextModeStore, IndexContentParams, RecordEventParams};
use chrono::{SecondsFormat, Utc};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::Path;
use std::sync::OnceLock;
use std::time::Instant;

const EXEC_PREVIEW_BYTES: usize = 4096;
const MAX_URL_FETCH_BYTES: usize = 10 * 1024 * 1024;

pub fn tool_definitions() -> Value {
    json!([
        {
            "name": "ctx_execute",
            "description": "Execute JavaScript, Python, PowerShell, or Shell code in a local sandbox to process large logs, filter data, or compute results without dumping raw output into the context window.",
            "annotations": {
                "readOnlyHint": false,
                "destructiveHint": false,
                "idempotentHint": false,
                "openWorldHint": false
            },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "language": {
                        "type": "string",
                        "enum": ["javascript", "nodejs", "python", "shell", "powershell", "cmd"],
                        "description": "Runtime language"
                    },
                    "code": { "type": "string", "description": "Source code snippet to execute" },
                    "file": { "type": "string", "description": "Optional script file path to execute" },
                    "args": { "type": "array", "items": { "type": "string" }, "description": "Optional command-line arguments" },
                    "intent": { "type": "string", "description": "One-line explanation of what this script analyzes" }
                }
            }
        },
        {
            "name": "ctx_batch",
            "description": "Run multiple shell commands sequentially, index all combined stdout/stderr into local SQLite FTS5/zstd storage, and return bounded Markdown snippets matching your queries (or a compact summary when queries are omitted). Prefer this over raw shell calls whenever running 2+ independent checks or verbose builds/tests.",
            "annotations": {
                "readOnlyHint": false,
                "destructiveHint": false,
                "idempotentHint": false,
                "openWorldHint": false
            },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "commands": { "type": "array", "items": { "type": "string" }, "description": "List of shell commands to execute" },
                    "queries": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Search queries to filter and extract from the combined output"
                    }
                },
                "required": ["commands"]
            }
        },
        {
            "name": "ctx_search",
            "description": "Search the local SQLite FTS5 database across indexed logs, files, tool outputs, and documentation using BM25 + Trigram RRF. If path is a file, directory, or URL, it is automatically indexed Just-In-Time if unindexed or modified.",
            "annotations": {
                "readOnlyHint": true,
                "destructiveHint": false,
                "idempotentHint": true,
                "openWorldHint": false
            },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "queries": { "type": "array", "items": { "type": "string" }, "description": "Search queries or tokens to match" },
                    "path": {
                        "type": "string",
                        "description": "Path to a file, directory, or URL to search (auto-indexed Just-In-Time if unindexed or changed). Omit to search active session."
                    },
                    "scope": {
                        "type": "string",
                        "enum": ["session", "worktree", "all"],
                        "description": "Search scope when path is omitted (default: session)"
                    },
                    "limit": { "type": "integer", "description": "Max number of snippets to return (default 5)" },
                    "offset": { "type": "integer", "description": "Offset for pagination" },
                    "reverse": {
                        "type": "boolean",
                        "description": "Search in reverse order (tail-first), prioritizing the newest lines/entries at the end of log files (default: false)"
                    }
                },
                "required": ["queries"]
            }
        },
        {
            "name": "ctx_resume",
            "description": "Retrieve current session state, active sources, indexed items, and compaction pointers. Supports scope='worktree' and optional checkpoint updates for quota-exhaustion restart continuity.",
            "annotations": {
                "readOnlyHint": false,
                "destructiveHint": false,
                "idempotentHint": true,
                "openWorldHint": false
            },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "seq": { "type": "integer", "description": "Optional journal event sequence to retrieve" },
                    "scope": {
                        "type": "string",
                        "enum": ["session", "worktree", "all"],
                        "description": "Optional scope (default: session; use 'worktree' to recover across conversation restarts)"
                    },
                    "checkpoint": {
                        "type": "object",
                        "description": "Optional worktree checkpoint to save for seamless quota-exhaustion restart recovery",
                        "properties": {
                            "goal": { "type": "string" },
                            "next_step": { "type": "string" },
                            "status": { "type": "string", "enum": ["in_progress", "blocked", "done"] },
                            "completed": { "type": "array", "items": { "type": "string" } },
                            "files": { "type": "array", "items": { "type": "string" } },
                            "notes": { "type": "string" }
                        }
                    }
                }
            }
        },
        {
            "name": "ctx_stats",
            "description": "Show context window savings report (raw bytes vs tokens returned to LLM, savings percentage, and database metrics).",
            "annotations": {
                "readOnlyHint": false,
                "destructiveHint": false,
                "idempotentHint": true,
                "openWorldHint": false
            },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "reset": { "type": "boolean", "description": "Reset session statistics" }
                }
            },
            "outputSchema": {
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "rawBytes": { "type": "integer" },
                    "returnedBytes": { "type": "integer" },
                    "savingsPct": { "type": "number" }
                }
            }
        },
        {
            "name": "ctx_doctor",
            "description": "Check database health, FTS5 availability, SQLite schema, and active sandbox runtimes.",
            "annotations": {
                "readOnlyHint": true,
                "destructiveHint": false,
                "idempotentHint": true,
                "openWorldHint": false
            },
            "inputSchema": {
                "type": "object",
                "properties": {}
            },
            "outputSchema": {
                "type": "object",
                "properties": {
                    "status": { "type": "string" },
                    "fts5": { "type": "boolean" }
                }
            }
        },
        {
            "name": "ctx_purge",
            "description": "Purge indexed sources and journal records for this session, worktree, or entire database.",
            "annotations": {
                "readOnlyHint": false,
                "destructiveHint": true,
                "idempotentHint": true,
                "openWorldHint": false
            },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "scope": {
                        "type": "string",
                        "enum": ["session", "worktree", "all"],
                        "description": "Scope to purge (default: session)"
                    }
                }
            }
        },
        {
            "name": "ctx_fetch_and_index",
            "description": "SSRF-safe fetch of a public HTTP/HTTPS URL, converting HTML to clean Markdown, caching with ETag/TTL, indexing into FTS5, and optionally returning matching search snippets.",
            "annotations": {
                "readOnlyHint": false,
                "destructiveHint": false,
                "idempotentHint": true,
                "openWorldHint": true
            },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "url": { "type": "string", "description": "Public HTTP/HTTPS URL to fetch and index" },
                    "queries": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Optional search queries to run immediately against the indexed page"
                    },
                    "ttl_secs": { "type": "integer", "description": "Cache TTL in seconds (default: 900)" },
                    "force_refresh": { "type": "boolean", "description": "Bypass local URL cache (default: false)" }
                },
                "required": ["url"]
            }
        }
    ])
}

pub fn fetch_url_text(url_str: &str, timeout_ms: u64) -> Result<String, String> {
    let res = crate::net_guard::fetch_url_safe(url_str, timeout_ms, MAX_URL_FETCH_BYTES, None)?;
    if crate::html_md::is_html_content(&res.content_type, &res.body) {
        Ok(crate::html_md::html_to_markdown(&res.body))
    } else {
        Ok(res.body)
    }
}

fn fetch_url_cached(
    store: &mut ContextModeStore,
    url_str: &str,
    timeout_ms: u64,
    ttl_secs: u64,
    force_refresh: bool,
) -> Result<(String, bool), String> {
    let max_age_ms = (ttl_secs as i64).saturating_mul(1000);
    if !force_refresh
        && max_age_ms > 0
        && let Ok(Some((cached_md, _, _))) = store.get_url_cache(url_str, max_age_ms)
    {
        return Ok((cached_md, true));
    }

    let prev_etag = if force_refresh {
        None
    } else {
        store.get_url_etag(url_str).ok().flatten()
    };

    let res = crate::net_guard::fetch_url_safe(
        url_str,
        timeout_ms,
        MAX_URL_FETCH_BYTES,
        prev_etag.as_deref(),
    )?;

    if res.not_modified
        && let Ok(Some((cached_md, _, _))) = store.get_url_cache(url_str, i64::MAX)
    {
        let _ = store.put_url_cache(
            url_str,
            res.etag.as_deref().or(prev_etag.as_deref()),
            &res.content_type,
            &cached_md,
            &format!("{}", cached_md.len()),
        );
        return Ok((cached_md, true));
    }

    let clean_text = if crate::html_md::is_html_content(&res.content_type, &res.body) {
        crate::html_md::html_to_markdown(&res.body)
    } else {
        res.body
    };
    let _ = store.put_url_cache(
        url_str,
        res.etag.as_deref(),
        &res.content_type,
        &clean_text,
        &format!("{}", clean_text.len()),
    );
    Ok((clean_text, false))
}

fn render_bar(ratio: f64, width: usize) -> String {
    let clamped = if ratio.is_finite() {
        ratio.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let filled = ((clamped * (width as f64)).round() as usize).min(width);
    let empty = width - filled;
    format!("[{}{}]", "=".repeat(filled), " ".repeat(empty))
}

fn detect_runtimes() -> &'static Value {
    static RUNTIMES: OnceLock<Value> = OnceLock::new();
    RUNTIMES.get_or_init(|| {
        let probe = |cmd: &str, args: &[&str]| -> Option<String> {
            let res = run_process(RunProcessOptions {
                cmd,
                args: args.iter().map(|s| (*s).to_string()).collect(),
                timeout_ms: 5000,
                max_bytes: 1024,
                ..Default::default()
            });
            if res.ok {
                let text = if !res.stdout.trim().is_empty() {
                    res.stdout.trim()
                } else {
                    res.stderr.trim()
                };
                text.lines().next().map(|l| l.trim().to_string())
            } else {
                None
            }
        };

        let node_bin = std::env::var("CONTEXT_MODE_NODE_BIN")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "node".to_string());
        let py_bin = if cfg!(windows) { "python" } else { "python3" };
        let ps_bin = if cfg!(windows) {
            "powershell.exe"
        } else {
            "pwsh"
        };

        json!({
            "rust": format!("ctxbuf v{}", env!("CARGO_PKG_VERSION")),
            "node": probe(&node_bin, &["-v"]).unwrap_or_else(|| "unavailable".to_string()),
            "python": probe(py_bin, &["--version"]).unwrap_or_else(|| "unavailable".to_string()),
            "powershell": probe(ps_bin, &["-NoProfile", "-Command", "$PSVersionTable.PSVersion.ToString()"]).unwrap_or_else(|| "unavailable".to_string()),
            "platform": std::env::consts::OS,
            "arch": std::env::consts::ARCH,
        })
    })
}

fn str_arg(args: &Value, key: &str) -> String {
    args.get(key)
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string()
}

fn str_vec_arg(args: &Value, key: &str) -> Vec<String> {
    match args.get(key) {
        Some(Value::Array(arr)) => arr
            .iter()
            .filter_map(|v| match v {
                Value::String(s) => Some(s.clone()),
                Value::Number(n) => Some(n.to_string()),
                Value::Bool(b) => Some(b.to_string()),
                _ => None,
            })
            .collect(),
        Some(Value::String(s)) if !s.is_empty() => vec![s.clone()],
        _ => Vec::new(),
    }
}

pub fn call_tool(
    store: &mut ContextModeStore,
    tool_name: &str,
    args: &Value,
    cwd: &Path,
    session_id: &str,
) -> Result<Value, String> {
    let cwd_str = cwd.to_string_lossy().into_owned();

    match tool_name {
        "ctx_execute" => {
            let start = Instant::now();
            let language = {
                let s = str_arg(args, "language");
                if s.is_empty() { "shell".to_string() } else { s }
            };
            let code = str_arg(args, "code");
            let file = str_arg(args, "file");
            let cmd_args = str_vec_arg(args, "args");
            let intent = str_arg(args, "intent");

            let scrub = store.get_scrub_sandbox_env();
            let res = execute_code_with_scrub(
                &language,
                &code,
                &file,
                &cmd_args,
                Some(cwd),
                Some(DEFAULT_TIMEOUT_MS),
                HashMap::new(),
                scrub,
            );
            let elapsed_ms = start.elapsed().as_millis() as u64;

            let protect_secrets = crate::redact::is_protect_env_enabled(store);
            let raw_stdout = if protect_secrets && !res.stdout.is_empty() {
                crate::redact::redact_secrets(&res.stdout).text
            } else {
                res.stdout.clone()
            };
            let raw_stderr = if protect_secrets && !res.stderr.is_empty() {
                crate::redact::redact_secrets(&res.stderr).text
            } else {
                res.stderr.clone()
            };

            let mut full_output = raw_stdout.clone();
            if !raw_stderr.is_empty() {
                if !full_output.is_empty() {
                    full_output.push('\n');
                }
                full_output.push_str(&raw_stderr);
            }
            let full_bytes = full_output.len();

            let mut output_path: Option<String> = None;
            if full_bytes > 0 {
                let raw_path = if !file.is_empty() {
                    format!("{file}.output.log")
                } else {
                    format!("ctx_execute_{}.log", Utc::now().timestamp_millis())
                };
                let label = if !intent.is_empty() {
                    intent.clone()
                } else {
                    format!("{language} script ({elapsed_ms}ms)")
                };
                if let Ok(indexed) = store.index_content(IndexContentParams {
                    session_id: Some(session_id),
                    worktree: Some(&cwd_str),
                    agent: Some("agent"),
                    kind: Some("execution"),
                    label: Some(&label),
                    path: Some(&raw_path),
                    content: &full_output,
                    ..Default::default()
                }) {
                    output_path = Some(indexed.path);
                }
            }

            let cutoff_bytes = store.get_cutoff(Some(session_id)) as usize;
            let preview_cap_bytes = if cutoff_bytes > 0 {
                cutoff_bytes * 2
            } else {
                EXEC_PREVIEW_BYTES * 8
            };

            let (returned_text, truncated) = if full_bytes > preview_cap_bytes {
                let mut intent_matched: Option<String> = None;
                if (res.ok || raw_stderr.trim().is_empty())
                    && !intent.is_empty()
                    && let Some(ref idx_path) = output_path
                {
                    let mut iq = vec![intent.clone()];
                    if !res.ok {
                        iq.push("error".to_string());
                        iq.push("failed".to_string());
                    }
                    if let Ok(sr) = store.search(
                        &iq,
                        Some(idx_path),
                        None,
                        Some(session_id),
                        Some(cwd),
                        "session",
                        5,
                        0,
                        !res.ok,
                        Some(preview_cap_bytes / 3),
                    ) && !sr.hits.is_empty()
                    {
                        let body = sr
                            .hits
                            .into_iter()
                            .map(|h| format!("[L{}-L{}] {}", h.start_line, h.end_line, h.snippet))
                            .collect::<Vec<_>>()
                            .join("\n\n---\n\n");
                        intent_matched =
                            Some(truncate_utf8_bytes(&body, preview_cap_bytes).to_string());
                    }
                }
                if let Some(matched) = intent_matched {
                    (matched, true)
                } else if !res.ok && !raw_stderr.trim().is_empty() {
                    // Prioritize compiler/runtime errors at the tail of stderr (70%) + stdout head (30%).
                    let head_cap = (preview_cap_bytes * 3) / 10;
                    let tail_cap = preview_cap_bytes
                        .saturating_sub(head_cap)
                        .saturating_sub(32);
                    let head = truncate_utf8_bytes(&raw_stdout, head_cap);
                    let mut tail_start = raw_stderr.len().saturating_sub(tail_cap);
                    while tail_start < raw_stderr.len() && !raw_stderr.is_char_boundary(tail_start)
                    {
                        tail_start += 1;
                    }
                    let tail = &raw_stderr[tail_start..];
                    let combined_preview = if head.is_empty() {
                        format!("[stderr tail]\n{tail}")
                    } else {
                        format!("{head}\n\n... [stderr tail] ...\n{tail}")
                    };
                    (combined_preview, true)
                } else {
                    (
                        truncate_utf8_bytes(&full_output, preview_cap_bytes).to_string(),
                        true,
                    )
                }
            } else {
                (full_output.clone(), false)
            };
            let returned_bytes = returned_text.len();

            let ev_path = if !file.is_empty() {
                Some(file.as_str())
            } else {
                output_path.as_deref()
            };
            let _ = store.record_event(RecordEventParams {
                session_id: Some(session_id),
                worktree: Some(&cwd_str),
                agent: Some("agent"),
                kind: Some("execution"),
                tool: Some("ctx_execute"),
                key: Some(&language),
                path: ev_path,
                ok: res.ok,
                exit_code: Some(res.exit_code as i64),
                bytes: full_bytes as u64,
                body: Some(&returned_text),
                sandbox_bytes: full_bytes as u64,
                returned_bytes: returned_bytes as u64,
                ..Default::default()
            });

            let mut response_text = returned_text;
            if truncated {
                let p_disp = output_path.as_deref().unwrap_or("output.log");
                response_text.push_str(&format!(
                    "\n\n... [{} truncated to protect context window; full output indexed into {}. Use ctx_search(queries: [...], path: \"{}\") to query it]",
                    format_bytes(full_bytes.saturating_sub(returned_bytes) as u64),
                    p_disp,
                    p_disp
                ));
            }

            Ok(json!({
                "ok": res.ok,
                "exitCode": res.exit_code,
                "elapsedMs": elapsed_ms,
                "language": language,
                "intent": if intent.is_empty() { Value::Null } else { Value::String(intent) },
                "path": output_path,
                "rawBytes": full_bytes,
                "returnedBytes": returned_bytes,
                "output": response_text,
            }))
        }

        "ctx_batch" => {
            let cmd_list = str_vec_arg(args, "commands");
            let queries = str_vec_arg(args, "queries");
            let mut outputs = Vec::new();

            let scrub = store.get_scrub_sandbox_env();
            for cmd in &cmd_list {
                if cmd.is_empty() {
                    continue;
                }
                let res = execute_code_with_scrub(
                    "shell",
                    cmd,
                    "",
                    &[],
                    Some(cwd),
                    Some(DEFAULT_TIMEOUT_MS),
                    HashMap::new(),
                    scrub,
                );
                let stderr_part = if res.stderr.is_empty() {
                    String::new()
                } else {
                    format!("\n[stderr]\n{}", res.stderr)
                };
                let text = format!(
                    "=== Command: {} (exit: {}) ===\n{}{}\n",
                    cmd, res.exit_code, res.stdout, stderr_part
                );
                outputs.push(text);
            }

            let raw_combined = outputs.join("\n");
            let combined =
                if crate::redact::is_protect_env_enabled(store) && !raw_combined.is_empty() {
                    crate::redact::redact_secrets(&raw_combined).text
                } else {
                    raw_combined
                };
            let total_raw_bytes = combined.len();
            let batch_path = format!("ctx_batch_{}.log", Utc::now().timestamp_millis());
            let label = format!("batch: {} commands", cmd_list.len());
            let indexed = store
                .index_content(IndexContentParams {
                    session_id: Some(session_id),
                    worktree: Some(&cwd_str),
                    agent: Some("agent"),
                    kind: Some("batch"),
                    label: Some(&label),
                    path: Some(&batch_path),
                    content: &combined,
                    ..Default::default()
                })
                .map_err(|e| e.to_string())?;

            let returned_content = if !queries.is_empty() {
                let search_res = store
                    .search(
                        &queries,
                        Some(&indexed.path),
                        None,
                        Some(session_id),
                        Some(cwd),
                        "session",
                        10,
                        0,
                        false,
                        None,
                    )
                    .map_err(|e| e.to_string())?;
                search_res
                    .hits
                    .into_iter()
                    .map(|h| format!("[ord {}] {}", h.ord, h.snippet))
                    .collect::<Vec<_>>()
                    .join("\n\n---\n\n")
            } else {
                let mut preview = truncate_utf8_bytes(&combined, EXEC_PREVIEW_BYTES).to_string();
                if total_raw_bytes > EXEC_PREVIEW_BYTES {
                    preview.push_str(&format!(
                        "\n\n... [truncated. Use ctx_search(queries: [...], path: \"{}\") to search full batch output]",
                        indexed.path
                    ));
                }
                preview
            };

            let returned_bytes = returned_content.len();
            let _ = store.record_event(RecordEventParams {
                session_id: Some(session_id),
                worktree: Some(&cwd_str),
                agent: Some("agent"),
                kind: Some("batch"),
                tool: Some("ctx_batch"),
                ok: true,
                bytes: total_raw_bytes as u64,
                body: Some(&returned_content),
                sandbox_bytes: total_raw_bytes as u64,
                returned_bytes: returned_bytes as u64,
                ..Default::default()
            });

            Ok(json!({
                "commandsRun": cmd_list.len(),
                "path": indexed.path,
                "rawBytes": total_raw_bytes,
                "returnedBytes": returned_bytes,
                "content": returned_content,
            }))
        }

        "ctx_search" => {
            let queries = str_vec_arg(args, "queries");
            let effective_path = args
                .get("path")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty());
            let scope = args
                .get("scope")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("session");
            let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(5) as usize;
            let offset = args.get("offset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let reverse = args
                .get("reverse")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);

            if let Some(p) = effective_path {
                let lower = p.to_ascii_lowercase();
                if lower.starts_with("http://") || lower.starts_with("https://") {
                    let (raw_text, _) = fetch_url_cached(store, p, 15_000, 900, false)
                        .map_err(|e| format!("Failed to fetch URL for search: {e}"))?;
                    store
                        .index_content(IndexContentParams {
                            session_id: Some(session_id),
                            worktree: Some(&cwd_str),
                            agent: Some("agent"),
                            kind: Some("web"),
                            label: Some(p),
                            path: Some(p),
                            content: &raw_text,
                            embed: true,
                            ..Default::default()
                        })
                        .map_err(|e| e.to_string())?;
                }
            }

            let mut res = store
                .search(
                    &queries,
                    effective_path,
                    None,
                    Some(session_id),
                    Some(cwd),
                    scope,
                    limit,
                    offset,
                    reverse,
                    None,
                )
                .map_err(|e| e.to_string())?;

            let mut ipi_warnings = 0usize;
            for hit in &mut res.hits {
                let is_web = hit.path.starts_with("http://") || hit.path.starts_with("https://");
                let kind = if is_web { "web" } else { "indexed" };
                let (wrapped, assessment) =
                    crate::ipi_guard::wrap_untrusted_snippet(kind, &hit.path, &hit.snippet, is_web);
                if assessment.risk_level != "none" {
                    ipi_warnings += 1;
                }
                hit.snippet = wrapped;
            }

            let res_json = serde_json::to_value(&res).unwrap_or_else(|_| json!({}));
            let returned_bytes = serde_json::to_string(&res_json)
                .map(|s| s.len())
                .unwrap_or(0);
            let ev_body = format!("ctx_search: {} hits", res.returned);
            let ev_path = res.path.as_deref().or(effective_path);

            let _ = store.record_event(RecordEventParams {
                session_id: Some(session_id),
                worktree: Some(&cwd_str),
                agent: Some("agent"),
                kind: Some("search"),
                tool: Some("ctx_search"),
                path: ev_path,
                ok: true,
                bytes: returned_bytes as u64,
                body: Some(&ev_body),
                sandbox_bytes: 0,
                returned_bytes: returned_bytes as u64,
                ..Default::default()
            });

            let mut closest_paths: Vec<String> = Vec::new();
            let palace_hints: Vec<Value> = Vec::new();
            if res.hits.is_empty()
                && let Ok(conn) = store.connection()
            {
                let hint = effective_path
                    .unwrap_or_else(|| queries.first().map(String::as_str).unwrap_or(""));
                closest_paths = crate::zero_hits::closest_indexed_paths(conn, hint, 3);
            }

            Ok(json!({
                "queries": queries,
                "path": res.path,
                "reverse": reverse,
                "totalMatches": res.total_matches,
                "returned": res.returned,
                "offset": res.offset,
                "ipiWarnings": ipi_warnings,
                "fuzzyCorrections": res.fuzzy_corrections,
                "hits": res.hits,
                "closestPaths": closest_paths,
                "palaceHints": palace_hints,
            }))
        }

        "ctx_resume" => {
            if let Some(seq) = args.get("seq").and_then(|v| v.as_i64()) {
                let ev = store
                    .get_event_by_seq(seq)
                    .map_err(|e| e.to_string())?
                    .ok_or_else(|| format!("Event sequence #{seq} not found"))?;
                return Ok(json!({ "event": ev }));
            }

            if let Some(cp_val) = args.get("checkpoint").filter(|v| v.is_object()) {
                let existing = store.get_checkpoint(&cwd_str);
                let now = Utc::now();
                let goal = cp_val
                    .get("goal")
                    .and_then(|v| v.as_str())
                    .map(ToOwned::to_owned)
                    .or_else(|| existing.as_ref().map(|c| c.goal.clone()))
                    .unwrap_or_else(|| "Active worktree task".to_string());
                let next_step = cp_val
                    .get("next_step")
                    .or_else(|| cp_val.get("nextStep"))
                    .and_then(|v| v.as_str())
                    .map(ToOwned::to_owned)
                    .or_else(|| existing.as_ref().map(|c| c.next_step.clone()))
                    .unwrap_or_else(|| "Continue next pending item".to_string());
                let status = cp_val
                    .get("status")
                    .and_then(|v| v.as_str())
                    .map(ToOwned::to_owned)
                    .or_else(|| existing.as_ref().map(|c| c.status.clone()))
                    .unwrap_or_else(|| "in_progress".to_string());
                let completed = if cp_val.get("completed").is_some() {
                    str_vec_arg(cp_val, "completed")
                } else {
                    existing
                        .as_ref()
                        .map(|c| c.completed.clone())
                        .unwrap_or_default()
                };
                let files = if cp_val.get("files").is_some() {
                    str_vec_arg(cp_val, "files")
                } else {
                    existing
                        .as_ref()
                        .map(|c| c.files.clone())
                        .unwrap_or_default()
                };
                let notes = cp_val
                    .get("notes")
                    .and_then(|v| v.as_str())
                    .map(ToOwned::to_owned)
                    .or_else(|| existing.and_then(|c| c.notes));

                let cp = WorktreeCheckpoint {
                    session_id: session_id.to_string(),
                    worktree: normalize_worktree_display(cwd),
                    updated_at: now.to_rfc3339_opts(SecondsFormat::Millis, true),
                    updated_ts: now.timestamp_millis(),
                    status,
                    goal,
                    completed,
                    next_step,
                    files,
                    notes,
                };
                store.save_checkpoint(&cp)?;
            }

            let scope = args
                .get("scope")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("session");

            let (state, stats_sid) = if scope == "worktree" {
                (
                    store
                        .get_worktree_resume_state(&cwd_str, 5)
                        .map_err(|e| e.to_string())?,
                    "all",
                )
            } else if scope == "all" || scope == "lifetime" {
                (
                    store
                        .get_resume_state(Some("all"), 5, None)
                        .map_err(|e| e.to_string())?,
                    "all",
                )
            } else {
                (
                    store
                        .get_resume_state(Some(session_id), 5, None)
                        .map_err(|e| e.to_string())?,
                    session_id,
                )
            };

            let stats = store
                .get_stats(Some(stats_sid), None)
                .map_err(|e| e.to_string())?;
            let checkpoint = store.get_checkpoint(&cwd_str);

            let mut obj = json!({
                "sessionId": session_id,
                "scope": scope,
                "stats": {
                    "calls": stats.calls,
                    "savedBytes": format_bytes(stats.kept_out_bytes),
                    "savingsPercent": format!("{}%", stats.savings_percent),
                    "tokensSaved": stats.tokens_kept_out,
                },
                "recentSources": state["recentSources"],
                "recentEvents": state["recentEvents"],
            });
            if let Some(cp) = checkpoint
                && let Value::Object(ref mut map) = obj
            {
                map.insert(
                    "checkpoint".to_string(),
                    serde_json::to_value(cp).unwrap_or(Value::Null),
                );
            }
            Ok(obj)
        }

        "ctx_stats" => {
            if args.get("reset").and_then(|v| v.as_bool()).unwrap_or(false) {
                store
                    .purge("session", Some(session_id), Some(&cwd_str), None)
                    .map_err(|e| e.to_string())?;
            }

            let s = store
                .get_stats(Some(session_id), None)
                .map_err(|e| e.to_string())?;
            let cutoff_bytes = store.get_cutoff(Some(session_id));
            let cutoff_str = if cutoff_bytes == 0 {
                "Disabled (unlimited)".to_string()
            } else {
                format!(
                    "{} ({} bytes)",
                    format_bytes(cutoff_bytes),
                    format_with_commas(cutoff_bytes)
                )
            };
            let auto_index_bytes = store.get_max_auto_index_bytes(Some(session_id));
            let auto_index_str = if auto_index_bytes == 0 {
                "Disabled (off)".to_string()
            } else {
                format!(
                    "{} ({} bytes)",
                    format_bytes(auto_index_bytes),
                    format_with_commas(auto_index_bytes)
                )
            };
            let exempt_cats = store.get_exempt_categories(Some(session_id));
            let exempt_exts = store.get_exempt_extensions(Some(session_id));
            let custom_exts = store.get_custom_exempt_extensions(Some(session_id));

            let ratio = if s.total_raw_bytes > 0 {
                (s.total_returned_bytes as f64) / (s.total_raw_bytes as f64)
            } else {
                0.0
            };

            let mut report_lines = vec![
                "────────────────────────────────────────────────────────────────────────────────"
                    .to_string(),
                format!(" MCP client ctxbuf stats [session: {session_id}]"),
                "────────────────────────────────────────────────────────────────────────────────"
                    .to_string(),
                format!("  Total Operations:      {}", s.calls),
                format!(
                    "  Raw Data Handled:      {}",
                    format_bytes(s.total_raw_bytes)
                ),
                format!(
                    "  Data Fed into LLM:     {}",
                    format_bytes(s.total_returned_bytes)
                ),
                format!(
                    "  Tokens Kept Out:       ~{} tokens ({})",
                    format_with_commas(s.tokens_kept_out),
                    format_bytes(s.kept_out_bytes)
                ),
                format!("  Reduction Rate:        {}% saved", s.savings_percent),
                String::new(),
                format!(
                    "  Active Read Cutoff:    {cutoff_str} (tool read cutoff, NOT LLM context window)"
                ),
                format!("  Auto-Index Ceiling:    {auto_index_str} (auto-indexes files on block)"),
                format!("  Exempt Categories:     {}", exempt_cats.join(", ")),
                format!(
                    "  Exempt Extensions:     {} extensions (e.g. .png, .pdf, .docx, .zip; never blocked)",
                    exempt_exts.len()
                ),
            ];
            if !custom_exts.is_empty() {
                report_lines.push(format!(
                    "  Custom Exemptions:     {}",
                    custom_exts.join(", ")
                ));
            }
            report_lines.extend([
                String::new(),
                format!(
                    "  Without ctxbuf         {}  {}",
                    render_bar(1.0, 28),
                    format_bytes(s.total_raw_bytes)
                ),
                format!(
                    "  With ctxbuf            {}  {}",
                    render_bar(ratio, 28),
                    format_bytes(s.total_returned_bytes)
                ),
                "────────────────────────────────────────────────────────────────────────────────"
                    .to_string(),
            ]);

            Ok(json!({
                "stats": {
                    "sessionId": s.session_id,
                    "calls": s.calls,
                    "totalRawBytes": s.total_raw_bytes,
                    "totalReturnedBytes": s.total_returned_bytes,
                    "keptOutBytes": s.kept_out_bytes,
                    "savingsPercent": s.savings_percent,
                    "tokensKeptOut": s.tokens_kept_out,
                    "sourcesCount": s.sources_count,
                    "chunksCount": s.chunks_count,
                    "activeCutoffBytes": cutoff_bytes,
                    "activeCutoffFormatted": cutoff_str,
                    "maxAutoIndexBytes": auto_index_bytes,
                    "maxAutoIndexFormatted": auto_index_str,
                    "exemptCategories": exempt_cats,
                    "exemptExtensions": exempt_exts,
                    "customExemptExtensions": custom_exts,
                },
                "report": report_lines.join("\n"),
            }))
        }

        "ctx_doctor" => {
            let mut doc = store.doctor();
            let cutoff_bytes = store.get_cutoff(Some(session_id));
            let exempt_cats = store.get_exempt_categories(Some(session_id));
            let exempt_exts = store.get_exempt_extensions(Some(session_id));
            let cutoff_fmt = if cutoff_bytes == 0 {
                "Disabled (unlimited)".to_string()
            } else {
                format!(
                    "{} ({} bytes)",
                    format_bytes(cutoff_bytes),
                    format_with_commas(cutoff_bytes)
                )
            };

            if let Value::Object(ref mut map) = doc {
                map.insert("activeCutoffBytes".to_string(), json!(cutoff_bytes));
                map.insert("activeCutoffFormatted".to_string(), json!(cutoff_fmt));
                map.insert("exemptCategories".to_string(), json!(exempt_cats));
                map.insert(
                    "exemptExtensionsCount".to_string(),
                    json!(exempt_exts.len()),
                );
            }

            Ok(json!({
                "doctor": doc,
                "runtimes": detect_runtimes().clone(),
                "external_memory": Value::Null,
            }))
        }

        "ctx_purge" => {
            let scope = args
                .get("scope")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("session");
            store
                .purge(scope, Some(session_id), Some(&cwd_str), None)
                .map_err(|e| e.to_string())
        }

        "ctx_fetch_and_index" => {
            let url = str_arg(args, "url");
            if url.trim().is_empty() {
                return Err("ctx_fetch_and_index requires a non-empty 'url'".to_string());
            }
            let queries = str_vec_arg(args, "queries");
            let ttl_secs = args.get("ttl_secs").and_then(|v| v.as_u64()).unwrap_or(900);
            let force_refresh = args
                .get("force_refresh")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);

            let (clean_md, from_cache) =
                fetch_url_cached(store, &url, 15_000, ttl_secs, force_refresh)
                    .map_err(|e| format!("Failed to fetch URL: {e}"))?;

            let indexed = store
                .index_content(IndexContentParams {
                    session_id: Some(session_id),
                    worktree: Some(&cwd_str),
                    agent: Some("agent"),
                    kind: Some("web"),
                    label: Some(&url),
                    path: Some(&url),
                    content: &clean_md,
                    embed: true,
                    ..Default::default()
                })
                .map_err(|e| e.to_string())?;

            if !queries.is_empty() {
                let mut res = store
                    .search(
                        &queries,
                        Some(&indexed.path),
                        None,
                        Some(session_id),
                        Some(cwd),
                        "session",
                        5,
                        0,
                        false,
                        None,
                    )
                    .map_err(|e| e.to_string())?;
                for hit in &mut res.hits {
                    let (wrapped, _) =
                        crate::ipi_guard::wrap_untrusted_snippet("web", &url, &hit.snippet, true);
                    hit.snippet = wrapped;
                }
                return Ok(json!({
                    "url": url,
                    "cached": from_cache,
                    "bytesTotal": indexed.bytes_total,
                    "chunkCount": indexed.chunk_count,
                    "queries": queries,
                    "totalMatches": res.total_matches,
                    "returned": res.returned,
                    "hits": res.hits,
                }));
            }

            let headings: Vec<String> = clean_md
                .lines()
                .filter(|l| l.starts_with('#'))
                .take(15)
                .map(|l| l.to_string())
                .collect();
            let raw_preview = truncate_utf8_bytes(&clean_md, 1500);
            let (preview, _) =
                crate::ipi_guard::wrap_untrusted_snippet("web", &url, raw_preview, true);
            Ok(json!({
                "url": url,
                "cached": from_cache,
                "bytesTotal": indexed.bytes_total,
                "chunkCount": indexed.chunk_count,
                "headings": headings,
                "preview": preview,
                "hint": format!("Indexed into '{}'. Query with ctx_search(queries: [...], path: \"{}\").", indexed.path, indexed.path),
            }))
        }

        other => Err(format!("Unknown tool: {other}")),
    }
}
