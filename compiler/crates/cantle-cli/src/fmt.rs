//! Source formatter for the Cantle language (`cantle fmt`).
//!
//! The formatter is deliberately conservative: it only ever changes whitespace
//! (indentation, trailing spaces, blank lines and line endings). Every token
//! of the program stays byte-for-byte identical, and lines that belong to a
//! multi-line string literal or a block comment are left untouched.
//!
//! There is one canonical style and no configuration:
//!
//! * four spaces per nesting level of `{ }`, `[ ]` and `( )`. A line opens at
//!   most one level (so `row.push(Brick {` indents its body once); a line
//!   that starts with `.` (a method chain) continues the previous code line,
//!   sitting inside the block that line left open or one level deeper when it
//!   left none, so `.a()` followed by `.b()` keeps both at one level; and a
//!   line that starts with closing delimiters aligns with the line that
//!   opened the innermost block it closes,
//! * `LF` line endings,
//! * no trailing whitespace,
//! * at most one consecutive blank line,
//! * exactly one trailing newline.
//!
//! An item marked `@fmt(ignore)` keeps its own lines exactly as written.
//!
//! The transformation is idempotent: formatting formatted source changes
//! nothing.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use cantle_diag::{Diagnostic, LineIndex, Renderer};
use cantle_lexer::{lex, CommentKind, TokenKind};
use cantle_parser::ast::{Element, Node, NodeKind};

/// One indentation level: four spaces.
pub const INDENT: &str = "    ";

fn is_opener(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::LBrace | TokenKind::LBracket | TokenKind::LParen
    )
}

fn is_closer(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::RBrace | TokenKind::RBracket | TokenKind::RParen
    )
}

/// One indentation level opened by a line. Consecutive opening delimiters on
/// the same line share one level (`row.push(Brick {` opens a single level).
struct Frame {
    /// Number of open delimiters that belong to this level.
    count: usize,
    /// Indentation level of the line that opened the frame. The body of the
    /// frame is indented one level deeper, and a line that closes the frame
    /// is aligned with the opening line.
    line_level: usize,
    /// Indentation level of a `.` continuation line that sits directly in
    /// this frame: one level deeper than the line it continues.
    dot_level: usize,
}

/// Pops one open delimiter from the innermost frame.
fn pop_delimiter(stack: &mut Vec<Frame>) {
    if let Some(top) = stack.last_mut() {
        top.count = top.count.saturating_sub(1);
        if top.count == 0 {
            stack.pop();
        }
    }
}

fn is_item_kind(kind: NodeKind) -> bool {
    matches!(
        kind,
        NodeKind::FnItem
            | NodeKind::StructItem
            | NodeKind::EnumItem
            | NodeKind::InterfaceItem
            | NodeKind::ImplItem
            | NodeKind::ConstItem
            | NodeKind::TypeItem
            | NodeKind::UseItem
            | NodeKind::ModItem
            | NodeKind::ExternBlock
            | NodeKind::TestItem
            | NodeKind::BenchItem
            | NodeKind::ActorItem
    )
}

/// `true` when the item carries `@fmt(ignore)`.
fn has_fmt_ignore(item: &Node, src: &str) -> bool {
    item.children.iter().any(|el| {
        let Element::Node(attr) = el else {
            return false;
        };
        if attr.kind != NodeKind::Attribute {
            return false;
        }
        let mut name: Option<&str> = None;
        let mut ignore = false;
        for part in &attr.children {
            match part {
                Element::Token(t) if t.kind == TokenKind::Ident && name.is_none() => {
                    name = Some(t.span.slice(src));
                }
                Element::Node(arg) if arg.kind == NodeKind::AttrArg => {
                    if let Some(t) = arg.children.iter().find_map(|e| e.as_token()) {
                        if t.span.slice(src) == "ignore" {
                            ignore = true;
                        }
                    }
                }
                _ => {}
            }
        }
        name == Some("fmt") && ignore
    })
}

/// Calls `frozen` with the span of every item marked `@fmt(ignore)`.
fn visit_fmt_ignored(node: &Node, src: &str, frozen: &mut dyn FnMut(cantle_diag::Span)) {
    for el in &node.children {
        let Element::Node(child) = el else {
            continue;
        };
        if is_item_kind(child.kind) && has_fmt_ignore(child, src) {
            frozen(child.span);
        } else {
            visit_fmt_ignored(child, src, frozen);
        }
    }
}

/// One physical line of the source: the content is `[start, content_end)` and
/// the line terminator (`\n`, `\r\n` or `\r`) is `[content_end, end)`.
struct RawLine {
    start: usize,
    content_end: usize,
    end: usize,
}

/// Splits `src` into physical lines, keeping the byte ranges of the line
/// terminators. A trailing line terminator does not produce an extra line.
fn split_lines(src: &str) -> Vec<RawLine> {
    let bytes = src.as_bytes();
    let mut lines = Vec::new();
    let mut start = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'\n' => {
                lines.push(RawLine {
                    start,
                    content_end: i,
                    end: i + 1,
                });
                i += 1;
                start = i;
            }
            b'\r' => {
                let end = if i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                    i + 2
                } else {
                    i + 1
                };
                lines.push(RawLine {
                    start,
                    content_end: i,
                    end,
                });
                i = end;
                start = i;
            }
            _ => i += 1,
        }
    }
    if start < bytes.len() {
        lines.push(RawLine {
            start,
            content_end: bytes.len(),
            end: bytes.len(),
        });
    }
    lines
}

/// Formats Cantle source text.
///
/// Returns the formatted source, or the lexical diagnostics when the input
/// cannot be lexed (in that case the caller must leave the file untouched).
pub fn format_source(src: &str) -> Result<String, Vec<Diagnostic>> {
    // The formatter never writes a byte-order mark.
    let src = src.strip_prefix('\u{feff}').unwrap_or(src);
    let lexed = lex(src);
    if lexed.diagnostics.iter().any(|d| d.is_error()) {
        return Err(lexed.diagnostics);
    }
    let lines = split_lines(src);
    let count = lines.len();
    if count == 0 {
        return Ok(String::new());
    }
    let index = LineIndex::new(src);

    // Lines whose leading whitespace is inside a literal/comment (copied
    // verbatim), lines whose trailing whitespace is inside one (not stripped),
    // and lines whose terminator is inside one (terminator bytes preserved).
    let mut starts_inside = vec![false; count];
    let mut ends_inside = vec![false; count];
    let mut keep_eol = vec![false; count];
    let mut frozen = vec![false; count];
    let mut protect = |span_start: usize, span_end: usize| {
        let first = index.line_of(span_start.min(src.len()));
        let last = index.line_of(span_end.saturating_sub(1).max(span_start).min(src.len()));
        if last > first && last < count {
            ends_inside[first] = true;
            keep_eol[first] = true;
            for l in (first + 1)..=last {
                starts_inside[l] = true;
                keep_eol[l] = true;
            }
        }
    };
    for token in &lexed.tokens {
        if matches!(token.kind, TokenKind::StrLit | TokenKind::RawStrLit) {
            protect(token.span.start, token.span.end);
        }
    }
    for comment in &lexed.comments {
        if comment.kind == CommentKind::Block {
            protect(comment.span.start, comment.span.end);
        }
    }

    // Items marked `@fmt(ignore)` keep their own lines byte for byte.
    if src.contains("@fmt") {
        let parsed = cantle_parser::parse(src, "<fmt>");
        visit_fmt_ignored(&parsed.tree.root, src, &mut |span| {
            let first = index.line_of(span.start.min(src.len()));
            let last = index
                .line_of(span.end.saturating_sub(1).max(span.start).min(src.len()));
            for l in first..=last.min(count.saturating_sub(1)) {
                frozen[l] = true;
                starts_inside[l] = true;
                ends_inside[l] = true;
            }
        });
    }

    // Tokens of each line (delimiters drive the indentation; comments and
    // string contents never reach this list).
    let mut line_tokens: Vec<Vec<TokenKind>> = vec![Vec::new(); count];
    for token in &lexed.tokens {
        if token.kind == TokenKind::NL || token.kind == TokenKind::Eof {
            continue;
        }
        let l = index.line_of(token.span.start);
        if l < count {
            line_tokens[l].push(token.kind);
        }
    }
    // Indentation level of each line, computed with a stack of frames.
    //
    // * a line that starts with closing delimiters closes them first and is
    //   aligned with the line that opened the innermost frame it closes,
    // * every other line sits one level inside the innermost open frame,
    // * a line that starts with `.` continues the expression of the line
    //   before it, so it sits one level deeper than that line: inside the
    //   frame that line opened, or at the frame's continuation level (which a
    //   plain statement inside the frame bumps one level deeper).
    let mut levels = vec![0usize; count];
    let mut stack: Vec<Frame> = Vec::new();
    // Continuation level at the top level of the file (outside any frame).
    let mut top_dot_level = 1usize;
    for l in 0..count {
        let kinds = &line_tokens[l];
        let text = &src[lines[l].start..lines[l].content_end];
        if text.chars().all(|c| c == ' ' || c == '\t') {
            // A blank line has no indentation and does not break a chain.
            continue;
        }
        if kinds.is_empty() && !starts_inside[l] {
            // A comment line is indented like ordinary code but leaves the
            // state of a method chain alone.
            levels[l] = stack.last().map_or(0, |top| top.line_level + 1);
            continue;
        }
        let mut i = 0usize;
        let mut closed_level: Option<usize> = None;
        while i < kinds.len() && is_closer(kinds[i]) {
            if let Some(top) = stack.last() {
                if closed_level.is_none() {
                    closed_level = Some(top.line_level);
                }
            }
            pop_delimiter(&mut stack);
            i += 1;
        }
        let body = stack.last().map_or(0, |top| top.line_level + 1);
        let is_dot = closed_level.is_none() && kinds.first() == Some(&TokenKind::Dot);
        let level = match closed_level {
            Some(closed) => closed,
            None if is_dot => stack.last().map_or(top_dot_level, |top| top.dot_level),
            None => body,
        };
        levels[l] = level;
        // A plain statement opens a chain: a `.` line that continues it goes
        // one level deeper. A line that closes frames continues an expression
        // that already started, so it leaves the level alone.
        if closed_level.is_none() && !is_dot && !kinds.is_empty() {
            match stack.last_mut() {
                Some(top) => top.dot_level = level + 1,
                None => top_dot_level = level + 1,
            }
        }
        let mut prev_open = false;
        for &kind in &kinds[i..] {
            if is_opener(kind) {
                // A line opens at most one indentation level: `row.push(Brick {`
                // or `json.array([` indent their body by four spaces, not eight.
                if prev_open {
                    match stack.last_mut() {
                        Some(top) => top.count += 1,
                        None => stack.push(Frame {
                            count: 1,
                            line_level: level,
                            dot_level: level + 1,
                        }),
                    }
                } else {
                    stack.push(Frame {
                        count: 1,
                        line_level: level,
                        dot_level: level + 1,
                    });
                }
                prev_open = true;
            } else if is_closer(kind) {
                pop_delimiter(&mut stack);
                prev_open = false;
            }
        }
    }

    let mut out = String::with_capacity(src.len() + 16);
    let mut pending_blank = false;
    let mut wrote_any = false;
    for l in 0..count {
        let line = &lines[l];
        let raw = &src[line.start..line.content_end];
        let terminator = &src[line.content_end..line.end];
        if starts_inside[l] {
            if pending_blank && wrote_any {
                out.push('\n');
            }
            pending_blank = false;
            out.push_str(raw);
            out.push_str(if frozen[l] { "\n" } else { terminator });
            wrote_any = true;
            continue;
        }
        let blank = raw.chars().all(|c| c == ' ' || c == '\t');
        if blank && !ends_inside[l] {
            if wrote_any {
                pending_blank = true;
            }
            continue;
        }
        let level = levels[l];
        let body = if ends_inside[l] {
            // Trailing whitespace on this line is part of the literal or
            // comment that continues on the next line.
            raw.trim_start_matches([' ', '\t'])
        } else {
            raw.trim_start_matches([' ', '\t']).trim_end_matches([' ', '\t'])
        };
        if pending_blank && wrote_any {
            out.push('\n');
        }
        pending_blank = false;
        for _ in 0..level {
            out.push_str(INDENT);
        }
        out.push_str(body);
        if keep_eol[l] {
            out.push_str(terminator);
        } else {
            out.push('\n');
        }
        wrote_any = true;
    }
    if wrote_any && !out.ends_with('\n') {
        out.push('\n');
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// `cantle fmt`
// ---------------------------------------------------------------------------

fn fmt_help() -> String {
    format!(
        "\
cantle fmt — format Cantle source files

USAGE
    cantle fmt [--check] [--write] <path>...
    cantle fmt -                    format standard input and print the result

A <path> is a `.cnt` file or a directory; directories are searched recursively
for `.cnt` files, skipping hidden directories and `target/`, `node_modules/`
and `.git/`. Without `--check` or `--write` a single file (or `-`) is formatted
and printed to standard output.

OPTIONS
    --check     Do not write anything; list the files that would change and
                exit with code 1 when at least one file needs formatting
    --write     Rewrite the files in place
    -h, --help  Print this help

STYLE
    One canonical style, no configuration: four spaces per nesting level of
    `{{ }}`, `[ ]` and `( )`; a line that starts with `.` (a method chain)
    continues the line before it, indented one level deeper, or inside the
    block that line left open; a line that starts with closing delimiters
    aligns with the line that opened the block it closes; LF line endings; no
    trailing whitespace; at most one consecutive blank line; exactly one
    trailing newline. Only whitespace changes: tokens are never rewritten,
    multi-line strings and block comments are left untouched, and an item
    marked `@fmt(ignore)` keeps its lines as written. Files with lexical
    errors are reported and left as they are.
EXIT CODES
    0   every file is formatted (or was formatted by `--write`)
    1   `--check`: a file needs formatting; or a file has lexical errors
    2   usage error, or a file could not be read or written
"
    )
}

/// Entry point of `cantle fmt`.
pub fn cmd_fmt(args: &[String]) -> ExitCode {
    let mut check = false;
    let mut write = false;
    let mut paths: Vec<String> = Vec::new();
    let mut after_dd = false;
    for arg in args {
        if after_dd {
            paths.push(arg.clone());
            continue;
        }
        match arg.as_str() {
            "--" => after_dd = true,
            "--check" => check = true,
            "--write" => write = true,
            "-h" | "--help" => {
                print!("{}", fmt_help());
                return ExitCode::SUCCESS;
            }
            "-" => paths.push("-".to_string()),
            s if s.starts_with('-') => {
                eprintln!("error: unknown option `{}`", s);
                eprintln!("run `cantle fmt --help` for usage");
                return ExitCode::from(2);
            }
            _ => paths.push(arg.clone()),
        }
    }
    if check && write {
        eprintln!("error: `--check` and `--write` cannot be used together");
        eprintln!("run `cantle fmt --help` for usage");
        return ExitCode::from(2);
    }
    if paths.is_empty() {
        eprintln!("error: `cantle fmt` needs a file path, a directory, or `-` for standard input");
        eprintln!("run `cantle fmt --help` for usage");
        return ExitCode::from(2);
    }
    if paths.iter().any(|p| p == "-") {
        if paths.len() > 1 {
            eprintln!("error: `-` (standard input) cannot be combined with other paths");
            return ExitCode::from(2);
        }
        if write {
            eprintln!("error: `--write` cannot be used with standard input");
            return ExitCode::from(2);
        }
        return fmt_stdin(check);
    }
    let mut files: Vec<PathBuf> = Vec::new();
    for path in &paths {
        match collect_files(path) {
            Ok(mut found) => files.append(&mut found),
            Err(e) => {
                eprintln!("error: {}", e);
                return ExitCode::from(2);
            }
        }
    }
    if !check && !write {
        // Printing several files in a row would be ambiguous.
        if paths.len() != 1 || files.len() != 1 {
            eprintln!("error: printing formatted source needs a single file; use `--check` or `--write` for several files or a directory");
            eprintln!("run `cantle fmt --help` for usage");
            return ExitCode::from(2);
        }
    }
    let mut changed = 0usize;
    let mut lex_errors = 0usize;
    for file in &files {
        let display = file.display().to_string();
        let src = match std::fs::read_to_string(file) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("error: cannot read `{}`: {}", display, e);
                return ExitCode::from(2);
            }
        };
        let formatted = match format_source(&src) {
            Ok(f) => f,
            Err(diags) => {
                eprintln!("error: `{}` was left unchanged: it has lexical errors", display);
                let renderer = Renderer::new(&display, &src);
                eprint!("{}", renderer.render_all(&diags));
                lex_errors += 1;
                continue;
            }
        };
        if formatted == src {
            if !check && !write {
                print!("{}", formatted);
            }
        } else if check {
            println!("{}: needs formatting", display);
            changed += 1;
        } else if write {
            if let Err(e) = std::fs::write(file, formatted.as_bytes()) {
                eprintln!("error: cannot write `{}`: {}", display, e);
                return ExitCode::from(2);
            }
            println!("formatted {}", display);
            changed += 1;
        } else {
            print!("{}", formatted);
        }
    }
    if check && changed > 0 {
        return ExitCode::from(1);
    }
    if lex_errors > 0 {
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}

fn fmt_stdin(check: bool) -> ExitCode {
    let mut src = String::new();
    if let Err(e) = std::io::stdin().read_to_string(&mut src) {
        eprintln!("error: cannot read standard input: {}", e);
        return ExitCode::from(2);
    }
    match format_source(&src) {
        Err(diags) => {
            let renderer = Renderer::new("<stdin>", &src);
            eprint!("{}", renderer.render_all(&diags));
            ExitCode::from(1)
        }
        Ok(formatted) => {
            if check {
                if formatted != src {
                    println!("<stdin>: needs formatting");
                    return ExitCode::from(1);
                }
                return ExitCode::SUCCESS;
            }
            let stdout = std::io::stdout();
            let mut handle = stdout.lock();
            if handle.write_all(formatted.as_bytes()).is_err() {
                return ExitCode::from(1);
            }
            let _ = handle.flush();
            ExitCode::SUCCESS
        }
    }
}

/// Collects the files named by `path`: an explicit file as-is, or every `.cnt`
/// file under a directory (recursively, skipping hidden directories, `target/`
/// and `node_modules/`).
fn collect_files(path: &str) -> Result<Vec<PathBuf>, String> {
    let p = Path::new(path);
    let meta = std::fs::metadata(p).map_err(|e| format!("cannot read `{}`: {}", path, e))?;
    if meta.is_dir() {
        let mut out = Vec::new();
        walk_dir(p, &mut out)?;
        out.sort();
        Ok(out)
    } else {
        Ok(vec![p.to_path_buf()])
    }
}

fn walk_dir(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries =
        std::fs::read_dir(dir).map_err(|e| format!("cannot read `{}`: {}", dir.display(), e))?;
    let mut children: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| format!("cannot read `{}`: {}", dir.display(), e))?;
        children.push(entry.path());
    }
    children.sort();
    for child in children {
        let name = child
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        if child.is_dir() {
            if name.starts_with('.') || name == "target" || name == "node_modules" {
                continue;
            }
            walk_dir(&child, out)?;
        } else if child.extension().and_then(|e| e.to_str()) == Some("cnt") {
            out.push(child);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cantle_lexer::lex;

    fn fmt(src: &str) -> String {
        format_source(src).expect("source should format")
    }

    /// Token kinds and texts, without the synthetic `NL` / `Eof` tokens.
    fn tokens(src: &str) -> Vec<(TokenKind, String)> {
        lex(src)
            .tokens
            .iter()
            .filter(|t| t.kind != TokenKind::NL && t.kind != TokenKind::Eof)
            .map(|t| (t.kind, t.text(src).to_string()))
            .collect()
    }

    fn assert_same_tokens(before: &str, after: &str) {
        assert_eq!(tokens(before), tokens(after), "token stream changed");
    }

    #[test]
    fn indents_by_brace_depth() {
        let src = "fn main() {\nlet x = 1\n  if x > 0 {\nprintln(\"hi\")\n  }\n}\n";
        let expected = "fn main() {\n    let x = 1\n    if x > 0 {\n        println(\"hi\")\n    }\n}\n";
        assert_eq!(fmt(src), expected);
        assert_same_tokens(src, expected);
    }

    #[test]
    fn closes_braces_else_and_match() {
        let src = "fn f(x: Int) -> Int {\nmatch x {\n1 => 10,\n_ => 20\n}\n}\n";
        let out = fmt(src);
        assert_eq!(
            out,
            "fn f(x: Int) -> Int {\n    match x {\n        1 => 10,\n        _ => 20\n    }\n}\n"
        );
    }

    #[test]
    fn line_with_leading_close_brace_and_else() {
        let src = "fn f() {\nif true {\n1\n} else {\n2\n}\n}\n";
        let out = fmt(src);
        assert_eq!(out, "fn f() {\n    if true {\n        1\n    } else {\n        2\n    }\n}\n");
        assert_same_tokens(src, &out);
    }

    #[test]
    fn strips_trailing_whitespace_and_normalises_newlines() {
        let src = "fn main() {   \r\n    let x = 1\t\r\n}\r\n";
        let out = fmt(src);
        assert_eq!(out, "fn main() {\n    let x = 1\n}\n");
        assert!(!out.contains('\r'));
        assert_same_tokens(src, &out);
    }

    #[test]
    fn collapses_blank_lines_and_ends_with_one_newline() {
        let src = "\n\nfn a() {}\n\n\n\nfn b() {}\n\n\n";
        assert_eq!(fmt(src), "fn a() {}\n\nfn b() {}\n");
    }

    #[test]
    fn empty_and_whitespace_only_sources() {
        assert_eq!(fmt(""), "");
        assert_eq!(fmt("   \n\n\t\n"), "");
        assert_eq!(fmt("\u{feff}fn a() {}\n"), "fn a() {}\n");
    }

    #[test]
    fn multi_line_strings_are_untouched() {
        let src = "fn main() {\nlet s = \"first\n  second   \nthird\"\nlet t = 1\n}\n";
        let out = fmt(src);
        assert_eq!(
            out,
            "fn main() {\n    let s = \"first\n  second   \nthird\"\n    let t = 1\n}\n"
        );
        assert_same_tokens(src, &out);
        assert_eq!(fmt(&out), out);
    }

    #[test]
    fn raw_strings_are_untouched() {
        let src = "fn page() -> String {\nlet html = r#\"<div>\n      <p>hi</p>\n</div>\"#\nhtml\n}\n";
        let out = fmt(src);
        assert!(out.contains("let html = r#\"<div>\n      <p>hi</p>\n</div>\"#\n"));
        assert_same_tokens(src, &out);
        assert_eq!(fmt(&out), out);
    }

    #[test]
    fn block_comments_are_untouched() {
        let src = "fn main() {\n/* keep\n   this   layout\n*/\nlet x = 1\n}\n";
        let out = fmt(src);
        assert_eq!(
            out,
            "fn main() {\n    /* keep\n   this   layout\n*/\n    let x = 1\n}\n"
        );
        assert_same_tokens(src, &out);
        assert_eq!(fmt(&out), out);
    }

    #[test]
    fn braces_inside_strings_and_comments_do_not_change_depth() {
        // `}}` is a literal brace inside a Cantle string, and braces inside
        // comments never open or close a block.
        let src = "fn main() {\nlet a = \"}}x}}\"\n/* { } {\n   } */\n// } } {\nlet b = 1\n}\n";
        let out = fmt(src);
        assert_eq!(
            out,
            "fn main() {\n    let a = \"}}x}}\"\n    /* { } {\n   } */\n    // } } {\n    let b = 1\n}\n"
        );
    }

    #[test]
    fn is_idempotent_on_tricky_input() {
        let src = "// doc\n@derive(Eq)\nstruct P {\nx: Int,\ny: Int\n}\n\n\n\nfn main() {\nlet p = P { x: 1, y: 2 }\nfor i in 0..=3 {\nif i > 1 {\nprintln(\"{i}\")\n}\n}\n}\n";
        let once = fmt(src);
        let twice = fmt(&once);
        assert_eq!(once, twice);
        assert_same_tokens(src, &once);
    }

    #[test]
    fn lexical_errors_are_rejected() {
        assert!(format_source("fn main() {\n    let s = \"unterminated\n}\n").is_err());
    }

    #[test]
    fn blocks_opened_on_continuation_lines_are_indented_one_level_deeper() {
        let src = "fn view() {\nui.column()\n.child(ui.switch(dark)\n.on_change(app, || {\nif ready {\nrun()\n} else {\nwait()\n}\n})))\n}\n";
        let out = fmt(src);
        assert_eq!(
            out,
            "fn view() {\n    ui.column()\n        .child(ui.switch(dark)\n            .on_change(app, || {\n                if ready {\n                    run()\n                } else {\n                    wait()\n                }\n            })))\n}\n"
        );
        assert_eq!(fmt(&out), out);
        assert_same_tokens(src, &out);
    }

    #[test]
    fn dot_continuation_lines_follow_the_line_they_continue() {
        // The call opens a block, so its `.` continuations sit inside that
        // block, one level deeper than the line that started the chain.
        let src = "fn f() {\nrender = || {\nif ui.get(app, signed_in) {\nform.child(ui.alert(\"You are signed in\")\n.tone(\"success\")\n.hint(\"Signed in as {mail}\"))\n}\n}\n}\n";
        let out = fmt(src);
        assert_eq!(
            out,
            "fn f() {\n    render = || {\n        if ui.get(app, signed_in) {\n            form.child(ui.alert(\"You are signed in\")\n                .tone(\"success\")\n                .hint(\"Signed in as {mail}\"))\n        }\n    }\n}\n"
        );
        assert_eq!(fmt(&out), out);
        assert_same_tokens(src, &out);
    }

    #[test]
    fn sibling_steps_after_a_nested_chain_return_to_the_chain_level() {
        let src = "fn view() {\nui.column()\n.child(ui.card()\n.width(400.0)\n.child(ui.bound(app, count)\n.bold()\n.text_align(\"center\"))\n.child(ui.text(\"hi\")\n.color(\"muted\")\n.text_align(\"center\")))\n}\n";
        let out = fmt(src);
        assert_eq!(
            out,
            "fn view() {\n    ui.column()\n        .child(ui.card()\n            .width(400.0)\n            .child(ui.bound(app, count)\n                .bold()\n                .text_align(\"center\"))\n            .child(ui.text(\"hi\")\n                .color(\"muted\")\n                .text_align(\"center\")))\n}\n"
        );
        assert_eq!(fmt(&out), out);
        assert_same_tokens(src, &out);
    }
}
