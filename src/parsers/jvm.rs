use super::{DiagnosticParser, DiagnosticSeverity, ParsedDiagnostic};
use regex::Regex;
use std::collections::HashSet;
use std::sync::LazyLock;

pub struct JvmParser;

/// A diagnostic that is only emitted when no more specific diagnostic for
/// the same failure was found. Maven and Gradle both wrap the real cause
/// in summary lines (`Failed to execute goal ...`, `Execution failed for
/// task ...`, `FAILURE: Build failed with an exception.`); emitting the
/// wrapper as well would count one failure two or three times, but
/// dropping it entirely would let an unknown failure format look green.
struct Candidate {
    code: &'static str,
    message: String,
    line: u64,
    is_setup_error: bool,
    suppress_if: &'static [&'static str],
}

fn candidate(
    code: &'static str,
    message: String,
    line: u64,
    is_setup_error: bool,
    suppress_if: &'static [&'static str],
) -> Candidate {
    Candidate {
        code,
        message,
        line,
        is_setup_error,
        suppress_if,
    }
}

/// Push a diagnostic unless an identical (code, location, message) one is
/// already present; both tools repeat diagnostics in their summaries.
#[allow(clippy::too_many_arguments)]
fn push_deduped(
    out: &mut Vec<ParsedDiagnostic>,
    seen: &mut HashSet<(String, Option<String>, String)>,
    severity: DiagnosticSeverity,
    code: &str,
    location: Option<String>,
    message: String,
    line: u64,
    is_setup_error: bool,
) {
    if seen.insert((code.to_string(), location.clone(), message.clone())) {
        out.push(ParsedDiagnostic {
            parser: "jvm".to_string(),
            severity,
            code: Some(code.to_string()),
            location,
            message,
            line,
            is_setup_error,
        });
    }
}

impl DiagnosticParser for JvmParser {
    fn name(&self) -> &'static str {
        "jvm"
    }

    fn matches(&self, sample: &str) -> bool {
        // Strong signatures only: a bare "[ERROR]" or the word "maven" /
        // "gradle" in prose is not enough to claim the log.
        const SIGNATURES: &[&str] = &[
            "[INFO] Scanning for projects",
            "[INFO] BUILD FAILURE",
            "[INFO] BUILD SUCCESS",
            "--- maven-",
            "[ERROR] COMPILATION ERROR",
            "[ERROR] Failed to execute goal",
            "[ERROR] Plugin ",
            "FAILURE: Build failed with an exception.",
            "BUILD FAILED in",
            "> Task :",
            "e: file://",
            "w: file://",
            "mvn test",
            "mvn verify",
            "./mvnw",
            "gradlew",
            "gradle test",
            "gradle build",
        ];
        if SIGNATURES.iter().any(|s| sample.contains(s)) {
            return true;
        }
        // Truncated logs that only kept the diagnostic lines themselves:
        // a Maven compiler line or a Surefire summary, or a javac line.
        sample.lines().any(|line| {
            let t = line.trim();
            (t.starts_with("[ERROR] ")
                && (t.contains(".java:[")
                    || t.contains(".kt:[")
                    || t.contains(".scala:[")
                    || t.contains("Tests run:")))
                || t.starts_with("[INFO] Tests run:")
                || (t.contains(".java:") && t.contains(": error:"))
                || (t.starts_with("e: ") && t.contains(".kt"))
        })
    }

    fn parse(&self, content: &str, _exit_code: Option<i32>) -> Vec<ParsedDiagnostic> {
        // Maven compiler diagnostic, e.g.
        //   [ERROR] /src/App.java:[10,5] ';' expected
        //   [WARNING] /src/App.java:[3,1] [deprecation] foo() is deprecated
        static MAVEN_COMPILER_RE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(
                r"^\[(ERROR|WARNING)\]\s+(.+?):\[(\d+),(\d+)\]\s+(?:error:\s+|warning:\s+)?(.+)$",
            )
            .expect("valid regex")
        });
        // Gradle Kotlin diagnostic, e.g.
        //   e: file:///src/Main.kt:10:5 Unresolved reference 'foo'.
        //   w: file:///src/Main.kt:3:1 Variable 'x' is never used
        static KOTLIN_FILE_RE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"^([ew]):\s+(file://\S+)\s*:?\s+(.+)$").expect("valid regex")
        });
        // Older Kotlin format, e.g. `e: /src/Main.kt: (10, 5): Unresolved reference 'foo'`
        static KOTLIN_PLAIN_RE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"^([ew]):\s+(\S+\.(?:kt|kts|java)):?\s*\((\d+),\s*(\d+)\):?\s*(.+)$")
                .expect("valid regex")
        });
        // Gradle javac diagnostic, e.g. `/src/App.java:10: error: ';' expected`
        static JAVAC_RE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"^(.+?\.(?:java|scala|groovy)):(\d+):\s+(error|warning):\s+(.+)$")
                .expect("valid regex")
        });
        // Surefire per-test failure, e.g.
        //   [ERROR] com.example.CalculatorTest.addsNumbers -- Time elapsed: 0.01 s <<< FAILURE!
        //   [ERROR] addsNumbers(com.example.CalculatorTest)  Time elapsed: 0.01 s <<< ERROR!
        static MAVEN_TEST_RE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"^\[ERROR\]\s+(.+?)\s+(?:--\s+)?Time elapsed:.*<<<\s+(?:FAILURE|ERROR)!$")
                .expect("valid regex")
        });
        // Surefire summary, e.g. `[ERROR] Tests run: 3, Failures: 1, Errors: 0, Skipped: 0`
        static MAVEN_SUMMARY_RE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(
                r"^\[(?:INFO|ERROR)\]\s+Tests run:\s*(\d+),\s*Failures:\s*(\d+),\s*Errors:\s*(\d+),\s*Skipped:\s*(\d+)",
            )
            .expect("valid regex")
        });
        // Gradle test summary, e.g. `3 tests completed, 1 failed`
        static GRADLE_SUMMARY_RE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"^(\d+) tests? completed, (\d+) failed$").expect("valid regex")
        });

        // Gradle per-test failure, e.g. `CalculatorTest > addsNumbers() FAILED`
        // (task lines such as `> Task :test FAILED` are wrappers, not tests).
        let is_gradle_test_failure =
            |t: &str| !t.starts_with('>') && t.contains(" > ") && t.ends_with(" FAILED");
        let severity = |is_error: bool| {
            if is_error {
                DiagnosticSeverity::Error
            } else {
                DiagnosticSeverity::Warning
            }
        };

        // A compilation / dependency / plugin failure is a setup error
        // only when no test actually ran; once Surefire or Gradle reports
        // test results, failures are real test failures, not setup ones.
        let any_test_result = content.lines().any(|line| {
            let t = line.trim();
            if t.starts_with("[INFO] Running ") || MAVEN_TEST_RE.is_match(t) {
                return true;
            }
            if let Some(caps) = MAVEN_SUMMARY_RE.captures(t) {
                return caps[1].parse::<u64>().unwrap_or(0) > 0;
            }
            if let Some(caps) = GRADLE_SUMMARY_RE.captures(t) {
                return caps[1].parse::<u64>().unwrap_or(0) > 0;
            }
            is_gradle_test_failure(t)
        });

        let mut out: Vec<ParsedDiagnostic> = Vec::new();
        let mut seen: HashSet<(String, Option<String>, String)> = HashSet::new();
        let mut candidates: Vec<Candidate> = Vec::new();
        let mut build_failure: Option<(u64, String)> = None;

        for (idx, line) in content.lines().enumerate() {
            let t = line.trim();
            let line_no = (idx as u64) + 1;

            // Run summaries are candidates, not diagnostics: Surefire
            // repeats its summary per class and again in the results
            // block, and the per-test lines already name the failures.
            // The summary only stands in when no per-test line was parsed.
            // (Checked first: the per-class Surefire variant ends in
            // `<<< FAILURE! -- in ...` and must not be read as a test.)
            let summary_failed = if let Some(caps) = MAVEN_SUMMARY_RE.captures(t) {
                let failures: u64 = caps[2].parse().unwrap_or(0);
                let errors: u64 = caps[3].parse().unwrap_or(0);
                failures + errors > 0
            } else if let Some(caps) = GRADLE_SUMMARY_RE.captures(t) {
                caps[2].parse::<u64>().unwrap_or(0) > 0
            } else {
                false
            };
            if MAVEN_SUMMARY_RE.is_match(t) || GRADLE_SUMMARY_RE.is_match(t) {
                if summary_failed {
                    candidates.push(candidate(
                        "TEST_RUN_FAILED",
                        t.to_string(),
                        line_no,
                        false,
                        &["TEST_FAILURE", "TEST_RUN_FAILED"],
                    ));
                }
                continue;
            }

            if let Some(caps) = MAVEN_TEST_RE.captures(t) {
                push_deduped(
                    &mut out,
                    &mut seen,
                    DiagnosticSeverity::Error,
                    "TEST_FAILURE",
                    Some(caps[1].trim().to_string()),
                    t.to_string(),
                    line_no,
                    false,
                );
                continue;
            }

            if is_gradle_test_failure(t) {
                push_deduped(
                    &mut out,
                    &mut seen,
                    DiagnosticSeverity::Error,
                    "TEST_FAILURE",
                    Some(t.trim_end_matches(" FAILED").trim().to_string()),
                    t.to_string(),
                    line_no,
                    false,
                );
                continue;
            }

            // Compiler diagnostics from either tool, normalised to
            // (is_error, location, message).
            let compiler: Option<(bool, String, String)> =
                if let Some(caps) = MAVEN_COMPILER_RE.captures(t) {
                    Some((
                        &caps[1] == "ERROR",
                        format!("{}:[{},{}]", &caps[2], &caps[3], &caps[4]),
                        caps[5].trim().to_string(),
                    ))
                } else if let Some(caps) = KOTLIN_FILE_RE.captures(t) {
                    Some((
                        &caps[1] == "e",
                        caps[2]
                            .trim_start_matches("file://")
                            .trim_end_matches(':')
                            .to_string(),
                        caps[3].trim().to_string(),
                    ))
                } else if let Some(caps) = KOTLIN_PLAIN_RE.captures(t) {
                    Some((
                        &caps[1] == "e",
                        format!("{}:{}:{}", &caps[2], &caps[3], &caps[4]),
                        caps[5].trim().to_string(),
                    ))
                } else {
                    JAVAC_RE.captures(t).map(|caps| {
                        (
                            &caps[3] == "error",
                            format!("{}:{}", &caps[1], &caps[2]),
                            caps[4].trim().to_string(),
                        )
                    })
                };
            if let Some((is_error, location, message)) = compiler {
                push_deduped(
                    &mut out,
                    &mut seen,
                    severity(is_error),
                    "COMPILATION_ERROR",
                    Some(location),
                    message,
                    line_no,
                    is_error && !any_test_result,
                );
                continue;
            }

            // Maven's wrapper for whatever actually failed. Classify it so
            // it can stand in for the cause when the cause itself was not
            // in a format parsed above, and stay silent when it was.
            if t.starts_with("[ERROR] Failed to execute goal") {
                let (code, suppress_if): (&'static str, &'static [&'static str]) =
                    if t.contains("There are test failures") {
                        ("TEST_RUN_FAILED", &["TEST_FAILURE", "TEST_RUN_FAILED"])
                    } else if t.contains("Compilation failure") || t.contains("compilation error") {
                        ("COMPILATION_ERROR", &["COMPILATION_ERROR"])
                    } else if t.contains("Could not resolve")
                        || t.contains("Could not find artifact")
                        || t.contains("dependencies")
                    {
                        (
                            "DEPENDENCY_RESOLUTION_FAILED",
                            &["DEPENDENCY_RESOLUTION_FAILED", "PLUGIN_RESOLUTION_FAILED"],
                        )
                    } else {
                        ("PLUGIN_EXECUTION_FAILED", &["PLUGIN_EXECUTION_FAILED"])
                    };
                candidates.push(candidate(
                    code,
                    t.trim_start_matches("[ERROR] ").to_string(),
                    line_no,
                    code != "TEST_RUN_FAILED" && !any_test_result,
                    suppress_if,
                ));
                continue;
            }

            // Gradle's wrapper, e.g. `Execution failed for task ':compileJava'.`
            // A task can also fail because its dependencies or plugins did
            // not resolve, so those diagnostics suppress the wrapper too.
            if t.starts_with("Execution failed for task ") {
                let (code, suppress_if): (&'static str, &'static [&'static str]) =
                    if t.contains("compile") || t.contains("Compile") {
                        (
                            "COMPILATION_ERROR",
                            &[
                                "COMPILATION_ERROR",
                                "DEPENDENCY_RESOLUTION_FAILED",
                                "PLUGIN_RESOLUTION_FAILED",
                            ],
                        )
                    } else if t.contains(":test") || t.contains("Test") {
                        (
                            "TEST_RUN_FAILED",
                            &[
                                "TEST_FAILURE",
                                "TEST_RUN_FAILED",
                                "DEPENDENCY_RESOLUTION_FAILED",
                                "PLUGIN_RESOLUTION_FAILED",
                            ],
                        )
                    } else {
                        (
                            "TASK_EXECUTION_FAILED",
                            &[
                                "TASK_EXECUTION_FAILED",
                                "DEPENDENCY_RESOLUTION_FAILED",
                                "PLUGIN_RESOLUTION_FAILED",
                            ],
                        )
                    };
                candidates.push(candidate(
                    code,
                    t.to_string(),
                    line_no,
                    code != "TEST_RUN_FAILED" && !any_test_result,
                    suppress_if,
                ));
                continue;
            }

            if t.starts_with("A problem occurred configuring") {
                candidates.push(candidate(
                    "CONFIGURATION_FAILED",
                    t.to_string(),
                    line_no,
                    !any_test_result,
                    &[
                        "CONFIGURATION_FAILED",
                        "DEPENDENCY_RESOLUTION_FAILED",
                        "PLUGIN_RESOLUTION_FAILED",
                    ],
                ));
                continue;
            }

            // Dependency / plugin resolution. The specific line naming the
            // missing artifact or plugin wins over the generic
            // "Could not resolve ..." context line above it.
            let bare = t
                .trim_start_matches("[ERROR] ")
                .trim_start_matches("> ")
                .trim();
            let resolution: Option<(&'static str, bool)> = if (bare.contains("Plugin [id:")
                && bare.contains("was not found"))
                || (bare.starts_with("Plugin ") && bare.contains("could not be resolved"))
            {
                Some(("PLUGIN_RESOLUTION_FAILED", false))
            } else if bare.contains("Could not find artifact")
                || bare.starts_with("Could not find ")
                || bare.contains("Non-resolvable parent POM")
            {
                Some(("DEPENDENCY_RESOLUTION_FAILED", false))
            } else if bare.starts_with("Could not resolve") {
                Some(("DEPENDENCY_RESOLUTION_FAILED", true))
            } else {
                None
            };
            if let Some((code, generic)) = resolution {
                if generic {
                    candidates.push(candidate(
                        code,
                        bare.to_string(),
                        line_no,
                        !any_test_result,
                        &["DEPENDENCY_RESOLUTION_FAILED", "PLUGIN_RESOLUTION_FAILED"],
                    ));
                } else {
                    push_deduped(
                        &mut out,
                        &mut seen,
                        DiagnosticSeverity::Error,
                        code,
                        None,
                        bare.to_string(),
                        line_no,
                        !any_test_result,
                    );
                }
                continue;
            }

            if t.contains("Could not complete execution for Gradle Test Executor")
                || t.contains("The forked VM terminated without properly saying goodbye")
            {
                push_deduped(
                    &mut out,
                    &mut seen,
                    DiagnosticSeverity::Error,
                    "TEST_EXECUTOR_FAILURE",
                    None,
                    t.to_string(),
                    line_no,
                    !any_test_result,
                );
                continue;
            }

            // Top-level build-failure markers. Kept as a fallback so an
            // unrecognised Maven/Gradle failure format can never look
            // green, without double-counting a cause parsed above.
            if (t == "FAILURE: Build failed with an exception."
                || t == "[INFO] BUILD FAILURE"
                || t.starts_with("BUILD FAILED"))
                && build_failure.is_none()
            {
                build_failure = Some((line_no, t.to_string()));
            }
        }

        for candidate in candidates {
            let suppressed = out.iter().any(|d| {
                d.code
                    .as_deref()
                    .is_some_and(|code| candidate.suppress_if.contains(&code))
            });
            if !suppressed {
                push_deduped(
                    &mut out,
                    &mut seen,
                    DiagnosticSeverity::Error,
                    candidate.code,
                    None,
                    candidate.message,
                    candidate.line,
                    candidate.is_setup_error,
                );
            }
        }

        if !out.iter().any(|d| d.severity == DiagnosticSeverity::Error)
            && let Some((line_no, message)) = build_failure
        {
            push_deduped(
                &mut out,
                &mut seen,
                DiagnosticSeverity::Error,
                "BUILD_FAILED",
                None,
                message,
                line_no,
                !any_test_result,
            );
        }

        out.sort_by_key(|d| d.line);
        out
    }
}
