use crate::adapters::install_target_with_options;
use crate::format::{apply_color_policy, color_enabled};
use crate::handoff::build_handoff_packet;
use crate::mcp::{McpProfile, run_mcp_stdio_with_options};
use crate::store::ContextModeStore;
use std::env;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

const HELP: &str = "\
ctxbuf — local indexed context buffer for AI coding agents

Usage:
  ctxbuf [--home DIR] [mcp [--profile full|readonly]]
                                                 Run stdio MCP server (default)
  ctxbuf capture [--timeout-ms N] -- CMD [ARGS]  Run once; store full output locally
  ctxbuf recent [--json]                         List recent captured runs
  ctxbuf show RUN [--json | --sarif]             Inspect a captured run's diagnostics
  ctxbuf diff BEFORE AFTER [--json]              Diff recognized diagnostics between runs
  ctxbuf log RUN START [END]                     Print a 1-based line range from a run log
  ctxbuf search --run RUN TEXT [--json]          Search literal text in a captured run log
  ctxbuf search QUERY [--json]                   Search indexed workspace files
  ctxbuf index FILE                              Index a workspace text file into FTS5
  ctxbuf checkpoint [show|clear]                 Manage worktree resume checkpoint
  ctxbuf handoff                                 Generate a compact redacted handoff packet
  ctxbuf tee-filter                              Filter noisy stdin through the secret-safe tee
  ctxbuf hook <event> [--format claude|codex|gemini]
                                                 Permission-safe advisory hook handler
  ctxbuf bench [--json]                          Run Loss & Recall eval ledger
  ctxbuf install --target <claude|codex|gemini|omp> [--mcp-only]
                                                 Wire ctxbuf MCP config (and optional hooks)
  ctxbuf --version | -V                          Print version
  ctxbuf --help | -h                             Print this help

State directory: --home DIR > $CTXBUF_HOME > ~/.ctxbuf (DIR must be absolute)
Environment: CTXBUF_PROFILE=full|readonly, CTXBUF_MAX_MCP_BYTES=8800
";

/// Print `text` to stdout, stripping ANSI escapes when `NO_COLOR` is set
/// or stdout is not a TTY (see [`crate::format::color_enabled`]).
fn print_stdout(text: &str) {
    print!("{}", apply_color_policy(text, color_enabled()));
}

/// Like [`print_stdout`], with a trailing newline.
fn println_stdout(text: &str) {
    println!("{}", apply_color_policy(text, color_enabled()));
}

fn home_dir() -> Result<PathBuf, String> {
    env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| "could not determine home directory".to_string())
}

/// Resolve the ctxbuf state directory, shared by every subcommand.
///
/// Precedence: `--home <DIR>` > `CTXBUF_HOME` > `~/.ctxbuf`. An explicit
/// `--home` or `CTXBUF_HOME` must be a non-empty absolute path; a relative
/// or empty value is an error rather than silently falling back, so state
/// never lands in an unexpected directory.
pub(crate) fn resolve_state_dir(
    flag: Option<&Path>,
    env_home: Option<OsString>,
    user_home: Option<OsString>,
) -> Result<PathBuf, String> {
    if let Some(dir) = flag {
        if dir.as_os_str().is_empty() || !dir.is_absolute() {
            return Err(format!(
                "--home must be an absolute directory, got '{}'",
                dir.display()
            ));
        }
        return Ok(dir.to_path_buf());
    }
    if let Some(dir) = env_home {
        let dir = PathBuf::from(dir);
        if dir.as_os_str().is_empty() || !dir.is_absolute() {
            return Err(format!(
                "CTXBUF_HOME must be an absolute directory, got '{}'",
                dir.display()
            ));
        }
        return Ok(dir);
    }
    let home = user_home
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| {
            "could not determine home directory; set CTXBUF_HOME to an absolute state directory"
                .to_string()
        })?;
    Ok(home.join(".ctxbuf"))
}

/// [`resolve_state_dir`] reading the real environment.
pub(crate) fn state_dir(flag: Option<&Path>) -> Result<PathBuf, String> {
    resolve_state_dir(
        flag,
        env::var_os("CTXBUF_HOME"),
        env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }),
    )
}

fn default_store(home: Option<&Path>) -> Result<ContextModeStore, String> {
    Ok(ContextModeStore::new(Some(
        state_dir(home)?.join("store.db"),
    )))
}

/// Open the default store, printing a clean error instead of panicking.
fn open_store(home: Option<&Path>) -> Result<ContextModeStore, i32> {
    default_store(home).map_err(|e| {
        eprintln!("error: {e}");
        1
    })
}

/// Strip a leading global `--home <DIR>` / `--home=<DIR>` flag.
///
/// Only the leading position is parsed, so a captured command's own
/// `--home` argument (after `capture --`) is never touched.
fn take_home_flag(args: Vec<String>) -> Result<(Option<PathBuf>, Vec<String>), String> {
    let mut home: Option<PathBuf> = None;
    let mut rest = args.as_slice();
    loop {
        let value = match rest {
            [flag, value, tail @ ..] if flag == "--home" => {
                rest = tail;
                value.clone()
            }
            [flag, tail @ ..] if flag.starts_with("--home=") => {
                rest = tail;
                flag["--home=".len()..].to_string()
            }
            [flag, ..] if flag == "--home" => {
                return Err("--home requires a directory".to_string());
            }
            _ => break,
        };
        if home.is_some() {
            return Err("--home given more than once".to_string());
        }
        home = Some(PathBuf::from(value));
    }
    // Validate an explicit flag eagerly so even --help/--version fail
    // cleanly on a relative or empty value instead of ignoring it.
    if let Some(dir) = &home {
        resolve_state_dir(Some(dir), None, None)?;
    }
    Ok((home, rest.to_vec()))
}

pub fn dispatch_main() -> i32 {
    let args: Vec<String> = env::args().skip(1).collect();
    let (home, args) = match take_home_flag(args) {
        Ok(pair) => pair,
        Err(e) => {
            eprintln!("error: {e}");
            return 2;
        }
    };
    let home = home.as_deref();
    if args.is_empty() {
        let state = state_dir(home).ok();
        let mut store = match open_store(home) {
            Ok(store) => store,
            Err(code) => return code,
        };
        run_mcp_stdio_with_options(&mut store, McpProfile::from_env(), state.as_deref());
        return 0;
    }

    match args[0].as_str() {
        "mcp" => {
            let mut profile = McpProfile::from_env();
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--profile" => {
                        i += 1;
                        if i >= args.len() {
                            eprintln!("error: --profile requires a value (full|readonly)");
                            return 2;
                        }
                        profile = match McpProfile::parse(&args[i]) {
                            Ok(p) => p,
                            Err(e) => {
                                eprintln!("error: {e}");
                                return 2;
                            }
                        };
                    }
                    other => {
                        eprintln!("error: unknown mcp option '{other}'");
                        return 2;
                    }
                }
                i += 1;
            }
            let state = state_dir(home).ok();
            let mut store = match open_store(home) {
                Ok(store) => store,
                Err(code) => return code,
            };
            run_mcp_stdio_with_options(&mut store, profile, state.as_deref());
            0
        }
        "hook" => crate::hook::dispatch(&args[1..], home),
        "--version" | "-V" | "-v" | "version" => {
            println_stdout(&format!("ctxbuf {VERSION}"));
            0
        }
        "--help" | "-h" | "help" => {
            print_stdout(HELP);
            0
        }
        "capture" | "recent" | "show" | "diff" | "log" | "search" | "index" => {
            crate::diag::dispatch(&args, home)
        }
        "install" => {
            let mut target = String::new();
            let mut mcp_only = false;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--target" | "-t" => {
                        i += 1;
                        if i >= args.len() {
                            eprintln!("error: --target requires a value (claude|codex|gemini|omp)");
                            return 2;
                        }
                        target = args[i].clone();
                    }
                    "--mcp-only" => {
                        mcp_only = true;
                    }
                    other => {
                        eprintln!("error: unknown option '{other}'");
                        return 2;
                    }
                }
                i += 1;
            }
            if target.is_empty() {
                eprintln!("error: specify --target <claude|codex|gemini|omp>");
                return 2;
            }
            let user_home = match home_dir() {
                Ok(h) => h,
                Err(e) => {
                    eprintln!("error: {e}");
                    return 1;
                }
            };
            let bin = match env::current_exe() {
                Ok(p) => p,
                Err(e) => {
                    eprintln!("error: could not resolve current executable: {e}");
                    return 1;
                }
            };
            match install_target_with_options(&target, &user_home, &bin, mcp_only) {
                Ok(files) => {
                    for f in files {
                        println_stdout(&format!("updated: {f}"));
                    }
                    0
                }
                Err(e) => {
                    eprintln!("error: {e}");
                    1
                }
            }
        }
        "handoff" => {
            let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
            let mut store = match open_store(home) {
                Ok(store) => store,
                Err(code) => return code,
            };
            let write = args.iter().any(|a| a == "--write");
            match build_handoff_packet(&mut store, &cwd, None, None, write) {
                Ok(pkt) => {
                    println_stdout(&pkt.markdown);
                    0
                }
                Err(e) => {
                    eprintln!("error: {e}");
                    1
                }
            }
        }
        "checkpoint" => {
            let sub = args.get(1).map(|s| s.as_str()).unwrap_or("show");
            let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
            let mut store = match open_store(home) {
                Ok(store) => store,
                Err(code) => return code,
            };
            match sub {
                "show" => match store.get_checkpoint(&cwd.to_string_lossy()) {
                    Some(cp) => {
                        println_stdout(&serde_json::to_string_pretty(&cp).unwrap_or_default());
                        0
                    }
                    None => {
                        println_stdout("No checkpoint recorded for this worktree.");
                        0
                    }
                },
                "clear" => {
                    store.clear_checkpoint(&cwd.to_string_lossy());
                    println_stdout("Checkpoint cleared.");
                    0
                }
                other => {
                    eprintln!(
                        "error: unknown checkpoint subcommand '{other}' (expected show|clear)"
                    );
                    2
                }
            }
        }
        "tee-filter" => {
            let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
            let mut store = match open_store(home) {
                Ok(store) => store,
                Err(code) => return code,
            };
            let cmd_args = args
                .iter()
                .position(|a| a == "--")
                .map(|idx| &args[idx + 1..])
                .unwrap_or(&args[1..]);
            crate::tee_filter::run_tee_filter("auto", cmd_args, &cwd, &mut store)
        }
        "bench" => crate::bench::run_bench_cli(&args[1..]),
        other => {
            eprintln!("error: unknown command '{other}'\n");
            eprint!("{HELP}");
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(path: &str) -> Option<OsString> {
        Some(OsString::from(path))
    }

    #[test]
    fn state_dir_precedence_flag_over_env_over_default() {
        // Absolute on both Unix and Windows.
        let (flag, env, user) = if cfg!(windows) {
            (r"C:\flag", r"C:\env", r"C:\users\me")
        } else {
            ("/flag", "/env", "/home/me")
        };
        assert_eq!(
            resolve_state_dir(Some(Path::new(flag)), os(env), os(user)).unwrap(),
            PathBuf::from(flag)
        );
        assert_eq!(
            resolve_state_dir(None, os(env), os(user)).unwrap(),
            PathBuf::from(env)
        );
        assert_eq!(
            resolve_state_dir(None, None, os(user)).unwrap(),
            PathBuf::from(user).join(".ctxbuf")
        );
    }

    #[test]
    fn state_dir_rejects_relative_and_empty_overrides() {
        for bad in ["", "relative", "relative/dir"] {
            assert!(resolve_state_dir(Some(Path::new(bad)), None, None).is_err());
            assert!(resolve_state_dir(None, os(bad), None).is_err());
        }
        // No override and no usable home directory is a clean error.
        assert!(resolve_state_dir(None, None, None).is_err());
        assert!(resolve_state_dir(None, None, os("")).is_err());
    }

    #[test]
    fn take_home_flag_only_parses_leading_flag() {
        // Absolute on Unix and Windows (`/tmp/x` is not absolute on Windows).
        let dir = std::env::temp_dir().join("x");
        let (home, rest) = take_home_flag(vec![
            "--home".into(),
            dir.to_string_lossy().into_owned(),
            "recent".into(),
        ])
        .unwrap();
        assert_eq!(home, Some(dir));
        assert_eq!(rest, ["recent"]);

        // A captured command's own --home is left alone.
        let (home, rest) = take_home_flag(vec![
            "capture".into(),
            "--".into(),
            "tool".into(),
            "--home".into(),
            "/tmp/y".into(),
        ])
        .unwrap();
        assert_eq!(home, None);
        assert_eq!(rest.len(), 5);

        assert!(take_home_flag(vec!["--home".into()]).is_err());
        assert!(take_home_flag(vec!["--home".into(), "relative".into()]).is_err());
        assert!(take_home_flag(vec!["--home=".into()]).is_err());
    }
}
