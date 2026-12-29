# Adding a Diagnostic Parser to `ctxbuf`

Every parser in `src/parsers/` is a small, self-contained Rust module with **zero `unsafe` code** and mandatory failure-recall fixtures.

## 1. Create `src/parsers/<tool>.rs`

Implement [`DiagnosticParser`](../src/parsers/mod.rs):

```rust
use super::{DiagnosticParser, DiagnosticSeverity, ParsedDiagnostic};

pub struct MyToolParser;

impl DiagnosticParser for MyToolParser {
    fn name(&self) -> &'static str {
        "mytool"
    }

    fn matches(&self, sample: &str) -> bool {
        sample.contains("mytool signature")
    }

    fn parse(&self, content: &str, _exit_code: Option<i32>) -> Vec<ParsedDiagnostic> {
        // Return structured ParsedDiagnostic entries.
        // Set `is_setup_error: true` when the tool crashes before any test/check runs.
        Vec::new()
    }
}
```

## 2. Register the parser

Export `pub mod mytool;` and insert `&mytool::MyToolParser` before `&generic::GenericParser` inside `builtin_parsers()` in `src/parsers/mod.rs`.

## 3. Add golden fixtures (mandatory setup-failure case)

Create fixtures under `tests/fixtures/parsers/<tool>/`:
- A normal failing run (e.g., `failing.log`).
- A **top-level / setup failure** run where 0 tests execute (the #1 cause of silent false-greens in lossy proxies).

Add regression assertions in `tests/test_parsers.rs` verifying:
1. `report.parser == "<tool>"`
2. Non-empty `diagnostics` **or** `report.unparsed_failure == true` with preserved `tail`.
3. `is_setup_error == true` for setup/collection/launch failures.

## 4. Verify

```sh
cargo test --test test_parsers
cargo test --no-default-features
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```
