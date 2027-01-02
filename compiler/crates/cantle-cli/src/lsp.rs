//! `cantle lsp`: a Language Server Protocol server for Cantle over stdio.
//!
//! The server speaks JSON-RPC 2.0 with the `Content-Length` header framing
//! defined by the Language Server Protocol. Only protocol messages are written
//! to stdout; human-readable errors go to stderr. The server never panics on
//! malformed input: broken JSON gets a `-32700` parse error, unknown requests
//! get `-32601`, and unknown notifications are ignored.
//!
//! Supported capabilities: full-document synchronization with published
//! diagnostics, hover, completion, document symbols, go to definition and
//! whole-document formatting (through `cantle fmt`).
//!
//! The analysis is deliberately lightweight and re-runs on every change: the
//! file is parsed, type-checked when it parses cleanly, and the syntax tree is
//! walked for symbols. Hover documents declarations, parameters, local
//! bindings, built-ins, keywords, attributes and effects; it does not infer
//! the type of an arbitrary expression.
use std::collections::{HashMap, HashSet};
use std::io::{self, BufRead, BufReader, Write};
use std::panic::AssertUnwindSafe;
use std::process::ExitCode;

use cantle_diag::{json_string, sort_diagnostics, Diagnostic, Severity, Span};
use cantle_lexer::{lex, Comment, CommentKind, Token, TokenKind};
use cantle_parser::ast::{Element, Node, NodeKind, Tree};
use cantle_parser::parse;
use cantle_typeck::builtins::{builtin_ctor, builtin_fn, BuiltinCtor, BuiltinFn};

use crate::json::Json;

/// Server name reported in `serverInfo`.
const SERVER_NAME: &str = "cantle-lsp";
/// Diagnostic `source` field.
const DIAG_SOURCE: &str = "cantle";
/// Upper bound for one header block (protects against runaway input).
const MAX_HEADER_BYTES: usize = 64 * 1024;
/// Upper bound for one message body.
const MAX_BODY_BYTES: usize = 256 * 1024 * 1024;

// ---------------------------------------------------------------- command --

fn lsp_help() -> String {
    format!(
        "\
cantle lsp - Language Server Protocol server for Cantle

USAGE:
    cantle lsp [--stdio]

Reads JSON-RPC 2.0 messages from stdin and writes them to stdout using the
`Content-Length` header framing defined by the Language Server Protocol.
Nothing else is written to stdout, so an editor can launch the server
directly. Diagnostics go to stderr.

OPTIONS:
    --stdio     Communicate over stdin/stdout (the default and only transport)
    -h, --help  Show this help

SUPPORTED MESSAGES:
    initialize, initialized, shutdown, exit
    textDocument/didOpen, textDocument/didChange, textDocument/didClose,
    textDocument/didSave
    textDocument/hover, textDocument/completion, textDocument/documentSymbol,
    textDocument/definition, textDocument/formatting

CAPABILITIES:
    * diagnostics on open, change and save (full-document sync, change: 1)
    * hover for keywords, @attributes, effects, built-in functions and types,
      parameters, local bindings and document symbols
    * completion for keywords, built-in types, document symbols, attributes,
      members after `.` and constructors after `::`
    * document outline (documentSymbol), go to definition, and
      whole-document formatting with `cantle fmt`

POSITIONS:
    Lines and columns are 0-based and columns count UTF-16 code units.

EXIT STATUS:
    0  stdin closed, or `exit` received after `shutdown`
    1  `exit` received without a prior `shutdown`
    2  invalid command-line usage
"
    )
}

/// Entry point for `cantle lsp`.
pub fn cmd_lsp(args: &[String]) -> ExitCode {
    let mut stdio = false;
    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => {
                print!("{}", lsp_help());
                return ExitCode::SUCCESS;
            }
            "--stdio" => stdio = true,
            other => {
                eprintln!("error: unknown option `{other}` for `cantle lsp`");
                eprintln!("usage: cantle lsp [--stdio]");
                return ExitCode::from(2);
            }
        }
    }
    let _ = stdio;
    serve()
}

// --------------------------------------------------------------- transport --

fn write_message<W: Write>(writer: &mut W, body: &str) -> io::Result<()> {
    write!(writer, "Content-Length: {}\r\n\r\n", body.len())?;
    writer.write_all(body.as_bytes())?;
    writer.flush()
}

/// Reads one framed message. Returns `Ok(None)` at end of input or when the
/// framing is unusable (the connection is then treated as closed).
fn read_message<R: BufRead>(reader: &mut R, line: &mut Vec<u8>) -> io::Result<Option<String>> {
    let mut content_length: Option<usize> = None;
    let mut header_bytes = 0usize;
    let mut saw_header = false;
    loop {
        line.clear();
        let n = reader.read_until(b'\n', line)?;
        if n == 0 {
            return Ok(None);
        }
        header_bytes += n;
        if header_bytes > MAX_HEADER_BYTES {
            return Ok(None);
        }
        let text = String::from_utf8_lossy(line);
        let trimmed = text.trim_end_matches(&['\r', '\n'][..]);
        if trimmed.is_empty() {
            if !saw_header {
                continue; // tolerate stray blank lines between messages
            }
            break;
        }
        saw_header = true;
        if let Some((name, value)) = trimmed.split_once(':') {
            if name.trim().eq_ignore_ascii_case("content-length") {
                if let Ok(len) = value.trim().parse::<usize>() {
                    content_length = Some(len);
                }
            }
        }
    }
    let len = content_length.unwrap_or(0);
    if len > MAX_BODY_BYTES {
        return Ok(None);
    }
    let mut body = vec![0u8; len];
    match reader.read_exact(&mut body) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    Ok(Some(String::from_utf8_lossy(&body).into_owned()))
}

fn serve() -> ExitCode {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = BufReader::new(stdin.lock());
    let mut writer = stdout.lock();
    let mut server = Server::new();
    let mut line: Vec<u8> = Vec::new();
    let mut out: Vec<String> = Vec::new();
    loop {
        let raw = match read_message(&mut reader, &mut line) {
            Ok(Some(raw)) => raw,
            Ok(None) => return ExitCode::SUCCESS,
            Err(_) => return ExitCode::SUCCESS,
        };
        out.clear();
        let exit = server.handle(&raw, &mut out);
        for msg in out.drain(..) {
            if write_message(&mut writer, &msg).is_err() {
                return ExitCode::SUCCESS;
            }
        }
        if let Some(code) = exit {
            return ExitCode::from(code);
        }
    }
}

// ------------------------------------------------------------ json helpers --

fn jstr(s: &str) -> String {
    json_string(s)
}

fn jnum(n: i64) -> String {
    n.to_string()
}

fn jbool(b: bool) -> String {
    if b { "true".to_string() } else { "false".to_string() }
}

fn jobj(fields: &[(&str, String)]) -> String {
    let mut out = String::from("{");
    for (i, (k, v)) in fields.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&json_string(k));
        out.push(':');
        out.push_str(v);
    }
    out.push('}');
    out
}

fn jarr(items: &[String]) -> String {
    let mut out = String::from("[");
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(item);
    }
    out.push(']');
    out
}

fn error_response(id: &str, code: i64, message: &str) -> String {
    jobj(&[
        ("jsonrpc", jstr("2.0")),
        ("id", id.to_string()),
        ("error", jobj(&[("code", jnum(code)), ("message", jstr(message))])),
    ])
}

// ----------------------------------------------------------------- server --

struct Server {
    docs: HashMap<String, Doc>,
    shutdown_received: bool,
}

struct Doc {
    text: String,
    version: Option<i64>,
    analysis: Analysis,
}

struct Analysis {
    starts: Vec<usize>,
    diags: Vec<Diagnostic>,
    symbols: Vec<Sym>,
    methods_by_type: HashMap<String, Vec<Sym>>,
    tokens: Vec<Token>,
    tree: Tree,
}

impl Server {
    fn new() -> Server {
        Server { docs: HashMap::new(), shutdown_received: false }
    }

    fn respond(&self, out: &mut Vec<String>, id: Option<&str>, result: String) {
        if let Some(id) = id {
            out.push(jobj(&[
                ("jsonrpc", jstr("2.0")),
                ("id", id.to_string()),
                ("result", result),
            ]));
        }
    }

    fn respond_null(&self, out: &mut Vec<String>, id: Option<&str>) {
        self.respond(out, id, "null".to_string());
    }

    /// Handles one raw message. Returns `Some(code)` when the server must exit.
    fn handle(&mut self, raw: &str, out: &mut Vec<String>) -> Option<u8> {
        let msg = match Json::parse(raw) {
            Ok(v) => v,
            Err(_) => {
                out.push(error_response("null", -32700, "parse error"));
                return None;
            }
        };
        if !matches!(&msg, Json::Obj(_)) {
            out.push(error_response("null", -32600, "invalid request: expected an object"));
            return None;
        }
        let id = msg.get("id").map(|v| v.render());
        if msg.get("jsonrpc").and_then(|v| v.as_str()) != Some("2.0") {
            out.push(error_response(
                id.as_deref().unwrap_or("null"),
                -32600,
                "invalid request: jsonrpc must be \"2.0\"",
            ));
            return None;
        }
        let Some(method) = msg.get("method").and_then(|v| v.as_str()).map(|m| m.to_string()) else {
            // A response from the client (we never send requests), or a message
            // with neither `method` nor `result`/`error`.
            if id.is_some() && msg.get("result").is_none() && msg.get("error").is_none() {
                out.push(error_response(
                    id.as_deref().unwrap_or("null"),
                    -32600,
                    "invalid request: missing method",
                ));
            }
            return None;
        };
        let params = msg.get("params").cloned();
        match method.as_str() {
            "initialize" => {
                self.respond(out, id.as_deref(), initialize_result());
                None
            }
            "shutdown" => {
                self.shutdown_received = true;
                self.respond_null(out, id.as_deref());
                None
            }
            "exit" => Some(if self.shutdown_received { 0 } else { 1 }),
            "textDocument/hover" => {
                let result = self.hover(params.as_ref());
                self.respond(out, id.as_deref(), result.unwrap_or_else(|| "null".to_string()));
                None
            }
            "textDocument/completion" => {
                let result = self.completion(params.as_ref());
                self.respond(out, id.as_deref(), result.unwrap_or_else(|| "null".to_string()));
                None
            }
            "textDocument/documentSymbol" => {
                let result = self.document_symbols(params.as_ref());
                self.respond(out, id.as_deref(), result.unwrap_or_else(|| "null".to_string()));
                None
            }
            "textDocument/definition" => {
                let result = self.definition(params.as_ref());
                self.respond(out, id.as_deref(), result.unwrap_or_else(|| "null".to_string()));
                None
            }
            "textDocument/formatting" => {
                let result = self.formatting(params.as_ref());
                self.respond(out, id.as_deref(), result.unwrap_or_else(|| "null".to_string()));
                None
            }
            "textDocument/didOpen" => {
                self.did_open(params.as_ref(), out);
                self.respond_null(out, id.as_deref());
                None
            }
            "textDocument/didChange" => {
                self.did_change(params.as_ref(), out);
                self.respond_null(out, id.as_deref());
                None
            }
            "textDocument/didClose" => {
                self.did_close(params.as_ref(), out);
                self.respond_null(out, id.as_deref());
                None
            }
            "textDocument/didSave" => {
                self.did_save(params.as_ref(), out);
                self.respond_null(out, id.as_deref());
                None
            }
            "initialized" | "$/cancelRequest" | "$/setTrace" | "$/logTrace"
            | "workspace/didChangeConfiguration" | "workspace/didChangeWatchedFiles"
            | "workspace/didChangeWorkspaceFolders" => {
                self.respond_null(out, id.as_deref());
                None
            }
            other => {
                if let Some(id) = id.as_deref() {
                    out.push(error_response(id, -32601, &format!("method not found: {other}")));
                }
                None
            }
        }
    }

    // ------------------------------------------------------- notifications --

    fn did_open(&mut self, params: Option<&Json>, out: &mut Vec<String>) {
        let Some(td) = params.and_then(|p| p.get("textDocument")) else { return };
        let Some(uri) = td.get("uri").and_then(|v| v.as_str()) else { return };
        let text = td.get("text").and_then(|v| v.as_str()).unwrap_or("");
        let version = td.get("version").and_then(|v| v.as_f64()).map(|v| v as i64);
        let uri = uri.to_string();
        let doc = Doc { text: text.to_string(), version, analysis: analyze(text) };
        self.docs.insert(uri.clone(), doc);
        self.publish(&uri, out);
    }

    fn did_change(&mut self, params: Option<&Json>, out: &mut Vec<String>) {
        let Some(params) = params else { return };
        let Some(td) = params.get("textDocument") else { return };
        let Some(uri) = td.get("uri").and_then(|v| v.as_str()).map(|u| u.to_string()) else { return };
        let version = td.get("version").and_then(|v| v.as_f64()).map(|v| v as i64);
        let changes = params
            .get("contentChanges")
            .and_then(|v| v.as_arr())
            .map(|a| a.to_vec())
            .unwrap_or_default();
        let Some(doc) = self.docs.get_mut(&uri) else { return };
        let mut text = doc.text.clone();
        for change in &changes {
            let Some(new_text) = change.get("text").and_then(|v| v.as_str()) else { continue };
            if let Some(range) = change.get("range") {
                let start = range.get("start");
                let end = range.get("end");
                let sl = start.and_then(|s| s.get("line")).and_then(|v| v.as_f64());
                let sc = start.and_then(|s| s.get("character")).and_then(|v| v.as_f64());
                let el = end.and_then(|s| s.get("line")).and_then(|v| v.as_f64());
                let ec = end.and_then(|s| s.get("character")).and_then(|v| v.as_f64());
                let (Some(sl), Some(sc), Some(el), Some(ec)) = (sl, sc, el, ec) else { continue };
                let starts = line_starts(&text);
                let a = offset_of(&text, &starts, sl.max(0.0) as u32, sc.max(0.0) as u32);
                let b = offset_of(&text, &starts, el.max(0.0) as u32, ec.max(0.0) as u32);
                if a <= b && b <= text.len() {
                    text.replace_range(a..b, new_text);
                }
            } else {
                text = new_text.to_string();
            }
        }
        doc.text = text;
        if version.is_some() {
            doc.version = version;
        }
        let analysis = analyze(&doc.text);
        doc.analysis = analysis;
        self.publish(&uri, out);
    }

    fn did_close(&mut self, params: Option<&Json>, out: &mut Vec<String>) {
        let Some(uri) = params
            .and_then(|p| p.get("textDocument"))
            .and_then(|t| t.get("uri"))
            .and_then(|v| v.as_str())
            .map(|u| u.to_string())
        else {
            return;
        };
        self.docs.remove(&uri);
        out.push(jobj(&[
            ("jsonrpc", jstr("2.0")),
            ("method", jstr("textDocument/publishDiagnostics")),
            ("params", jobj(&[("uri", jstr(&uri)), ("diagnostics", jarr(&[]))])),
        ]));
    }

    fn did_save(&mut self, params: Option<&Json>, out: &mut Vec<String>) {
        let Some(params) = params else { return };
        let Some(uri) = params
            .get("textDocument")
            .and_then(|t| t.get("uri"))
            .and_then(|v| v.as_str())
            .map(|u| u.to_string())
        else {
            return;
        };
        let Some(doc) = self.docs.get_mut(&uri) else { return };
        if let Some(text) = params.get("text").and_then(|v| v.as_str()) {
            doc.text = text.to_string();
            let analysis = analyze(&doc.text);
            doc.analysis = analysis;
        }
        self.publish(&uri, out);
    }

    fn publish(&self, uri: &str, out: &mut Vec<String>) {
        let Some(doc) = self.docs.get(uri) else { return };
        let items: Vec<String> = doc
            .analysis
            .diags
            .iter()
            .map(|d| diagnostic_json(&doc.text, &doc.analysis.starts, d))
            .collect();
        let mut fields = vec![("uri", jstr(uri)), ("diagnostics", jarr(&items))];
        if let Some(version) = doc.version {
            fields.push(("version", jnum(version)));
        }
        out.push(jobj(&[
            ("jsonrpc", jstr("2.0")),
            ("method", jstr("textDocument/publishDiagnostics")),
            ("params", jobj(&fields)),
        ]));
    }

    // ------------------------------------------------------------ requests --

    fn request_target<'a>(&'a self, params: Option<&Json>) -> Option<(&'a Doc, String, u32, u32)> {
        let params = params?;
        let uri = params.get("textDocument")?.get("uri")?.as_str()?.to_string();
        let pos = params.get("position")?;
        let line = pos.get("line")?.as_f64()?.max(0.0) as u32;
        let character = pos.get("character")?.as_f64()?.max(0.0) as u32;
        let doc = self.docs.get(&uri)?;
        Some((doc, uri, line, character))
    }

    fn hover(&self, params: Option<&Json>) -> Option<String> {
        let (doc, _uri, line, character) = self.request_target(params)?;
        let starts = &doc.analysis.starts;
        let off = offset_of(&doc.text, starts, line, character);
        let value = hover_at(doc, off)?;
        let range = match token_at(&doc.analysis.tokens, off) {
            Some(idx) => {
                let span = doc.analysis.tokens[idx].span;
                range_json(&doc.text, starts, span.start, span.end)
            }
            None => range_json(&doc.text, starts, off, off),
        };
        Some(jobj(&[
            ("contents", jobj(&[("kind", jstr("markdown")), ("value", jstr(&value))])),
            ("range", range),
        ]))
    }

    fn completion(&self, params: Option<&Json>) -> Option<String> {
        let (doc, _uri, line, character) = self.request_target(params)?;
        let starts = &doc.analysis.starts;
        let off = offset_of(&doc.text, starts, line, character);
        let line_start = starts.get(line as usize).copied().unwrap_or(0).min(off);
        let prefix = &doc.text[line_start..off];
        let trimmed = prefix.trim_end();
        let items: Vec<String> = if trimmed.ends_with("..") {
            general_items(doc)
        } else if let Some(before) = trimmed.strip_suffix('.') {
            member_items(doc, off, before)
        } else if let Some(before) = trimmed.strip_suffix("::") {
            assoc_items(doc, before)
        } else if trimmed.ends_with('@') {
            attribute_items()
        } else {
            general_items(doc)
        };
        Some(jobj(&[("isIncomplete", jbool(false)), ("items", jarr(&items))]))
    }

    fn document_symbols(&self, params: Option<&Json>) -> Option<String> {
        let uri = params?.get("textDocument")?.get("uri")?.as_str()?.to_string();
        let doc = self.docs.get(&uri)?;
        let arr: Vec<String> = doc
            .analysis
            .symbols
            .iter()
            .map(|s| symbol_json(s, &doc.text, &doc.analysis.starts))
            .collect();
        Some(jarr(&arr))
    }

    fn definition(&self, params: Option<&Json>) -> Option<String> {
        let (doc, uri, line, character) = self.request_target(params)?;
        let a = &doc.analysis;
        let off = offset_of(&doc.text, &a.starts, line, character);
        let idx = token_at(&a.tokens, off)?;
        let tok = &a.tokens[idx];
        if tok.kind != TokenKind::Ident {
            return None;
        }
        let name = tok.span.slice(&doc.text);
        let sym = find_symbol(&a.symbols, name)?;
        Some(jobj(&[
            ("uri", jstr(&uri)),
            ("range", range_json(&doc.text, &a.starts, sym.name_span.start, sym.name_span.end)),
        ]))
    }

    fn formatting(&self, params: Option<&Json>) -> Option<String> {
        let uri = params?.get("textDocument")?.get("uri")?.as_str()?.to_string();
        let doc = self.docs.get(&uri)?;
        let text = &doc.text;
        let formatted = match crate::fmt::format_source(text) {
            Ok(f) => f,
            Err(_) => return Some(jarr(&[])),
        };
        if formatted == *text {
            return Some(jarr(&[]));
        }
        let (el, ec) = position_of(text, &doc.analysis.starts, text.len());
        let edit = jobj(&[
            (
                "range",
                jobj(&[
                    ("start", jobj(&[("line", jnum(0)), ("character", jnum(0))])),
                    ("end", jobj(&[("line", jnum(el as i64)), ("character", jnum(ec as i64))])),
                ]),
            ),
            ("newText", jstr(&formatted)),
        ]);
        Some(jarr(&[edit]))
    }
}

fn initialize_result() -> String {
    jobj(&[
        (
            "capabilities",
            jobj(&[
                ("positionEncoding", jstr("utf-16")),
                (
                    "textDocumentSync",
                    jobj(&[
                        ("openClose", jbool(true)),
                        ("change", jnum(1)),
                        ("save", jobj(&[("includeText", jbool(false))])),
                    ]),
                ),
                ("hoverProvider", jbool(true)),
                (
                    "completionProvider",
                    jobj(&[
                        ("triggerCharacters", jarr(&[jstr("."), jstr(":")])),
                        ("resolveProvider", jbool(false)),
                    ]),
                ),
                ("documentSymbolProvider", jbool(true)),
                ("definitionProvider", jbool(true)),
                ("documentFormattingProvider", jbool(true)),
            ]),
        ),
        (
            "serverInfo",
            jobj(&[
                ("name", jstr(SERVER_NAME)),
                ("version", jstr(env!("CARGO_PKG_VERSION"))),
            ]),
        ),
    ])
}

// --------------------------------------------------------------- analysis --

fn analyze(src: &str) -> Analysis {
    let parsed = parse(src, "<lsp>");
    let mut diags = parsed.diagnostics;
    let clean = !diags.iter().any(|d| d.is_error());
    if clean {
        let checked = std::panic::catch_unwind(AssertUnwindSafe(|| {
            cantle_typeck::check_with_report(&parsed.tree, src, "<lsp>")
        }));
        if let Ok((type_diags, _report)) = checked {
            diags.extend(type_diags);
        }
    }
    sort_diagnostics(&mut diags);
    dedupe_diagnostics(&mut diags);
    let lexed = lex(src);
    let tokens: Vec<Token> = lexed
        .tokens
        .into_iter()
        .filter(|t| t.kind != TokenKind::NL && t.kind != TokenKind::Eof)
        .collect();
    let mut symbols = Vec::new();
    collect_symbols(&parsed.tree.root, src, &lexed.comments, &mut symbols);
    let mut methods_by_type: HashMap<String, Vec<Sym>> = HashMap::new();
    collect_methods(&symbols, &mut methods_by_type);
    Analysis {
        starts: line_starts(src),
        diags,
        symbols,
        methods_by_type,
        tokens,
        tree: parsed.tree,
    }
}

fn dedupe_diagnostics(diags: &mut Vec<Diagnostic>) {
    let mut seen: HashSet<(String, usize, usize, String)> = HashSet::new();
    diags.retain(|d| seen.insert((d.code.clone(), d.span.start, d.span.end, d.message.clone())));
}

fn diagnostic_json(src: &str, starts: &[usize], d: &Diagnostic) -> String {
    let start = d.span.start.min(src.len());
    let end = d.span.end.max(start).min(src.len());
    let severity = match d.severity {
        Severity::Error => 1,
        Severity::Warning => 2,
        Severity::Lint => 3,
    };
    let mut fields = vec![
        ("range", range_json(src, starts, start, end)),
        ("severity", jnum(severity)),
        ("code", jstr(&d.code)),
        ("source", jstr(DIAG_SOURCE)),
        ("message", jstr(&d.message)),
    ];
    if let Some(help) = &d.help {
        fields.push(("data", jobj(&[("help", jstr(help))])));
    }
    jobj(&fields)
}

// ---------------------------------------------------------------- symbols --

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SymKind {
    Fn,
    Method,
    Struct,
    Enum,
    Interface,
    Const,
    TypeAlias,
    Mod,
    Impl,
    Field,
    Variant,
    Actor,
}

impl SymKind {
    /// LSP `SymbolKind` number.
    fn lsp_symbol(self) -> i64 {
        match self {
            SymKind::Fn => 12,
            SymKind::Method => 6,
            SymKind::Struct => 23,
            SymKind::Enum => 10,
            SymKind::Interface => 11,
            SymKind::Const => 14,
            SymKind::TypeAlias => 5,
            SymKind::Mod => 2,
            SymKind::Impl => 3,
            SymKind::Field => 8,
            SymKind::Variant => 22,
            SymKind::Actor => 5,
        }
    }

    /// LSP `CompletionItemKind` number.
    fn completion(self) -> i64 {
        match self {
            SymKind::Fn => 3,
            SymKind::Method => 2,
            SymKind::Struct => 22,
            SymKind::Enum => 13,
            SymKind::Interface => 8,
            SymKind::Const => 21,
            SymKind::TypeAlias => 7,
            SymKind::Mod => 9,
            SymKind::Impl => 9,
            SymKind::Field => 5,
            SymKind::Variant => 20,
            SymKind::Actor => 7,
        }
    }

    fn label(self) -> &'static str {
        match self {
            SymKind::Fn => "Function",
            SymKind::Method => "Method",
            SymKind::Struct => "Struct",
            SymKind::Enum => "Enum",
            SymKind::Interface => "Interface",
            SymKind::Const => "Constant",
            SymKind::TypeAlias => "Type alias",
            SymKind::Mod => "Module",
            SymKind::Impl => "Implementation",
            SymKind::Field => "Field",
            SymKind::Variant => "Variant",
            SymKind::Actor => "Actor",
        }
    }
}

#[derive(Clone, Debug)]
struct Sym {
    name: String,
    detail: String,
    kind: SymKind,
    span: Span,
    name_span: Span,
    doc: String,
    container: Option<String>,
    children: Vec<Sym>,
}

impl Sym {
    fn new(name: String, detail: String, kind: SymKind, span: Span, name_span: Span, doc: String) -> Sym {
        Sym { name, detail, kind, span, name_span, doc, container: None, children: Vec::new() }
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

fn is_type_node(kind: NodeKind) -> bool {
    matches!(
        kind,
        NodeKind::TypePath
            | NodeKind::TypeParen
            | NodeKind::TypeTuple
            | NodeKind::TypePointer
            | NodeKind::TypeFn
            | NodeKind::TypeAny
            | NodeKind::TypeImpl
            | NodeKind::TypeBorrow
    )
}

fn collapse(s: &str) -> String {
    let mut out = String::new();
    let mut space = false;
    for ch in s.chars() {
        if ch.is_whitespace() {
            space = true;
        } else {
            if space && !out.is_empty() {
                out.push(' ');
            }
            space = false;
            out.push(ch);
        }
    }
    out
}

fn first_ident(node: &Node, src: &str) -> Option<(String, Span)> {
    for el in &node.children {
        if let Element::Token(t) = el {
            if t.kind == TokenKind::Ident {
                return Some((t.span.slice(src).to_string(), t.span));
            }
        }
    }
    None
}

fn first_ident_deep(node: &Node, src: &str) -> Option<(String, Span)> {
    for el in &node.children {
        match el {
            Element::Token(t) if t.kind == TokenKind::Ident => {
                return Some((t.span.slice(src).to_string(), t.span));
            }
            Element::Node(child) => {
                if let Some(found) = first_ident_deep(child, src) {
                    return Some(found);
                }
            }
            _ => {}
        }
    }
    None
}

fn test_name(node: &Node, src: &str) -> Option<(String, Span)> {
    for el in &node.children {
        if let Element::Token(t) = el {
            if t.kind == TokenKind::StrLit {
                let raw = t.span.slice(src);
                let inner = raw.strip_prefix('"').and_then(|s| s.strip_suffix('"')).unwrap_or(raw);
                return Some((inner.to_string(), t.span));
            }
        }
    }
    first_ident(node, src)
}

fn header_to_brace(node: &Node, src: &str, kw: TokenKind) -> String {
    let start = node
        .children
        .iter()
        .filter_map(|e| e.as_token())
        .find(|t| t.kind == kw)
        .map(|t| t.span.start)
        .unwrap_or(node.span.start);
    let end = node
        .children
        .iter()
        .filter_map(|e| e.as_token())
        .find(|t| t.kind == TokenKind::LBrace)
        .map(|t| t.span.start)
        .unwrap_or(node.span.end);
    if end <= start || end > src.len() || start > src.len() {
        return String::new();
    }
    collapse(&src[start..end]).trim().to_string()
}

fn header_to_eq(node: &Node, src: &str, kw: TokenKind) -> String {
    let start = node
        .children
        .iter()
        .filter_map(|e| e.as_token())
        .find(|t| t.kind == kw)
        .map(|t| t.span.start)
        .unwrap_or(node.span.start);
    let end = node
        .children
        .iter()
        .filter_map(|e| e.as_token())
        .find(|t| t.kind == TokenKind::Eq)
        .map(|t| t.span.start)
        .unwrap_or(node.span.end);
    if end <= start || end > src.len() || start > src.len() {
        return String::new();
    }
    collapse(&src[start..end]).trim().to_string()
}

fn fn_detail(node: &Node, src: &str) -> String {
    let start = node
        .children
        .iter()
        .filter_map(|e| e.as_token())
        .find(|t| t.kind == TokenKind::KwFn)
        .map(|t| t.span.start)
        .unwrap_or(node.span.start);
    let end = node.child_node(NodeKind::Block).map(|b| b.span.start).unwrap_or(node.span.end);
    if end <= start || end > src.len() || start > src.len() {
        return String::new();
    }
    collapse(&src[start..end]).trim().trim_end_matches('{').trim().to_string()
}

fn impl_target_node(imp: &Node) -> Option<&Node> {
    let types: Vec<&Node> = imp
        .children
        .iter()
        .filter_map(|e| e.as_node())
        .filter(|n| is_type_node(n.kind))
        .collect();
    let has_for = imp
        .children
        .iter()
        .filter_map(|e| e.as_token())
        .any(|t| t.kind == TokenKind::KwFor);
    if has_for {
        types.last().copied()
    } else {
        types.first().copied()
    }
}

fn impl_base_type(imp: &Node, src: &str) -> Option<String> {
    let target = impl_target_node(imp)?;
    first_ident_deep(target, src).map(|(name, _)| name)
}

fn doc_before(comments: &[Comment], src: &str, start: usize) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut cursor = start;
    for c in comments.iter().rev() {
        if c.span.end > cursor {
            continue;
        }
        if c.kind != CommentKind::Doc && c.kind != CommentKind::ModuleDoc {
            break;
        }
        if c.span.end > src.len() || cursor > src.len() {
            break;
        }
        let gap = &src[c.span.end..cursor];
        if gap.matches('\n').count() > 1 {
            break;
        }
        lines.push(strip_doc_prefix(&c.text));
        cursor = c.span.start;
    }
    lines.reverse();
    lines.join("\n").trim().to_string()
}

fn strip_doc_prefix(text: &str) -> String {
    let trimmed = text.trim();
    if let Some(rest) = trimmed.strip_prefix("///") {
        rest.strip_prefix(' ').unwrap_or(rest).to_string()
    } else if let Some(rest) = trimmed.strip_prefix("//!") {
        rest.strip_prefix(' ').unwrap_or(rest).to_string()
    } else if let Some(rest) = trimmed.strip_prefix("/**") {
        rest.strip_suffix("*/").unwrap_or(rest).trim_start().to_string()
    } else {
        trimmed.to_string()
    }
}

fn collect_symbols(root: &Node, src: &str, comments: &[Comment], out: &mut Vec<Sym>) {
    for el in &root.children {
        let Element::Node(child) = el else { continue };
        if is_item_kind(child.kind) {
            if let Some(sym) = build_symbol(child, src, comments) {
                out.push(sym);
            }
        }
    }
}

fn field_symbol(
    node: &Node,
    src: &str,
    comments: &[Comment],
    kind: SymKind,
    container: Option<String>,
) -> Option<Sym> {
    let (name, name_span) = first_ident(node, src)?;
    let doc = doc_before(comments, src, node.span.start);
    let mut detail = collapse(node.span.slice(src));
    while detail.ends_with(',') {
        detail.pop();
    }
    Some(Sym { name, detail, kind, span: node.span, name_span, doc, container, children: Vec::new() })
}

fn build_symbol(node: &Node, src: &str, comments: &[Comment]) -> Option<Sym> {
    let doc = doc_before(comments, src, node.span.start);
    let sym = match node.kind {
        NodeKind::FnItem => {
            let (name, name_span) = first_ident(node, src)?;
            Sym::new(name, fn_detail(node, src), SymKind::Fn, node.span, name_span, doc)
        }
        NodeKind::TestItem | NodeKind::BenchItem => {
            let (name, name_span) = test_name(node, src)?;
            let detail = if node.kind == NodeKind::TestItem { "test" } else { "bench" };
            Sym::new(name, detail.to_string(), SymKind::Fn, node.span, name_span, doc)
        }
        NodeKind::StructItem => {
            let (name, name_span) = first_ident(node, src)?;
            let detail = header_to_brace(node, src, TokenKind::KwStruct);
            let mut sym = Sym::new(name, detail, SymKind::Struct, node.span, name_span, doc);
            for field in node.child_nodes(NodeKind::StructField) {
                if let Some(fs) = field_symbol(field, src, comments, SymKind::Field, None) {
                    sym.children.push(fs);
                }
            }
            sym
        }
        NodeKind::EnumItem => {
            let (name, name_span) = first_ident(node, src)?;
            let detail = header_to_brace(node, src, TokenKind::KwEnum);
            let mut sym = Sym::new(name, detail, SymKind::Enum, node.span, name_span, doc);
            for variant in node.child_nodes(NodeKind::Variant) {
                if let Some((vname, vspan)) = first_ident(variant, src) {
                    let vdoc = doc_before(comments, src, variant.span.start);
                    let vdetail = collapse(variant.span.slice(src));
                    sym.children.push(Sym::new(
                        vname,
                        vdetail,
                        SymKind::Variant,
                        variant.span,
                        vspan,
                        vdoc,
                    ));
                }
            }
            sym
        }
        NodeKind::InterfaceItem => {
            let (name, name_span) = first_ident(node, src)?;
            let detail = header_to_brace(node, src, TokenKind::KwInterface);
            let mut sym = Sym::new(name, detail, SymKind::Interface, node.span, name_span, doc);
            for el in &node.children {
                let Element::Node(child) = el else { continue };
                if child.kind == NodeKind::InterfaceFn {
                    if let Some((fname, fspan)) = first_ident(child, src) {
                        let fdoc = doc_before(comments, src, child.span.start);
                        let fdetail = collapse(child.span.slice(src));
                        sym.children.push(Sym::new(
                            fname,
                            fdetail,
                            SymKind::Method,
                            child.span,
                            fspan,
                            fdoc,
                        ));
                    }
                } else if child.kind == NodeKind::AssociatedType {
                    if let Some((tname, tspan)) = first_ident(child, src) {
                        let tdoc = doc_before(comments, src, child.span.start);
                        let tdetail = collapse(child.span.slice(src));
                        sym.children.push(Sym::new(
                            tname,
                            tdetail,
                            SymKind::TypeAlias,
                            child.span,
                            tspan,
                            tdoc,
                        ));
                    }
                }
            }
            sym
        }
        NodeKind::ConstItem => {
            let (name, name_span) = first_ident(node, src)?;
            let detail = header_to_eq(node, src, TokenKind::KwConst);
            Sym::new(name, detail, SymKind::Const, node.span, name_span, doc)
        }
        NodeKind::TypeItem => {
            let (name, name_span) = first_ident(node, src)?;
            let detail = collapse(node.span.slice(src));
            Sym::new(name, detail, SymKind::TypeAlias, node.span, name_span, doc)
        }
        NodeKind::ImplItem => {
            let base = impl_base_type(node, src);
            let target = impl_target_node(node)?;
            let (_, name_span) = first_ident_deep(target, src)?;
            let header = header_to_brace(node, src, TokenKind::KwImpl);
            let name = if header.is_empty() { "impl".to_string() } else { header };
            let target_display = collapse(target.span.slice(src));
            let detail = format!("impl {}", target_display);
            let mut sym = Sym::new(name, detail, SymKind::Impl, node.span, name_span, doc);
            for f in node.child_nodes(NodeKind::FnItem) {
                if let Some(mut ms) = build_symbol(f, src, comments) {
                    ms.kind = SymKind::Method;
                    ms.container = base.clone();
                    sym.children.push(ms);
                }
            }
            sym
        }
        NodeKind::ModItem => {
            let (name, name_span) = first_ident(node, src)?;
            let detail = header_to_brace(node, src, TokenKind::KwMod);
            let mut sym = Sym::new(name, detail, SymKind::Mod, node.span, name_span, doc);
            for el in &node.children {
                let Element::Node(child) = el else { continue };
                if is_item_kind(child.kind) {
                    if let Some(cs) = build_symbol(child, src, comments) {
                        sym.children.push(cs);
                    }
                }
            }
            sym
        }
        NodeKind::ExternBlock => {
            let detail = header_to_brace(node, src, TokenKind::KwExtern);
            let name_span = node
                .children
                .iter()
                .filter_map(|e| e.as_token())
                .find(|t| t.kind == TokenKind::StrLit)
                .map(|t| t.span)
                .unwrap_or(node.span);
            let name = if detail.is_empty() { "extern".to_string() } else { detail.clone() };
            let mut sym = Sym::new(name, detail, SymKind::Mod, node.span, name_span, doc);
            for f in node.child_nodes(NodeKind::ExternFn) {
                if let Some((fname, fspan)) = first_ident(f, src) {
                    let fdoc = doc_before(comments, src, f.span.start);
                    let fdetail = collapse(f.span.slice(src));
                    sym.children.push(Sym::new(fname, fdetail, SymKind::Fn, f.span, fspan, fdoc));
                }
            }
            sym
        }
        NodeKind::ActorItem => {
            let (name, name_span) = first_ident(node, src)?;
            let detail = header_to_brace(node, src, TokenKind::KwActor);
            let mut sym = Sym::new(name.clone(), detail, SymKind::Actor, node.span, name_span, doc);
            for el in &node.children {
                let Element::Node(child) = el else { continue };
                if child.kind == NodeKind::ActorField {
                    if let Some(fs) =
                        field_symbol(child, src, comments, SymKind::Field, Some(name.clone()))
                    {
                        sym.children.push(fs);
                    }
                } else if child.kind == NodeKind::FnItem {
                    if let Some(mut ms) = build_symbol(child, src, comments) {
                        ms.kind = SymKind::Method;
                        ms.container = Some(name.clone());
                        sym.children.push(ms);
                    }
                }
            }
            sym
        }
        _ => return None,
    };
    Some(sym)
}

fn collect_methods(syms: &[Sym], out: &mut HashMap<String, Vec<Sym>>) {
    for s in syms {
        if s.kind == SymKind::Method {
            if let Some(container) = &s.container {
                out.entry(container.clone()).or_default().push(s.clone());
            }
        }
        collect_methods(&s.children, out);
    }
}

fn find_symbol<'a>(syms: &'a [Sym], name: &str) -> Option<&'a Sym> {
    fn search<'a>(syms: &'a [Sym], name: &str, include_fields: bool) -> Option<&'a Sym> {
        for s in syms {
            if !include_fields && matches!(s.kind, SymKind::Field | SymKind::Variant) {
                continue;
            }
            if s.name == name {
                return Some(s);
            }
        }
        for s in syms {
            if !include_fields && matches!(s.kind, SymKind::Field | SymKind::Variant) {
                continue;
            }
            if let Some(found) = search(&s.children, name, include_fields) {
                return Some(found);
            }
        }
        None
    }
    search(syms, name, false).or_else(|| search(syms, name, true))
}

fn find_method<'a>(syms: &'a [Sym], name: &str, container: &str) -> Option<&'a Sym> {
    for s in syms {
        if s.kind == SymKind::Method && s.name == name && s.container.as_deref() == Some(container) {
            return Some(s);
        }
        if let Some(found) = find_method(&s.children, name, container) {
            return Some(found);
        }
    }
    None
}

fn all_methods<'a>(syms: &'a [Sym], out: &mut Vec<&'a Sym>) {
    for s in syms {
        if s.kind == SymKind::Method {
            out.push(s);
        }
        all_methods(&s.children, out);
    }
}

fn symbol_at_span<'a>(syms: &'a [Sym], span: Span) -> Option<&'a Sym> {
    for s in syms {
        if s.name_span.start == span.start && s.name_span.end == span.end {
            return Some(s);
        }
        if let Some(found) = symbol_at_span(&s.children, span) {
            return Some(found);
        }
    }
    None
}

fn symbol_json(s: &Sym, src: &str, starts: &[usize]) -> String {
    let range = range_json(src, starts, s.span.start, s.span.end);
    let sel_start = s.name_span.start.clamp(s.span.start, s.span.end);
    let sel_end = s.name_span.end.clamp(sel_start, s.span.end);
    let selection = range_json(src, starts, sel_start, sel_end);
    let mut fields = vec![
        ("name", jstr(&s.name)),
        ("detail", jstr(&s.detail)),
        ("kind", jnum(s.kind.lsp_symbol())),
        ("range", range),
        ("selectionRange", selection),
    ];
    if !s.children.is_empty() {
        let kids: Vec<String> = s.children.iter().map(|c| symbol_json(c, src, starts)).collect();
        fields.push(("children", jarr(&kids)));
    }
    jobj(&fields)
}

// --------------------------------------------------------------- positions --

fn line_starts(src: &str) -> Vec<usize> {
    let mut starts = vec![0usize];
    for (i, b) in src.bytes().enumerate() {
        if b == b'\n' {
            starts.push(i + 1);
        }
    }
    starts
}

fn line_index_of(starts: &[usize], offset: usize) -> usize {
    match starts.binary_search(&offset) {
        Ok(i) => i,
        Err(i) => i.saturating_sub(1),
    }
}

fn position_of(src: &str, starts: &[usize], offset: usize) -> (u32, u32) {
    let mut off = offset.min(src.len());
    while off > 0 && !src.is_char_boundary(off) {
        off -= 1;
    }
    let line = line_index_of(starts, off);
    let start = starts.get(line).copied().unwrap_or(0).min(off);
    let mut col: u32 = 0;
    for ch in src[start..off].chars() {
        col += ch.len_utf16() as u32;
    }
    (line as u32, col)
}

fn offset_of(src: &str, starts: &[usize], line: u32, character: u32) -> usize {
    let line = line as usize;
    if line >= starts.len() {
        return src.len();
    }
    let start = starts[line];
    let next = if line + 1 < starts.len() { starts[line + 1] } else { src.len() };
    let mut end = next;
    while end > start && matches!(src.as_bytes()[end - 1], b'\n' | b'\r') {
        end -= 1;
    }
    let mut col: u32 = 0;
    let mut off = start;
    for ch in src[start..end].chars() {
        if col >= character {
            break;
        }
        col += ch.len_utf16() as u32;
        off += ch.len_utf8();
    }
    off
}

fn range_json(src: &str, starts: &[usize], start: usize, end: usize) -> String {
    let end = end.max(start);
    let (sl, sc) = position_of(src, starts, start);
    let (el, ec) = position_of(src, starts, end);
    jobj(&[
        (
            "start",
            jobj(&[("line", jnum(sl as i64)), ("character", jnum(sc as i64))]),
        ),
        (
            "end",
            jobj(&[("line", jnum(el as i64)), ("character", jnum(ec as i64))]),
        ),
    ])
}

// ------------------------------------------------------------------- hover --

fn token_at(tokens: &[Token], off: usize) -> Option<usize> {
    if tokens.is_empty() {
        return None;
    }
    let idx = tokens.partition_point(|t| t.span.end <= off);
    if idx >= tokens.len() {
        return None;
    }
    let t = &tokens[idx];
    if t.span.start <= off && off <= t.span.end {
        Some(idx)
    } else {
        None
    }
}

fn ancestor_at<'a>(node: &'a Node, off: usize, kind: NodeKind) -> Option<&'a Node> {
    if node.kind == kind && node.span.start <= off && off <= node.span.end {
        return Some(node);
    }
    for el in &node.children {
        if let Element::Node(child) = el {
            if child.span.start <= off && off <= child.span.end {
                if let Some(found) = ancestor_at(child, off, kind) {
                    return Some(found);
                }
            }
        }
    }
    None
}

fn walk_nodes<'a>(node: &'a Node, f: &mut dyn FnMut(&'a Node)) {
    f(node);
    for el in &node.children {
        if let Element::Node(child) = el {
            walk_nodes(child, f);
        }
    }
}

fn type_after_colon(node: &Node, src: &str, tokens: &[Token]) -> Option<String> {
    let lo = node.span.start;
    let hi = node.span.end.min(src.len());
    let inner: Vec<&Token> = tokens
        .iter()
        .filter(|t| t.span.start >= lo && t.span.end <= hi)
        .collect();
    let ci = inner.iter().position(|t| t.kind == TokenKind::Colon)?;
    let colon = inner[ci];
    let stop = inner[ci + 1..]
        .iter()
        .find(|t| t.kind == TokenKind::Eq || t.kind == TokenKind::Semi)
        .map(|t| t.span.start)
        .unwrap_or(hi);
    if stop <= colon.span.end || stop > src.len() {
        return None;
    }
    let ty = collapse(&src[colon.span.end..stop]);
    let ty = ty.trim();
    if ty.is_empty() {
        None
    } else {
        Some(ty.to_string())
    }
}

/// Finds the declared type of a parameter or local binding named `name` that
/// is in scope before `before` (the nearest preceding declaration wins).
fn binding_type(root: &Node, src: &str, tokens: &[Token], name: &str, before: usize) -> Option<String> {
    let mut best: Option<(usize, String)> = None;
    walk_nodes(root, &mut |node| {
        if node.kind != NodeKind::Param && node.kind != NodeKind::LetStmt {
            return;
        }
        if node.span.start > before {
            return;
        }
        let Some((bname, _)) = first_ident_deep(node, src) else { return };
        if bname != name {
            return;
        }
        let Some(ty) = type_after_colon(node, src, tokens) else { return };
        if best.as_ref().map_or(true, |(start, _)| *start < node.span.start) {
            best = Some((node.span.start, ty));
        }
    });
    best.map(|(_, ty)| ty)
}

fn symbol_hover(sym: &Sym) -> String {
    let mut md = format!("```cantle\n{}\n```", sym.detail);
    if !sym.doc.is_empty() {
        md.push_str("\n\n");
        md.push_str(&sym.doc);
    } else {
        md.push_str("\n\n");
        match &sym.container {
            Some(container) if sym.kind == SymKind::Method => {
                md.push_str(&format!("{} of `{}`.", sym.kind.label(), container));
            }
            _ => {
                md.push_str(sym.kind.label());
                md.push('.');
            }
        }
    }
    md
}

fn param_hover(fn_node: &Node, src: &str, tokens: &[Token], span: Span, name: &str) -> Option<String> {
    let params = fn_node.child_node(NodeKind::Params)?;
    let fn_name = first_ident(fn_node, src).map(|(n, _)| n).unwrap_or_default();
    for p in params.child_nodes(NodeKind::Param) {
        let Some((pname, pspan)) = first_ident_deep(p, src) else { continue };
        let by_span = pspan.start == span.start && pspan.end == span.end;
        if by_span || pname == name {
            let ty = type_after_colon(p, src, tokens).unwrap_or_else(|| "Any".to_string());
            return Some(format!(
                "```cantle\n{}: {}\n```\n\nParameter of `{}`.",
                pname, ty, fn_name
            ));
        }
    }
    None
}

fn local_hover(
    root: &Node,
    src: &str,
    tokens: &[Token],
    name: &str,
    span: Span,
    off: usize,
    decl_only: bool,
) -> Option<String> {
    let mut decl: Option<String> = None;
    let mut best: Option<(usize, String)> = None;
    walk_nodes(root, &mut |node| {
        if node.kind != NodeKind::LetStmt {
            return;
        }
        let Some((bname, bspan)) = first_ident_deep(node, src) else { return };
        if bname != name {
            return;
        }
        let is_decl = bspan.start == span.start && bspan.end == span.end;
        if !is_decl && node.span.start >= off {
            return;
        }
        let head = if node
            .children
            .iter()
            .filter_map(|e| e.as_token())
            .any(|t| t.kind == TokenKind::KwVar)
        {
            "var"
        } else {
            "let"
        };
        let rendered = match type_after_colon(node, src, tokens) {
            Some(ty) => format!("{} {}: {}", head, name, ty),
            None => format!("{} {}", head, name),
        };
        if is_decl {
            decl = Some(rendered);
        } else if !decl_only
            && best.as_ref().map_or(true, |(start, _)| *start < node.span.start)
        {
            best = Some((node.span.start, rendered));
        }
    });
    decl.or(best.map(|(_, r)| r))
        .map(|r| format!("```cantle\n{}\n```\n\nLocal binding.", r))
}

fn canonical_type_name(ty: &str) -> &str {
    let t = ty.trim();
    let end = t.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(t.len());
    let base = &t[..end];
    match base {
        "Str" | "str" | "StringView" => "String",
        "Int" | "Int64" | "Int32" | "Int16" | "Int8" | "i64" | "i32" | "i16" | "i8" | "UInt"
        | "UInt64" | "UInt32" | "UInt16" | "UInt8" | "u64" | "u32" | "u16" | "u8" => "Int",
        "Float" | "Float64" | "Float32" | "f64" | "f32" => "Float",
        "RangeInclusive" => "Range",
        other => other,
    }
}

fn builtin_methods_for(canon: &str) -> Option<&'static [&'static str]> {
    BUILTIN_METHODS.iter().find(|(name, _)| *name == canon).map(|(_, methods)| *methods)
}

/// The receiver type of the token at `recv_idx` when it is a plain identifier
/// or `self`; `None` for chained or complex receivers.
fn receiver_type(doc: &Doc, recv_idx: usize) -> Option<String> {
    let a = &doc.analysis;
    let src = &doc.text;
    let tok = a.tokens.get(recv_idx)?;
    if tok.kind == TokenKind::KwSelf {
        let imp = ancestor_at(&a.tree.root, tok.span.start, NodeKind::ImplItem)?;
        return impl_base_type(imp, src);
    }
    if tok.kind != TokenKind::Ident {
        return None;
    }
    let name = tok.span.slice(src);
    binding_type(&a.tree.root, src, &a.tokens, name, tok.span.start)
}

fn method_hover(doc: &Doc, idx: usize, name: &str) -> Option<String> {
    let a = &doc.analysis;
    let recv_type = idx.checked_sub(2).and_then(|ri| receiver_type(doc, ri));
    if let Some(ty) = recv_type {
        let canon = canonical_type_name(&ty).to_string();
        if let Some(sym) = find_method(&a.symbols, name, &canon) {
            return Some(symbol_hover(sym));
        }
        if let Some(methods) = builtin_methods_for(&canon) {
            if methods.contains(&name) {
                return Some(format!(
                    "```cantle\n{}::{}\n```\n\nBuilt-in method on `{}`.",
                    canon, name, canon
                ));
            }
        }
    }
    if GENERIC_METHODS.contains(&name) {
        return Some(format!(
            "```cantle\n{}\n```\n\nBuilt-in method available on every type.",
            name
        ));
    }
    let owners: Vec<&str> = BUILTIN_METHODS
        .iter()
        .filter(|(_, methods)| methods.contains(&name))
        .map(|(ty, _)| *ty)
        .collect();
    if !owners.is_empty() {
        let list = owners.iter().map(|t| format!("`{}`", t)).collect::<Vec<_>>().join(", ");
        return Some(format!("```cantle\n{}\n```\n\nBuilt-in method on {}.", name, list));
    }
    None
}

fn path_at(tokens: &[Token], idx: usize, src: &str) -> String {
    let mut start = idx;
    while start >= 2 {
        let sep = &tokens[start - 1];
        let prev = &tokens[start - 2];
        if (sep.kind == TokenKind::Dot || sep.kind == TokenKind::ColonColon)
            && prev.kind == TokenKind::Ident
        {
            start -= 2;
            continue;
        }
        break;
    }
    let mut end = idx;
    while end + 2 < tokens.len() {
        let sep = &tokens[end + 1];
        let next = &tokens[end + 2];
        if (sep.kind == TokenKind::Dot || sep.kind == TokenKind::ColonColon)
            && next.kind == TokenKind::Ident
        {
            end += 2;
            continue;
        }
        break;
    }
    let s = tokens[start].span.start.min(src.len());
    let e = tokens[end].span.end.min(src.len());
    collapse(&src[s..e]).replace(' ', "")
}

fn pretty_ret(ret: &str) -> String {
    if let Some(base) = ret.strip_suffix("OfArg") {
        format!("{}<T>", base)
    } else if let Some(base) = ret.strip_suffix("Elem") {
        format!("{}<T>", base)
    } else {
        ret.to_string()
    }
}

fn fn_sig(path: &str, params: &[&str], ret: &str) -> String {
    format!("fn {}({}) -> {}", path, params.join(", "), pretty_ret(ret))
}

fn builtin_fn_hover(b: &BuiltinFn) -> String {
    let mut md = format!(
        "```cantle\n{}\n```\n\nBuilt-in function from the Cantle standard library.",
        fn_sig(b.path, b.params, b.ret)
    );
    if b.max == usize::MAX {
        if b.min == 0 {
            md.push_str(" Takes any number of arguments.");
        } else {
            md.push_str(&format!(" Takes at least {} arguments.", b.min));
        }
    } else if b.min != b.max {
        md.push_str(&format!(" Takes {} to {} arguments.", b.min, b.max));
    } else if b.min == 0 {
        md.push_str(" Takes no arguments.");
    }
    md
}

fn ctor_sig(b: &BuiltinCtor) -> String {
    format!("{}({}) -> {}", b.path, b.params.join(", "), pretty_ret(&b.ret))
}

fn builtin_ctor_hover(b: &BuiltinCtor) -> String {
    format!("```cantle\n{}\n```\n\nBuilt-in constructor.", ctor_sig(b))
}

fn builtin_hover(path: &str, name: &str) -> Option<String> {
    if let Some(b) = builtin_fn(path) {
        return Some(builtin_fn_hover(b));
    }
    if let Some(b) = builtin_ctor(path) {
        return Some(builtin_ctor_hover(b));
    }
    if let Some(prelude_path) = cantle_typeck::builtins::prelude_builtin(name) {
        if let Some(b) = builtin_fn(prelude_path) {
            return Some(builtin_fn_hover(b));
        }
    }
    if let Some(doc) = builtin_type_doc(name) {
        return Some(format!("```cantle\n{}\n```\n\n{}", name, doc));
    }
    if cantle_typeck::builtins::builtin_type(name).is_some()
        || cantle_typeck::builtins::builtin_generic_arity(name).is_some()
    {
        return Some(format!("```cantle\n{}\n```\n\nBuilt-in type.", name));
    }
    None
}

fn hover_at(doc: &Doc, off: usize) -> Option<String> {
    let a = &doc.analysis;
    let src = &doc.text;
    let idx = token_at(&a.tokens, off)?;
    let tok = &a.tokens[idx];
    let text = tok.span.slice(src);
    if let Some(doc_text) = keyword_doc(text) {
        return Some(format!("```cantle\n{}\n```\n\n{}", text, doc_text));
    }
    if tok.kind != TokenKind::Ident {
        return None;
    }
    if idx > 0 && a.tokens[idx - 1].kind == TokenKind::At {
        if let Some(d) = attribute_doc(text) {
            return Some(format!("```cantle\n@{}\n```\n\n{}", text, d));
        }
    }
    if ancestor_at(&a.tree.root, off, NodeKind::EffectClause).is_some() {
        if let Some(d) = effect_doc(text) {
            return Some(format!("```cantle\nwith {}\n```\n\n{}", text, d));
        }
    }
    if let Some(sym) = symbol_at_span(&a.symbols, tok.span) {
        return Some(symbol_hover(sym));
    }
    if let Some(h) = local_hover(&a.tree.root, src, &a.tokens, text, tok.span, off, true) {
        return Some(h);
    }
    if let Some(fn_node) = ancestor_at(&a.tree.root, off, NodeKind::FnItem) {
        if let Some(h) = param_hover(fn_node, src, &a.tokens, tok.span, text) {
            return Some(h);
        }
    }
    if let Some(h) = local_hover(&a.tree.root, src, &a.tokens, text, tok.span, off, false) {
        return Some(h);
    }
    if idx > 0 && a.tokens[idx - 1].kind == TokenKind::Dot {
        if let Some(h) = method_hover(doc, idx, text) {
            return Some(h);
        }
    }
    let path = path_at(&a.tokens, idx, src);
    if let Some(h) = builtin_hover(&path, text) {
        return Some(h);
    }
    if let Some(sym) = find_symbol(&a.symbols, text) {
        return Some(symbol_hover(sym));
    }
    None
}

// -------------------------------------------------------------- completion --

fn push_item(items: &mut Vec<String>, seen: &mut HashSet<String>, label: &str, kind: i64, detail: &str) {
    if label.is_empty() || !seen.insert(label.to_string()) {
        return;
    }
    let mut fields = vec![("label", jstr(label)), ("kind", jnum(kind))];
    if !detail.is_empty() {
        fields.push(("detail", jstr(detail)));
    }
    items.push(jobj(&fields));
}

fn trailing_ident(s: &str) -> &str {
    let bytes = s.as_bytes();
    let mut end = s.len();
    while end > 0 {
        let b = bytes[end - 1];
        if b.is_ascii_alphanumeric() || b == b'_' {
            end -= 1;
        } else {
            break;
        }
    }
    &s[end..]
}

fn attribute_items() -> Vec<String> {
    let mut items = Vec::new();
    let mut seen = HashSet::new();
    for &(name, doc) in ATTRIBUTES {
        push_item(&mut items, &mut seen, &format!("@{}", name), 14, doc);
    }
    items
}

fn collect_completion_symbols(syms: &[Sym], items: &mut Vec<String>, seen: &mut HashSet<String>) {
    for s in syms {
        if s.kind == SymKind::Impl {
            collect_completion_symbols(&s.children, items, seen);
            continue;
        }
        push_item(items, seen, &s.name, s.kind.completion(), &s.detail);
        if s.kind == SymKind::Mod {
            collect_completion_symbols(&s.children, items, seen);
        }
    }
}

fn general_items(doc: &Doc) -> Vec<String> {
    let a = &doc.analysis;
    let mut items = Vec::new();
    let mut seen = HashSet::new();
    collect_completion_symbols(&a.symbols, &mut items, &mut seen);
    for &(kw, _) in KEYWORDS {
        push_item(&mut items, &mut seen, kw, 14, "keyword");
    }
    for &(ty, _) in BUILTIN_TYPES {
        push_item(&mut items, &mut seen, ty, 7, "built-in type");
    }
    for &name in PRELUDE_FNS {
        let detail = cantle_typeck::builtins::prelude_builtin(name)
            .and_then(builtin_fn)
            .map(|b| fn_sig(b.path, b.params, b.ret))
            .unwrap_or_default();
        push_item(&mut items, &mut seen, name, 3, &detail);
    }
    items
}

fn member_items(doc: &Doc, off: usize, before: &str) -> Vec<String> {
    let a = &doc.analysis;
    let src = &doc.text;
    let recv = trailing_ident(before);
    let mut items = Vec::new();
    let mut seen = HashSet::new();
    if !recv.is_empty() {
        let recv_type = if recv == "self" {
            ancestor_at(&a.tree.root, off, NodeKind::ImplItem).and_then(|imp| impl_base_type(imp, src))
        } else {
            binding_type(&a.tree.root, src, &a.tokens, recv, off)
        };
        if let Some(ty) = recv_type {
            let canon = canonical_type_name(&ty).to_string();
            if let Some(methods) = a.methods_by_type.get(&canon) {
                for m in methods {
                    push_item(&mut items, &mut seen, &m.name, m.kind.completion(), &m.detail);
                }
            }
            if let Some(methods) = builtin_methods_for(&canon) {
                for &m in methods {
                    push_item(&mut items, &mut seen, m, 2, &format!("{} method", canon));
                }
            }
            for &m in GENERIC_METHODS {
                push_item(&mut items, &mut seen, m, 2, "method on any type");
            }
            if !items.is_empty() {
                return items;
            }
        }
    }
    let mut methods: Vec<&Sym> = Vec::new();
    all_methods(&a.symbols, &mut methods);
    for m in methods {
        push_item(&mut items, &mut seen, &m.name, m.kind.completion(), &m.detail);
    }
    for &(ty, list) in BUILTIN_METHODS {
        for &m in list {
            push_item(&mut items, &mut seen, m, 2, &format!("{} method", ty));
        }
    }
    for &m in GENERIC_METHODS {
        push_item(&mut items, &mut seen, m, 2, "method on any type");
    }
    items
}

fn assoc_items(doc: &Doc, before: &str) -> Vec<String> {
    let a = &doc.analysis;
    let base = trailing_ident(before);
    if base.is_empty() {
        return general_items(doc);
    }
    let mut items = Vec::new();
    let mut seen = HashSet::new();
    if let Some(sym) = find_symbol(&a.symbols, base) {
        if sym.kind == SymKind::Enum {
            for v in &sym.children {
                if v.kind == SymKind::Variant {
                    push_item(&mut items, &mut seen, &v.name, 20, &v.detail);
                }
            }
        }
        if matches!(sym.kind, SymKind::Struct | SymKind::Actor) {
            for f in &sym.children {
                if f.kind == SymKind::Field {
                    push_item(&mut items, &mut seen, &f.name, 5, &f.detail);
                }
            }
        }
    }
    if let Some(methods) = a.methods_by_type.get(base) {
        for m in methods {
            push_item(&mut items, &mut seen, &m.name, m.kind.completion(), &m.detail);
        }
    }
    let prefix = format!("{}::", base);
    for c in cantle_typeck::builtins::BUILTIN_CTORS {
        if let Some(rest) = c.path.strip_prefix(&prefix) {
            push_item(&mut items, &mut seen, rest, 4, &ctor_sig(c));
        }
    }
    if items.is_empty() {
        return general_items(doc);
    }
    items
}

// ------------------------------------------------------------------ tables --

/// Reserved words and what they do.
const KEYWORDS: &[(&str, &str)] = &[
    ("fn", "Declares a function."),
    ("let", "Declares an immutable local binding."),
    ("var", "Declares a mutable local binding."),
    ("struct", "Declares a struct type with named fields."),
    ("enum", "Declares an enum type with variants."),
    ("interface", "Declares an interface: a set of function signatures and associated types."),
    ("impl", "Implements methods for a type, or implements an interface for a type."),
    ("const", "Declares a compile-time constant."),
    ("type", "Declares a type alias, or an associated type inside an interface."),
    ("use", "Imports names from another module."),
    ("mod", "Declares a module."),
    ("pub", "Marks an item as visible outside its module."),
    ("if", "Runs a block when a condition holds."),
    ("else", "The alternative branch of an `if`."),
    ("match", "Pattern-matches a value against arms."),
    ("while", "Loops while a condition holds."),
    ("for", "Loops over an iterator or range."),
    ("in", "Separates the loop binding from the iterable in a `for` loop."),
    ("loop", "Loops forever until `break` or `return`."),
    ("return", "Returns a value from the current function."),
    ("break", "Exits the innermost loop."),
    ("continue", "Skips to the next iteration of the innermost loop."),
    ("true", "The boolean value true."),
    ("false", "The boolean value false."),
    ("self", "The receiver of a method."),
    ("unsafe", "Marks a block or function that performs unchecked operations."),
    ("extern", "Declares an external (FFI) block of functions."),
    ("any", "The dynamic `Any` type: a value of any type."),
    ("region", "Marks a region-based memory scope."),
    ("actor", "Declares an actor: state with methods that handle messages one at a time."),
    ("async", "Marks an asynchronous function or block."),
    ("await", "Waits for an asynchronous operation to finish."),
    ("with", "Starts the effect clause of a function, e.g. `with io + alloc`."),
    ("par", "Runs the iterations of a loop in parallel."),
    ("reduce", "Combines the results of a parallel loop."),
];

fn keyword_doc(text: &str) -> Option<&'static str> {
    KEYWORDS.iter().find(|(kw, _)| *kw == text).map(|(_, doc)| *doc)
}

/// Attributes accepted by the compiler.
const ATTRIBUTES: &[(&str, &str)] = &[
    ("derive", "Generates standard implementations for a struct or enum, e.g. `@derive(Eq, Show)`."),
    ("must_use", "Warns when the return value of the function is ignored."),
    ("noalloc", "Allocation-free function; the compiler proves it with E0421."),
    ("deprecated", "Marks an item as deprecated; the message is shown at every use."),
    ("fmt", "Formatter control; `@fmt(ignore)` keeps the item's layout exactly as written."),
    ("repr", "Layout control; `@repr(c)` gives a struct the C memory layout."),
    ("export", "Exports the function to another target, e.g. `@export(c)`, `@export(py)`, `@export(js)`."),
    ("gpu", "Marks a function for execution on the GPU."),
    ("tile", "Sets the tiling parameters of a GPU function."),
    ("no_panic", "Marks a function that must never panic."),
];

fn attribute_doc(name: &str) -> Option<&'static str> {
    ATTRIBUTES.iter().find(|(n, _)| *n == name).map(|(_, doc)| *doc)
}

/// Effects that can appear in a `with` clause.
const EFFECTS: &[(&str, &str)] = &[
    ("io", "Performs input/output."),
    ("async", "Uses asynchronous operations with `await`."),
    ("grad", "Uses automatic differentiation."),
    ("py", "Interoperates with Python."),
    ("alloc", "Allocates memory on the heap."),
    ("panic", "May panic."),
    ("net", "Uses networking."),
    ("fs", "Accesses the file system."),
    ("time", "Reads clocks or sleeps."),
    ("sys", "Calls operating-system services."),
    ("rand", "Uses randomness."),
    ("gpu", "Runs on the GPU."),
    ("blocking", "May block the current thread."),
    ("env", "Reads environment variables."),
    ("process", "Spawns or controls processes."),
    ("console", "Reads or writes the console."),
    ("tensor", "Uses tensor operations."),
    ("ffi", "Calls foreign (C) code."),
    ("native", "Calls native platform functions."),
    ("send", "Sends values between actors or tasks."),
    ("sync", "Uses synchronization primitives."),
    ("await", "Awaits an asynchronous value."),
];

fn effect_doc(name: &str) -> Option<&'static str> {
    EFFECTS.iter().find(|(n, _)| *n == name).map(|(_, doc)| *doc)
}

/// Built-in types shown in hover and completion.
const BUILTIN_TYPES: &[(&str, &str)] = &[
    ("Bool", "Boolean type: `true` or `false`."),
    ("Int", "The default signed integer (64-bit)."),
    ("Int64", "Signed 64-bit integer."),
    ("Int32", "Signed 32-bit integer."),
    ("Int16", "Signed 16-bit integer."),
    ("Int8", "Signed 8-bit integer."),
    ("UInt", "Unsigned 64-bit integer."),
    ("UInt64", "Unsigned 64-bit integer."),
    ("UInt32", "Unsigned 32-bit integer."),
    ("UInt16", "Unsigned 16-bit integer."),
    ("UInt8", "Unsigned 8-bit integer."),
    ("Float", "The default floating-point number (64-bit)."),
    ("Float64", "64-bit floating-point number."),
    ("Float32", "32-bit floating-point number."),
    ("Char", "A single Unicode scalar value."),
    ("String", "An owned, growable UTF-8 string."),
    ("StringView", "A borrowed view into a string."),
    ("StringBuilder", "A mutable buffer for building strings efficiently."),
    ("Unit", "The unit type: a function that returns nothing returns `Unit`."),
    ("Void", "The unit type: a function that returns nothing returns `Void`."),
    ("Never", "The type of an expression that never produces a value."),
    ("Any", "A dynamically typed value that can hold anything."),
    ("List", "A growable list: `List<T>`."),
    ("Set", "A hash set of unique values: `Set<T>`."),
    ("Map", "A hash map from keys to values: `Map<K, V>`."),
    ("Option", "An optional value: `Some(value)` or `None`."),
    ("Result", "The result of an operation that can fail: `Ok(value)` or `Err(error)`."),
    ("Box", "A heap allocation that owns a single value: `Box<T>`."),
    ("Shared", "A reference-counted shared pointer: `Shared<T>`."),
    ("Weak", "A weak reference to a `Shared<T>` value."),
    ("Iterator", "A lazy sequence of values: `Iterator<T>`."),
    ("Range", "A half-open range of integers: `start..end`."),
    ("RangeInclusive", "An inclusive range of integers: `start..=end`."),
    ("Array", "A fixed-size array: `Array<T>` or `Array<T, N>`."),
    ("Tensor", "A multi-dimensional numeric tensor for tensor and GPU computation."),
];

fn builtin_type_doc(name: &str) -> Option<&'static str> {
    let canonical = match name {
        "i64" | "int" => "Int",
        "i32" => "Int32",
        "i16" => "Int16",
        "i8" => "Int8",
        "u64" => "UInt64",
        "u32" => "UInt32",
        "u16" => "UInt16",
        "u8" => "UInt8",
        "f64" => "Float64",
        "f32" => "Float32",
        "str" => "String",
        "any" => "Any",
        "void" => "Void",
        "unit" => "Unit",
        other => other,
    };
    BUILTIN_TYPES.iter().find(|(n, _)| *n == canonical).map(|(_, doc)| *doc)
}

/// Functions available in every module without an import.
const PRELUDE_FNS: &[&str] = &[
    "panic",
    "assert",
    "todo",
    "unreachable",
    "drop",
    "print",
    "println",
    "eprintln",
];

/// Methods available on every type.
const GENERIC_METHODS: &[&str] = &[
    "to_string",
    "to_str",
    "str",
    "clone",
    "copy",
    "is_equal",
    "equals",
    "eq",
    "compare",
    "cmp",
    "hash",
];

/// Built-in methods per receiver type. Kept in sync with the compiler's
/// method tables; they are private to the type checker, so this list is
/// maintained here.
const BUILTIN_METHODS: &[(&str, &[&str])] = &[
    (
        "String",
        &[
            "len", "byte_len", "char_count", "is_empty", "is_ascii", "to_uppercase", "to_upper",
            "to_lowercase", "to_lower", "trim", "trim_start", "trim_left", "trim_end", "trim_right",
            "contains", "starts_with", "ends_with", "find", "rfind", "split", "split_whitespace",
            "lines", "replace", "repeat", "chars", "bytes", "parse_int", "parse_float", "slice",
            "char_at", "to_view", "push_str", "append", "is_alphabetic", "is_alpha", "is_numeric",
            "is_digit", "is_alphanumeric", "is_alnum", "is_whitespace", "is_uppercase",
            "is_lowercase",
        ],
    ),
    (
        "Char",
        &[
            "to_string", "to_str", "is_alphabetic", "is_alpha", "is_numeric", "is_digit",
            "is_alphanumeric", "is_alnum", "is_whitespace", "is_uppercase", "is_lowercase",
            "is_ascii", "to_uppercase", "to_upper", "to_lowercase", "to_lower", "to_int", "as_int",
            "code",
        ],
    ),
    (
        "Int",
        &[
            "abs", "pow", "min", "max", "clamp", "signum", "to_float", "as_float", "to_int",
            "as_int", "is_even", "is_odd", "to_char",
        ],
    ),
    (
        "Float",
        &[
            "abs", "sqrt", "floor", "ceil", "round", "trunc", "sin", "cos", "tan", "ln", "log10",
            "log2", "exp", "signum", "pow", "min", "max", "clamp", "to_int", "as_int", "to_float",
            "as_float", "is_nan", "is_infinite", "is_inf", "is_finite",
        ],
    ),
    (
        "List",
        &[
            "len", "is_empty", "push", "append", "append_item", "pop", "first", "last", "get",
            "insert", "remove", "clear", "contains", "index_of", "iter", "into_iter", "iter_mut",
            "to_list", "to_vec", "sum", "join", "sort", "reverse", "rev", "slice", "extend",
            "count", "enumerate", "zip", "take", "skip", "min", "max", "flatten", "swap",
        ],
    ),
    (
        "Map",
        &[
            "len", "is_empty", "insert", "get", "remove", "contains_key", "has_key", "contains",
            "keys", "values", "entries", "items", "iter", "clear", "extend",
        ],
    ),
    (
        "Set",
        &[
            "len", "is_empty", "insert", "contains", "remove", "clear", "to_list", "to_vec", "iter",
            "union", "intersection", "difference",
        ],
    ),
    (
        "Range",
        &["start", "end", "contains", "len", "is_empty", "iter", "to_list", "rev"],
    ),
    (
        "Iterator",
        &[
            "next", "enumerate", "zip", "chain", "take", "skip", "rev", "collect", "to_list", "sum",
            "count", "min", "max", "last", "nth", "collect_string",
        ],
    ),
    (
        "Option",
        &[
            "is_some", "is_none", "unwrap", "expect", "unwrap_or", "unwrap_or_default", "or",
            "ok_or", "as_ref", "to_list", "iter",
        ],
    ),
    (
        "Result",
        &[
            "is_ok", "is_err", "unwrap", "expect", "unwrap_err", "unwrap_or", "unwrap_or_default",
            "ok", "err", "context",
        ],
    ),
    (
        "StringBuilder",
        &[
            "push", "push_str", "append", "push_char", "build", "finish", "to_string", "len",
            "is_empty", "clear",
        ],
    ),
    ("Tuple", &["len", "get", "first", "last", "to_list", "to_vec", "iter"]),
    ("Weak", &["upgrade", "strong_count", "ref_count"]),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_use_utf16_columns() {
        let src = "a\u{1F600}b\ncd\n";
        let starts = line_starts(src);
        let off = "a\u{1F600}".len();
        let (line, col) = position_of(src, &starts, off);
        assert_eq!((line, col), (0, 3));
        assert_eq!(offset_of(src, &starts, 0, 3), off);
        assert_eq!(offset_of(src, &starts, 1, 1), "a\u{1F600}b\n".len() + 1);
        // Columns past the end of a line clamp to the line end.
        assert_eq!(offset_of(src, &starts, 0, 99), "a\u{1F600}b".len());
        assert_eq!(offset_of(src, &starts, 9, 0), src.len());
    }

    #[test]
    fn analysis_extracts_symbols_and_methods() {
        let src = "\
/// A point.
pub struct Point {
    x: Int
}

pub enum Shape {
    Circle(Float),
    Empty,
}

pub interface Named {
    fn name(self) -> String
    type Id
}

pub const MAX: Int = 10

pub type Pair = (Int, Int)

impl Point {
    /// Makes a point.
    pub fn new(x: Int) -> Point {
        Point { x: x }
    }
}

mod util {
    pub fn helper() -> Int {
        1
    }
}

test \"works\" {
    assert(true)
}
";
        let a = analyze(src);
        let point = a.symbols.iter().find(|s| s.name == "Point").expect("Point");
        assert_eq!(point.kind, SymKind::Struct);
        assert_eq!(point.doc, "A point.");
        assert_eq!(point.detail, "struct Point");
        assert_eq!(point.children.len(), 1);
        assert_eq!(point.children[0].name, "x");
        let methods = a.methods_by_type.get("Point").expect("impl methods");
        assert_eq!(methods.len(), 1);
        assert_eq!(methods[0].name, "new");
        assert_eq!(methods[0].doc, "Makes a point.");
        assert!(a.symbols.iter().any(|s| s.name == "Shape" && s.children.len() == 2));
        assert!(a.symbols.iter().any(|s| s.name == "Named" && s.children.len() == 2));
        assert!(a.symbols.iter().any(|s| s.name == "MAX" && s.kind == SymKind::Const));
        assert!(a.symbols.iter().any(|s| s.name == "Pair" && s.kind == SymKind::TypeAlias));
        assert!(a.symbols.iter().any(|s| s.name == "works" && s.kind == SymKind::Fn));
        let util = a.symbols.iter().find(|s| s.name == "util").expect("mod util");
        assert_eq!(util.children.len(), 1);
        assert_eq!(util.children[0].name, "helper");
    }

    #[test]
    fn hover_docs_builtins_and_keywords() {
        assert!(keyword_doc("fn").is_some());
        assert!(attribute_doc("noalloc").unwrap().contains("E0421"));
        assert!(builtin_hover("std.core.println", "println").is_some());
        assert!(builtin_hover("List::new", "new").is_some());
        assert!(builtin_hover("String", "String").is_some());
        assert!(builtin_hover("Tensor", "Tensor").is_some());
        assert!(builtin_methods_for("String").unwrap().contains(&"trim"));
        assert_eq!(canonical_type_name("List<Int>"), "List");
        assert_eq!(canonical_type_name("i64"), "Int");
    }

    #[test]
    fn error_responses_are_valid_json() {
        let msg = error_response("1", -32601, "method not found: x");
        let parsed = Json::parse(&msg).expect("valid json");
        assert_eq!(parsed.get("error").and_then(|e| e.get("code")).and_then(|c| c.as_f64()), Some(-32601.0));
    }
}
