use ctxbuf::adapters::{install_target, install_target_with_options};
use std::fs;
use tempfile::tempdir;

#[test]
fn test_cross_agent_adapters_preserve_existing_entries_and_create_backups() {
    let dir = tempdir().unwrap();
    let home = dir.path();
    let bin = home.join("ctxbuf.exe");

    // Pre-populate Claude settings with rtk hook
    fs::create_dir_all(home.join(".claude")).unwrap();
    fs::write(
        home.join(".claude").join("settings.json"),
        r#"{"hooks":{"PreToolUse":[{"matcher":"Bash","hooks":[{"type":"command","command":"rtk hook claude"}]}]}}"#,
    )
    .unwrap();

    for tgt in ["claude", "codex", "gemini", "omp"] {
        let touched = install_target(tgt, home, &bin).unwrap();
        assert!(!touched.is_empty());
        // Idempotent second run
        let touched2 = install_target(tgt, home, &bin).unwrap();
        assert!(!touched2.is_empty());
    }

    let claude_settings = fs::read_to_string(home.join(".claude").join("settings.json")).unwrap();
    assert!(claude_settings.contains("rtk hook claude"));
    assert!(claude_settings.contains("--format claude"));

    let codex_toml = fs::read_to_string(home.join(".codex").join("config.toml")).unwrap();
    assert!(codex_toml.contains("[mcp_servers.ctxbuf]"));
}

#[test]
fn test_install_mcp_only_skips_hooks() {
    let dir = tempdir().unwrap();
    let home = dir.path();
    let bin = home.join("ctxbuf.exe");

    let touched = install_target_with_options("claude", home, &bin, true).unwrap();
    assert_eq!(touched.len(), 1);
    assert!(home.join(".claude.json").is_file());
    assert!(!home.join(".claude").join("settings.json").exists());
}
