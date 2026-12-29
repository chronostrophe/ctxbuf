//! Bounded command-run capture, diagnostic extraction, and run-to-run diffing.

use memchr::{memchr, memmem::Finder};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, VecDeque};
use std::fmt::{self, Write as _};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::LazyLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

const OUTPUT_BYTES: usize = 4096;
const PREVIEW_BYTES: usize = 384;
const LINE_BYTES: usize = 4096;
const ROWS: usize = 6;
const DEFAULT_TIMEOUT_MS: u64 = 120_000;
const MAX_INDEX_BYTES: u64 = 50 * 1024 * 1024;

#[allow(dead_code)]
pub(crate) const USAGE: &str = "\
  capture [--timeout-ms N] -- PROGRAM [ARG...]   Run once; keep the full log locally\n\
  recent [--json]                              List recent completed runs\n\
  show RUN [--json]                            Inspect a captured run\n\
  diff BEFORE AFTER [--json]                   Compare recognized diagnostics\n\
  log RUN START [END]                          Preview a 1-based log line range\n\
  search --run RUN TEXT [--json]               Find literal text in a captured log\n\
  index FILE                                   Index a workspace text file\n\
  search QUERY [--json]                        Find ranked snippets in indexed files\n\
  (state dir: --home DIR > $CTXBUF_HOME > ~/.ctxbuf)\n";

struct Report {
    text: String,
    clipped: bool,
}

impl Report {
    fn new() -> Self {
        Self {
            text: String::new(),
            clipped: false,
        }
    }

    fn preview(&mut self, text: &str) -> fmt::Result {
        self.write_str(&preview_text(text))
    }

    fn print(self) -> io::Result<()> {
        let mut out = io::stdout().lock();
        out.write_all(self.text.as_bytes())?;
        if self.clipped {
            out.write_all(b"\n[preview limit reached]\n")?;
        }
        out.flush()
    }
}

impl fmt::Write for Report {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        if !self.clipped {
            for ch in text.chars() {
                if ch.is_control() && ch != '\n' && ch != '\t' {
                    continue;
                }
                if self.text.len() + ch.len_utf8() > OUTPUT_BYTES - 32 {
                    self.clipped = true;
                    break;
                }
                self.text.push(ch);
            }
        }
        Ok(())
    }
}

/// The bounded preview shown for a value in human output (trailing newlines
/// trimmed, clipped to `PREVIEW_BYTES` with an ellipsis). JSON output uses
/// the same preview so both forms stay bounded and consistent.
fn preview_text(text: &str) -> String {
    let trimmed = text.trim_end_matches(['\r', '\n']);
    let end = trimmed.floor_char_boundary(PREVIEW_BYTES);
    let mut preview = trimmed[..end].to_owned();
    if end < trimmed.len() {
        preview.push('…');
    }
    preview
}

/// Print one JSON value to stdout. This bypasses [`Report`], whose preview
/// cap would corrupt JSON by clipping it; callers build the whole value
/// first (with the same row/preview bounds as human output) so a failure
/// never leaves partial JSON on stdout.
fn print_json(value: &Value) -> WorkResult<()> {
    let mut out = io::stdout().lock();
    writeln!(out, "{}", serde_json::to_string_pretty(value)?)?;
    out.flush()?;
    Ok(())
}

struct Workspace {
    root: PathBuf,
    state: PathBuf,
}

fn workspace_state_dir(home: &Path, cwd: &Path) -> PathBuf {
    let root = cwd
        .ancestors()
        .find(|dir| dir.join(".git").exists())
        .unwrap_or(cwd);
    // Fixed, stable FNV-1a (not Rust's version-dependent DefaultHasher).
    let key =
        root.as_os_str()
            .as_encoded_bytes()
            .iter()
            .fold(0xcbf29ce484222325_u64, |hash, byte| {
                let byte = if cfg!(windows) {
                    byte.to_ascii_lowercase()
                } else {
                    *byte
                };
                (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
            });
    home.join(format!("{key:016x}"))
}

pub(crate) fn workspace_runs_dir(state_home: &Path, cwd: &Path) -> Option<PathBuf> {
    let canon_cwd = fs::canonicalize(cwd).unwrap_or_else(|_| cwd.to_path_buf());
    let runs = workspace_state_dir(state_home, &canon_cwd).join("runs");
    runs.is_dir().then_some(runs)
}

impl Workspace {
    fn open(home: Option<&Path>) -> io::Result<Self> {
        let cwd = fs::canonicalize(std::env::current_dir()?)?;
        let root = cwd
            .ancestors()
            .find(|dir| dir.join(".git").exists())
            .unwrap_or(&cwd);
        let home = crate::cli::state_dir(home).map_err(io::Error::other)?;
        Ok(Self {
            root: root.to_path_buf(),
            state: workspace_state_dir(&home, root),
        })
    }

    fn runs(&self) -> PathBuf {
        self.state.join("runs")
    }

    fn index_path(&self) -> PathBuf {
        self.state.join("index.db")
    }

    fn run_dir(&self, id: &str) -> io::Result<PathBuf> {
        if !valid_id(id) {
            return Err(io::Error::other(
                "invalid run ID; use an ID printed by capture or recent",
            ));
        }
        Ok(self.runs().join(id))
    }
}

fn valid_id(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 20 | 31) {
                b == b'-'
            } else {
                b.is_ascii_digit()
            }
        })
}

#[derive(Serialize, Deserialize)]
struct RunStatus {
    exit_code: i32,
    timed_out: bool,
    bytes: u64,
    program: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    spawn_error: Option<String>,
}

fn load_status(dir: &Path) -> Result<RunStatus, Box<dyn std::error::Error>> {
    let file = File::open(dir.join("status.json"))?;
    Ok(serde_json::from_reader(BufReader::new(file))?)
}

fn create_run(workspace: &Workspace) -> io::Result<(String, PathBuf)> {
    let runs = workspace.runs();
    fs::create_dir_all(&runs)?;
    let micros = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_micros();
    let prefix = format!("{micros:020}-{:010}", std::process::id());
    for suffix in 0..10_000 {
        let id = format!("{prefix}-{suffix:04}");
        let dir = runs.join(&id);
        match fs::create_dir(&dir) {
            Ok(()) => return Ok((id, dir)),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err),
        }
    }
    Err(io::Error::other("no free run ID"))
}

type WorkResult<T> = Result<T, Box<dyn std::error::Error>>;

fn capture(
    workspace: &Workspace,
    program: &str,
    args: &[String],
    timeout_ms: u64,
    out: &mut Report,
) -> WorkResult<i32> {
    let (id, dir) = create_run(workspace)?;
    let log_path = dir.join("output.log");
    let log = OpenOptions::new()
        .append(true)
        .create_new(true)
        .open(&log_path)?;
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log);
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);
    let (exit_code, timed_out, spawn_error) = match command.spawn() {
        Ok(mut child) => match wait_with_timeout(&mut child, Duration::from_millis(timeout_ms))? {
            Some(status) => (status.code().unwrap_or(1), false, None),
            None => (124, true, None),
        },
        Err(err) => (127, false, Some(err.to_string())),
    };
    let status = RunStatus {
        exit_code,
        timed_out,
        bytes: fs::metadata(&log_path)?.len(),
        program: program.to_owned(),
        spawn_error,
    };
    let pending = dir.join("status.pending");
    serde_json::to_writer(File::create(&pending)?, &status)?;
    fs::rename(&pending, dir.join("status.json"))?;
    show(&id, &log_path, &status, out, false)?;
    Ok(exit_code)
}

// Scan physical lines. Keep just a display prefix plus enough carry to match
// a literal that straddles two buffered reads, even on arbitrarily long lines.
fn scan_log(
    path: &Path,
    needle: Option<&str>,
    mut visit: impl FnMut(u64, &[u8], bool, bool) -> bool,
) -> io::Result<()> {
    let mut input = BufReader::new(File::open(path)?);
    let finder = needle.map(|s| Finder::new(s.as_bytes()));
    let overlap = needle.map_or(0, |s| s.len() - 1);
    let mut carry = Vec::with_capacity(overlap * 2);
    let mut prefix = Vec::with_capacity(LINE_BYTES);
    let mut excerpt = Vec::new();
    let mut line_no = 1;
    let mut clipped = false;
    loop {
        let buf = input.fill_buf()?;
        if buf.is_empty() {
            if !prefix.is_empty() {
                let matched = !excerpt.is_empty();
                visit(
                    line_no,
                    if matched { &excerpt } else { &prefix },
                    clipped,
                    matched,
                );
            }
            return Ok(());
        }
        let newline = memchr(b'\n', buf);
        let part = &buf[..newline.unwrap_or(buf.len())];
        let take = part.len().min(LINE_BYTES - prefix.len());
        prefix.extend_from_slice(&part[..take]);
        clipped |= take < part.len();
        if let Some(finder) = &finder
            && excerpt.is_empty()
        {
            let mut crossing = None;
            if !carry.is_empty() {
                carry.extend_from_slice(&part[..overlap.min(part.len())]);
                crossing = finder.find(&carry).map(|at| (carry.as_slice(), at));
            }
            if let Some((data, at)) = crossing.or_else(|| finder.find(part).map(|at| (part, at))) {
                let start = at.saturating_sub(64);
                let end = (at + overlap + 1 + 63).min(data.len());
                excerpt.extend_from_slice(&data[start..end]);
            } else if newline.is_none() && overlap != 0 {
                if part.len() >= overlap {
                    carry.clear();
                    carry.extend_from_slice(&part[part.len() - overlap..]);
                } else if carry.is_empty() {
                    carry.extend_from_slice(part);
                } else if carry.len() > overlap {
                    carry.drain(..carry.len() - overlap);
                }
            }
        }
        let consumed = part.len() + usize::from(newline.is_some());
        input.consume(consumed);
        if newline.is_some() {
            let matched = !excerpt.is_empty();
            if !visit(
                line_no,
                if matched { &excerpt } else { &prefix },
                clipped,
                matched,
            ) {
                return Ok(());
            }
            line_no += 1;
            prefix.clear();
            carry.clear();
            clipped = false;
            excerpt.clear();
        }
    }
}

#[derive(Default)]
struct Occurrences {
    first_line: u64,
    count: u64,
}

type Diagnostics = BTreeMap<String, Occurrences>;

fn analyze(path: &Path, keep_tail: bool) -> io::Result<(Diagnostics, VecDeque<(u64, String)>)> {
    static DIAGNOSTIC: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?ix)^(?:(?:error(?:\[[\w-]+\])?|fatal(?:\s+error)?|\w+(?:Error|Exception))\s*:|FAILED\s|.+?:\s+(?:fatal\s+)?error(?:\s|:))")
            .expect("valid diagnostic regex")
    });
    let mut diagnostics = Diagnostics::new();
    let mut tail = VecDeque::new();
    scan_log(path, None, |line, bytes, _, _| {
        let text = String::from_utf8_lossy(bytes);
        let text = text.trim();
        if DIAGNOSTIC.is_match(text) {
            let item = if let Some(item) = diagnostics.get_mut(text) {
                item
            } else {
                diagnostics.entry(text.to_owned()).or_default()
            };
            if item.count == 0 {
                item.first_line = line;
            }
            item.count += 1;
        } else if keep_tail && diagnostics.is_empty() && !text.is_empty() {
            let mut saved = if tail.len() == 4 {
                let (_, mut saved): (u64, String) = tail.pop_front().expect("four tail entries");
                saved.clear();
                saved
            } else {
                String::new()
            };
            saved.push_str(text);
            tail.push_back((line, saved));
        }
        true
    })?;
    Ok((diagnostics, tail))
}

fn status_line(id: &str, status: &RunStatus, out: &mut Report) -> fmt::Result {
    write!(
        out,
        "run={id} exit={}{} bytes={} program=",
        status.exit_code,
        if status.timed_out { " (timeout)" } else { "" },
        status.bytes
    )?;
    out.preview(&status.program)?;
    writeln!(out)
}

/// JSON form of one `status_line`: the same fields, with `program` (and
/// `spawn_error`, when present) preview-bounded exactly as human output.
fn run_json(id: &str, status: &RunStatus) -> Value {
    let mut run = json!({
        "run": id,
        "exit_code": status.exit_code,
        "timed_out": status.timed_out,
        "bytes": status.bytes,
        "program": preview_text(&status.program),
    });
    if let Some(error) = &status.spawn_error {
        run["spawn_error"] = json!(preview_text(error));
    }
    run
}

fn diagnostic_json(line: u64, count: u64, message: &str) -> Value {
    json!({ "line": line, "count": count, "message": preview_text(message) })
}

fn show(id: &str, path: &Path, status: &RunStatus, out: &mut Report, json: bool) -> WorkResult<()> {
    if json {
        let mut value = run_json(id, status);
        value["log"] = json!(path.display().to_string());
        if status.spawn_error.is_some() {
            value["diagnostic_count"] = json!(0);
            value["diagnostics"] = json!([]);
            value["tail"] = json!([]);
            return print_json(&value);
        }
        let (diagnostics, tail) = analyze(path, status.exit_code != 0)?;
        // Same earliest-`ROWS` selection as the human listing below.
        let mut first = BinaryHeap::new();
        for (message, item) in &diagnostics {
            first.push((item.first_line, message, item.count));
            if first.len() > ROWS {
                first.pop();
            }
        }
        value["diagnostic_count"] = json!(diagnostics.len());
        value["diagnostics"] = json!(
            first
                .into_sorted_vec()
                .into_iter()
                .map(|(line, message, count)| diagnostic_json(line, count, message))
                .collect::<Vec<_>>()
        );
        value["tail"] = if diagnostics.is_empty() {
            json!(
                tail.into_iter()
                    .map(|(line, message)| json!({
                        "line": line,
                        "message": preview_text(&message),
                    }))
                    .collect::<Vec<_>>()
            )
        } else {
            json!([])
        };
        return print_json(&value);
    }
    status_line(id, status, out)?;
    writeln!(out, "Log: {}", path.display())?;
    if let Some(error) = &status.spawn_error {
        write!(out, "Could not start: ")?;
        out.preview(error)?;
        writeln!(out)?;
        return Ok(());
    }
    let (diagnostics, tail) = analyze(path, status.exit_code != 0)?;
    writeln!(out, "{} distinct recognized diagnostics", diagnostics.len())?;
    // Only the earliest few are displayed. Don't sort the whole diagnostic set.
    let mut first = BinaryHeap::new();
    for (message, item) in &diagnostics {
        first.push((item.first_line, message, item.count));
        if first.len() > ROWS {
            first.pop();
        }
    }
    for (line, message, count) in first.into_sorted_vec() {
        write!(out, "  L{line} ({count}×): ")?;
        out.preview(message)?;
        writeln!(out)?;
    }
    if diagnostics.is_empty() && !tail.is_empty() {
        writeln!(out, "Last non-empty output lines:")?;
        for (line, message) in tail {
            write!(out, "  L{line}: ")?;
            out.preview(&message)?;
            writeln!(out)?;
        }
    }
    if diagnostics.len() > ROWS {
        writeln!(
            out,
            "  … {} more; use search or log",
            diagnostics.len() - ROWS
        )?;
    }
    Ok(())
}

fn diff(
    workspace: &Workspace,
    before: &str,
    after: &str,
    out: &mut Report,
    json: bool,
) -> WorkResult<()> {
    let before_dir = workspace.run_dir(before)?;
    let after_dir = workspace.run_dir(after)?;
    let before_status = load_status(&before_dir)?;
    let after_status = load_status(&after_dir)?;
    if json {
        // Checked before printing anything, so an error never follows
        // partial JSON on stdout (same message as the human path).
        if before_status.spawn_error.is_some() || after_status.spawn_error.is_some() {
            return Err(io::Error::other(
                "cannot compare diagnostics: a command did not start; use show",
            )
            .into());
        }
        let (old, _) = analyze(&before_dir.join("output.log"), false)?;
        let (new, _) = analyze(&after_dir.join("output.log"), false)?;
        // Same first-three-per-category bound as the human listing below;
        // `counts` always reports the full totals.
        let mut added = Vec::new();
        let mut cleared = Vec::new();
        let mut kept = Vec::new();
        for (message, item) in &new {
            if let Some(previous) = old.get(message) {
                if kept.len() < 3 {
                    kept.push(json!({
                        "line": item.first_line,
                        "before_count": previous.count,
                        "after_count": item.count,
                        "message": preview_text(message),
                    }));
                }
            } else if added.len() < 3 {
                added.push(diagnostic_json(item.first_line, item.count, message));
            }
        }
        for (message, item) in &old {
            if !new.contains_key(message) && cleared.len() < 3 {
                cleared.push(diagnostic_json(item.first_line, item.count, message));
            }
        }
        let shared = new.keys().filter(|key| old.contains_key(*key)).count();
        return print_json(&json!({
            "before": run_json(before, &before_status),
            "after": run_json(after, &after_status),
            "counts": {
                "new": new.len() - shared,
                "cleared": old.len() - shared,
                "still_present": shared,
            },
            "new": added,
            "cleared": cleared,
            "still_present": kept,
        }));
    }
    status_line(before, &before_status, out)?;
    status_line(after, &after_status, out)?;
    if before_status.spawn_error.is_some() || after_status.spawn_error.is_some() {
        return Err(io::Error::other(
            "cannot compare diagnostics: a command did not start; use show",
        )
        .into());
    }
    let (old, _) = analyze(&before_dir.join("output.log"), false)?;
    let (new, _) = analyze(&after_dir.join("output.log"), false)?;
    let shared = new.keys().filter(|key| old.contains_key(*key)).count();
    writeln!(
        out,
        "Recognized diagnostics: {} new, {} cleared, {shared} still present",
        new.len() - shared,
        old.len() - shared
    )?;
    if before_status.timed_out || after_status.timed_out {
        writeln!(out, "Timed-out runs may have incomplete diagnostics.")?;
    }
    if old.is_empty()
        && new.is_empty()
        && (before_status.exit_code != 0 || after_status.exit_code != 0)
    {
        writeln!(
            out,
            "A run failed without recognized diagnostics; use show or log."
        )?;
    }
    let mut added = 0;
    let mut cleared = 0;
    let mut kept = 0;
    for (message, item) in &new {
        if let Some(previous) = old.get(message) {
            kept += 1;
            if kept <= 3 {
                write!(
                    out,
                    "  = L{} ({} → {}): ",
                    item.first_line, previous.count, item.count
                )?;
                out.preview(message)?;
                writeln!(out)?;
            }
        } else {
            added += 1;
            if added <= 3 {
                write!(out, "  + L{}: ", item.first_line)?;
                out.preview(message)?;
                writeln!(out)?;
            }
        }
    }
    for (message, item) in &old {
        if !new.contains_key(message) {
            cleared += 1;
            if cleared <= 3 {
                write!(out, "  - L{}: ", item.first_line)?;
                out.preview(message)?;
                writeln!(out)?;
            }
        }
    }
    if added > 3 || cleared > 3 || kept > 3 {
        writeln!(
            out,
            "  More entries omitted; inspect the source runs with show or search."
        )?;
    }
    Ok(())
}

fn recent(workspace: &Workspace, out: &mut Report, json: bool) -> WorkResult<()> {
    let entries = match fs::read_dir(workspace.runs()) {
        Ok(entries) => entries,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            if json {
                return print_json(&json!({ "runs": [] }));
            }
            writeln!(out, "No completed runs in this workspace.")?;
            return Ok(());
        }
        Err(err) => return Err(err.into()),
    };
    let mut latest = BinaryHeap::new();
    for entry in entries {
        let id = entry?.file_name().to_string_lossy().into_owned();
        if valid_id(&id) && workspace.run_dir(&id)?.join("status.json").is_file() {
            latest.push(Reverse(id));
            if latest.len() > ROWS {
                latest.pop();
            }
        }
    }
    if json {
        // Load every status before printing, so a failure cannot leave
        // partial JSON on stdout.
        let mut runs = Vec::new();
        for Reverse(id) in latest.into_sorted_vec() {
            runs.push(run_json(&id, &load_status(&workspace.run_dir(&id)?)?));
        }
        return print_json(&json!({ "runs": runs }));
    }
    if latest.is_empty() {
        writeln!(out, "No completed runs in this workspace.")?;
    }
    for Reverse(id) in latest.into_sorted_vec() {
        status_line(&id, &load_status(&workspace.run_dir(&id)?)?, out)?;
    }
    Ok(())
}

fn preview_log(
    workspace: &Workspace,
    id: &str,
    needle: Option<&str>,
    start: u64,
    end: u64,
    out: &mut Report,
    json: bool,
) -> WorkResult<()> {
    let dir = workspace.run_dir(id)?;
    let path = dir.join("output.log");
    if !json {
        writeln!(out, "Log: {}", path.display())?;
    }
    let mut rows = 0;
    let mut more = false;
    let mut matches = Vec::new();
    scan_log(&path, needle, |line, bytes, clipped, matched| {
        if line < start || (needle.is_some() && !matched) {
            return true;
        }
        if line > end {
            return false;
        }
        if needle.is_some() && rows == ROWS {
            more = true;
            return false;
        }
        rows += 1;
        if json {
            matches.push(json!({
                "line": line,
                "text": preview_text(&String::from_utf8_lossy(bytes)),
                "clipped": clipped,
            }));
        } else {
            // Formatting into Report cannot fail.
            let _ = write!(out, "L{line}: ");
            let _ = out.preview(&String::from_utf8_lossy(bytes));
            if clipped {
                let _ = write!(out, " [long line; see raw log]");
            }
            let _ = writeln!(out);
        }
        line < end && !out.clipped
    })?;
    if json {
        return print_json(&json!({
            "run": id,
            "query": needle,
            "log": path.display().to_string(),
            "matches": matches,
            "more": more,
        }));
    }
    if rows == 0 {
        writeln!(out, "No matching lines.")?;
    } else if more {
        writeln!(
            out,
            "More matches omitted; narrow the search or inspect the raw log."
        )?;
    }
    Ok(())
}

fn index(workspace: &Workspace, name: &str, out: &mut Report) -> WorkResult<()> {
    let path = fs::canonicalize(name)?;
    if !path.starts_with(&workspace.root) || !path.is_file() {
        return Err(
            io::Error::other("index expects a regular file inside the current workspace").into(),
        );
    }
    let mut file = File::open(&path)?;
    let metadata = file.metadata()?;
    if metadata.len() > MAX_INDEX_BYTES {
        return Err(io::Error::other("file exceeds the 50 MiB index limit").into());
    }
    let mut text = String::new();
    (&mut file)
        .take(MAX_INDEX_BYTES + 1)
        .read_to_string(&mut text)?;
    if text.len() as u64 > MAX_INDEX_BYTES || text.contains('\0') {
        return Err(
            io::Error::other("index expects a UTF-8 text file no larger than 50 MiB").into(),
        );
    }
    let relative = path
        .strip_prefix(&workspace.root)?
        .to_str()
        .ok_or_else(|| io::Error::other("index expects a UTF-8 file path"))?;
    let relative = relative.replace('\\', "/");
    let chunks = diag_index::replace(&workspace.index_path(), &relative, &text)?;
    writeln!(
        out,
        "Indexed {relative} ({} bytes, {chunks} chunks)",
        text.len()
    )?;
    Ok(())
}

fn search(workspace: &Workspace, query: &str, out: &mut Report, json: bool) -> WorkResult<()> {
    let (total, hits) = diag_index::lookup(&workspace.index_path(), query, ROWS)?;
    if json {
        return print_json(&json!({
            "query": query,
            "total": total,
            "hits": hits
                .into_iter()
                .map(|hit| json!({
                    "path": hit.path,
                    "start_line": hit.start_line,
                    "end_line": hit.end_line,
                    "snippet": preview_text(&hit.snippet),
                }))
                .collect::<Vec<_>>(),
        }));
    }
    writeln!(out, "{total} indexed matches; showing {}", hits.len())?;
    for hit in hits {
        writeln!(out, "{}:{}-{}", hit.path, hit.start_line, hit.end_line)?;
        out.preview(&hit.snippet)?;
        writeln!(out)?;
    }
    Ok(())
}

fn positive_number(text: &str) -> WorkResult<u64> {
    let value = text.parse()?;
    if value == 0 {
        return Err(io::Error::other("expected a positive integer").into());
    }
    Ok(value)
}

fn execute(args: &[String], home: Option<&Path>, out: &mut Report) -> WorkResult<i32> {
    let workspace = Workspace::open(home)?;
    match args {
        [cmd, rest @ ..] if cmd == "capture" => {
            let (timeout_ms, rest) = match rest {
                [flag, value, rest @ ..] if flag == "--timeout-ms" => {
                    (positive_number(value)?, rest)
                }
                _ => (DEFAULT_TIMEOUT_MS, rest),
            };
            if let [separator, program, args @ ..] = rest
                && separator == "--"
                && !program.is_empty()
            {
                return capture(&workspace, program, args, timeout_ms, out);
            }
            return Err(
                io::Error::other("expected capture [--timeout-ms N] -- PROGRAM [ARG...]").into(),
            );
        }
        [cmd] if cmd == "recent" => recent(&workspace, out, false)?,
        [cmd, flag] if cmd == "recent" && flag == "--json" => recent(&workspace, out, true)?,
        [cmd, id] if cmd == "show" => {
            let dir = workspace.run_dir(id)?;
            show(id, &dir.join("output.log"), &load_status(&dir)?, out, false)?;
        }
        [cmd, id, flag] if cmd == "show" && flag == "--json" => {
            let dir = workspace.run_dir(id)?;
            show(id, &dir.join("output.log"), &load_status(&dir)?, out, true)?;
        }
        [cmd, id, flag] if cmd == "show" && flag == "--sarif" => {
            let dir = workspace.run_dir(id)?;
            let status = load_status(&dir)?;
            let content = fs::read_to_string(dir.join("output.log")).unwrap_or_default();
            let redacted = crate::redact::redact_secrets(&content).text;
            let report = crate::parsers::parse_log_text(&redacted, Some(status.exit_code));
            let sarif = crate::parsers::to_sarif(&report, id);
            print_json(&sarif)?;
        }
        [cmd, old, new] if cmd == "diff" => diff(&workspace, old, new, out, false)?,
        [cmd, old, new, flag] if cmd == "diff" && flag == "--json" => {
            diff(&workspace, old, new, out, true)?
        }
        [cmd, id, first, rest @ ..] if cmd == "log" && rest.len() <= 1 => {
            let start = positive_number(first)?;
            let end = rest
                .first()
                .map_or(Ok(start.saturating_add(7)), |value| positive_number(value))?;
            if end < start || end - start >= 100 {
                return Err(
                    io::Error::other("expected a forward range of at most 100 lines").into(),
                );
            }
            preview_log(&workspace, id, None, start, end, out, false)?;
        }
        [cmd, flag, id, query]
            if cmd == "search"
                && flag == "--run"
                && !query.trim().is_empty()
                && query.len() <= 256
                && !query.contains('\n') =>
        {
            preview_log(&workspace, id, Some(query), 1, u64::MAX, out, false)?;
        }
        [cmd, flag, id, query, json_flag]
            if cmd == "search"
                && flag == "--run"
                && json_flag == "--json"
                && !query.trim().is_empty()
                && query.len() <= 256
                && !query.contains('\n') =>
        {
            preview_log(&workspace, id, Some(query), 1, u64::MAX, out, true)?;
        }
        [cmd, query] if cmd == "search" && !query.trim().is_empty() && query.len() <= 256 => {
            search(&workspace, query, out, false)?
        }
        [cmd, query, flag]
            if cmd == "search"
                && flag == "--json"
                && !query.trim().is_empty()
                && query.len() <= 256 =>
        {
            search(&workspace, query, out, true)?
        }
        [cmd, path] if cmd == "index" => index(&workspace, path, out)?,
        _ => {
            return Err(io::Error::other(
                "invalid arguments; see ctxbuf --help (queries: 1–256 bytes)",
            )
            .into());
        }
    }
    Ok(0)
}

pub(crate) fn dispatch(args: &[String], home: Option<&Path>) -> i32 {
    let mut out = Report::new();
    let code = match execute(args, home, &mut out) {
        Ok(code) => code,
        Err(err) => {
            let _ = write!(out, "ctxbuf: ");
            let _ = out.preview(&err.to_string());
            let _ = writeln!(out);
            1
        }
    };
    if let Err(err) = out.print()
        && err.kind() != io::ErrorKind::BrokenPipe
    {
        eprintln!("ctxbuf: {err}");
        return 1;
    }
    code
}

// --- Process timeout helper ---
use std::process::{Child, ExitStatus};
use std::thread;
use std::time::Instant;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn kill(child: &mut Child) {
    #[cfg(windows)]
    {
        let pid = child.id().to_string();
        let _ = Command::new("taskkill.exe")
            .args(["/F", "/T", "/PID", &pid])
            .creation_flags(CREATE_NO_WINDOW)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

fn wait_with_timeout(child: &mut Child, timeout: Duration) -> io::Result<Option<ExitStatus>> {
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(Some(status)),
            Ok(None) => {
                let remaining = timeout.saturating_sub(start.elapsed());
                if remaining.is_zero() {
                    kill(child);
                    return Ok(None);
                }
                thread::sleep(remaining.min(Duration::from_millis(10)));
            }
            Err(err) => {
                kill(child);
                return Err(err);
            }
        }
    }
}

// --- Per-workspace FTS5 file index helper ---
pub mod diag_index {
    use rusqlite::{Connection, OpenFlags, params};
    use std::fmt::Write as _;
    use std::fs;
    use std::path::Path;
    use std::time::Duration;

    const CHUNK_BYTES: usize = 4096;
    const CHUNK_LINES: usize = 12;

    type IndexResult<T> = Result<T, Box<dyn std::error::Error>>;

    pub fn replace(db: &Path, path: &str, text: &str) -> IndexResult<usize> {
        if let Some(parent) = db.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut conn = Connection::open(db)?;
        conn.busy_timeout(Duration::from_secs(3))?;
        let tx = conn.transaction()?;
        tx.execute_batch(
            "CREATE VIRTUAL TABLE IF NOT EXISTS chunks USING fts5(
            path UNINDEXED, first_line UNINDEXED, last_line UNINDEXED, body,
            tokenize='porter unicode61'
        );",
        )?;
        tx.execute("DELETE FROM chunks WHERE path = ?1", [path])?;
        let mut count = 0;
        {
            let mut insert = tx.prepare("INSERT INTO chunks VALUES (?1, ?2, ?3, ?4)")?;
            let mut rows = text.split_inclusive('\n').enumerate().peekable();
            let mut offset = 0;
            while let Some((line_no, line)) = rows.next() {
                let first = line_no + 1;
                let mut last = first;
                let mut bytes = line.len();
                while last - first + 1 < CHUNK_LINES {
                    let Some((_, next)) = rows.peek() else { break };
                    if bytes + next.len() > CHUNK_BYTES {
                        break;
                    }
                    bytes += next.len();
                    last += 1;
                    rows.next();
                }
                let mut body = &text[offset..offset + bytes];
                // Split exceptional long lines without losing their original line number.
                while !body.is_empty() {
                    let take = body.floor_char_boundary(CHUNK_BYTES);
                    insert.execute(params![path, first, last, &body[..take]])?;
                    count += 1;
                    body = &body[take..];
                }
                offset += bytes;
            }
        }
        tx.commit()?;
        Ok(count)
    }

    pub struct Hit {
        pub path: String,
        pub start_line: u64,
        pub end_line: u64,
        pub snippet: String,
    }

    pub fn lookup(db: &Path, query: &str, limit: usize) -> IndexResult<(usize, Vec<Hit>)> {
        if !db.try_exists()? {
            return Ok((0, Vec::new()));
        }
        let mut expression = String::with_capacity(query.len() + 8);
        for word in query
            .split_whitespace()
            .filter(|word| word.chars().any(char::is_alphanumeric))
        {
            if !expression.is_empty() {
                expression.push(' ');
            }
            // Always treat the input as literal terms, not FTS operators.
            write!(expression, "\"{}\"", word.replace('"', "\"\""))?;
        }
        if expression.is_empty() {
            return Ok((0, Vec::new()));
        }
        let conn = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        conn.busy_timeout(Duration::from_secs(3))?;
        let total = conn.query_row(
            "SELECT count(*) FROM chunks WHERE chunks MATCH ?1",
            [&expression],
            |row| row.get(0),
        )?;
        let mut stmt = conn.prepare(
            "SELECT path, first_line, last_line, snippet(chunks, 3, '', '', '…', 24)
         FROM chunks WHERE chunks MATCH ?1 ORDER BY rank, path, first_line, rowid LIMIT ?2",
        )?;
        let hits = stmt.query_map(params![expression, limit], |row| {
            Ok(Hit {
                path: row.get(0)?,
                start_line: row.get(1)?,
                end_line: row.get(2)?,
                snippet: row.get(3)?,
            })
        })?;
        Ok((total, hits.collect::<rusqlite::Result<_>>()?))
    }
}
