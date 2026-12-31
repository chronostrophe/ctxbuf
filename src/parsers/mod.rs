//! Pluggable diagnostic parsers enforcing the zero-lie invariant.
//!
//! Every parser returns structured [`ParsedDiagnostic`] entries. When a run
//! exits non-zero and **no** parser recognizes a diagnostic, [`parse_log_text`]
//! sets `unparsed_failure = true` and preserves the last non-empty lines so
//! broken suites can never look green.

pub mod cargo_rustc;
pub mod dotnet;
pub mod generic;
pub mod jest_vitest;
pub mod jvm;
pub mod playwright;
pub mod pytest;
pub mod tsc;
pub mod xcode;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiagnosticSeverity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedDiagnostic {
    pub parser: String,
    pub severity: DiagnosticSeverity,
    pub code: Option<String>,
    pub location: Option<String>,
    pub message: String,
    pub line: u64,
    pub is_setup_error: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParseReport {
    pub parser: String,
    pub diagnostics: Vec<ParsedDiagnostic>,
    pub unparsed_failure: bool,
    pub tail: Vec<(u64, String)>,
    pub total_lines: u64,
    pub dropped_lines: u64,
}

pub trait DiagnosticParser: Sync {
    /// Stable short identifier (e.g., `"cargo"`, `"tsc"`, `"jest"`).
    fn name(&self) -> &'static str;

    /// Fast check indicating whether `sample` looks like output from this tool.
    fn matches(&self, sample: &str) -> bool;

    /// Extract structured diagnostics from `content`.
    fn parse(&self, content: &str, exit_code: Option<i32>) -> Vec<ParsedDiagnostic>;
}

const TAIL_LINES: usize = 8;

/// Built-in parsers ordered from most specific to most general.
pub fn builtin_parsers() -> &'static [&'static dyn DiagnosticParser] {
    &[
        &cargo_rustc::CargoRustcParser,
        &tsc::TscParser,
        &jest_vitest::JestVitestParser,
        &playwright::PlaywrightParser,
        &pytest::PytestParser,
        &dotnet::DotnetParser,
        &jvm::JvmParser,
        &xcode::XcodeParser,
        &generic::GenericParser,
    ]
}

/// Select the best matching parser and enforce the zero-lie failure invariant.
pub fn parse_log_text(content: &str, exit_code: Option<i32>) -> ParseReport {
    let total_lines = content.lines().count() as u64;
    let sample_end = content
        .char_indices()
        .nth(16 * 1024)
        .map(|(idx, _)| idx)
        .unwrap_or(content.len());
    let sample = &content[..sample_end];

    let mut chosen: &'static dyn DiagnosticParser = &generic::GenericParser;
    for parser in builtin_parsers() {
        if parser.name() != "generic" && parser.matches(sample) {
            chosen = *parser;
            break;
        }
    }

    let mut diagnostics = chosen.parse(content, exit_code);
    let mut parser_name = chosen.name();

    // If a specific parser matched the header but missed an error on a failing
    // run, fall back to the generic diagnostic matcher before declaring unparsed.
    if diagnostics.is_empty() && exit_code.is_some_and(|c| c != 0) && parser_name != "generic" {
        let fallback = generic::GenericParser.parse(content, exit_code);
        if !fallback.is_empty() {
            diagnostics = fallback;
            parser_name = "generic";
        }
    }

    let unparsed_failure = exit_code.is_some_and(|c| c != 0) && diagnostics.is_empty();
    let tail = if unparsed_failure {
        let mut ring = std::collections::VecDeque::with_capacity(TAIL_LINES);
        for (i, l) in content.lines().enumerate() {
            if !l.trim().is_empty() {
                if ring.len() == TAIL_LINES {
                    ring.pop_front();
                }
                ring.push_back(((i as u64) + 1, l.to_string()));
            }
        }
        ring.into_iter().collect()
    } else {
        Vec::new()
    };

    let kept_lines = if unparsed_failure {
        tail.len() as u64
    } else {
        diagnostics.len() as u64
    };
    let dropped_lines = total_lines.saturating_sub(kept_lines);

    ParseReport {
        parser: parser_name.to_string(),
        diagnostics,
        unparsed_failure,
        tail,
        total_lines,
        dropped_lines,
    }
}

/// Convert a [`ParseReport`] into a minimal valid SARIF 2.1.0 JSON object.
pub fn to_sarif(report: &ParseReport, run_id: &str) -> Value {
    let results: Vec<Value> = report
        .diagnostics
        .iter()
        .map(|d| {
            let level = match d.severity {
                DiagnosticSeverity::Error => "error",
                DiagnosticSeverity::Warning => "warning",
            };
            let mut result = json!({
                "ruleId": d.code.clone().unwrap_or_else(|| format!("ctxbuf.{}", d.parser)),
                "level": level,
                "message": { "text": d.message },
                "locations": [{
                    "physicalLocation": {
                        "artifactLocation": {
                            "uri": d.location.clone().unwrap_or_else(|| format!("ctxbuf://runs/{run_id}/log"))
                        },
                        "region": {
                            "startLine": d.line.max(1)
                        }
                    }
                }],
                "properties": {
                    "parser": d.parser,
                    "isSetupError": d.is_setup_error
                }
            });
            if let Some(code) = &d.code {
                result["properties"]["code"] = json!(code);
            }
            result
        })
        .collect();

    json!({
        "version": "2.1.0",
        "$schema": "https://json.schemastore.org/sarif-2.1.0.json",
        "runs": [{
            "tool": {
                "driver": {
                    "name": "ctxbuf",
                    "version": env!("CARGO_PKG_VERSION"),
                    "informationUri": "https://github.com/chronostrophe/ctxbuf"
                }
            },
            "properties": {
                "runId": run_id,
                "parser": report.parser,
                "unparsedFailure": report.unparsed_failure,
                "totalLines": report.total_lines,
                "droppedLines": report.dropped_lines
            },
            "results": results
        }]
    })
}
