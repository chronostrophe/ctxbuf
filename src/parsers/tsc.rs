use super::{DiagnosticParser, DiagnosticSeverity, ParsedDiagnostic};
use regex::Regex;
use std::sync::LazyLock;

pub struct TscParser;

impl DiagnosticParser for TscParser {
    fn name(&self) -> &'static str {
        "tsc"
    }

    fn matches(&self, sample: &str) -> bool {
        sample.contains("error TS")
    }

    fn parse(&self, content: &str, _exit_code: Option<i32>) -> Vec<ParsedDiagnostic> {
        static TSC_RE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"^(.+?(?:\(\d+,\d+\)|:\d+:\d+))\s*[:-]\s*error\s+(TS\d+):\s+(.+)$")
                .expect("valid regex")
        });

        let mut out = Vec::new();
        for (idx, line) in content.lines().enumerate() {
            let t = line.trim();
            if let Some(caps) = TSC_RE.captures(t) {
                out.push(ParsedDiagnostic {
                    parser: "tsc".to_string(),
                    severity: DiagnosticSeverity::Error,
                    code: caps.get(2).map(|m| m.as_str().to_string()),
                    location: caps.get(1).map(|m| m.as_str().to_string()),
                    message: caps
                        .get(3)
                        .map(|m| m.as_str().to_string())
                        .unwrap_or_else(|| t.to_string()),
                    line: (idx as u64) + 1,
                    is_setup_error: false,
                });
            }
        }
        out
    }
}
