use crate::executor::{RunProcessOptions, run_process};
use crate::parsers::parse_log_text;
use crate::store::{ContextModeStore, IndexContentParams};
use chrono::Utc;
use std::path::Path;

pub const TEE_PASS_THROUGH_BYTES: usize = 4096;
const UNPARSED_FAILURE_TAIL_LINES: usize = 25;
const PREVIEW_LINES: usize = 120;

pub fn detect_profile(cmd: &[String]) -> &'static str {
    let joined = cmd.join(" ").to_ascii_lowercase();
    if joined.contains("cargo") {
        "cargo"
    } else if joined.contains("pytest") || joined.contains("py.test") {
        "pytest"
    } else if joined.contains("playwright") {
        "playwright"
    } else if joined.contains("jest") || joined.contains("vitest") {
        "jest"
    } else if joined.contains("tsc") {
        "tsc"
    } else if joined.contains("eslint") || joined.contains("biome") {
        "eslint"
    } else if joined.contains("mypy") {
        "mypy"
    } else if joined.contains("go test") || joined.contains("go build") {
        "go"
    } else if joined.contains("git diff") {
        "git-diff"
    } else {
        "auto"
    }
}

pub fn mask_command_output(profile: &str, raw: &str, indexed_path: &str) -> String {
    mask_command_output_with_exit(profile, raw, indexed_path, None)
}

fn unparsed_failure_header(code: i32) -> String {
    format!(
        "[ctxbuf tee-filter: UNPARSED FAILURE (exit {code}) — zero recognized diagnostic lines; preserving tail so failures are never hidden.]\n"
    )
}

/// Mask verbose command output while enforcing the zero-lie invariant: if
/// `exit_code` is non-zero and zero diagnostic lines were matched, preserve the
/// last non-empty lines verbatim so failing runs can never look green.
pub fn mask_command_output_with_exit(
    profile: &str,
    raw: &str,
    indexed_path: &str,
    exit_code: Option<i32>,
) -> String {
    let failure = exit_code.filter(|&code| code != 0);
    if raw.len() <= TEE_PASS_THROUGH_BYTES {
        if let Some(code) = failure
            && parse_log_text(raw, exit_code).unparsed_failure
        {
            return unparsed_failure_header(code) + raw;
        }
        return raw.to_string();
    }

    let prof = if profile == "auto" {
        if raw.contains("Compiling ") || raw.contains("test result:") {
            "cargo"
        } else if raw.contains("FAILURES") || raw.contains("short test summary info") {
            "pytest"
        } else if raw.contains("error TS") {
            "tsc"
        } else if raw.contains("Test Suites:") && (raw.contains("FAIL") || raw.contains("PASS")) {
            "jest"
        } else if raw.contains("playwright")
            || (raw.contains("[chromium]") && raw.contains("Error:"))
        {
            "playwright"
        } else if raw.contains("diff --git ") {
            "git-diff"
        } else {
            "auto"
        }
    } else {
        profile
    };

    let mut kept: Vec<&str> = Vec::new();
    let mut skipped_ok = 0usize;
    let mut skipped_compile = 0usize;

    for line in raw.lines() {
        let t = line.trim();
        match prof {
            "cargo" => {
                if t.starts_with("Compiling ")
                    || t.starts_with("Downloading ")
                    || t.starts_with("Downloaded ")
                    || t.starts_with("Fresh ")
                {
                    skipped_compile += 1;
                    continue;
                }
                if t.starts_with("test ") && t.ends_with("... ok") {
                    skipped_ok += 1;
                    continue;
                }
                if t.contains("error")
                    || t.contains("FAILED")
                    || t.contains("panicked")
                    || t.starts_with("warning:")
                    || t.starts_with("test result:")
                    || t.starts_with("---- ")
                    || t.starts_with("note:")
                    || t.starts_with("--> ")
                    || t.starts_with("assertion")
                {
                    kept.push(line);
                }
            }
            "pytest" => {
                if t.starts_with("FAILED")
                    || t.starts_with("ERROR")
                    || t.starts_with("E   ")
                    || t.contains("FAILURES")
                    || t.contains("short test summary")
                    || t.contains("passed")
                    || t.contains("failed")
                    || t.contains("SyntaxError")
                    || t.contains("Traceback")
                {
                    kept.push(line);
                } else {
                    skipped_ok += 1;
                }
            }
            "tsc" => {
                if t.contains("error TS")
                    || t.starts_with("Found ")
                    || t.contains("Cannot find ")
                    || t.contains("error ")
                {
                    kept.push(line);
                } else {
                    skipped_ok += 1;
                }
            }
            "eslint" => {
                if t.contains(" error ")
                    || t.contains(" warning ")
                    || t.contains(" problems (")
                    || t.contains("✖ ")
                    || t.contains("Error:")
                {
                    kept.push(line);
                } else {
                    skipped_ok += 1;
                }
            }
            "jest" => {
                if t.starts_with("FAIL ")
                    || t.starts_with("● ")
                    || t.starts_with("Test Suites:")
                    || t.starts_with("Tests:")
                    || t.contains("Cannot find module")
                    || t.contains("SyntaxError")
                    || t.contains("ReferenceError")
                    || t.contains("TypeError")
                    || t.contains("Error:")
                    || t.contains("failed")
                    || t.contains("FAIL")
                {
                    kept.push(line);
                } else {
                    skipped_ok += 1;
                }
            }
            "playwright" => {
                if t.starts_with("Error:")
                    || t.contains("failed")
                    || t.contains("Timeout")
                    || t.contains("Test timeout")
                    || t.contains("page.goto:")
                    || t.contains("browserType.launch:")
                    || t.contains("[chromium]")
                    || t.contains("[firefox]")
                    || t.contains("[webkit]")
                    || t.contains("FAIL")
                {
                    kept.push(line);
                } else {
                    skipped_ok += 1;
                }
            }
            "mypy" => {
                if t.contains(": error:")
                    || t.contains(": note:")
                    || t.starts_with("Found ")
                    || t.starts_with("Success:")
                {
                    kept.push(line);
                } else {
                    skipped_ok += 1;
                }
            }
            "go" => {
                if t.starts_with("--- FAIL:")
                    || t.starts_with("FAIL")
                    || t.contains("panic:")
                    || t.contains("cannot ")
                    || t.contains(": undefined:")
                    || t.contains("error:")
                {
                    kept.push(line);
                } else {
                    skipped_ok += 1;
                }
            }
            "git-diff" => {
                if t.starts_with("diff --git ")
                    || t.starts_with("+++ ")
                    || t.starts_with("--- ")
                    || t.starts_with("@@ ")
                {
                    kept.push(line);
                } else {
                    skipped_ok += 1;
                }
            }
            _ => {
                if t.contains("error")
                    || t.contains("Error")
                    || t.contains("ERROR")
                    || t.contains("FAIL")
                    || t.contains("panic")
                    || t.contains("warning")
                    || t.contains("WARN")
                    || t.contains("Exception")
                {
                    kept.push(line);
                } else {
                    skipped_ok += 1;
                }
            }
        }
    }

    let omitted = if prof == "pytest" && kept.len() > PREVIEW_LINES {
        // Reserve space for pytest's late summary without reordering the preview.
        let summary = |line: &str| {
            let line = line.trim_start();
            line.starts_with("FAILED ") || line.starts_with("ERROR ")
        };
        let ids = kept.iter().filter(|line| summary(line)).count();
        let mut context = PREVIEW_LINES.saturating_sub(ids);
        let omitted = kept.len() - PREVIEW_LINES;
        kept.retain(|line| {
            if summary(line) {
                true
            } else if context > 0 {
                context -= 1;
                true
            } else {
                false
            }
        });
        omitted
    } else {
        0
    };

    // Profile matches include progress and counters like "PASS (0) FAIL (0)".
    // Check only the lines that will actually survive the output limit.
    kept.truncate(PREVIEW_LINES);
    let mut out = String::new();
    if let Some(code) = failure
        && (kept.is_empty() || parse_log_text(&kept.join("\n"), exit_code).unparsed_failure)
    {
        out = unparsed_failure_header(code);
        let tail: Vec<&str> = raw
            .lines()
            .filter(|l| !l.trim().is_empty())
            .rev()
            .take(UNPARSED_FAILURE_TAIL_LINES)
            .collect();
        // Preserve profile-specific context that the structured parsers missed.
        kept.retain(|line| !tail.contains(line));
        for l in kept.into_iter().chain(tail.into_iter().rev()) {
            out.push_str(l);
            out.push('\n');
        }
    } else {
        if skipped_compile > 0 {
            out.push_str(&format!(
                "[tee-filter: collapsed {skipped_compile} compile/download lines]\n"
            ));
        }
        if skipped_ok > 0 {
            out.push_str(&format!(
                "[tee-filter: collapsed {skipped_ok} passing/noise lines]\n"
            ));
        }
        if omitted > 0 {
            let suffix = if omitted == 1 { "" } else { "s" };
            out.push_str(&format!(
                "[tee-filter: omitted {omitted} matching line{suffix} from the preview]\n"
            ));
        }
        for l in kept {
            out.push_str(l);
            out.push('\n');
        }
    }

    let raw_len = raw.len().max(1);
    let out_len = out.len();
    let pct = ((raw_len.saturating_sub(out_len)) * 100) / raw_len;
    out.push_str(&format!(
        "[ctxbuf tee-filter: raw {raw_len} B -> {out_len} B (-{pct}%); full output indexed at \"{indexed_path}\". Query with ctx_search.]\n"
    ));
    out
}

pub fn run_tee_filter(
    profile: &str,
    cmd: &[String],
    cwd: &Path,
    store: &mut ContextModeStore,
) -> i32 {
    if cmd.is_empty() {
        eprintln!("tee-filter requires a command after --");
        return 1;
    }
    let resolved_profile = if profile == "auto" {
        detect_profile(cmd)
    } else {
        profile
    };
    let res = run_process(RunProcessOptions {
        cmd: &cmd[0],
        args: cmd[1..].to_vec(),
        cwd: Some(cwd),
        ..Default::default()
    });

    let mut combined = res.stdout.clone();
    if !res.stderr.is_empty() {
        if !combined.is_empty() {
            combined.push('\n');
        }
        combined.push_str(&res.stderr);
    }
    let redacted = crate::redact::redact_secrets(&combined).text;
    let path_key = format!("tee_filter_{}.log", Utc::now().timestamp_millis());
    let _ = store.index_content(IndexContentParams {
        worktree: Some(&cwd.to_string_lossy()),
        agent: Some("agent"),
        kind: Some("tee_filter"),
        label: Some(&cmd.join(" ")),
        path: Some(&path_key),
        content: &redacted,
        ..Default::default()
    });

    let masked =
        mask_command_output_with_exit(resolved_profile, &redacted, &path_key, Some(res.exit_code));
    print!("{masked}");
    res.exit_code
}
