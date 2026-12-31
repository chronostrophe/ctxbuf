# Hook examples

`ctxbuf` can be wired as advisory hooks for Claude Code, Codex CLI, and Gemini CLI.

The easiest way is:

```sh
ctxbuf install --target claude
ctxbuf install --target codex
ctxbuf install --target gemini
```

`ctxbuf install` backs up existing config files before editing them (for example `settings.json.bak.YYYYMMDD-HHMMSS`) and then writes/merges the `ctxbuf` hook entries.

If you prefer to edit config by hand, use the snippets below. They match the current event names, matchers, timeouts, and flags in [`src/adapters.rs`](../src/adapters.rs).

## Backup and revert

- Before manual edits, copy the config file first (for example `cp ~/.claude/settings.json ~/.claude/settings.json.bak`).
- To revert a manual change, restore your backup copy.
- To revert an `ctxbuf install` change, restore the matching `*.bak.*` file it created next to the config file.
- Hooks are advisory/fail-open; removing the `ctxbuf` entries disables them.

## Claude Code

File: `~/.claude/settings.json` (Windows: `%USERPROFILE%\.claude\settings.json`)

Unix path example (`/path/to/ctxbuf`):

```json
{
  "hooks": {
    "PreToolUse": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "\"/path/to/ctxbuf\" hook pre-tool-use --format claude",
            "timeout": 15
          }
        ],
        "matcher": "Read|Bash|Edit|Write"
      }
    ],
    "PostToolUse": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "\"/path/to/ctxbuf\" hook post-tool-use --format claude",
            "timeout": 5
          }
        ],
        "matcher": "Read|Bash|Edit|Write"
      }
    ],
    "SessionStart": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "\"/path/to/ctxbuf\" hook session-start --format claude",
            "timeout": 10
          }
        ]
      }
    ],
    "Stop": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "\"/path/to/ctxbuf\" hook stop --format claude",
            "timeout": 5
          }
        ]
      }
    ]
  }
}
```

Windows PowerShell path example (`C:/path/to/ctxbuf.exe`):

```json
{
  "hooks": {
    "PreToolUse": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "\"C:/path/to/ctxbuf.exe\" hook pre-tool-use --format claude",
            "timeout": 15
          }
        ],
        "matcher": "Read|Bash|Edit|Write"
      }
    ],
    "PostToolUse": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "\"C:/path/to/ctxbuf.exe\" hook post-tool-use --format claude",
            "timeout": 5
          }
        ],
        "matcher": "Read|Bash|Edit|Write"
      }
    ],
    "SessionStart": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "\"C:/path/to/ctxbuf.exe\" hook session-start --format claude",
            "timeout": 10
          }
        ]
      }
    ],
    "Stop": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "\"C:/path/to/ctxbuf.exe\" hook stop --format claude",
            "timeout": 5
          }
        ]
      }
    ]
  }
}
```

## Codex CLI

File: `~/.codex/hooks.json` (Windows: `%USERPROFILE%\.codex\hooks.json`)

Unix path example (`/path/to/ctxbuf`):

```json
{
  "hooks": {
    "PreToolUse": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "\"/path/to/ctxbuf\" hook pre-tool-use --format codex",
            "timeout": 15
          }
        ],
        "matcher": "Read|Bash|Edit|Write"
      }
    ],
    "PostToolUse": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "\"/path/to/ctxbuf\" hook post-tool-use --format codex",
            "timeout": 5
          }
        ],
        "matcher": "Read|Bash|Edit|Write"
      }
    ],
    "SessionStart": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "\"/path/to/ctxbuf\" hook session-start --format codex",
            "timeout": 10
          }
        ]
      }
    ],
    "Stop": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "\"/path/to/ctxbuf\" hook stop --format codex",
            "timeout": 5
          }
        ]
      }
    ]
  }
}
```

Windows PowerShell path example (`C:/path/to/ctxbuf.exe`):

```json
{
  "hooks": {
    "PreToolUse": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "\"C:/path/to/ctxbuf.exe\" hook pre-tool-use --format codex",
            "timeout": 15
          }
        ],
        "matcher": "Read|Bash|Edit|Write"
      }
    ],
    "PostToolUse": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "\"C:/path/to/ctxbuf.exe\" hook post-tool-use --format codex",
            "timeout": 5
          }
        ],
        "matcher": "Read|Bash|Edit|Write"
      }
    ],
    "SessionStart": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "\"C:/path/to/ctxbuf.exe\" hook session-start --format codex",
            "timeout": 10
          }
        ]
      }
    ],
    "Stop": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "\"C:/path/to/ctxbuf.exe\" hook stop --format codex",
            "timeout": 5
          }
        ]
      }
    ]
  }
}
```

Codex MCP config is separate (`~/.codex/config.toml`). `ctxbuf install --target codex` adds this block if missing:

```toml
[mcp_servers.ctxbuf]
command = "/path/to/ctxbuf"
args = ["mcp"]
```

Windows example:

```toml
[mcp_servers.ctxbuf]
command = "C:/path/to/ctxbuf.exe"
args = ["mcp"]
```

## Gemini CLI

File: `~/.gemini/settings.json` (Windows: `%USERPROFILE%\.gemini\settings.json`)

Gemini hook events/matchers differ from Claude/Codex.

Unix path example (`/path/to/ctxbuf`):

```json
{
  "hooks": {
    "BeforeTool": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "\"/path/to/ctxbuf\" hook pre-tool-use --format gemini",
            "timeout": 15
          }
        ],
        "matcher": "read_file|run_shell_command|write_file|replace"
      }
    ],
    "AfterTool": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "\"/path/to/ctxbuf\" hook post-tool-use --format gemini",
            "timeout": 5
          }
        ],
        "matcher": "read_file|run_shell_command|write_file|replace"
      }
    ],
    "SessionStart": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "\"/path/to/ctxbuf\" hook session-start --format gemini",
            "timeout": 10
          }
        ]
      }
    ]
  }
}
```

Windows PowerShell path example (`C:/path/to/ctxbuf.exe`):

```json
{
  "hooks": {
    "BeforeTool": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "\"C:/path/to/ctxbuf.exe\" hook pre-tool-use --format gemini",
            "timeout": 15
          }
        ],
        "matcher": "read_file|run_shell_command|write_file|replace"
      }
    ],
    "AfterTool": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "\"C:/path/to/ctxbuf.exe\" hook post-tool-use --format gemini",
            "timeout": 5
          }
        ],
        "matcher": "read_file|run_shell_command|write_file|replace"
      }
    ],
    "SessionStart": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "\"C:/path/to/ctxbuf.exe\" hook session-start --format gemini",
            "timeout": 10
          }
        ]
      }
    ]
  }
}
```

## Notes

- `ctxbuf` hooks are advisory and fail-open. They do not emit `permissionDecision: "allow"` and do not replace failing tool output.
- Use `--mcp-only` with `ctxbuf install` if you want MCP registration without hooks.
