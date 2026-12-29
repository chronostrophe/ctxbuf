use super::{DiagnosticParser, DiagnosticSeverity, ParsedDiagnostic};
use regex::Regex;
use std::sync::LazyLock;

pub struct GenericParser;

impl DiagnosticParser for GenericParser {
    fn name(&self) -> &'static str {
        "generic"
    }

    fn matches(&self, _sample: &str) -> bool {
        true
    }

    fn parse(&self, content: &str, _exit_code: Option<i32>) -> Vec<ParsedDiagnostic> {
        static DIAGNOSTIC: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"(?ix)^(?:(?:error(?:\[[\w-]+\])?|fatal(?:\s+error)?|\w+(?:Error|Exception))\s*:|FAILED\s|.+?:\s+(?:fatal\s+)?error(?:\s|:))")
                .expect("valid diagnostic regex")
        });

        let mut out = Vec::new();
        for (idx, line) in content.lines().enumerate() {
            let t = line.trim();
            if DIAGNOSTIC.is_match(t) {
                out.push(ParsedDiagnostic {
                    parser: "generic".to_string(),
                    severity: DiagnosticSeverity::Error,
                    code: None,
                    location: None,
                    message: t.to_string(),
                    line: (idx as u64) + 1,
                    is_setup_error: false,
                });
            }
        }
        out
    }
}
