use ctxbuf::tee_filter::{detect_profile, mask_command_output, mask_command_output_with_exit};

#[test]
fn test_tee_filter_masks_verbose_cargo_log_while_keeping_errors() {
    let mut raw = String::new();
    for i in 0..200 {
        raw.push_str(&format!("   Compiling crate_{i} v0.1.0\n"));
        raw.push_str(&format!("test module::test_ok_{i} ... ok\n"));
    }
    raw.push_str("error[E0308]: mismatched types\n  --> src/main.rs:12:5\n");
    raw.push_str("test result: FAILED. 200 passed; 1 failed;\n");

    assert_eq!(detect_profile(&["cargo".into(), "test".into()]), "cargo");
    let masked = mask_command_output("cargo", &raw, "tee_filter_1.log");
    assert!(masked.len() < raw.len() / 4, "expected >75% reduction");
    assert!(masked.contains("error[E0308]: mismatched types"));
    assert!(masked.contains("test result: FAILED"));
    assert!(masked.contains("ctx_search"));
}

#[test]
fn test_tee_filter_handles_tsc_and_preserves_unparsed_nonzero_tail() {
    assert_eq!(detect_profile(&["tsc".into(), "--noEmit".into()]), "tsc");
    assert_eq!(detect_profile(&["eslint".into(), ".".into()]), "eslint");

    let mut tsc_raw = "info checking module\n".repeat(250);
    tsc_raw.push_str("src/index.ts(10,3): error TS2322: bad assignment\nFound 1 error.\n");
    let tsc_masked = mask_command_output_with_exit("tsc", &tsc_raw, "tee_tsc.log", Some(2));
    assert!(tsc_masked.contains("error TS2322"));
    assert!(tsc_masked.len() < tsc_raw.len() / 4);

    let mut crash_raw = "step ok progress line\n".repeat(260);
    crash_raw.push_str("segfault in custom runner before banner\n");
    let crash_masked =
        mask_command_output_with_exit("auto", &crash_raw, "tee_crash.log", Some(139));
    assert!(crash_masked.contains("UNPARSED FAILURE (exit 139)"));
    assert!(crash_masked.contains("segfault in custom runner before banner"));
}

#[test]
fn pytest_preserves_late_failure_ids_when_tracebacks_fill_the_preview() {
    let mut raw = "E   AssertionError: values are different\n".repeat(120);
    raw.push_str("FAILED test_a.py::test_late - AssertionError\n");
    raw.push_str("ERROR test_b.py::test_setup - ValueError\n");
    let masked = mask_command_output_with_exit("pytest", &raw, "pytest.log", Some(1));
    assert_eq!(masked.matches("E   AssertionError").count(), 118);
    assert!(masked.contains("FAILED test_a.py::test_late"));
    assert!(masked.contains("ERROR test_b.py::test_setup"));
    assert!(masked.contains("omitted 2 matching lines"));
}

#[test]
fn pytest_bounds_a_summary_that_exceeds_the_preview() {
    let mut raw = String::new();
    for i in 0..121 {
        raw.push_str(&format!(
            "FAILED test_file.py::test_case_{i} - AssertionError\n"
        ));
    }
    let masked = mask_command_output_with_exit("pytest", &raw, "pytest.log", Some(1));
    assert_eq!(masked.matches("FAILED test_file.py").count(), 120);
    assert!(masked.contains("test_case_119 "));
    assert!(!masked.contains("test_case_120 "));
    assert!(masked.contains("omitted 1 matching line"));
}
