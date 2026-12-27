//! Conformance test.
//!
//! Every ```cnt block in `docs/reference/Cantle-Dil-Referansi.md` (the Turkish
//! reference document) is extracted and passed through the Cantle 0.1 parser.
//! If a block is a statement/expression fragment rather than a whole program,
//! it is wrapped in a `fn __fragment() { ... }` body and parsed again. Expected
//! result: 106/106 blocks, zero diagnostics.
//!
//! Details and rationale: `compiler/CONFORMANCE.md`.
use std::path::PathBuf;
use cantle_diag::Renderer;
use cantle_parser::{parse, ParseResult};
/// Repository root: `compiler/crates/cantle-parser` → three directories up.
fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}
fn reference_path() -> PathBuf {
    repo_root().join("docs/reference/Cantle-Dil-Referansi.md")
}
/// Returns the ```cnt fenced blocks in the Markdown (opening line, body).
fn cnt_blocks(md: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut lines = md.lines().enumerate();
    while let Some((i, line)) = lines.next() {
        if line.trim_start().starts_with("```cnt") {
            let mut body = String::new();
            for (_, l) in lines.by_ref() {
                if l.trim_start().starts_with("```") {
                    break;
                }
                body.push_str(l);
                body.push('\n');
            }
            out.push((i + 1, body));
        }
    }
    out
}

fn summarize(r: &ParseResult, src: &str) -> String {
    let renderer = Renderer::new("reference.cnt", src);
    renderer.render_all(&r.diagnostics)
}

#[test]
fn reference_blocks_parse_cleanly() {
    let path = reference_path();
    let md = match std::fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) => {
            // The compiler folder may have been copied out of the repository
            // without the reference document.
            eprintln!("conformance test skipped: cannot read {} ({})", path.display(), e);
            return;
        }
    };
    let blocks = cnt_blocks(&md);
    assert_eq!(
        blocks.len(),
        106,
        "the number of ```cnt blocks in the reference document changed; CONFORMANCE.md must be updated"
    );

    let mut whole = 0usize;
    let mut fragment = 0usize;
    let mut failed: Vec<String> = Vec::new();

    for (line, block) in &blocks {
        let r = parse(block, "reference.cnt");
        if r.diagnostics.is_empty() {
            whole += 1;
            continue;
        }
        // It may be a statement/expression fragment: try it inside a function body.
        let wrapped = format!("fn __fragment() {{\n{block}}}\n");
        let r2 = parse(&wrapped, "reference.cnt");
        if r2.diagnostics.is_empty() {
            fragment += 1;
        } else {
            failed.push(format!(
                "--- block at line {} ---\n{}\n(as a whole program: {})\n(wrapped: {})",
                line,
                block,
                summarize(&r, block),
                summarize(&r2, &wrapped)
            ));
        }
    }

    assert!(
        failed.is_empty(),
        "{} blocks failed to parse:\n{}",
        failed.len(),
        failed.join("\n")
    );
    assert_eq!(whole, 86, "the number of blocks parsed as whole programs changed");
    assert_eq!(fragment, 20, "the number of blocks parsed inside a wrapper changed");
    assert_eq!(whole + fragment, blocks.len());

    println!(
        "conformance: {}/{} blocks clean ({} whole programs, {} statement/expression fragments)",
        whole + fragment,
        blocks.len(),
        whole,
        fragment
    );
}

#[test]
fn example_files_parse_cleanly() {
    for name in ["merhaba.cnt", "tur.cnt"] {
        let path = repo_root().join("examples").join(name);
        let src = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("cannot read {}: {}", path.display(), e));
        let r = parse(&src, name);
        assert!(
            r.diagnostics.is_empty(),
            "{}: unexpected diagnostics:\n{}",
            name,
            summarize(&r, &src)
        );
        assert!(r.tree.root.children.len() >= 2, "{}: tree looks empty", name);
    }
}

#[test]
fn fragment_wrapping_works() {
    // The wrapping rule the test relies on: a top-level statement is an error,
    // but inside a function body it parses cleanly.
    let fragment = "let a = 1\nlet b = 2\na + b\n";
    let outside = parse(fragment, "fragment.cnt");
    assert!(outside.has_errors(), "a top-level statement should be an error");
    let inside = parse(&format!("fn __fragment() {{\n{fragment}}}\n"), "fragment.cnt");
    assert!(
        inside.diagnostics.is_empty(),
        "{}",
        summarize(&inside, fragment)
    );
}
