//! # cantle-diag
//!
//! Diagnostic infrastructure for the Cantle 0.1 compiler. This crate defines three
//! components shared by the lexer, parser, and command-line interface:

//!
//! * [`Span`]: a byte range in the source (half-open: `[start, end)`),
//! * [`Diagnostic`]: code, severity, English message, location, label, help, and notes,
//! * [`Renderer`]: human-readable (line numbers, `|` gutter, `^` marker) and
//!   `--json` (English field names) output formats.
//!
//! The format follows the sketch in section 17 of the language reference:
//!
//! ```text
//! error[E0100]: message
//!   --> example.cnt:3:5
//!    |
//!  3 |     let x = ;
//!    |             ^ expected an expression here
//!    |
//! help: ...
//! ```
#![forbid(unsafe_code)]

use std::fmt::Write as _;

/// A half-open byte range in the source: `[start, end)`.
///
/// Spans always fall on UTF-8 character boundaries; `start <= end`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    /// The `start..end` range (`end` is set to `start` if `end < start`).
    pub fn new(start: usize, end: usize) -> Span {
        Span {
            start,
            end: if end < start { start } else { end },
        }
    }

    /// A zero-width span at `at`.
    pub fn point(at: usize) -> Span {
        Span { start: at, end: at }
    }

    /// The smallest span containing both spans.
    pub fn to(self, other: Span) -> Span {
        Span {
            start: self.start.min(other.start),
            end: self.end.max(other.end),
        }
    }

    pub fn len(&self) -> usize {
        self.end.saturating_sub(self.start)
    }

    pub fn is_empty(&self) -> bool {
        self.end <= self.start
    }

    /// Slices the span from source text (bounds are rounded to character boundaries).
    pub fn slice<'a>(&self, source: &'a str) -> &'a str {
        let s = floor_char_boundary(source, self.start);
        let mut e = floor_char_boundary(source, self.end.max(s));
        if e <= s && s < source.len() {
            e = ceil_char_boundary(source, self.end.max(s + 1));
        }
        &source[s..e]
    }
}

/// Rounds `at` down to a character boundary in `source`.
fn floor_char_boundary(source: &str, at: usize) -> usize {
    let mut i = at.min(source.len());
    while i > 0 && !source.is_char_boundary(i) {
        i -= 1;
    }
    i
}

/// Rounds `at` up to a character boundary in `source`.
fn ceil_char_boundary(source: &str, at: usize) -> usize {
    let mut i = at.min(source.len());
    while i < source.len() && !source.is_char_boundary(i) {
        i += 1;
    }
    i
}

/// Index of source line starts. `\n`, `\r\n`, and `\r` count as line endings.
#[derive(Clone, Debug)]
pub struct LineIndex {
    starts: Vec<usize>,
}

impl LineIndex {
    pub fn new(source: &str) -> LineIndex {
        let bytes = source.as_bytes();
        let mut starts = vec![0usize];
        let mut i = 0;
        while i < bytes.len() {
            match bytes[i] {
                b'\n' => {
                    starts.push(i + 1);
                    i += 1;
                }
                b'\r' => {
                    if i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                        starts.push(i + 2);
                        i += 2;
                    } else {
                        starts.push(i + 1);
                        i += 1;
                    }
                }
                _ => i += 1,
            }
        }
        LineIndex { starts }
    }

    /// Number of lines (1 for an empty file).
    pub fn line_count(&self) -> usize {
        self.starts.len()
    }

    /// Zero-based line index containing `offset`.
    pub fn line_of(&self, offset: usize) -> usize {
        match self.starts.binary_search(&offset) {
            Ok(i) => i,
            Err(i) => i.saturating_sub(1),
        }
    }

    /// Byte start of a zero-based line index.
    pub fn line_start(&self, line: usize) -> usize {
        let i = line.min(self.starts.len().saturating_sub(1));
        self.starts.get(i).copied().unwrap_or(0)
    }

    /// Byte range of a line (excluding the line ending).
    pub fn line_range(&self, source: &str, line: usize) -> (usize, usize) {
        let start = self.line_start(line);
        let end = if line + 1 < self.starts.len() {
            self.starts[line + 1]
        } else {
            source.len()
        };
        (start, end.min(source.len()))
    }

    /// Line text (with line-ending characters trimmed).
    pub fn line_text<'a>(&self, source: &'a str, line: usize) -> &'a str {
        let (start, end) = self.line_range(source, line);
        let mut text = &source[start..end];
        while let Some(rest) = text.strip_suffix('\n') {
            text = rest;
        }
        while let Some(rest) = text.strip_suffix('\r') {
            text = rest;
        }
        text
    }

    /// One-based (line, column) position of `offset`. The column is measured in
    /// Unicode scalar values.
    pub fn line_col(&self, source: &str, offset: usize) -> (usize, usize) {
        let off = floor_char_boundary(source, offset);
        let line = self.line_of(off);
        let start = self.line_start(line).min(off);
        let col = source[start..off].chars().count() + 1;
        (line + 1, col)
    }
}

/// Diagnostic severity.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Severity {
    Error,
    Warning,
    Lint,
}

impl Severity {
    /// Short heading word used in rendered diagnostics: `error`, `warning`, `lint`.
    pub fn label(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Lint => "lint",
        }
    }
}

/// A single diagnostic: code, severity, English message, location, and optional label,
/// help, and notes.
#[derive(Clone, Debug)]
pub struct Diagnostic {
    /// Stable diagnostic code: `E00xx`, `E01xx`, `W0xxx`, `L0xxx`.
    pub code: String,
    pub severity: Severity,
    /// What happened (one sentence, in English).
    pub message: String,
    pub span: Span,
    /// Short description next to the `^` marker.
    pub label: Option<String>,
    /// `help: ...` line.
    pub help: Option<String>,
    /// `note: ...` lines.
    pub notes: Vec<String>,
}

impl Diagnostic {
    pub fn error(code: &str, span: Span, message: impl Into<String>) -> Diagnostic {
        Diagnostic {
            code: code.to_string(),
            severity: Severity::Error,
            message: message.into(),
            span,
            label: None,
            help: None,
            notes: Vec::new(),
        }
    }

    pub fn warning(code: &str, span: Span, message: impl Into<String>) -> Diagnostic {
        Diagnostic {
            severity: Severity::Warning,
            ..Diagnostic::error(code, span, message)
        }
    }

    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn with_help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }

    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.notes.push(note.into());
        self
    }

    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }
}

/// Sorts diagnostics deterministically by (start, end, code).
pub fn sort_diagnostics(diagnostics: &mut [Diagnostic]) {
    diagnostics.sort_by(|a, b| {
        a.span
            .start
            .cmp(&b.span.start)
            .then(a.span.end.cmp(&b.span.end))
            .then_with(|| a.code.cmp(&b.code))
    });
}

/// Helper for rendering diagnostics as human-readable text or JSON.
pub struct Renderer<'a> {
    pub file: &'a str,
    pub source: &'a str,
    pub index: LineIndex,
}

impl<'a> Renderer<'a> {
    pub fn new(file: &'a str, source: &'a str) -> Renderer<'a> {
        Renderer {
            file,
            source,
            index: LineIndex::new(source),
        }
    }

    /// Human-readable diagnostic text (ends with a newline).
    pub fn render(&self, d: &Diagnostic) -> String {
        let mut out = String::new();
        let (line, col) = self.index.line_col(self.source, d.span.start);
        let _ = writeln!(out, "{}[{}]: {}", d.severity.label(), d.code, d.message);
        let _ = writeln!(out, "  --> {}:{}:{}", self.file, line, col);

        let line0 = line.saturating_sub(1);
        let width = line.to_string().len().max(2);
        let gutter = " ".repeat(width);
        let text = self.index.line_text(self.source, line0);
        let (line_start, line_end) = self.index.line_range(self.source, line0);

        let _ = writeln!(out, "{} |", gutter);
        let _ = writeln!(out, "{:>width$} | {}", line, text, width = width);

        // Marker: clamp the span to this line.
        let start = d.span.start.max(line_start).min(line_end);
        let end = d.span.end.max(start + 1).min(line_end);
        let pad: usize = self.source[line_start..start].chars().count();
        let carets: usize = self.source[start..end].chars().count().max(1);
        let mut marker = String::new();
        marker.push_str(&" ".repeat(pad));
        marker.push_str(&"^".repeat(carets));
        if let Some(label) = &d.label {
            marker.push(' ');
            marker.push_str(label);
        }
        let _ = writeln!(out, "{} | {}", gutter, marker);
        let _ = writeln!(out, "{} |", gutter);

        if let Some(help) = &d.help {
            let _ = writeln!(out, "help: {}", help);
        }
        for note in &d.notes {
            let _ = writeln!(out, "note: {}", note);
        }
        out
    }

    /// Single-line JSON object:
    /// `{"code","severity","message","file","line","column","help","notes"}`.
    pub fn render_json(&self, d: &Diagnostic) -> String {
        let (line, col) = self.index.line_col(self.source, d.span.start);
        let help = match &d.help {
            Some(h) => json_string(h),
            None => "null".to_string(),
        };
        let notes = d
            .notes
            .iter()
            .map(|n| json_string(n))
            .collect::<Vec<_>>()
            .join(",");
        format!(
            "{{\"code\":{},\"severity\":{},\"message\":{},\"file\":{},\"line\":{},\"column\":{},\"help\":{},\"notes\":[{}]}}",
            json_string(&d.code),
            json_string(d.severity.label()),
            json_string(&d.message),
            json_string(self.file),
            line,
            col,
            help,
            notes
        )
    }

    /// Combines all diagnostics in human-readable format.
    pub fn render_all(&self, diagnostics: &[Diagnostic]) -> String {
        let mut out = String::new();
        for (i, d) in diagnostics.iter().enumerate() {
            if i > 0 {
                out.push('\n');
            }
            out.push_str(&self.render(d));
        }
        out
    }

    /// Writes all diagnostics as a JSON array.
    pub fn render_json_all(&self, diagnostics: &[Diagnostic]) -> String {
        let items = diagnostics
            .iter()
            .map(|d| self.render_json(d))
            .collect::<Vec<_>>()
            .join(",");
        format!("[{}]", items)
    }
}

/// Escapes text as a JSON string (including quotation marks).
pub fn json_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_index_handles_lf_crlf_cr() {
        let src = "a\nbb\r\nccc\rdddd";
        let idx = LineIndex::new(src);
        assert_eq!(idx.line_count(), 4);
        assert_eq!(idx.line_col(src, 0), (1, 1));
        assert_eq!(idx.line_col(src, 2), (2, 1));
        assert_eq!(idx.line_col(src, 3), (2, 2));
        assert_eq!(idx.line_col(src, 6), (3, 1));
        assert_eq!(idx.line_col(src, 10), (4, 1));
        assert_eq!(idx.line_text(src, 1), "bb");
        assert_eq!(idx.line_text(src, 3), "dddd");
    }

    #[test]
    fn line_col_counts_unicode_scalars() {
        let src = "let ad = \"dünya\"\n";
        let idx = LineIndex::new(src);
        let at = src.rfind('d').unwrap() + 1; // start of 'ü'
        assert_eq!(idx.line_col(src, at), (1, 12));
    }

    #[test]
    fn render_matches_reference_shape() {
        let src = "fn main() {\n    let x = ;\n}\n";
        let r = Renderer::new("example.cnt", src);
        let at = src.find(';').unwrap();
        let d = Diagnostic::error("E0022", Span::new(at, at + 1), "expected an expression")
            .with_label("an expression is expected here")
            .with_help("write a variable name or a literal");
        let text = r.render(&d);
        let expected = "error[E0022]: expected an expression\n  --> example.cnt:2:13\n   |\n 2 |     let x = ;\n   |             ^ an expression is expected here\n   |\nhelp: write a variable name or a literal\n";
        assert_eq!(text, expected);
    }

    #[test]
    fn render_clips_multiline_span_to_first_line() {
        let src = "aaa\nbbb\nccc\n";
        let r = Renderer::new("x.cnt", src);
        let d = Diagnostic::error("E0001", Span::new(1, 9), "multiline");
        let text = r.render(&d);
        assert!(text.contains(" 1 | aaa"));
        assert!(text.contains("^^"));
    }

    #[test]
    fn json_escapes_and_fields() {
        let src = "let a = \"x\"\n";
        let r = Renderer::new("a\"b.cnt", src);
        let d = Diagnostic::error("E0001", Span::new(0, 3), "line\nbreak")
            .with_note("note \"one\"")
            .with_help("a help line");
        let json = r.render_json(&d);
        assert!(json.contains("\"code\":\"E0001\""));
        assert!(json.contains("\"severity\":\"error\""));
        assert!(json.contains("\"message\":\"line\\nbreak\""));
        assert!(json.contains("\"file\":\"a\\\"b.cnt\""));
        assert!(json.contains("\"line\":1"));
        assert!(json.contains("\"column\":1"));
        assert!(json.contains("\"help\":\"a help line\""));
        assert!(json.contains("\"notes\":[\"note \\\"one\\\"\"]"));
    }

    #[test]
    fn sorting_is_deterministic() {
        let mut d = vec![
            Diagnostic::error("E0020", Span::new(5, 6), "b"),
            Diagnostic::error("E0010", Span::new(1, 2), "a"),
            Diagnostic::error("E0001", Span::new(1, 2), "c"),
        ];
        sort_diagnostics(&mut d);
        let codes: Vec<_> = d.iter().map(|x| x.code.as_str()).collect();
        assert_eq!(codes, vec!["E0001", "E0010", "E0020"]);
    }

    #[test]
    fn span_slice_is_char_boundary_safe() {
        let src = "ağb";
        let s = Span::new(1, 2);
        assert_eq!(s.slice(src), "ğ");
        let s2 = Span::new(1, 100);
        assert_eq!(s2.slice(src), "ğb");
    }
}
