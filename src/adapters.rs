use chrono::Utc;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

fn backup_file(path: &Path) -> Result<(), String> {
    if path.is_file() {
        let ts = Utc::now().format("%Y%m%d-%H%M%S").to_string();
        let bak = Path::new(&format!("{}.bak.{ts}", path.display())).to_path_buf();
        fs::copy(path, &bak).map_err(|e| format!("Backup failed for {}: {e}", path.display()))?;
    }
    Ok(())
}

fn read_json_or_empty(path: &Path) -> Value {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .unwrap_or_else(|| json!({}))
}

fn upsert_mcp_entry(root: &mut Value, bin_str: &str, include_type_stdio: bool) {
    if !root.is_object() {
        *root = json!({});
    }
    let obj = root.as_object_mut().unwrap();
    let mcp = obj
        .entry("mcpServers")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .unwrap();
    let mut entry = json!({
        "command": bin_str,
        "args": ["mcp"]
    });
    if include_type_stdio {
        entry["type"] = json!("stdio");
    }
    mcp.insert("ctxbuf".to_string(), entry);
}

fn upsert_hook_array(arr: &mut Vec<Value>, matcher: Option<&str>, cmd: &str, timeout: u64) {
    arr.retain(|item| {
        let s = item.to_string();
        !s.contains("ctxbuf")
    });
    let mut entry = json!({
        "hooks": [
            {
                "type": "command",
                "command": cmd,
                "timeout": timeout
            }
        ]
    });
    if let Some(m) = matcher {
        entry["matcher"] = json!(m);
    }
    arr.push(entry);
}

pub fn install_target(target: &str, home: &Path, bin_path: &Path) -> Result<Vec<String>, String> {
    install_target_with_options(target, home, bin_path, false)
}

pub fn install_target_with_options(
    target: &str,
    home: &Path,
    bin_path: &Path,
    mcp_only: bool,
) -> Result<Vec<String>, String> {
    let bin_str = bin_path.to_string_lossy().replace('\\', "/");
    let quoted_bin = format!("\"{}\"", bin_path.to_string_lossy());
    let mut touched = Vec::new();

    match target {
        "claude" => {
            let claude_json = home.join(".claude.json");
            backup_file(&claude_json)?;
            let mut root = read_json_or_empty(&claude_json);
            upsert_mcp_entry(&mut root, &bin_str, true);
            crate::fs_util::write_file_atomic(
                &claude_json,
                (serde_json::to_string_pretty(&root).unwrap() + "\n").as_bytes(),
            )
            .map_err(|e| e.to_string())?;
            touched.push(claude_json.to_string_lossy().into_owned());

            if !mcp_only {
                let settings = home.join(".claude").join("settings.json");
                if let Some(p) = settings.parent() {
                    let _ = fs::create_dir_all(p);
                }
                backup_file(&settings)?;
                let mut sroot = read_json_or_empty(&settings);
                let hooks = sroot
                    .as_object_mut()
                    .unwrap()
                    .entry("hooks")
                    .or_insert_with(|| json!({}))
                    .as_object_mut()
                    .unwrap();
                for (ev, matcher, sub, to) in [
                    (
                        "PreToolUse",
                        Some("Read|Bash|Edit|Write"),
                        "pre-tool-use",
                        15u64,
                    ),
                    (
                        "PostToolUse",
                        Some("Read|Bash|Edit|Write"),
                        "post-tool-use",
                        5u64,
                    ),
                    ("SessionStart", None, "session-start", 10u64),
                    ("Stop", None, "stop", 5u64),
                ] {
                    let arr = hooks
                        .entry(ev)
                        .or_insert_with(|| json!([]))
                        .as_array_mut()
                        .unwrap();
                    upsert_hook_array(
                        arr,
                        matcher,
                        &format!("{quoted_bin} hook {sub} --format claude"),
                        to,
                    );
                }
                crate::fs_util::write_file_atomic(
                    &settings,
                    (serde_json::to_string_pretty(&sroot).unwrap() + "\n").as_bytes(),
                )
                .map_err(|e| e.to_string())?;
                touched.push(settings.to_string_lossy().into_owned());
            }
        }
        "codex" => {
            let cfg_toml = home.join(".codex").join("config.toml");
            if let Some(p) = cfg_toml.parent() {
                let _ = fs::create_dir_all(p);
            }
            backup_file(&cfg_toml)?;
            let existing = fs::read_to_string(&cfg_toml).unwrap_or_default();
            if !existing.contains("[mcp_servers.ctxbuf]") {
                let mut next = existing;
                if !next.ends_with('\n') && !next.is_empty() {
                    next.push('\n');
                }
                next.push_str(&format!(
                    "\n[mcp_servers.ctxbuf]\ncommand = \"{bin_str}\"\nargs = [\"mcp\"]\n"
                ));
                crate::fs_util::write_file_atomic(&cfg_toml, next.as_bytes())
                    .map_err(|e| e.to_string())?;
            }
            touched.push(cfg_toml.to_string_lossy().into_owned());

            if !mcp_only {
                let hooks_json = home.join(".codex").join("hooks.json");
                backup_file(&hooks_json)?;
                let mut hroot = read_json_or_empty(&hooks_json);
                let hooks = hroot
                    .as_object_mut()
                    .unwrap()
                    .entry("hooks")
                    .or_insert_with(|| json!({}))
                    .as_object_mut()
                    .unwrap();
                for (ev, matcher, sub, to) in [
                    (
                        "PreToolUse",
                        Some("Read|Bash|Edit|Write"),
                        "pre-tool-use",
                        15u64,
                    ),
                    (
                        "PostToolUse",
                        Some("Read|Bash|Edit|Write"),
                        "post-tool-use",
                        5u64,
                    ),
                    ("SessionStart", None, "session-start", 10u64),
                    ("Stop", None, "stop", 5u64),
                ] {
                    let arr = hooks
                        .entry(ev)
                        .or_insert_with(|| json!([]))
                        .as_array_mut()
                        .unwrap();
                    upsert_hook_array(
                        arr,
                        matcher,
                        &format!("{quoted_bin} hook {sub} --format codex"),
                        to,
                    );
                }
                crate::fs_util::write_file_atomic(
                    &hooks_json,
                    (serde_json::to_string_pretty(&hroot).unwrap() + "\n").as_bytes(),
                )
                .map_err(|e| e.to_string())?;
                touched.push(hooks_json.to_string_lossy().into_owned());
            }
        }
        "gemini" => {
            let settings = home.join(".gemini").join("settings.json");
            if let Some(p) = settings.parent() {
                let _ = fs::create_dir_all(p);
            }
            backup_file(&settings)?;
            let mut root = read_json_or_empty(&settings);
            upsert_mcp_entry(&mut root, &bin_str, false);
            if !mcp_only {
                let hooks = root
                    .as_object_mut()
                    .unwrap()
                    .entry("hooks")
                    .or_insert_with(|| json!({}))
                    .as_object_mut()
                    .unwrap();
                for (ev, matcher, sub, to) in [
                    (
                        "BeforeTool",
                        Some("read_file|run_shell_command|write_file|replace"),
                        "pre-tool-use",
                        15u64,
                    ),
                    (
                        "AfterTool",
                        Some("read_file|run_shell_command|write_file|replace"),
                        "post-tool-use",
                        5u64,
                    ),
                    ("SessionStart", None, "session-start", 10u64),
                ] {
                    let arr = hooks
                        .entry(ev)
                        .or_insert_with(|| json!([]))
                        .as_array_mut()
                        .unwrap();
                    upsert_hook_array(
                        arr,
                        matcher,
                        &format!("{quoted_bin} hook {sub} --format gemini"),
                        to,
                    );
                }
            }
            crate::fs_util::write_file_atomic(
                &settings,
                (serde_json::to_string_pretty(&root).unwrap() + "\n").as_bytes(),
            )
            .map_err(|e| e.to_string())?;
            touched.push(settings.to_string_lossy().into_owned());
        }
        "omp" => {
            let mcp_json = home.join(".omp").join("agent").join("mcp.json");
            if let Some(p) = mcp_json.parent() {
                let _ = fs::create_dir_all(p);
            }
            backup_file(&mcp_json)?;
            let mut root = read_json_or_empty(&mcp_json);
            upsert_mcp_entry(&mut root, &bin_str, false);
            crate::fs_util::write_file_atomic(
                &mcp_json,
                (serde_json::to_string_pretty(&root).unwrap() + "\n").as_bytes(),
            )
            .map_err(|e| e.to_string())?;
            touched.push(mcp_json.to_string_lossy().into_owned());
        }
        other => return Err(format!("Unsupported install target: {other}")),
    }

    Ok(touched)
}
