# Changelog

All notable changes to `ctxbuf` are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.3.5] - 2027-01-01

### Added
- **5-target prebuilt release matrix** (`.github/workflows/release.yml`): added native `aarch64-unknown-linux-gnu` (`ubuntu-24.04-arm`) and `x86_64-apple-darwin` (`macos-15-intel`) archives alongside Linux x86_64, macOS ARM64, and Windows x86_64.
- **Public roadmap (`ROADMAP.md`):** Horizons A–E (`v0.3.5` → `v1.0.0`) grounded in prefix-cache physics, observation masking, content-addressed dedup, online template mining, taint/Spotlighting security, systemic flakiness clustering, and execution-proof receipts.

### Documentation
- **Refreshed `README.md`:** logo hero header, category positioning, concise comparison matrix, roadmap link, and evergreen demo alt text; added contributor credit for `@semih-aydin` (`#38`) and `@ssmurfgg04-gif` (`#39`).
- Updated GitHub repository homepage (`https://crates.io/crates/ctxbuf`) and discovery topics.

## [0.3.4] - 2026-12-31

### Added
- **`xcodebuild` / `swift test` diagnostic parser** (`src/parsers/xcode.rs`) with failing and setup-failure fixtures (#32, #38 — thanks @semih-aydin!).

### Documentation
- **Cross-OS manual hook examples** (`docs/hooks.md`) covering Unix and Windows PowerShell configs for Claude Code, Codex CLI, and Gemini CLI, verified against `src/adapters.rs` (#20, #39 — thanks @ssmurfgg04-gif!).

## [0.3.3] - 2026-12-31

### Fixed
- **Reserve pytest failure summary slots inside the 120-line preview (`#36` by `@liufei53434-ai`):** keep late `FAILED`/`ERROR` summary IDs visible without reordering when long tracebacks fill the tee-filter preview, print singular/plural omission notices, and add 2 regression tests (`src/tee_filter.rs`, `tests/test_tee_filter.rs`).

### Added
- **Pandas pytest failure-recall benchmark (`#37` by `@liufei53434-ai`, closes `#31`):** `docs/benchmarks/pandas-pytest.md` recording a reproducible 9.27 MB pandas 2.3.3 pytest log (`76/76` parser recall, `34/76 -> 76/76` tee-filter preview recall after `#36`, exact SHA-256, and honest caveats).

## [0.3.2] - 2026-12-30

### Added
- **`dotnet` diagnostic parser (`#34` by `@Prabhhx07`, closes `#27`):** `src/parsers/dotnet.rs` covering MSBuild/CSC errors & warnings, `dotnet test` / xUnit failures, restore/SDK/testhost setup errors, deduped summaries, and zero-lie non-zero exit handling with fixtures.
- **`jvm` diagnostic parser (`#35` by `@Prabhhx07`, closes `#28`):** `src/parsers/jvm.rs` covering Maven/Surefire, Gradle, Kotlin/Java/Scala/Groovy compiler errors, dependency/plugin resolution setup errors, deduped wrappers, and zero-lie non-zero exit handling with fixtures.
- **Pre-tag release parity gate (`scripts/check_release_parity.py`):** verifies `version` and canonical descriptions stay aligned across `Cargo.toml`, `lhm.plugin.json`, `server.json` (`<= 100`-char cap), `README.md` badge, and all 6 harness plugin manifests.

### Fixed
- Guard against false-green summaries on non-zero exits (`#33` by `@SuNeK9`, closes `#30`): emit `UNPARSED FAILURE` marker on short unparsed failures and check `unparsed_failure` against the truncated 120-line preview so misleading `PASS (0) FAIL (0)` counters never hide real diagnostics; preserve raw whitespace on non-empty parser tail lines; add 6 integration tests (`tests/test_zero_lie.rs`) including 256 seeded UTF-8/CRLF/ANSI logs.

### Changed
- Aligned canonical project descriptions across `Cargo.toml`, `lhm.plugin.json`, `server.json` (94-char MCP Registry summary), and `plugins/antigravity/ctxbuf/plugin.json` (plus Glama and CodeTriage listings), and synced all 6 plugin manifests to the release version.

## [0.3.1] - 2026-12-29

### Fixed / Security
- Apply `scrub_secrets` environment stripping across **all** `execute_code_with_scrub` runtimes (Node, PowerShell, `cmd`, POSIX shell), not only Python (`src/executor.rs`).
- Mark `ctx_execute` and `ctx_batch` MCP annotations `destructiveHint: true` and clarify that `ctx_execute` runs in a local subprocess with the caller's OS permissions rather than an isolated sandbox (`src/tools.rs`).
- Redact secrets in `diag capture` *before* persisting `output.log` on disk and defensively redact `preview_text()` output (`src/diag.rs`).
- Pin validated DNS socket addresses with a custom `ureq` `Resolver` in `fetch_url_safe()` so DNS rebinding cannot swap in a disallowed IP between validation and connect (`src/net_guard.rs`).

### Added
- Plugin & marketplace bundles for **Claude Code** (`.claude-plugin/marketplace.json`, `plugins/claude/`), **Codex CLI** (`.agents/plugins/marketplace.json`, `plugins/codex/`), and **Antigravity** (`plugins/antigravity/`), each offering both `ctxbuf` (full) and `ctxbuf-readonly` (`--profile readonly`) plus the canonical `skills/ctxbuf/SKILL.md`.

## [0.3.0] - 2026-12-29

### Added
- Permission-safe advisory `ctxbuf hook <pre-tool-use|post-tool-use|session-start|stop> --format <claude|codex|gemini>` handler (`src/hook.rs`); never emits `permissionDecision: "allow"` and fails open.
- `--mcp-only` flag on `ctxbuf install --target <claude|codex|gemini|omp>`.
- Modular `DiagnosticParser` trait (`src/parsers/`) with built-in `cargo`, `tsc`, `pytest`, `jest`/`vitest` (including suite-level setup crash detection), `playwright` (including browser launch setup failures), and `generic` parsers plus golden fixtures under `tests/fixtures/parsers/`.
- `ctxbuf show <RUN> --sarif` SARIF 2.1.0 export.
- MCP `--profile readonly` (and `CTXBUF_PROFILE=readonly`) exposing only `ctx_search`, `ctx_resume`, `ctx_stats`, and `ctx_doctor` (zero shell exec, zero outbound HTTP, zero destructive deletes).
- MCP `resources` capability (`resources/list`, `resources/templates/list`, `resources/read`) serving secret-redacted `ctxbuf://runs/{run_id}/...` and `ctxbuf://worktree/checkpoint` with SEP-2549 `_meta` cache hints (`ttlMs`, `cacheScope`).
- `outputSchema` on `ctx_doctor` and `ctx_stats`.
- Upgraded `ctxbuf bench` to a Loss & Recall eval ledger covering 6 failing-log cases (including Jest/Playwright setup failures & unparsed crash tail survival), latency, `BytesDiv4` honesty labels, hook permission-safety invariant, and explicit `limitations`.
- [docs/adding-a-parser.md](docs/adding-a-parser.md) contributor guide.
- `--json` output flag for `recent`, `show`, `diff`, and `search` (#10): machine-readable stdout for scripts and agent hooks; default human-readable output is unchanged.
- `--home <DIR>` global flag and consistent `CTXBUF_HOME` handling across all subcommands, sharing one state-dir helper (`--home` > `CTXBUF_HOME` > `~/.ctxbuf`); relative or empty values fail with a clear error.

### Fixed
- `ctxbuf install` hook commands now resolve to a real `ctxbuf hook` subcommand instead of exiting `2: unknown command 'hook'`.
- `tee-filter` now handles `tsc`, `eslint`, `jest`, `playwright`, `mypy`, and `go` profiles and enforces a zero-lie `exit_code` invariant (non-zero exits with zero matched diagnostics preserve the last 25 non-empty lines).
- `.github/workflows/claim.yml` for `/claim` and `/unclaim` issue assignment (max 2 active claims per contributor, 7-day stale auto-release).
- `assets/social-preview.png` (1280×640 OpenGraph banner).
- `lhm.plugin.json` for LobeHub MCP Marketplace (`chronostrophe-ctxbuf`).
- `.github/workflows/release.yml` for cross-OS release archives (`x86_64-unknown-linux-gnu`, `aarch64-apple-darwin`, `x86_64-pc-windows-msvc`), `SHA256SUMS.txt`, and OIDC publishing to the Official MCP Registry.
- `llms-install.md` setup guide for agentic MCP clients.

### Changed
- Added `docs.rs`, Glama `A` score, Official MCP Registry, and TensorBlock MCP Index badges (`#23` by `@wilsonccccc`) to `README.md`.

## [0.2.2] - 2026-12-28

### Changed
- Exposed `mcp-name: io.github.chronostrophe/ctxbuf` as visible plain text in `README.md` for Official MCP Registry verification (`crates.io` strips HTML comments).
- Published `io.github.chronostrophe/ctxbuf@0.2.2` to the Official MCP Registry.

## [0.2.1] - 2026-12-28

### Changed
- Scrubbed remaining internal labels in runtime output and `User-Agent`.
- Added `.mcp.json`, `server.json`, `assets/logo.png`, and `.github/ISSUE_TEMPLATE/good-first-issue.yml`.

## [0.2.0] - 2026-12-28

### Changed
- Clean-room rewrite of extractors, `zero_hits`, and `semantic` scoring with zero `unsafe` code.
- Renamed MCP `serverInfo.name` to `ctxbuf`.

## [0.1.2] - 2026-12-28

### Added
- `glama.json`, Glama listing backlink, and `crates.io` install instructions.
- Synthetic secret-key redaction tests (`#22`) — thanks to **@Prabhhx07**!
- `NO_COLOR` and TTY detection for CLI output (`#21`) — thanks to **@Prabhhx07**!

### Changed
- Set MSRV (`rust-version`) to `1.91` for `str::floor_char_boundary`.

## [0.1.1] - 2026-12-28

### Fixed
- Removed stray `#[cfg(windows)]` on `memchr` import in `src/diag.rs`.

## [0.1.0] - 2026-12-27

### Added
- Initial release of `ctxbuf`: local SQLite WAL + `zstd` + FTS5/trigram context store, optional tree-sitter chunking, secret/SSRF/IPI guards, diagnostic capture/diff CLI, `tee-filter`, and stdio MCP server (8 tools).
