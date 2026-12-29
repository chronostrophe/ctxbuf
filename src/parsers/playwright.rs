use super::{DiagnosticParser, DiagnosticSeverity, ParsedDiagnostic};

pub struct PlaywrightParser;

impl DiagnosticParser for PlaywrightParser {
    fn name(&self) -> &'static str {
        "playwright"
    }

    fn matches(&self, sample: &str) -> bool {
        sample.contains("playwright")
            || sample.contains("browserType.launch:")
            || sample.contains("[chromium]")
            || sample.contains("[firefox]")
            || sample.contains("[webkit]")
    }

    fn parse(&self, content: &str, _exit_code: Option<i32>) -> Vec<ParsedDiagnostic> {
        let mut out = Vec::new();
        for (idx, line) in content.lines().enumerate() {
            let t = line.trim();
            let line_no = (idx as u64) + 1;
            let is_top_level_setup = t.contains("browserType.launch:")
                || t.contains("No tests found")
                || t.contains("globalSetup")
                || t.contains("Error: Cannot find module")
                || t.contains("Error reading config")
                || t.contains("Timed out waiting");

            if is_top_level_setup {
                out.push(ParsedDiagnostic {
                    parser: "playwright".to_string(),
                    severity: DiagnosticSeverity::Error,
                    code: Some("SETUP_ERROR".to_string()),
                    location: None,
                    message: t.to_string(),
                    line: line_no,
                    is_setup_error: true,
                });
            } else if t.starts_with("Error:")
                || t.contains("Test timeout of")
                || t.contains("page.goto:")
                || (t.contains("failed") && t.contains("expected"))
            {
                out.push(ParsedDiagnostic {
                    parser: "playwright".to_string(),
                    severity: DiagnosticSeverity::Error,
                    code: None,
                    location: None,
                    message: t.to_string(),
                    line: line_no,
                    is_setup_error: false,
                });
            }
        }
        out
    }
}
