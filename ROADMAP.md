# ctxbuf Roadmap

`ctxbuf` is a local-first, MIT-licensed Rust execution buffer built for noisy builds, tests, CI logs, and AI coding agents.

**Current release:** `v0.3.5` · **License:** MIT · **Contributors welcome:** comment `/claim` on any unassigned [`good first issue`](https://github.com/chronostrophe/ctxbuf/labels/good%20first%20issue) (max 2 active claims per contributor, 7-day idle auto-release, 24-hour review SLA).

---

## Core Commitments

- **Zero-lie reporting:** non-zero exits can never appear green.
- **Cache-friendly & low-overhead:** stay lean on context windows, startup footprint, and local latency.
- **Local-first & permission-safe:** raw logs stay on disk under `$CTXBUF_HOME`; hooks stay advisory and fail-open.
- **Static Rust core:** no mandatory cloud service or heavy runtime dependencies.

---

## Direction

### Now — Daily Driver & Cross-Platform Reach
- Prebuilt binaries across Linux, macOS (ARM64 + Intel), and Windows.
- Zero-Cargo installers (Homebrew [`#17`](https://github.com/chronostrophe/ctxbuf/issues/17), winget [`#18`](https://github.com/chronostrophe/ctxbuf/issues/18), Nix [`#19`](https://github.com/chronostrophe/ctxbuf/issues/19)).
- Broader client setup guides ([`#2`](https://github.com/chronostrophe/ctxbuf/issues/2) Cursor, [`#3`](https://github.com/chronostrophe/ctxbuf/issues/3) Zed, [`#4`](https://github.com/chronostrophe/ctxbuf/issues/4) Continue) and smoother coexistence with other MCP servers.
- Better interactive workflows and expanded reproducible benchmarks.

### Next — Workflows, Portability & CI Integration
- More structured format extractors and diagnostic parsers (e.g., [`#9`](https://github.com/chronostrophe/ctxbuf/issues/9), [`#13`](https://github.com/chronostrophe/ctxbuf/issues/13)).
- Shareable, secret-redacted run artifacts and tighter CI/PR reporting.
- Verifiable execution metadata and deeper MCP ecosystem compatibility.
- Modular internal crates as APIs stabilize.

### Later — Intelligence, Safety & Scale
- Smarter storage efficiency and cross-run regression insight for long-running projects and noisy test suites.
- Stronger provenance, prompt-injection hardening ([`#29`](https://github.com/chronostrophe/ctxbuf/issues/29)), and MCP security tooling.
- Optional observability integrations and editor-level UX.
- Long-term format stability and community governance toward `v1.0`.

*Specific designs, timelines, and prioritization evolve based on user feedback and real-world benchmarks.*

---

## Get Involved

- Pick up an open [`good first issue`](https://github.com/chronostrophe/ctxbuf/labels/good%20first%20issue) and comment `/claim`.
- See [CONTRIBUTING.md](CONTRIBUTING.md) and [docs/adding-a-parser.md](docs/adding-a-parser.md).
- Have a real-world failing log, integration request, or benchmark case? Open an issue.
