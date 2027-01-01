# ctxbuf Roadmap (`v0.3.5` → `v1.0.0`)

`ctxbuf` is building the **flight data recorder, evidence kernel, and cache-aware ACI for software execution** — one static MIT-licensed Rust binary sitting between noisy builds, tests, CI logs, and finite-attention, prefix-cached AI coding agents.

> Think `.har` files + `git` + `in-toto` proofs + prefix-cache physics, built for compilers, test suites, CI, and coding agents.

**Current release:** `v0.3.5` · **License:** MIT · **Contributors welcome:** comment `/claim` on any unassigned [`good first issue`](https://github.com/chronostrophe/ctxbuf/labels/good%20first%20issue) (max 2 active claims per contributor, 7-day idle auto-release, 24-hour review SLA).

---

## Guiding Principles & Anti-Goals

Every milestone follows empirical systems and agent-evaluation findings rather than byte-stripping vanity metrics:

- **Zero-lie invariant:** non-zero exits can never look green. Unknown runner crashes emit `unparsed_failure: true` and preserve verbatim tail lines.
- **Prefix-cache physics:** compress *before* first send and return immutable `ctxbuf://` pointers. Never rewrite prior conversation turns mid-session (which raises billed cost under prefix caching and breaks preserved-thinking signatures).
- **Zero mandatory LLM calls in the capture path:** deterministic AST chunking, native structured streams, BM25/trigram recall, template mining, and observation masking come first.
- **Permission-safe & local-first:** hooks are advisory and fail-open (`<50ms` p99 target); raw logs stay on disk under `$CTXBUF_HOME`.
- **Lean startup footprint:** keep MCP startup tool definitions compact (`<600` tokens target) instead of injecting 10k+ token schema walls.

---

## Horizon A — Daily Driver & Honest Benchmark (`v0.3.5` → `v0.4.0`)

- [x] **`v0.3.0`–`v0.3.4`:** SQLite WAL + `zstd` + FTS5/trigram store, `tree-sitter` chunking, 9 diagnostic parsers (`cargo`, `tsc`, `pytest`, `jest`/`vitest`, `playwright`, `dotnet`, `jvm`, `xcode`, `generic`), SARIF 2.1.0, `--profile readonly`, `ctxbuf://` resources, secret/SSRF/IPI guards, advisory hooks, Claude/Codex/Antigravity plugins, Official MCP Registry OIDC releases.
- [ ] **`v0.3.5` (current):** Full 5-target prebuilt release matrix (`linux-x86_64`, `linux-arm64`, `macos-arm64`, `macos-x86_64`, `windows-x86_64`), public `ROADMAP.md`, refreshed README, contributor credit & cross-directory version parity.
- [ ] **`v0.3.6`:** Zero-Cargo installers — Homebrew formula (`#17`), winget/Scoop manifest (`#18`), shell/PowerShell 1-line installers, and Nix flake (`#19`).
- [ ] **`v0.3.7`:** Canonical `ctxbuf_*` MCP tool names (with opt-in legacy `ctx_*` aliases so `ctxbuf` coexists cleanly alongside `context-mode`), SQLite WAL `busy_timeout` + `<50ms` p99 fail-open hook budget, upstream double-compression detection, and client guides (`#2` Cursor, `#3` Zed, `#4` Continue, Cline, OpenCode).
- [ ] **`v0.3.8`:** Reproducible 3-axis `ctxbuf bench` v2 measuring **(1) Failure Recall @ `k` tokens + 0% false-green**, **(2) Net dollar cost under prefix caching (`c=0.0, 0.1, 0.5`)**, and **(3) Latency overhead** vs raw output & naive tail truncation across all supported parsers.
- [ ] **`v0.3.9`:** `ctxbuf watch` terminal MVP with collapsible errors and one-key copy of a token-minimal AI Failure Card, plus fresh demo capture.
- [ ] **`v0.4.0`:** Graduation milestone & public benchmark writeup.

## Horizon B — Replayable Proof Bundles & Ecosystem Gravity (`v0.4.1` → `v0.5.0`)

- [ ] **`.ctxbuf` replayable bundle (`v0.4.1`):** portable, secret-redacted archive (`ctxbuf export` / `ctxbuf open`) — "`.har` for builds, tests, and agent runs."
- [ ] **Zero-lie GitHub Action (`v0.4.2`):** bounded PR failure summary + SARIF 2.1.0 upload + downloadable `.ctxbuf` artifact.
- [ ] **Execution proof receipts (`v0.4.3`):** `ctxbuf prove` emitting `in-toto` Statement v1 / DSSE-ready receipts binding `git_sha`, `dirty_diff_hash`, `cmd`, `env_hash`, `exit_code`, counts, `unparsed_failure`, and raw-log Merkle root.
- [ ] **Native structured stream capture (`v0.4.4`):** zero-regex ingest for `cargo --message-format=json`, `go test -json`, JUnit XML (`#13`), ESLint/Biome JSON (`#9`), and Bazel BEP.
- [ ] **Next-gen MCP protocol alignment (`v0.4.5`):** `structuredContent` + `outputSchema`, lightweight `resource_link` blocks, cache hints (`ttlMs`/`cacheScope`), and deferred `<600`-token tool discovery.
- [ ] **Composable Rust crates (`v0.4.6`–`v0.4.8`):** extract `ctxbuf-diag`, `ctxbuf-redact`, and `ctxbuf-proof` without changing `cargo install ctxbuf`.
- [ ] **`v0.5.0`:** Ecosystem milestone with Action, `.ctxbuf` bundles, and reusable crates.

## Horizon C — Information Theory & Cache-Aware ACI (`v0.5.1` → `v0.6.0`)

- [ ] **FastCDC + BLAKE3 deduplicated chunk store** (`zstd` dictionary compression across repeated test runs).
- [ ] **Drain3-style online log template mining** for unknown logs (Docker, K8s, Terraform, CUDA, custom C++) with cross-run novelty diffs.
- [ ] **Compressibility/MDL anomaly alarm** catching unexpected runner crashes even without a dedicated parser.
- [ ] **Causal error-cascade ranking** prioritizing the earliest root-cause span ahead of downstream cascading errors.
- [ ] **Loop, redundancy & stale-run circuit breakers** (`IDENTICAL_TO`, `LOOP_DETECTED`, `STALE_RUN`).
- [ ] **Cross-run failure fingerprinting & systemic flakiness clustering** (`NEW | FIXED | PERSISTENT | REGRESSED | FLAKY | SYSTEMIC_CLUSTER`).
- [ ] **Local ↔ CI differential diff** highlighting diagnostic delta plus toolchain/lockfile/env-key drift (values redacted).
- [ ] **`LazySweep` cache-aware economics governor** (`ctxbuf stats --economics`) separating uncached, cache-write, cache-read, and output tokens.

## Horizon D — Capability Firewall, Observability & Spec Freeze (`v0.6.1` → `v0.7.0`)

- [ ] **Immutable provenance & taint tags** across stored chunks and `ctxbuf://` URIs.
- [ ] **Per-run randomized Spotlighting delimiters** with adversarial red-team IPI tests (`#29`).
- [ ] **Multi-agent provenance separation** keeping trusted control metadata isolated from untrusted raw excerpts.
- [ ] **`ctxbuf mcp-audit`:** local SHA-256 hash-pinning for installed MCP server tool schemas to catch silent rug-pulls.
- [ ] **OpenTelemetry GenAI exporter (`--otel`):** standard `execute_tool` / `gen_ai.*` spans linking `ctxbuf://` URIs, cache economics, and taint flags.
- [ ] **Optional Ed25519 / Sigstore-compatible DSSE signing** for team CI gates.
- [ ] **100+ golden fixtures, `cargo-fuzz`, and `SECURITY.md`**, culminating in frozen `ctxbuf://` and `.ctxbuf` v1 specs.

## Horizon E — Category Standard (`v1.0.0`)

- [ ] Frozen compatibility guarantees for `ctxbuf://`, `.ctxbuf`, and SQLite schema migrations.
- [ ] Editor / LSP inline lens (VS Code, Zed, Neovim) surfacing root-cause diffs and proof badges.
- [ ] Co-maintainer governance across parser and ecosystem tracks.

---

## References & Research Foundation

- Yang et al. (2026) — *Context Has a Price: Adding and Removing Context for LLM Coding Agents under Prefix Caching* (`arXiv:2611.22238`)
- *Mark Now, Sweep Later / LazySweep* (2026) — `arXiv:2612.28038`
- Lindenbauer et al. (2025, NeurIPS DL4C) — *The Complexity Trap* (`arXiv:2508.21433`)
- Yang et al. (2024, NeurIPS) — *SWE-agent* (`arXiv:2405.15793`)
- He et al. (2017, IEEE ICWS) — *Drain: An Online Log Parsing Approach*
- Xia et al. (2016, USENIX ATC) — *FastCDC*
- Hines et al. (2024) — *Spotlighting* (`arXiv:2403.14720`)
- Debenedetti et al. (2025) — *CaMeL* (`arXiv:2503.18813`) & *Can CaMeLs Talk?* (`arXiv:2610.05640`)
- Parry et al. (2025, ACM TOSEM) — *Systemic Flakiness* (`arXiv:2504.16777`)
- Standards: OASIS SARIF 2.1.0, in-toto v1.2, DSSE v1.0, Sigstore Bundle v0.3, OpenTelemetry GenAI semantic conventions.

## Want to help shape `ctxbuf`?

- Browse open [`good first issue`s](https://github.com/chronostrophe/ctxbuf/labels/good%20first%20issue) and comment `/claim`.
- See [CONTRIBUTING.md](CONTRIBUTING.md) and [docs/adding-a-parser.md](docs/adding-a-parser.md).
