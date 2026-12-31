use super::{DiagnosticParser, DiagnosticSeverity, ParsedDiagnostic};
use regex::Regex;
use std::collections::HashSet;
use std::sync::LazyLock;

pub struct XcodeParser;

impl DiagnosticParser for XcodeParser {
    fn name(&self) -> &'static str {
        "xcode"
    }

    fn matches(&self, sample: &str) -> bool {
        sample.contains("xcodebuild")
            || sample.contains("swift test")
            || sample.contains("** TEST FAILED **")
            || sample.contains("** BUILD FAILED **")
            || sample.contains("Test Suite '")
            || (sample.contains("Test Case '") && sample.contains("failed"))
            || sample.contains("Signing for \"")
            || sample.contains(".swift:")
                && (sample.contains(": error: ") || sample.contains(": warning: "))
    }

    fn parse(&self, content: &str, _exit_code: Option<i32>) -> Vec<ParsedDiagnostic> {
        // Swift / Clang compiler diagnostics:
        //   /path/to/File.swift:12:5: error: cannot find 'foo' in scope
        //   /path/to/File.m:42:10: warning: unused variable 'x'
        static COMPILER_RE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"^(.+?:\d+(?::\d+)?):\s+(error|warning):\s+(.+)$").expect("valid regex")
        });
        // XCTest / swift test per-case failure:
        //   Test Case '-[AppTests.AuthTests testLogin]' failed (0.012 seconds).
        //   Test Case 'AuthTests.testLogin' failed (0.012 seconds).
        static XCTEST_FAIL_RE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"^Test Case '([^']+)' failed(?:\s+\([^)]*\))?\.?$").expect("valid regex")
        });
        static XCTEST_PASS_RE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"^Test Case '([^']+)' passed(?:\s+\([^)]*\))?\.?$").expect("valid regex")
        });
        // Top-level xcodebuild error lines:
        //   xcodebuild: error: Unable to find a destination matching the provided destination specifier:
        static XCODEBUILD_ERR_RE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"^(?:xcodebuild:\s+)?error:\s+(.+)$").expect("valid regex")
        });

        let any_test_result = content.lines().any(|line| {
            let t = line.trim();
            XCTEST_FAIL_RE.is_match(t) || XCTEST_PASS_RE.is_match(t)
        });

        let mut out: Vec<ParsedDiagnostic> = Vec::new();
        let mut seen_compiler: HashSet<(String, String, String)> = HashSet::new();
        let mut seen_setup: HashSet<String> = HashSet::new();

        for (idx, line) in content.lines().enumerate() {
            let t = line.trim();
            let line_no = (idx as u64) + 1;

            if let Some(caps) = XCTEST_FAIL_RE.captures(t) {
                out.push(ParsedDiagnostic {
                    parser: "xcode".to_string(),
                    severity: DiagnosticSeverity::Error,
                    code: Some("TEST_FAILURE".to_string()),
                    location: Some(caps[1].to_string()),
                    message: t.to_string(),
                    line: line_no,
                    is_setup_error: false,
                });
                continue;
            }

            if let Some(caps) = COMPILER_RE.captures(t) {
                let location = caps[1].trim().to_string();
                let sev_str = &caps[2];
                let message = caps[3].trim().to_string();
                let is_error = sev_str == "error";
                if seen_compiler.insert((sev_str.to_string(), location.clone(), message.clone())) {
                    out.push(ParsedDiagnostic {
                        parser: "xcode".to_string(),
                        severity: if is_error {
                            DiagnosticSeverity::Error
                        } else {
                            DiagnosticSeverity::Warning
                        },
                        code: Some(if is_error {
                            "COMPILER_ERROR".to_string()
                        } else {
                            "COMPILER_WARNING".to_string()
                        }),
                        location: Some(location),
                        message,
                        line: line_no,
                        is_setup_error: is_error && !any_test_result,
                    });
                }
                continue;
            }

            if let Some(caps) = XCODEBUILD_ERR_RE.captures(t) {
                let message = caps[1].trim().to_string();
                let code = if message.contains("Signing for ")
                    || message.contains("provisioning profile")
                    || message.contains("development team")
                {
                    "SIGNING_ERROR"
                } else {
                    "XCODEBUILD_ERROR"
                };
                if seen_setup.insert(message.clone()) {
                    out.push(ParsedDiagnostic {
                        parser: "xcode".to_string(),
                        severity: DiagnosticSeverity::Error,
                        code: Some(code.to_string()),
                        location: None,
                        message,
                        line: line_no,
                        is_setup_error: !any_test_result,
                    });
                }
                continue;
            }

            if t == "** TEST FAILED **" {
                out.push(ParsedDiagnostic {
                    parser: "xcode".to_string(),
                    severity: DiagnosticSeverity::Error,
                    code: Some("TEST_FAILED".to_string()),
                    location: None,
                    message: t.to_string(),
                    line: line_no,
                    is_setup_error: !any_test_result,
                });
            }
        }

        if out.is_empty()
            && let Some((idx, line)) = content
                .lines()
                .enumerate()
                .find(|(_, l)| l.trim() == "** BUILD FAILED **")
        {
            out.push(ParsedDiagnostic {
                parser: "xcode".to_string(),
                severity: DiagnosticSeverity::Error,
                code: Some("BUILD_FAILED".to_string()),
                location: None,
                message: line.trim().to_string(),
                line: (idx as u64) + 1,
                is_setup_error: !any_test_result,
            });
        }

        out
    }
}
