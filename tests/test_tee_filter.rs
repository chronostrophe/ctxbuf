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
