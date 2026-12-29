# Contributing to `ctxbuf`

Thank you for helping keep coding agents fast, focused, and honest.

## Review SLA
We aim to review and respond to every issue and pull request within **24 hours**.

## Claiming Good First Issues
Comment `/claim` on any unassigned `good first issue` or `help wanted` ticket to assign it to yourself (up to 2 open claims at a time; comment `/unclaim` anytime to step back). Inactive claims with no update or open PR after 7 days are automatically released so others can pick them up. Sharing a 2–4 line plan when you claim helps us give faster, sharper pointers!

## Local Development

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

### Feature Flags
- Default build includes `treesitter` (8 language grammars for AST-aware chunking).
- Build without tree-sitter grammars: `cargo test --no-default-features`.

## Good First Issues & Roadmap
Areas where focused PRs are especially welcome:
- Shell completions (`bash`, `zsh`, `fish`, `powershell`)
- Packaging (`Formula` for Homebrew, `winget`, Nix flake, AUR)
- Additional MCP client adapters (`Cursor`, `Zed`, `Continue`)
- Additional diagnostic parsers in `src/parsers/` (see [docs/adding-a-parser.md](docs/adding-a-parser.md) — `go test`, `mypy`, `eslint`/`biome`, `dotnet`, `maven`/`gradle`, `xcodebuild`)
- Regression & fuzzing corpora (top-level setup crashes, redaction bypasses, IPI red-team fixtures)
- Scale reports on real OSS repos (`ctxbuf bench --json` + cold/warm indexing numbers)
- Cross-OS hook wrappers (clean opt-in advisory hooks for Claude Code, Codex, Gemini CLI)
- Additional extractors and regression tests under `tests/`

## Pull Request Guidelines
1. Keep PRs focused on one clear bug, feature, test, or doc improvement.
2. Add or update unit/integration tests covering your change.
3. Run `cargo test` and `cargo clippy --all-targets` before opening the PR.
4. **AI-assisted contributions:** Disclose if an AI tool generated part of your PR, and verify every line yourself — unreviewed or untested dumps will be closed.
5. Never commit real API keys, tokens, or personal absolute paths. Use dummy values prefixed clearly (`fake-`, `example-`, `test-`).

## License
By contributing, you agree that your contributions will be licensed under the [MIT License](LICENSE).
