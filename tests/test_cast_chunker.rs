use ctxbuf::chunker::{ChunkOptions, chunk_content};

#[cfg(feature = "treesitter")]
#[test]
fn test_cast_chunker_preserves_functions_and_scopes_across_languages() {
    let rust_src = r#"
pub struct AuthService {
    ttl: u64,
}

impl AuthService {
    pub fn verify_token(&self, tok: &str) -> bool {
        !tok.is_empty() && self.ttl > 0
    }

    pub fn refresh_token(&mut self, next_ttl: u64) {
        self.ttl = next_ttl;
    }
}
"#;
    let chunks = chunk_content(
        rust_src,
        ChunkOptions {
            max_bytes: 256,
            hard_limit: 512,
            path: "src/auth.rs",
            format: None,
        },
    );
    assert!(!chunks.is_empty());
    assert!(chunks.iter().any(|c| c.kind == "ast_rust"));
    assert!(chunks.iter().any(|c| c.context.contains("AuthService")));

    let py_src = "class Worker:\n    def run(self):\n        return 42\n";
    let py_chunks = chunk_content(
        py_src,
        ChunkOptions {
            path: "worker.py",
            ..Default::default()
        },
    );
    assert!(py_chunks.iter().any(|c| c.kind == "ast_python"));

    let ts_src =
        "export interface User { id: string; }\nexport function greet(u: User) { return u.id; }\n";
    let ts_chunks = chunk_content(
        ts_src,
        ChunkOptions {
            path: "greet.ts",
            ..Default::default()
        },
    );
    assert!(ts_chunks.iter().any(|c| c.kind == "ast_typescript"));
}

#[test]
fn test_cast_chunker_falls_back_for_minified_and_markdown() {
    let minified = "a".repeat(600);
    let min_chunks = chunk_content(
        &minified,
        ChunkOptions {
            path: "bundle.min.js",
            ..Default::default()
        },
    );
    assert!(!min_chunks.is_empty());
    assert!(min_chunks.iter().all(|c| c.kind != "ast_javascript"));

    let md = "# Title\n\nSome markdown body.\n";
    let md_chunks = chunk_content(
        md,
        ChunkOptions {
            path: "README.md",
            ..Default::default()
        },
    );
    assert!(!md_chunks.is_empty());
    assert!(md_chunks.iter().all(|c| !c.kind.starts_with("ast_")));
}
