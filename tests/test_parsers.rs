use ctxbuf::parsers::{parse_log_text, to_sarif};

#[test]
fn jest_suite_setup_failure_is_never_false_green() {
    let log = include_str!("fixtures/parsers/jest/setup_failure.json");
    let report = parse_log_text(log, Some(1));
    assert_eq!(report.parser, "jest");
    assert!(!report.diagnostics.is_empty());
    assert!(report.diagnostics.iter().any(|d| d.is_setup_error));
    let sarif = to_sarif(&report, "run_jest_1");
    assert_eq!(sarif["version"], "2.1.0");
    assert_eq!(sarif["runs"][0]["results"].as_array().unwrap().len(), 1);
}

#[test]
fn playwright_browser_launch_failure_is_flagged_as_setup_error() {
    let log = include_str!("fixtures/parsers/playwright/setup_failure.log");
    let report = parse_log_text(log, Some(1));
    assert_eq!(report.parser, "playwright");
    assert!(report.diagnostics.iter().any(|d| d.is_setup_error));
}

#[test]
fn tsc_parser_handles_both_paren_and_colon_formats() {
    let log = include_str!("fixtures/parsers/tsc/failing.log");
    let report = parse_log_text(log, Some(2));
    assert_eq!(report.parser, "tsc");
    assert_eq!(report.diagnostics.len(), 2);
    assert_eq!(report.diagnostics[0].code.as_deref(), Some("TS2322"));
    assert_eq!(report.diagnostics[1].code.as_deref(), Some("TS2304"));
}

#[test]
fn pytest_collection_error_is_marked_setup_error() {
    let log = include_str!("fixtures/parsers/pytest/collection_error.log");
    let report = parse_log_text(log, Some(2));
    assert_eq!(report.parser, "pytest");
    assert!(report.diagnostics.iter().any(|d| d.is_setup_error));
}

#[test]
fn unparsed_nonzero_exit_preserves_tail_and_sets_flag() {
    let log = "line 1 ok\nline 2 ok\ncustom daemon aborted code 77\n";
    let report = parse_log_text(log, Some(77));
    assert!(report.unparsed_failure);
    assert!(report.diagnostics.is_empty());
    assert!(
        report
            .tail
            .iter()
            .any(|(_, s)| s.contains("custom daemon aborted code 77"))
    );
}
