# Changelog

All notable changes to `ctxbuf` are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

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
