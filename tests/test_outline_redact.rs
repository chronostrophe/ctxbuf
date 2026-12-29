use ctxbuf::outline::*;
use ctxbuf::redact::*;
use ctxbuf::store::ContextModeStore;
use std::path::Path;
use tempfile::TempDir;

#[test]
fn test_outline_rust_and_comment_filtering() {
    let src = r#"
// pub fn commented_out() {}
/*
pub struct IgnoredStruct {}
*/
pub mod inner;
mod private_mod {
    fn hidden_helper() {}
}

pub struct Engine {
    id: u64,
}

enum State {
    Ready,
}

pub trait Runner {
    fn run(&self);
}

impl Runner for Engine {
    fn run(&self) {}
}

pub fn execute(cmd: &str) -> bool {
    let cb: fn(i32) -> i32 = |x| x + 1;
    cb(1) > 0 && !cmd.is_empty()
}

macro_rules! make_item {
    ($x:ident) => {};
}
"#;

    let entries = extract_entries(Path::new("src/engine.rs"), src);
    let sigs: Vec<&str> = entries.iter().map(|e| e.signature.as_str()).collect();

    assert!(sigs.iter().any(|s| s.contains("pub mod inner;")));
    assert!(sigs.iter().any(|s| s.contains("mod private_mod")));
    assert!(sigs.iter().any(|s| s.contains("fn hidden_helper()")));
    assert!(sigs.iter().any(|s| s.contains("pub struct Engine")));
    assert!(sigs.iter().any(|s| s.contains("enum State")));
    assert!(sigs.iter().any(|s| s.contains("pub trait Runner")));
    assert!(sigs.iter().any(|s| s.contains("impl Runner for Engine")));
    assert!(sigs.iter().any(|s| s.contains("pub fn execute")));
    assert!(sigs.iter().any(|s| s.contains("macro_rules! make_item")));
    assert!(!sigs.iter().any(|s| s.contains("commented_out")));
    assert!(!sigs.iter().any(|s| s.contains("IgnoredStruct")));

    let outline = extract_outline(Path::new("src/engine.rs"), src, MAX_OUTLINE_BYTES).unwrap();
    assert!(outline.starts_with("[outline: "));
    assert!(outline.contains("L"));
    assert!(outline.len() <= MAX_OUTLINE_BYTES);
}

#[test]
fn test_outline_js_ts_python_go() {
    let ts_src = r#"
export interface ServiceConfig {
    endpoint: string;
}
export type HandlerId = string;
export enum Mode {
    Fast,
    Safe,
}
export class Client {
    name: string = "x";
}
export async function fetchItems(url: string): Promise<void> {
    const localVal = 42;
}
const computeHash = (input: string): string => input.trim();
"#;
    for ext in ["ts", "tsx", "js", "jsx", "mjs", "cjs", "mts", "cts"] {
        let path_str = format!("mod.{ext}");
        let entries = extract_entries(Path::new(&path_str), ts_src);
        assert!(
            entries.len() >= 6,
            "expected >= 6 entries for {ext}, got {entries:?}"
        );
    }

    let py_src = r#"
# def commented_py():
"""
def inside_docstring():
    pass
"""
class Pipeline:
    async def run_async(self, batch: list[str]) -> int:
        return len(batch)

def helper(x: int) -> int:
    return x * 2
"#;
    for ext in ["py", "pyw"] {
        let path_str = format!("app.{ext}");
        let entries = extract_entries(Path::new(&path_str), py_src);
        let sigs: Vec<&str> = entries.iter().map(|e| e.signature.as_str()).collect();
        assert_eq!(entries.len(), 3, "unexpected python entries: {entries:?}");
        assert!(sigs.iter().any(|s| s.contains("class Pipeline:")));
        assert!(sigs.iter().any(|s| s.contains("async def run_async")));
        assert!(sigs.iter().any(|s| s.contains("def helper")));
    }

    let go_src = r#"
package server

type Config struct {
    Port int
}

type Store interface {
    Get(key string) string
}

func (c *Config) Addr() string {
    return ":8080"
}

func main() {
    println("ok")
}
"#;
    let go_entries = extract_entries(Path::new("main.go"), go_src);
    assert_eq!(go_entries.len(), 4, "go entries: {go_entries:?}");
}

#[test]
fn test_outline_jvm_csharp_c_cpp_shell_sql() {
    let cs_src = r#"
public interface IRepository {
    Task<int> CountAsync(string filter);
}
public record UserDto(string Id, string Name);
public struct Point {
    public int X;
}
public enum Status { Active, Closed }
public sealed class Worker {
    public async Task<bool> RunAsync(int maxItems) {
        var x = CountItems();
        if (maxItems > 0) {
            return true;
        }
        return false;
    }
}
"#;
    let cs_entries = extract_entries(Path::new("Worker.cs"), cs_src);
    let cs_sigs: Vec<&str> = cs_entries.iter().map(|e| e.signature.as_str()).collect();
    assert!(cs_sigs.iter().any(|s| s.contains("interface IRepository")));
    assert!(cs_sigs.iter().any(|s| s.contains("CountAsync")));
    assert!(cs_sigs.iter().any(|s| s.contains("record UserDto")));
    assert!(cs_sigs.iter().any(|s| s.contains("struct Point")));
    assert!(cs_sigs.iter().any(|s| s.contains("enum Status")));
    assert!(cs_sigs.iter().any(|s| s.contains("class Worker")));
    assert!(cs_sigs.iter().any(|s| s.contains("RunAsync")));
    assert!(!cs_sigs.iter().any(|s| s.contains("if (maxItems")));
    assert!(!cs_sigs.iter().any(|s| s.contains("var x =")));

    let kt_src = r#"
data class Session(val id: String)
sealed interface Result
fun handleEvent(name: String): Int {
    return name.length
}
"#;
    assert_eq!(extract_entries(Path::new("App.kt"), kt_src).len(), 3);
    assert_eq!(extract_entries(Path::new("Build.kts"), kt_src).len(), 3);

    let scala_src = r#"
case class Item(id: Long)
trait Codec
def encode(item: Item): String = item.toString
"#;
    assert_eq!(extract_entries(Path::new("Main.scala"), scala_src).len(), 3);

    let cpp_src = r#"
#include <string>
namespace engine {
class Scheduler {
public:
    void tick();
};
struct Metrics {
    int count;
};
enum class Mode { Fast, Slow };
int compute_total(int a, int b) {
    std::string msg("hello");
    if (a > b) {
        return a;
    }
    return a + b;
}
}
"#;
    let cpp_entries = extract_entries(Path::new("scheduler.cpp"), cpp_src);
    let cpp_sigs: Vec<&str> = cpp_entries.iter().map(|e| e.signature.as_str()).collect();
    assert!(cpp_sigs.iter().any(|s| s.contains("namespace engine")));
    assert!(cpp_sigs.iter().any(|s| s.contains("class Scheduler")));
    assert!(cpp_sigs.iter().any(|s| s.contains("struct Metrics")));
    assert!(cpp_sigs.iter().any(|s| s.contains("enum class Mode")));
    assert!(cpp_sigs.iter().any(|s| s.contains("int compute_total")));
    assert!(!cpp_sigs.iter().any(|s| s.contains("std::string msg")));
    assert!(!cpp_sigs.iter().any(|s| s.contains("#include")));
    assert!(!cpp_sigs.iter().any(|s| s.contains("if (a > b)")));

    let hpp_entries = extract_entries(
        Path::new("api.hpp"),
        "int init_engine(const char* name);\nvoid shutdown_engine();\n",
    );
    assert_eq!(hpp_entries.len(), 2);

    let sh_src = r#"
# function ignored_comment() {
function setup_env {
    echo "ok"
}
build_release() {
    cargo build --release
}
"#;
    assert_eq!(extract_entries(Path::new("deploy.sh"), sh_src).len(), 2);
    assert_eq!(
        extract_entries(
            Path::new("Module.psm1"),
            "function Get-Status {\n  Write-Output 'ok'\n}\n"
        )
        .len(),
        1
    );

    let sql_src = r#"
-- CREATE TABLE ignored_comment (id INT);
create table users (id int primary key);
CREATE OR REPLACE VIEW active_users AS SELECT * FROM users;
CREATE UNIQUE INDEX idx_users_id ON users(id);
create function calc_score(x int) returns int as $$ select x; $$;
CREATE PROCEDURE purge_old() LANGUAGE SQL AS $$ DELETE FROM users; $$;
"#;
    let sql_entries = extract_entries(Path::new("schema.sql"), sql_src);
    assert_eq!(sql_entries.len(), 5, "sql entries: {sql_entries:?}");
}

#[test]
fn test_outline_markdown_and_structured_configs() {
    let md_src = r#"
# Top Heading
Some prose.
```rust
# Not a heading inside backticks
## Also skipped
```
~~~markdown
### Skipped inside tilde fence
~~~
## Section Two
### Subsection
#### Depth Four Ignored
"#;
    let md_entries = extract_entries(Path::new("README.md"), md_src);
    let md_sigs: Vec<&str> = md_entries.iter().map(|e| e.signature.as_str()).collect();
    assert_eq!(
        md_sigs,
        vec!["# Top Heading", "## Section Two", "### Subsection"]
    );

    let json_src = r#"{
  "name": "ctxbuf",
  "version": "2.0.1",
  "dependencies": {
    "regex": "1",
    "nested": {
      "deep": true
    }
  },
  "scripts": [
    { "inner_key": "ignored" }
  ]
}"#;
    let json_entries = extract_entries(Path::new("package.json"), json_src);
    let json_sigs: Vec<&str> = json_entries.iter().map(|e| e.signature.as_str()).collect();
    assert_eq!(json_sigs.len(), 4, "json entries: {json_sigs:?}");
    assert!(!json_sigs.iter().any(|s| s.contains("regex")));
    assert!(!json_sigs.iter().any(|s| s.contains("inner_key")));

    let yaml_src = r#"
---
name: pipeline
  nested_ignored: true
services:
  web:
    image: nginx
env: production
"#;
    let yaml_entries = extract_entries(Path::new("compose.yml"), yaml_src);
    assert_eq!(yaml_entries.len(), 3, "yaml entries: {yaml_entries:?}");

    let toml_src = r#"
title = "Config"

[package]
name = "app"

[dependencies]
serde = "1"

[[bin]]
name = "cli"
"#;
    let toml_entries = extract_entries(Path::new("Cargo.toml"), toml_src);
    let toml_sigs: Vec<&str> = toml_entries.iter().map(|e| e.signature.as_str()).collect();
    assert_eq!(
        toml_sigs,
        vec![
            "title = \"Config\"",
            "[package]",
            "[dependencies]",
            "[[bin]]"
        ]
    );
}

#[test]
fn test_outline_max_bytes_and_utf8_bounding() {
    assert_eq!(
        extract_outline(Path::new("notes.txt"), "plain text", MAX_OUTLINE_BYTES),
        None
    );
    assert_eq!(
        extract_outline(Path::new("empty.rs"), "// no symbols", MAX_OUTLINE_BYTES),
        None
    );
    assert_eq!(
        extract_outline(Path::new("tiny.rs"), "pub fn a() {}\n", 31),
        None
    );

    let mut many_fns = String::new();
    for i in 0..40 {
        many_fns.push_str(&format!(
            "pub fn process_pipeline_stage_{i:02}(input_payload: &str, unicode_marker_αβγδ: usize) -> bool {{ true }}\n"
        ));
    }

    let bounded = extract_outline(Path::new("many.rs"), &many_fns, 260).unwrap();
    assert!(bounded.len() <= 260, "len was {}", bounded.len());
    assert!(bounded.starts_with("[outline: 40 symbols, 40 lines]"));
    assert!(bounded.contains("more symbols)"));

    for line in bounded.lines().filter(|l| l.starts_with('L')) {
        let sig_part = line.split_once(": ").unwrap().1;
        assert!(
            sig_part.len() <= 120,
            "signature exceeded 120 bytes: {} ({})",
            sig_part.len(),
            sig_part
        );
    }

    // Tiny budget with single long multi-byte symbol (splits right on 'é')
    let single = "pub fn café_über_long_symbol_name_with_unicode_αβγδεζηθ(arg: &str) {}\n";
    let tight = extract_outline(Path::new("single.rs"), single, 46).unwrap();
    assert!(tight.len() <= 46);
    assert!(tight.starts_with("[outline: 1 symbols, 1 lines]"));
}

#[test]
fn test_sensitive_paths_and_allowed_templates() {
    let blocked = [
        ".env",
        ".env.local",
        ".env.production",
        "config/.env.DEV",
        "certs/server.pem",
        "certs/private.KEY",
        "keystore.p12",
        "windows.pfx",
        "/home/user/.ssh/id_rsa",
        "id_ed25519",
        "id_ecdsa",
        ".npmrc",
        ".pypirc",
        ".netrc",
        "credentials.json",
        "secrets.json",
        "secrets.yaml",
        "secrets.yml",
        "gcp/service-account.json",
        "service-account-prod-123.JSON",
    ];
    for p in blocked {
        assert!(
            is_sensitive_path(Path::new(p)).is_some(),
            "expected {p} to be flagged sensitive"
        );
    }

    let allowed = [
        ".env.example",
        ".env.sample",
        ".env.template",
        ".env.dist",
        ".env.schema",
        "config/.ENV.EXAMPLE",
        "id_rsa.pub",
        "id_ed25519.pub",
        "src/main.rs",
        "package.json",
        "README.md",
    ];
    for p in allowed {
        assert_eq!(
            is_sensitive_path(Path::new(p)),
            None,
            "expected {p} to be allowed"
        );
    }
}

#[test]
fn test_command_targets_sensitive_path() {
    let blocked_cmds = [
        "cat .env",
        "cat \".env.local\"",
        "type secrets.json",
        "Get-Content -Path 'C:\\app\\secrets.yaml'",
        "gc .\\.env.production",
        "head -n 20 /etc/ssl/server.key",
        "tail -f service-account-prod.json",
        "more .npmrc",
        "less ~/.netrc",
        "sed -n '1,10p' id_rsa",
        "awk '{print $1}' credentials.json",
        "grep API_KEY .env",
        "rg SECRET secrets.yml",
        "findstr /i token .pypirc",
        "cd backend && cat .env",
        "/usr/bin/cat -n .env",
    ];
    for cmd in blocked_cmds {
        assert!(
            command_targets_sensitive_path(cmd).is_some(),
            "expected command to be blocked: {cmd}"
        );
    }

    let allowed_cmds = [
        "cat .env.example",
        "cat \".env.sample\"",
        "Get-Content .env.template",
        "head -n 20 .env.dist",
        "cat .env.schema",
        "git status",
        "ls -la .env",
        "dir secrets.json",
        "cargo test",
        "echo \"cat .env\"",
        "cat src/lib.rs | grep pub",
    ];
    for cmd in allowed_cmds {
        assert_eq!(
            command_targets_sensitive_path(cmd),
            None,
            "expected command to be allowed: {cmd}"
        );
    }
}

#[test]
fn test_redact_secrets_all_kinds_and_no_code_false_positives() {
    let sample = concat!(
        "-----BEGIN RSA PRIVATE KEY-----\nMIIEowIBAAKCAQEA12345\n-----END RSA PRIVATE KEY-----\n",
        "OPENAI=sk-proj-1234567890abcdefghij1234\n",
        "OPENAI2=sk-proj-1234567890abcdefghij1234\n",
        "ANTHROPIC=sk-ant-api03-abcdef1234567890\n",
        "GOOGLE=AIzaSyDaGmWKa4JsXZ-HjGw7ISLn_3namBGt1\n",
        "GH=ghp_1234567890abcdef1234567890\n",
        "GH_PAT=github_pat_1234567890_abcdefghij1234567890\n",
        "AWS=AKIAIOSFODNN7EXAMPLE\n",
        "SLACK=xoxb-1234567890-1234567890-abcdefgh\n",
        "STRIPE=sk_live_51H1234567890abcdef12\n",
        "JWT=eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3OCJ9.SflKxwRJSMeKKF2QT4fwpMeJf36POk6yJV_adQssw5c\n",
        "DB=postgres://admin:super_db_pass_99@db.internal:5432/prod\n",
        "MY_API_KEY=plain_env_secret_value_12345\n",
        "\"client_secret\": \"json_secret_value_67890\"\n",
    );

    let res = redact_secrets(sample);
    assert_eq!(res.redacted_count, 14);
    assert!(res.text.contains("[REDACTED:PEM_KEY]"));
    assert!(res.text.contains("OPENAI=[REDACTED:OPENAI_KEY]"));
    assert!(res.text.contains("ANTHROPIC=[REDACTED:ANTHROPIC_KEY]"));
    assert!(res.text.contains("GOOGLE=[REDACTED:GOOGLE_KEY]"));
    assert!(res.text.contains("GH=[REDACTED:GITHUB_TOKEN]"));
    assert!(res.text.contains("GH_PAT=[REDACTED:GITHUB_TOKEN]"));
    assert!(res.text.contains("AWS=[REDACTED:AWS_KEY]"));
    assert!(res.text.contains("SLACK=[REDACTED:SLACK_TOKEN]"));
    assert!(res.text.contains("STRIPE=[REDACTED:STRIPE_KEY]"));
    assert!(res.text.contains("JWT=[REDACTED:JWT]"));
    assert!(
        res.text
            .contains("DB=postgres://admin:[REDACTED:DB_URI]@db.internal:5432/prod")
    );
    assert!(res.text.contains("MY_API_KEY=[REDACTED:ENV_SECRET]"));
    assert!(
        res.text
            .contains("\"client_secret\": \"[REDACTED:ENV_SECRET]\"")
    );
    assert!(!res.text.contains("MIIEowIBAAKCAQEA12345"));
    assert!(!res.text.contains("super_db_pass_99"));
    assert!(!res.text.contains("plain_env_secret_value_12345"));
    assert!(!res.text.contains("json_secret_value_67890"));

    // Deduplicated kinds in discovery order
    assert_eq!(
        res.kinds,
        vec![
            "PEM_KEY",
            "OPENAI_KEY",
            "ANTHROPIC_KEY",
            "GOOGLE_KEY",
            "GITHUB_TOKEN",
            "AWS_KEY",
            "SLACK_TOKEN",
            "STRIPE_KEY",
            "JWT",
            "DB_URI",
            "ENV_SECRET",
        ]
    );

    // Placeholders should NOT be redacted
    let placeholders = r#"
API_KEY=changeme_now_123
SECRET_KEY=your_secret_key_here
ACCESS_TOKEN=example_access_token
AUTH_TOKEN=dummy_auth_token_1
PRIVATE_KEY=placeholder_value
PASSWORD=xxxxxxxxxxxx
CLIENT_SECRET=<insert_client_secret>
API_KEY=${MY_API_KEY}
AUTH_TOKEN=************
SECRET_KEY=[REDACTED:ENV_SECRET]
"#;
    let ph_res = redact_secrets(placeholders);
    assert_eq!(ph_res.redacted_count, 0, "unexpected redaction: {ph_res:?}");

    // Ordinary Rust and TypeScript code should have zero false positives
    let ordinary_code = r#"
pub struct AuthConfig {
    pub api_key: String,
    pub access_token: Option<String>,
    pub password: String,
}

pub fn load_auth() -> Result<AuthConfig, String> {
    let api_key = std::env::var("API_KEY").unwrap_or_default();
    let service_name = "task-manager-controller-service";
    let desk_slug = "desk-workspace-configuration";
    Ok(AuthConfig { api_key, access_token: Some(service_name.into()), password: desk_slug.into() })
}

export interface ClientOptions {
    api_key: string;
    auth_token: string;
    client_secret?: string;
}

export const buildClient = (opts: ClientOptions) => {
    const api_key = process.env.API_KEY;
    const password = opts.client_secret ?? "";
    return { api_key, password, tag: "flask-sqlalchemy-extension-module" };
};
"#;
    let code_res = redact_secrets(ordinary_code);
    assert_eq!(
        code_res.redacted_count, 0,
        "false positive on ordinary code: {code_res:?}"
    );
    assert_eq!(code_res.text, ordinary_code);
}

#[test]
fn test_redact_synthetic_labelled_aws_github_openai_keys() {
    // Every token is explicitly synthetic (`fake-` / `example-` / `test-`,
    // per CONTRIBUTING.md) and the expected output pins the surrounding
    // non-secret text byte-for-byte, not just the redaction marker.
    let cases: [(&str, &str, &str); 9] = [
        // AWS access key IDs (`AKIA` + 16 uppercase/digit chars).
        (
            "before fake-AKIAFAKE1234567890AB after",
            "before fake-[REDACTED:AWS_KEY] after",
            "AWS_KEY",
        ),
        (
            "key \"example-AKIAEXAMPLE123456789\", next",
            "key \"example-[REDACTED:AWS_KEY]\", next",
            "AWS_KEY",
        ),
        (
            "(test-AKIATEST1234567890AB)",
            "(test-[REDACTED:AWS_KEY])",
            "AWS_KEY",
        ),
        // GitHub classic and fine-grained (`github_pat_`) tokens.
        (
            "token fake-ghp_fake1234567890abcdefghij end",
            "token fake-[REDACTED:GITHUB_TOKEN] end",
            "GITHUB_TOKEN",
        ),
        (
            "example-github_pat_example1234567890_abcdefghij1234567890 done",
            "example-[REDACTED:GITHUB_TOKEN] done",
            "GITHUB_TOKEN",
        ),
        (
            "test-github_pat_test1234567890_abcdefghij1234567890 done",
            "test-[REDACTED:GITHUB_TOKEN] done",
            "GITHUB_TOKEN",
        ),
        // OpenAI project, plain, and service-account keys.
        (
            "openai sk-proj-fake-1234567890abcdefghij done",
            "openai [REDACTED:OPENAI_KEY] done",
            "OPENAI_KEY",
        ),
        (
            "example-sk-1234567890abcdefghij1234 done",
            "example-[REDACTED:OPENAI_KEY] done",
            "OPENAI_KEY",
        ),
        (
            "test-sk-svcacct-test1234567890abcdefghij done",
            "test-[REDACTED:OPENAI_KEY] done",
            "OPENAI_KEY",
        ),
    ];

    for (input, expected, kind) in cases {
        let res = redact_secrets(input);
        assert_eq!(res.text, expected, "unexpected redaction for: {input}");
        assert_eq!(res.redacted_count, 1, "unexpected count for: {input}");
        assert_eq!(res.kinds, vec![kind], "unexpected kinds for: {input}");
    }

    // All three providers in one log excerpt: only the tokens change.
    let mixed = concat!(
        "deploy log: aws fake-AKIAFAKE1234567890AB; ",
        "github example-github_pat_example1234567890_abcdefghij1234567890; ",
        "openai test-sk-proj-test1234567890abcdefghij.\n",
        "next line stays as-is\n",
    );
    let res = redact_secrets(mixed);
    assert_eq!(
        res.text,
        concat!(
            "deploy log: aws fake-[REDACTED:AWS_KEY]; ",
            "github example-[REDACTED:GITHUB_TOKEN]; ",
            "openai test-[REDACTED:OPENAI_KEY].\n",
            "next line stays as-is\n",
        )
    );
    assert_eq!(res.redacted_count, 3);
    assert_eq!(res.kinds, vec!["AWS_KEY", "GITHUB_TOKEN", "OPENAI_KEY"]);
}

#[test]
fn test_redact_synthetic_lookalikes_and_non_secrets_preserved() {
    // Prefix mentions and too-short synthetic lookalikes are not secrets:
    // the whole input must survive unchanged.
    let non_secrets = concat!(
        "fake-AKIA is only a prefix, example-github_pat_ is only a prefix, ",
        "test-sk-proj- is only a prefix\n",
        "short values: fake-AKIA123 example-ghp_short test-sk-short ",
        "github_pat_example_short sk-proj-test-short\n",
        "ordinary words: fake example test token key secret\n",
    );
    let res = redact_secrets(non_secrets);
    assert_eq!(res.redacted_count, 0, "unexpected redaction: {res:?}");
    assert_eq!(res.text, non_secrets);
    assert!(res.kinds.is_empty());
}

#[test]
fn test_protect_env_store_round_trip() {
    let tmp = TempDir::new().unwrap();
    let db_path = tmp.path().join("redact_meta.db");
    let mut store = ContextModeStore::new(Some(db_path));

    let env_override = std::env::var("CONTEXT_MODE_PROTECT_ENV").ok();
    if env_override.is_none() {
        assert!(is_protect_env_enabled(&mut store));
    }

    assert!(!set_protect_env_enabled(&mut store, false));
    assert_eq!(store.get_meta("protect_env").as_deref(), Some("false"));
    if env_override.is_none() {
        assert!(!is_protect_env_enabled(&mut store));
    }

    assert!(set_protect_env_enabled(&mut store, true));
    assert_eq!(store.get_meta("protect_env").as_deref(), Some("true"));
    if env_override.is_none() {
        assert!(is_protect_env_enabled(&mut store));
    }
}

#[test]
fn test_wave17_expanded_sensitive_paths_inline_reads_and_regexset() {
    assert_eq!(is_sensitive_path(Path::new(".envrc")), Some("env_file"));
    assert_eq!(
        is_sensitive_path(Path::new(r"C:\Users\alice\.aws\credentials")),
        Some("credentials_config")
    );
    assert_eq!(
        is_sensitive_path(Path::new("~/.kube/config")),
        Some("credentials_config")
    );
    assert_eq!(is_sensitive_path(Path::new("vault.kdbx")), Some("keystore"));
    assert_eq!(
        is_sensitive_path(Path::new("certs/app.jks")),
        Some("keystore")
    );
    assert_eq!(is_sensitive_path(Path::new(".env.example")), None);

    assert_eq!(
        command_targets_sensitive_path("rtk cat ~/.aws/credentials"),
        Some("credentials_config")
    );
    assert_eq!(
        command_targets_sensitive_path("python3 -c \"print(open('.env').read())\""),
        Some("env_file")
    );
    assert_eq!(
        command_targets_sensitive_path("node -e \"fs.readFileSync('.kube/config', 'utf8')\""),
        Some("credentials_config")
    );
    assert_eq!(
        command_targets_sensitive_path("powershell -Command \"Get-Content secrets.kdbx\""),
        Some("keystore")
    );
    assert_eq!(
        command_targets_sensitive_path("python -c \"print(open('.env.example').read())\""),
        None
    );

    let clean_text = "pub fn safe() -> i32 { 42 }\n".repeat(1500);
    let clean_res = redact_secrets(&clean_text);
    assert_eq!(clean_res.redacted_count, 0);
    assert_eq!(clean_res.text.len(), clean_text.len());

    let mixed = concat!(
        "AWS=AKIA1234567890ABCDEF\n",
        "DB=postgres://admin:SuperSecretPass99@localhost:5432/prod\n",
        "GH=ghp_1234567890abcdefghij1234567890abcd\n",
    );
    let mixed_res = redact_secrets(mixed);
    assert_eq!(mixed_res.redacted_count, 3);
    assert!(mixed_res.text.contains("[REDACTED:AWS_KEY]"));
    assert!(mixed_res.text.contains("[REDACTED:DB_URI]"));
    assert!(mixed_res.text.contains("[REDACTED:GITHUB_TOKEN]"));
}

#[cfg(feature = "treesitter")]
#[test]
fn test_ast_skeleton_includes_line_ranges_and_effect_tags() {
    use ctxbuf::outline::{MAX_OUTLINE_BYTES, extract_outline};
    use std::path::Path;

    let rust_src = r#"
pub struct Client {
    base: String,
}

impl Client {
    pub async fn fetch_data(&mut self, url: &str) -> String {
        let _ = std::fs::read_to_string("cfg.json");
        self.base = url.to_string();
        self.base.clone()
    }
}
"#;
    let out = extract_outline(Path::new("src/client.rs"), rust_src, MAX_OUTLINE_BYTES).unwrap();
    assert!(out.starts_with("[outline: "));
    assert!(out.contains("L2-L4: pub struct Client"));
    assert!(out.contains("[async]"));
    assert!(out.contains("[io]"));
    assert!(out.contains("[mut]"));
}
