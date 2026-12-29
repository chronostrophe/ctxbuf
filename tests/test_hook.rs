use ctxbuf::hook::{HOOK_EVENTS, handle_hook_event};
use ctxbuf::store::ContextModeStore;
use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};
use tempfile::tempdir;

#[test]
fn hook_never_emits_permission_decision_across_all_events_and_formats() {
    let dir = tempdir().unwrap();
    let mut store = ContextModeStore::new(Some(dir.path().join("store.db")));
    let big = "line ok\n".repeat(4000);
    let payload = json!({
        "tool_name": "Bash",
        "cwd": dir.path().to_string_lossy(),
        "tool_response": { "stdout": big }
    })
    .to_string();

    for event in HOOK_EVENTS {
        for fmt in ["claude", "codex", "gemini"] {
            let out = handle_hook_event(event, fmt, &payload, &mut store);
            assert!(
                !out.contains("permissionDecision"),
                "hook {event}/{fmt} must never emit permissionDecision: {out}"
            );
            if event == "pre-tool-use" || event == "stop" {
                assert!(out.is_empty(), "passive event {event} must stay empty");
            }
            if event == "post-tool-use" {
                let parsed: Value = serde_json::from_str(&out).unwrap();
                let ctx = parsed["hookSpecificOutput"]["additionalContext"]
                    .as_str()
                    .unwrap();
                assert!(ctx.contains("original output untouched"));
            }
        }
    }
}

#[test]
fn hook_cli_exits_zero_and_fails_open_on_bad_json() {
    let dir = tempdir().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_ctxbuf"))
        .args([
            "--home",
            &dir.path().to_string_lossy(),
            "hook",
            "post-tool-use",
            "--format",
            "claude",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(b"{not-json")
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    assert!(out.stdout.is_empty());
}
