use super::{DiagnosticParser, DiagnosticSeverity, ParsedDiagnostic};
use regex::Regex;
use std::sync::LazyLock;

pub struct JestVitestParser;

impl DiagnosticParser for JestVitestParser {
    fn name(&self) -> &'static str {
        "jest"
    }

    fn matches(&self, sample: &str) -> bool {
        sample.contains("Test Suites:")
            || sample.contains("numFailedTestSuites")
            || sample.contains("Test Files")
            || (sample.contains("FAIL ") && sample.contains("Tests:"))
    }

    fn parse(&self, content: &str, _exit_code: Option<i32>) -> Vec<ParsedDiagnostic> {
        static ZERO_FAILED_TESTS: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r#""numFailedTests"\s*:\s*0\b"#).expect("valid regex"));
        static NONZERO_FAILED_SUITES: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r#""numFailedTestSuites"\s*:\s*[1-9]\d*\b"#).expect("valid regex")
        });

        let mut out = Vec::new();
        let suite_setup_json =
            ZERO_FAILED_TESTS.is_match(content) && NONZERO_FAILED_SUITES.is_match(content);

        for (idx, line) in content.lines().enumerate() {
            let t = line.trim();
            let line_no = (idx as u64) + 1;
            let is_setup = t.contains("failed to run")
                || t.contains("Cannot find module")
                || t.contains("SyntaxError:")
                || t.contains("setup file")
                || suite_setup_json;

            if t.starts_with("FAIL ") {
                out.push(ParsedDiagnostic {
                    parser: "jest".to_string(),
                    severity: DiagnosticSeverity::Error,
                    code: Some(if is_setup {
                        "SUITE_SETUP_ERROR".to_string()
                    } else {
                        "TEST_FAILURE".to_string()
                    }),
                    location: t.strip_prefix("FAIL ").map(|s| s.trim().to_string()),
                    message: t.to_string(),
                    line: line_no,
                    is_setup_error: is_setup,
                });
            } else if t.starts_with("● ")
                || t.contains("Cannot find module")
                || t.starts_with("SyntaxError:")
                || t.starts_with("ReferenceError:")
                || t.starts_with("TypeError:")
            {
                out.push(ParsedDiagnostic {
                    parser: "jest".to_string(),
                    severity: DiagnosticSeverity::Error,
                    code: Some(if is_setup {
                        "SUITE_SETUP_ERROR".to_string()
                    } else {
                        "ASSERTION_OR_RUNTIME".to_string()
                    }),
                    location: None,
                    message: t.to_string(),
                    line: line_no,
                    is_setup_error: is_setup,
                });
            } else if t.starts_with("Test Suites:") && t.contains("failed") {
                out.push(ParsedDiagnostic {
                    parser: "jest".to_string(),
                    severity: DiagnosticSeverity::Error,
                    code: Some("SUITE_FAILED".to_string()),
                    location: None,
                    message: t.to_string(),
                    line: line_no,
                    is_setup_error: content.contains("0 total") || suite_setup_json,
                });
            }
        }

        // Catch pure JSON reports where numFailedTests == 0 but numFailedTestSuites > 0
        // (the exact silent false-green trap seen in lossy test proxies).
        if out.is_empty() && suite_setup_json {
            out.push(ParsedDiagnostic {
                parser: "jest".to_string(),
                severity: DiagnosticSeverity::Error,
                code: Some("SUITE_SETUP_ERROR".to_string()),
                location: None,
                message:
                    "Jest suite-level failure detected (numFailedTests=0, numFailedTestSuites>0)"
                        .to_string(),
                line: 1,
                is_setup_error: true,
            });
        }
        out
    }
}
