# ctxbuf

[![crates.io](https://img.shields.io/crates/v/ctxbuf.svg)](https://crates.io/crates/ctxbuf)
[![docs.rs](https://docs.rs/ctxbuf/badge.svg)](https://docs.rs/ctxbuf)
[![Glama score](https://glama.ai/mcp/servers/chronostrophe/ctxbuf/badges/score.svg)](https://glama.ai/mcp/servers/chronostrophe/ctxbuf)
[![MCP Registry](https://img.shields.io/badge/MCP%20Registry-v0.2.2-blue)](https://registry.modelcontextprotocol.io/v0/servers?search=io.github.chronostrophe/ctxbuf)
[![MIT License](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Indexed on TensorBlock MCP Index](https://mcp-index.tensorblock.co/v1/servers/github-chronostrophe-ctxbuf-d9a4fcc7/badge.svg)](https://www.tensorblock.co/mcp/servers/github-chronostrophe-ctxbuf-d9a4fcc7)


A local indexed context buffer for AI coding agents.

`ctxbuf` sits between noisy shell commands, huge logs, source trees, and your
agent's context window. Instead of dumping 50,000 lines straight into a prompt,
it captures the full output once in a local SQLite WAL + `zstd` + FTS5/trigram
store, redacts secrets, diffs recognized diagnostics across runs, and returns
only a bounded slice.

```text
command / log / file / URL
        │
        ▼
  ctxbuf (capture · extract · chunk · redact · index)
        │
        ├── full raw log & zstd chunks (local SQLite WAL, zero cloud calls)
        └── bounded slice (<= 8.8 KB) ──► Claude Code / Codex / Gemini / any MCP client
```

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
ctxbuf mcp
```

Or wire it into a supported client config:

```sh
ctxbuf install --target claude   # or codex | gemini
```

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

Contributions are welcome — see [CONTRIBUTING.md](CONTRIBUTING.md) (24-hour review SLA) and [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md).

## License

Licensed under the [MIT License](LICENSE).
