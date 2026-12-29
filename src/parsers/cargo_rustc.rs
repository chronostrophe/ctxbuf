use super::{DiagnosticParser, DiagnosticSeverity, ParsedDiagnostic};
use regex::Regex;
use std::sync::LazyLock;

pub struct CargoRustcParser;

impl DiagnosticParser for CargoRustcParser {
    fn name(&self) -> &'static str {
        "cargo"
    }

    fn matches(&self, sample: &str) -> bool {
        sample.contains("error[E")
            || sample.contains("Compiling ")
            || sample.contains("test result:")
            || sample.contains("panicked at ")
    }

    fn parse(&self, content: &str, _exit_code: Option<i32>) -> Vec<ParsedDiagnostic> {
        static ERROR_RE: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"^error(?:\[(E\d+)\])?:\s+(.+)$").expect("valid regex"));
        static WARN_RE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"^warning(?:\[([\w-]+)\])?:\s+(.+)$").expect("valid regex")
        });
        static LOC_RE: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"^\s*-->\s+(.+)$").expect("valid regex"));

        let mut out: Vec<ParsedDiagnostic> = Vec::new();
        for (idx, raw_line) in content.lines().enumerate() {
            let line_no = (idx as u64) + 1;
            let t = raw_line.trim();
            if let Some(caps) = ERROR_RE.captures(t) {
                let code = caps.get(1).map(|m| m.as_str().to_string());
                let msg = caps.get(2).map(|m| m.as_str()).unwrap_or(t);
                out.push(ParsedDiagnostic {
                    parser: "cargo".to_string(),
                    severity: DiagnosticSeverity::Error,
                    code,
                    location: None,
                    message: msg.to_string(),
                    line: line_no,
                    is_setup_error: msg.contains("could not compile")
                        || msg.contains("failed to parse manifest"),
                });
            } else if t.contains("panicked at ") {
                out.push(ParsedDiagnostic {
                    parser: "cargo".to_string(),
                    severity: DiagnosticSeverity::Error,
                    code: Some("PANIC".to_string()),
                    location: None,
                    message: t.to_string(),
                    line: line_no,
                    is_setup_error: false,
                });
            } else if let Some(caps) = LOC_RE.captures(raw_line)
                && let Some(last) = out.last_mut()
                && last.location.is_none()
            {
                last.location = caps.get(1).map(|m| m.as_str().trim().to_string());
            } else if let Some(caps) = WARN_RE.captures(t) {
                let code = caps.get(1).map(|m| m.as_str().to_string());
                let msg = caps.get(2).map(|m| m.as_str()).unwrap_or(t);
                if !msg.starts_with("`") || msg.contains("generated") {
                    out.push(ParsedDiagnostic {
                        parser: "cargo".to_string(),
                        severity: DiagnosticSeverity::Warning,
                        code,
                        location: None,
                        message: msg.to_string(),
                        line: line_no,
                        is_setup_error: false,
                    });
                }
            }
        }
        out
    }
}
