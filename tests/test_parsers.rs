use ctxbuf::parsers::{DiagnosticSeverity, parse_log_text, to_sarif};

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

#[test]
fn dotnet_failing_test_run_reports_failed_test_and_summary() {
    let log = include_str!("fixtures/parsers/dotnet/failing.log");
    let report = parse_log_text(log, Some(1));
    assert_eq!(report.parser, "dotnet");
    assert!(!report.unparsed_failure);
    assert_eq!(report.diagnostics.len(), 2);
    assert_eq!(report.diagnostics[0].code.as_deref(), Some("TEST_FAILURE"));
    assert_eq!(
        report.diagnostics[0].location.as_deref(),
        Some("Calculator.Tests.CalculatorTests.AddsNumbers")
    );
    assert_eq!(
        report.diagnostics[1].code.as_deref(),
        Some("TEST_RUN_FAILED")
    );
    assert!(report.diagnostics.iter().all(|d| !d.is_setup_error));
}

#[test]
fn dotnet_build_failure_before_tests_is_setup_error_and_deduped() {
    let log = include_str!("fixtures/parsers/dotnet/setup_failure.log");
    let report = parse_log_text(log, Some(1));
    assert_eq!(report.parser, "dotnet");
    assert!(!report.unparsed_failure);
    // MSBuild repeats the error in its end-of-build summary; it is one diagnostic.
    assert_eq!(report.diagnostics.len(), 1);
    let diag = &report.diagnostics[0];
    assert_eq!(diag.code.as_deref(), Some("CS1002"));
    assert_eq!(
        diag.location.as_deref(),
        Some("/home/runner/work/calculator/src/Calculator/Program.cs(10,5)")
    );
    assert_eq!(diag.message, "; expected");
    assert!(diag.is_setup_error);
}

#[test]
fn dotnet_restore_and_sdk_failures_are_setup_errors() {
    let restore = "  Determining projects to restore...\n\
        /home/runner/work/app/src/App/App.csproj : error NU1101: Unable to find package Contoso.Missing.Package. No packages exist with this id in source(s): nuget.org\n\
          Failed to restore /home/runner/work/app/src/App/App.csproj (in 1.23 sec).\n";
    let report = parse_log_text(restore, Some(1));
    assert_eq!(report.parser, "dotnet");
    assert!(report.diagnostics.iter().all(|d| d.is_setup_error));
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code.as_deref() == Some("NU1101"))
    );

    let sdk = "The command could not be loaded, possibly because:\n\
        No .NET SDKs were found.\n";
    let report = parse_log_text(sdk, Some(1));
    assert_eq!(report.parser, "dotnet");
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(report.diagnostics[0].code.as_deref(), Some("SDK_NOT_FOUND"));
    assert!(report.diagnostics[0].is_setup_error);
}

#[test]
fn dotnet_testhost_crash_is_setup_error() {
    let log = "Test run for /home/runner/work/app/tests/App.Tests/bin/Debug/net8.0/App.Tests.dll (.NETCoreApp,Version=v8.0)\n\
        VSTest version 17.11.1 (x64)\n\
        Starting test execution, please wait...\n\
        Testhost process exited with error: Unhandled exception. System.IO.FileNotFoundException: Could not load file or assembly 'Contoso.Missing'.\n";
    let report = parse_log_text(log, Some(1));
    assert_eq!(report.parser, "dotnet");
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(
        report.diagnostics[0].code.as_deref(),
        Some("TESTHOST_FAILURE")
    );
    assert!(report.diagnostics[0].is_setup_error);
}

#[test]
fn dotnet_warning_keeps_warning_severity_and_is_not_setup_error() {
    let log = "/home/runner/work/app/src/App/Program.cs(3,13): warning CS0168: The variable 'unused' is declared but never used [/home/runner/work/app/src/App/App.csproj]\n\
        Build succeeded.\n";
    let report = parse_log_text(log, Some(0));
    assert_eq!(report.parser, "dotnet");
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(report.diagnostics[0].severity, DiagnosticSeverity::Warning);
    assert_eq!(report.diagnostics[0].code.as_deref(), Some("CS0168"));
    assert!(!report.diagnostics[0].is_setup_error);
}

#[test]
fn dotnet_passed_summary_with_nonzero_exit_is_never_false_green() {
    let log = "Passed!  - Failed:     0, Passed:     3, Skipped:     0, Total:     3, Duration: 40 ms - App.Tests.dll (net8.0)\n";
    let report = parse_log_text(log, Some(1));
    assert_eq!(report.parser, "dotnet");
    assert!(report.diagnostics.is_empty());
    assert!(report.unparsed_failure);
}

#[test]
fn jvm_maven_failing_test_run_reports_failed_test_once() {
    let log = include_str!("fixtures/parsers/jvm/failing.log");
    let report = parse_log_text(log, Some(1));
    assert_eq!(report.parser, "jvm");
    // The Surefire summary, the results block, BUILD FAILURE, and the
    // "Failed to execute goal" wrapper all repeat this one failure; only
    // the per-test diagnostic is reported.
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(report.diagnostics[0].code.as_deref(), Some("TEST_FAILURE"));
    assert_eq!(
        report.diagnostics[0].location.as_deref(),
        Some("com.example.CalculatorTest.addsNumbers")
    );
    assert!(!report.diagnostics[0].is_setup_error);
    assert!(!report.unparsed_failure);
}

#[test]
fn jvm_gradle_compilation_failure_before_tests_is_setup_error() {
    let log = include_str!("fixtures/parsers/jvm/setup_failure.log");
    let report = parse_log_text(log, Some(1));
    assert_eq!(report.parser, "jvm");
    // The `FAILURE:` marker and the `Execution failed for task` wrapper
    // repeat the compiler diagnostic and are not double-counted.
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(
        report.diagnostics[0].code.as_deref(),
        Some("COMPILATION_ERROR")
    );
    assert_eq!(
        report.diagnostics[0].location.as_deref(),
        Some("/home/runner/work/demo/demo/src/main/kotlin/com/example/Main.kt:10:5")
    );
    assert_eq!(
        report.diagnostics[0].message,
        "Unresolved reference 'missingValue'."
    );
    assert!(report.diagnostics[0].is_setup_error);
    assert!(!report.unparsed_failure);
}

#[test]
fn jvm_maven_compilation_and_resolution_failures_are_setup_errors() {
    let compile_log = "\
[INFO] Scanning for projects...
[ERROR] COMPILATION ERROR :
[ERROR] /home/runner/work/demo/src/main/java/com/example/App.java:[10,5] ';' expected
[INFO] 1 error
[INFO] BUILD FAILURE
[ERROR] Failed to execute goal org.apache.maven.plugins:maven-compiler-plugin:3.11.0:compile (default-compile) on project demo: Compilation failure
";
    let report = parse_log_text(compile_log, Some(1));
    assert_eq!(report.parser, "jvm");
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(
        report.diagnostics[0].code.as_deref(),
        Some("COMPILATION_ERROR")
    );
    assert_eq!(
        report.diagnostics[0].location.as_deref(),
        Some("/home/runner/work/demo/src/main/java/com/example/App.java:[10,5]")
    );
    assert_eq!(report.diagnostics[0].message, "';' expected");
    assert!(report.diagnostics[0].is_setup_error);

    let dependency_log = "\
[INFO] Scanning for projects...
[INFO] BUILD FAILURE
[ERROR] Failed to execute goal on project demo: Could not resolve dependencies for project com.example:demo:jar:1.0.0: Could not find artifact com.example:missing:jar:1.0.0 in central (https://repo.maven.apache.org/maven2)
";
    let report = parse_log_text(dependency_log, Some(1));
    assert_eq!(report.parser, "jvm");
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(
        report.diagnostics[0].code.as_deref(),
        Some("DEPENDENCY_RESOLUTION_FAILED")
    );
    assert!(report.diagnostics[0].is_setup_error);

    let plugin_log = "\
[INFO] Scanning for projects...
[ERROR] Plugin org.apache.maven.plugins:maven-compiler-plugin:3.11.0 or one of its dependencies could not be resolved: Failed to read artifact descriptor
[INFO] BUILD FAILURE
";
    let report = parse_log_text(plugin_log, Some(1));
    assert_eq!(report.parser, "jvm");
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(
        report.diagnostics[0].code.as_deref(),
        Some("PLUGIN_RESOLUTION_FAILED")
    );
    assert!(report.diagnostics[0].is_setup_error);
}

#[test]
fn jvm_gradle_test_failure_is_not_setup_error() {
    let log = "\
> Task :test FAILED
CalculatorTest > addsNumbers() FAILED
    org.opentest4j.AssertionFailedError at CalculatorTest.java:12
3 tests completed, 1 failed
FAILURE: Build failed with an exception.
* What went wrong:
Execution failed for task ':test'.
> There were failing tests. See the report at: file:///home/runner/work/demo/demo/build/reports/tests/test/index.html
BUILD FAILED in 4s
";
    let report = parse_log_text(log, Some(1));
    assert_eq!(report.parser, "jvm");
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(report.diagnostics[0].code.as_deref(), Some("TEST_FAILURE"));
    assert_eq!(
        report.diagnostics[0].location.as_deref(),
        Some("CalculatorTest > addsNumbers()")
    );
    assert!(!report.diagnostics[0].is_setup_error);
    assert!(!report.unparsed_failure);

    // A summary with no per-test line still reports the failed run.
    let summary_only = "[ERROR] Tests run: 3, Failures: 1, Errors: 0, Skipped: 0\n";
    let report = parse_log_text(summary_only, Some(1));
    assert_eq!(report.parser, "jvm");
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(
        report.diagnostics[0].code.as_deref(),
        Some("TEST_RUN_FAILED")
    );
    assert!(!report.diagnostics[0].is_setup_error);
}

#[test]
fn jvm_gradle_dependency_and_plugin_failures_are_setup_errors() {
    let dependency_log = "\
FAILURE: Build failed with an exception.
* What went wrong:
Execution failed for task ':compileJava'.
> Could not resolve all files for configuration ':compileClasspath'.
   > Could not find com.example:missing:1.0.0.
BUILD FAILED in 2s
";
    let report = parse_log_text(dependency_log, Some(1));
    assert_eq!(report.parser, "jvm");
    // The generic "Could not resolve all files" context line and the
    // compile-task wrapper do not double-count the missing artifact.
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(
        report.diagnostics[0].code.as_deref(),
        Some("DEPENDENCY_RESOLUTION_FAILED")
    );
    assert!(report.diagnostics[0].is_setup_error);

    let plugin_log = "\
FAILURE: Build failed with an exception.
* What went wrong:
A problem occurred configuring root project 'demo'.
> Plugin [id: 'org.jetbrains.kotlin.jvm', version: '2.0.0'] was not found in any of the following sources:
BUILD FAILED in 1s
";
    let report = parse_log_text(plugin_log, Some(1));
    assert_eq!(report.parser, "jvm");
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(
        report.diagnostics[0].code.as_deref(),
        Some("PLUGIN_RESOLUTION_FAILED")
    );
    assert!(report.diagnostics[0].is_setup_error);
}

#[test]
fn jvm_gradle_failure_marker_alone_is_setup_error() {
    let log = "\
FAILURE: Build failed with an exception.
* What went wrong:
Something unexpected happened before any task ran.
BUILD FAILED in 1s
";
    let report = parse_log_text(log, Some(1));
    assert_eq!(report.parser, "jvm");
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(report.diagnostics[0].code.as_deref(), Some("BUILD_FAILED"));
    assert_eq!(
        report.diagnostics[0].message,
        "FAILURE: Build failed with an exception."
    );
    assert!(report.diagnostics[0].is_setup_error);
    assert!(!report.unparsed_failure);
}

#[test]
fn jvm_warning_keeps_warning_severity_and_is_not_setup_error() {
    let log = "\
[INFO] Scanning for projects...
[WARNING] /home/runner/work/demo/src/main/java/com/example/App.java:[3,1] [deprecation] oldMethod() in com.example.App has been deprecated
[INFO] BUILD SUCCESS
";
    let report = parse_log_text(log, Some(0));
    assert_eq!(report.parser, "jvm");
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(report.diagnostics[0].severity, DiagnosticSeverity::Warning);
    assert!(!report.diagnostics[0].is_setup_error);
}

#[test]
fn jvm_build_success_with_nonzero_exit_is_never_false_green() {
    let log = "[INFO] Scanning for projects...\n[INFO] BUILD SUCCESS\n";
    let report = parse_log_text(log, Some(1));
    assert_eq!(report.parser, "jvm");
    assert!(report.diagnostics.is_empty());
    assert!(report.unparsed_failure);
}

#[test]
fn xcode_failing_test_run_reports_test_failure_and_assertion_error() {
    let log = include_str!("fixtures/parsers/xcode/failing.log");
    let report = parse_log_text(log, Some(65));
    assert_eq!(report.parser, "xcode");
    assert!(!report.unparsed_failure);
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code.as_deref() == Some("TEST_FAILURE")
                && d.location.as_deref() == Some("-[AppTests.AuthTests testExpiredToken]"))
    );
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code.as_deref() == Some("TEST_FAILED"))
    );
    assert!(report.diagnostics.iter().all(|d| !d.is_setup_error));
}

#[test]
fn xcode_build_and_signing_failure_is_setup_error() {
    let log = include_str!("fixtures/parsers/xcode/setup_failure.log");
    let report = parse_log_text(log, Some(65));
    assert_eq!(report.parser, "xcode");
    assert!(!report.unparsed_failure);
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code.as_deref() == Some("COMPILER_ERROR") && d.is_setup_error)
    );
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code.as_deref() == Some("SIGNING_ERROR") && d.is_setup_error)
    );
}

#[test]
fn xcode_build_failed_marker_alone_is_setup_error() {
    let log = "Command line invocation:\n    xcodebuild test -scheme App\n** BUILD FAILED **\n";
    let report = parse_log_text(log, Some(65));
    assert_eq!(report.parser, "xcode");
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(report.diagnostics[0].code.as_deref(), Some("BUILD_FAILED"));
    assert!(report.diagnostics[0].is_setup_error);
}
