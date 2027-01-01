<div align="center">
  <img src="assets/logo.png" alt="ctxbuf logo" width="84" height="84" />
  <h1>ctxbuf</h1>
  <p><strong>The lossless, permission-safe, zero-lie local execution buffer for AI coding agents.</strong></p>
  <p>
    <a href="https://crates.io/crates/ctxbuf"><img src="https://img.shields.io/crates/v/ctxbuf.svg" alt="crates.io" /></a>
    <a href="https://docs.rs/ctxbuf"><img src="https://docs.rs/ctxbuf/badge.svg" alt="docs.rs" /></a>
    <a href="https://glama.ai/mcp/servers/chronostrophe/ctxbuf"><img src="https://glama.ai/mcp/servers/chronostrophe/ctxbuf/badges/score.svg" alt="Glama score" /></a>
    <a href="https://registry.modelcontextprotocol.io/v0/servers?search=io.github.chronostrophe/ctxbuf"><img src="https://img.shields.io/badge/MCP%20Registry-v0.3.5-blue" alt="MCP Registry" /></a>
    <a href="https://rustyard.store/apps/ctxbuf/"><img src="https://rustyard.store/badge.svg" alt="Listed on Rustyard" /></a>
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="MIT License" /></a>
  </p>
  <p>
    <a href="https://www.tensorblock.co/mcp/servers/github-chronostrophe-ctxbuf-d9a4fcc7"><img src="https://mcp-index.tensorblock.co/v1/servers/github-chronostrophe-ctxbuf-d9a4fcc7/badge.svg" alt="Indexed on TensorBlock MCP Index" /></a>
    <a href="https://github.com/Sagargupta16/awesome-mcp-servers"><img src="https://sagargupta.online/awesome-mcp-servers/badge.svg" alt="Listed in Awesome MCP Servers" /></a>
    <a href="https://www.codetriage.com/chronostrophe/ctxbuf"><img src="https://www.codetriage.com/chronostrophe/ctxbuf/badges/users.svg" alt="CodeTriage" /></a>
  </p>
  <p>
    <a href="#quickstart">Quickstart</a> ·
    <a href="#why-ctxbuf">Why ctxbuf?</a> ·
    <a href="#plugins--marketplaces">Plugins</a> ·
    <a href="ROADMAP.md">Roadmap</a> ·
    <a href="docs/hooks.md">Hooks Guide</a> ·
    <a href="#contributing">Contribute</a>
  </p>
</div>

`ctxbuf` sits between noisy shell commands, huge logs, source trees, and your
agent's context window. Instead of dumping 50,000 lines straight into a prompt
— or running lossy regex proxies that silently drop setup crashes, mutate prompt
caches, or auto-allow commands — it captures the full output once in a local
SQLite WAL + `zstd` + FTS5/trigram store, redacts secrets, enforces a zero-lie
failure invariant, diffs recognized diagnostics across runs, and returns only a
bounded slice with `ctxbuf://` pointers.

### Why `ctxbuf`?

- **Zero-lie invariant:** Non-zero exits can **never** look green. If a parser recognizes zero diagnostics (e.g., an unusual runner crash), `ctxbuf` flags `unparsed_failure: true` and preserves the verbatim tail lines.
- **Permission-safe hooks:** `ctxbuf hook` is strictly advisory and fail-open — it **never** emits `permissionDecision: "allow"` and never replaces failing tool output.
- **Readonly MCP profile (`--profile readonly`):** Exposes only local read/checkpoint tools (`ctx_search`, `ctx_resume`, `ctx_stats`, `ctx_doctor`) and `ctxbuf://` resources — zero shell execution, zero outbound HTTP, zero destructive deletes.
- **Prompt-cache-friendly pointers:** Serves immutable, secret-redacted `ctxbuf://runs/{run_id}/...` MCP resources with caching hints (`ttlMs`, `cacheScope`) instead of rewriting conversation prefixes.
- **Single static Rust binary:** Zero Node.js/Python runtime dependencies, zero `unsafe` in clean-room modules, built for Windows/PowerShell, Linux, and macOS.

```text
command / log / file / URL
        │
        ▼
  ctxbuf (capture · extract · chunk · redact · index)
        │
        ├── full raw log & zstd chunks (local SQLite WAL, zero cloud calls)
        └── bounded slice (<= 8.8 KB) ──► Claude Code / Codex / Gemini / any MCP client
```

![ctxbuf demo: zero-lie Jest setup crash capture, SARIF 2.1.0, honest Loss & Recall eval ledger, and readonly MCP profile](assets/demo.gif)

### How `ctxbuf` Compares

| Property | Naive Tail / Truncate | Regex Log Proxies | Sandbox MCP Servers | **`ctxbuf`** |
| :--- | :---: | :---: | :---: | :---: |
| License | N/A | Varies (MIT) | Some non-OSI (Elastic-2.0) | **Pure MIT** |
| Non-zero exit false-green risk | High | Possible on unknown runners | Partial | **Impossible** (`unparsed_failure` + tail) |
| Full raw log recoverable locally | No | Limited FIFO | Yes (SQLite) | **Yes** (SQLite WAL + `zstd` + FTS5) |
| Prefix-cache friendly pointers | N/A | Can mutate prefixes | Large startup schemas | **Immutable `ctxbuf://` URIs** |
| Advisory fail-open hooks | N/A | Can auto-allow commands | Heavy hook latency risk | **Never emits `allow`** |
| Readonly zero-exec MCP profile | No | No | No | **Yes** (`--profile readonly`) |
| Single static Rust binary (Win/Linux/macOS) | N/A | Yes | Often Node/Python | **Yes** (5 release targets) |

## Roadmap

We're building `ctxbuf` into the **flight data recorder, evidence kernel, and cache-aware ACI for software execution** — from 5-target releases and `ctxbuf_*` zero-collision naming (`v0.3.x`), through `.ctxbuf` replay bundles, execution-proof receipts (`in-toto` / DSSE), and a zero-lie GitHub Action (`v0.4.x–v0.5.0`), to FastCDC dedup, Drain3 log mining, systemic flakiness clustering, and taint/Spotlighting firewalls (`v0.6.x+`).

Read the full evidence-backed plan in **[ROADMAP.md](ROADMAP.md)**.

## Quickstart

### Install from crates.io

```sh
cargo install ctxbuf
ctxbuf --version
```

### Build from source (Rust 1.91+, edition 2024)

```sh
cargo install --path .
ctxbuf --version
```

### Capture a noisy run and diff diagnostics

```sh
ctxbuf capture -- cargo test
ctxbuf capture -- cargo test
ctxbuf diff <before-run-id> <after-run-id>
ctxbuf search --run <run-id> "panicked at"
ctxbuf log <run-id> 120 180
```

### Run as an MCP server

```sh
ctxbuf mcp                       # full profile (8 tools + ctxbuf:// resources)
ctxbuf mcp --profile readonly    # zero-exec, zero-SSRF, zero-delete profile
```

Or wire it into a supported client config:

```sh
ctxbuf install --target claude --mcp-only   # MCP only (zero hooks)
ctxbuf install --target claude              # MCP + advisory permission-safe hooks
# targets: claude | codex | gemini | omp
```

Manual hook config examples (Unix + Windows): [docs/hooks.md](docs/hooks.md)

### Run the Loss & Recall eval ledger

```sh
ctxbuf bench --json
ctxbuf show <run-id> --sarif
```

## Plugins & Marketplaces

All three marketplaces ship **both** `ctxbuf` (full 8-tool MCP server) and `ctxbuf-readonly` (`--profile readonly`: zero shell exec, zero SSRF, zero destructive deletes) plus the shared `skills/ctxbuf/SKILL.md` workflow guide.

> **Prerequisite:** Install the `ctxbuf` binary (`cargo install ctxbuf` or download a [GitHub Release archive](https://github.com/chronostrophe/ctxbuf/releases)) so `ctxbuf` is on `PATH`.

- **Claude Code:**
  ```text
  /plugin marketplace add chronostrophe/ctxbuf
  /plugin install ctxbuf@ctxbuf
  # or: /plugin install ctxbuf-readonly@ctxbuf
  ```
- **Codex CLI:**
  ```sh
  codex plugin marketplace add chronostrophe/ctxbuf
  codex plugin add ctxbuf@ctxbuf
  # or: codex plugin add ctxbuf-readonly@ctxbuf
  ```
- **Antigravity:**
  Copy `plugins/antigravity/ctxbuf` (or `plugins/antigravity/ctxbuf-readonly`) into `~/.gemini/config/plugins/` (Windows: `%USERPROFILE%\.gemini\config\plugins\`), or keep it workspace-scoped under `.agents/plugins/`.

> **Note:** If you already run another MCP server that exposes the same `ctx_*` tool names (e.g., `context-mode`), install `ctxbuf` in an isolated workspace or enable only one at a time to avoid tool-name collisions.

## MCP Resources

| URI Template | Purpose |
| :--- | :--- |
| `ctxbuf://runs/{run_id}/diagnostics` | Structured diagnostics + `unparsed_failure` loss ledger (JSON) |
| `ctxbuf://runs/{run_id}/log` | Secret-redacted bounded preview of a captured run log |
| `ctxbuf://runs/{run_id}/lines/{start}-{end}` | 1-based line slice (max 100 lines) from a captured run |
| `ctxbuf://worktree/checkpoint` | Current worktree resume checkpoint |

## MCP Tools

| Tool | Purpose |
| :--- | :--- |
| `ctx_execute` | Run Python, Node, PowerShell, or shell code locally and return a bounded summary |
| `ctx_batch` | Run multiple shell commands, index combined output, and return matching snippets |
| `ctx_search` | BM25 + trigram RRF search across indexed outputs, logs, files, and URLs |
| `ctx_resume` | Retrieve session/worktree state and compaction resume checkpoints |
| `ctx_stats` | Inspect local store statistics and estimated token savings |
| `ctx_doctor` | Verify local SQLite, FTS5, and runtime health |
| `ctx_purge` | Clear session or worktree entries from the local store |
| `ctx_fetch_and_index` | Fetch a URL with SSRF & IPI guards, convert to Markdown, and index locally |

## Key Components

- **Bounded output guard** (`src/mcp.rs`): Caps MCP replies cleanly at `8800` bytes (override via `CTXBUF_MAX_MCP_BYTES`) with balanced Markdown code fences.
- **Diagnostic capture & diffing** (`src/diag.rs`): Runs commands once, keeps the raw log under `$CTXBUF_HOME` (default `~/.ctxbuf`), and diffs new / cleared / persistent diagnostics across runs.
- **Hybrid local retrieval** (`src/store/`, `src/semantic.rs`, `src/zero_hits.rs`): SQLite FTS5 BM25 + trigram RRF + optional quantized vector scoring + closest-path diagnostics on zero hits.
- **AST-aware chunking & heterogeneous extractors** (`src/chunker.rs`, `src/cast_chunker.rs`, `src/extract/`): Optional default `treesitter` feature covering 8 languages plus JSONL, CSV, HTML tables, and logs.
- **Safety guards** (`src/redact.rs`, `src/ipi_guard.rs`, `src/net_guard.rs`): Secret redaction, indirect prompt-injection filtering, and SSRF protection for fetched URLs.

## Glama MCP Server Listing

[![ctxbuf MCP server – quality and maintenance score on Glama](https://glama.ai/mcp/servers/chronostrophe/ctxbuf/badges/card.svg)](https://glama.ai/mcp/servers/chronostrophe/ctxbuf)

Browse `ctxbuf`'s tools, quality score, and maintenance status on [Glama](https://glama.ai/mcp/servers/chronostrophe/ctxbuf), or inspect it online with [MCP Inspector](https://glama.ai/mcp/inspector).

Official MCP Registry: `mcp-name: io.github.chronostrophe/ctxbuf`

## Contributing

Contributions are welcome — open [`good first issue`](https://github.com/chronostrophe/ctxbuf/labels/good%20first%20issue)s are ready to pick up right now. Drop `/claim` on any unassigned issue (auto-assigned via GitHub Actions, 24-hour review SLA); see [CONTRIBUTING.md](CONTRIBUTING.md), [docs/adding-a-parser.md](docs/adding-a-parser.md), and [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md).

### Contributors

- **@Prabhhx07** — `NO_COLOR`/TTY detection (`#21`), synthetic redaction tests (`#22`), `--json` CLI output (`#24`), `CTXBUF_HOME`/`--home` store override (`#25`), `dotnet` parser (`#34`), and Maven/Gradle `jvm` parser (`#35`)
- **@SuNeK9** — zero-lie non-zero exit fuzz/regression suite and `tee_filter`/`parse_log_text` fixes (`#33`)
- **@liufei53434-ai** — real-world 9.27 MB pandas pytest log benchmark (`#31`, `#37`) and pytest preview recall fix (`#36`)
- **@semih-aydin** — `xcodebuild` / `swift test` diagnostic parser and fixtures (`#32`, `#38`)
- **@ssmurfgg04-gif** — cross-OS manual hook configuration guide (`#20`, `#39`)

*(Merged code, test, docs, and packaging PRs are credited here and in [CHANGELOG.md](CHANGELOG.md). Reciprocal directory badge PR `#23` by `@wilsonccccc` is noted separately in `CHANGELOG.md`.)*

## License

Licensed under the [MIT License](LICENSE).
