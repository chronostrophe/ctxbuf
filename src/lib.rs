//! `ctxbuf` — a local indexed context buffer for AI coding agents.
//!
//! Captures bulky command output, logs, source files, and fetched pages into a
//! local SQLite WAL + `zstd` + FTS5/trigram store, compares recognized compiler
//! and test diagnostics across runs, enforces secret/SSRF/IPI guards, and serves
//! bounded replies over stdio MCP.

pub mod adapters;
pub mod bench;
#[cfg(feature = "treesitter")]
pub mod cast_chunker;
pub mod checkpoint;
pub mod chunker;
pub mod cli;
pub mod diag;
pub mod executor;
pub mod extract;
pub mod format;
pub mod fs_util;
pub mod handoff;
pub mod hook;
pub mod html_md;
pub mod ipi_guard;
pub mod markdown;
pub mod mcp;
pub mod net_guard;
pub mod outline;
pub mod parsers;
pub mod redact;
pub mod semantic;
pub mod shell_parse;
pub mod store;
pub mod tee_filter;
pub mod tools;
pub mod zero_hits;
