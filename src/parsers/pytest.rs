use super::{DiagnosticParser, DiagnosticSeverity, ParsedDiagnostic};

pub struct PytestParser;

impl DiagnosticParser for PytestParser {
    fn name(&self) -> &'static str {
        "pytest"
    }

    fn matches(&self, sample: &str) -> bool {
        sample.contains("=== FAILURES ===")
            || sample.contains("=== ERRORS ===")
            || sample.contains("short test summary info")
            || sample.contains("ERROR collecting ")
            || sample.contains("pytest")
    }

    fn parse(&self, content: &str, _exit_code: Option<i32>) -> Vec<ParsedDiagnostic> {
        let mut out = Vec::new();
        for (idx, line) in content.lines().enumerate() {
            let t = line.trim();
            let line_no = (idx as u64) + 1;
            if t.starts_with("ERROR collecting ") || t.starts_with("ImportError while ") {
                out.push(ParsedDiagnostic {
                    parser: "pytest".to_string(),
                    severity: DiagnosticSeverity::Error,
                    code: Some("COLLECTION_ERROR".to_string()),
                    location: t
                        .strip_prefix("ERROR collecting ")
                        .map(|s| s.trim().to_string()),
                    message: t.to_string(),
                    line: line_no,
                    is_setup_error: true,
                });
            } else if t.starts_with("FAILED ") || t.starts_with("ERROR ") {
                let loc = t
                    .split_whitespace()
                    .nth(1)
                    .map(|s| s.trim_end_matches(':').to_string());
                out.push(ParsedDiagnostic {
                    parser: "pytest".to_string(),
                    severity: DiagnosticSeverity::Error,
                    code: None,
                    location: loc,
                    message: t.to_string(),
                    line: line_no,
                    is_setup_error: false,
                });
            } else if t.starts_with("E   ") {
                out.push(ParsedDiagnostic {
                    parser: "pytest".to_string(),
                    severity: DiagnosticSeverity::Error,
                    code: None,
                    location: None,
                    message: t.trim_start_matches("E   ").trim().to_string(),
                    line: line_no,
                    is_setup_error: false,
                });
            }
        }
        out
    }
}
