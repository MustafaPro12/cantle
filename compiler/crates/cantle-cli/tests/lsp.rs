//! End-to-end tests of `cantle lsp`.
//!
//! Every test starts the real binary (`CARGO_BIN_EXE_cantle lsp`), speaks
//! JSON-RPC 2.0 over stdin/stdout with `Content-Length` framing, and checks
//! the replies, the published diagnostics and the exit codes.
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStderr, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

const BIN: &str = env!("CARGO_BIN_EXE_cantle");
const WAIT: Duration = Duration::from_secs(30);

// ---------------------------------------------------------------------------
// A tiny JSON reader/writer, enough for the protocol messages used here.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

fn jstr(s: &str) -> Json {
    Json::Str(s.to_string())
}

fn jnum(n: i64) -> Json {
    Json::Num(n as f64)
}

fn jobj(pairs: Vec<(&str, Json)>) -> Json {
    Json::Obj(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

fn jarr(items: Vec<Json>) -> Json {
    Json::Arr(items)
}

impl Json {
    fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Obj(pairs) => pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s),
            _ => None,
        }
    }

    fn as_i64(&self) -> Option<i64> {
        match self {
            Json::Num(n) => Some(*n as i64),
            _ => None,
        }
    }

    fn as_arr(&self) -> Option<&[Json]> {
        match self {
            Json::Arr(items) => Some(items),
            _ => None,
        }
    }

    fn is_null(&self) -> bool {
        matches!(self, Json::Null)
    }

    fn render(&self) -> String {
        match self {
            Json::Null => "null".to_string(),
            Json::Bool(true) => "true".to_string(),
            Json::Bool(false) => "false".to_string(),
            Json::Num(n) => {
                if n.fract() == 0.0 && n.abs() < 9.0e15 {
                    format!("{}", *n as i64)
                } else {
                    format!("{}", n)
                }
            }
            Json::Str(s) => {
                let mut out = String::with_capacity(s.len() + 2);
                out.push('"');
                for c in s.chars() {
                    match c {
                        '"' => out.push_str("\\\""),
                        '\\' => out.push_str("\\\\"),
                        '\n' => out.push_str("\\n"),
                        '\r' => out.push_str("\\r"),
                        '\t' => out.push_str("\\t"),
                        c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
                        c => out.push(c),
                    }
                }
                out.push('"');
                out
            }
            Json::Arr(items) => {
                let parts: Vec<String> = items.iter().map(Json::render).collect();
                format!("[{}]", parts.join(","))
            }
            Json::Obj(pairs) => {
                let parts: Vec<String> = pairs
                    .iter()
                    .map(|(k, v)| format!("{}:{}", Json::Str(k.clone()).render(), v.render()))
                    .collect();
                format!("{{{}}}", parts.join(","))
            }
        }
    }
}

struct Parser<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Parser<'a> {
    fn skip_ws(&mut self) {
        while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\t' | b'\n' | b'\r') {
            self.i += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.b.get(self.i).copied()
    }

    fn expect(&mut self, c: u8) -> Result<(), String> {
        if self.peek() == Some(c) {
            self.i += 1;
            Ok(())
        } else {
            Err(format!("expected `{}` at byte {}", c as char, self.i))
        }
    }

    fn value(&mut self) -> Result<Json, String> {
        match self.peek().ok_or_else(|| "unexpected end of JSON".to_string())? {
            b'n' => {
                self.literal("null")?;
                Ok(Json::Null)
            }
            b't' => {
                self.literal("true")?;
                Ok(Json::Bool(true))
            }
            b'f' => {
                self.literal("false")?;
                Ok(Json::Bool(false))
            }
            b'"' => Ok(Json::Str(self.string()?)),
            b'[' => {
                self.i += 1;
                let mut items = Vec::new();
                if self.peek() == Some(b']') {
                    self.i += 1;
                    return Ok(Json::Arr(items));
                }
                loop {
                    items.push(self.value()?);
                    match self.peek() {
                        Some(b',') => self.i += 1,
                        Some(b']') => {
                            self.i += 1;
                            return Ok(Json::Arr(items));
                        }
                        _ => return Err(format!("bad array at byte {}", self.i)),
                    }
                }
            }
            b'{' => {
                self.i += 1;
                let mut pairs = Vec::new();
                if self.peek() == Some(b'}') {
                    self.i += 1;
                    return Ok(Json::Obj(pairs));
                }
                loop {
                    let key = self.string()?;
                    self.expect(b':')?;
                    let val = self.value()?;
                    pairs.push((key, val));
                    match self.peek() {
                        Some(b',') => self.i += 1,
                        Some(b'}') => {
                            self.i += 1;
                            return Ok(Json::Obj(pairs));
                        }
                        _ => return Err(format!("bad object at byte {}", self.i)),
                    }
                }
            }
            _ => self.number(),
        }
    }

    fn literal(&mut self, word: &str) -> Result<(), String> {
        if self.b[self.i..].starts_with(word.as_bytes()) {
            self.i += word.len();
            Ok(())
        } else {
            Err(format!("bad literal at byte {}", self.i))
        }
    }

    fn number(&mut self) -> Result<Json, String> {
        let start = self.i;
        while self.i < self.b.len()
            && matches!(self.b[self.i], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')
        {
            self.i += 1;
        }
        let text = std::str::from_utf8(&self.b[start..self.i]).map_err(|e| e.to_string())?;
        text.parse::<f64>()
            .map(Json::Num)
            .map_err(|_| format!("bad number at byte {}", start))
    }

    fn string(&mut self) -> Result<String, String> {
        self.expect(b'"')?;
        let mut out = String::new();
        loop {
            let c = *self
                .b
                .get(self.i)
                .ok_or_else(|| "unterminated string".to_string())?;
            self.i += 1;
            match c {
                b'"' => return Ok(out),
                b'\\' => {
                    let e = *self
                        .b
                        .get(self.i)
                        .ok_or_else(|| "unterminated escape".to_string())?;
                    self.i += 1;
                    match e {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let hi = self.hex4()?;
                            let code = if (0xD800..0xDC00).contains(&hi) {
                                if self.b.get(self.i) == Some(&b'\\')
                                    && self.b.get(self.i + 1) == Some(&b'u')
                                {
                                    self.i += 2;
                                    let lo = self.hex4()?;
                                    0x10000 + ((hi - 0xD800) << 10) + (lo - 0xDC00)
                                } else {
                                    0xFFFD
                                }
                            } else {
                                hi
                            };
                            out.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
                        }
                        _ => return Err(format!("bad escape at byte {}", self.i)),
                    }
                }
                _ => {
                    // Copy one UTF-8 scalar as is.
                    let start = self.i - 1;
                    let len = if c < 0x80 {
                        1
                    } else if c >> 5 == 0b110 {
                        2
                    } else if c >> 4 == 0b1110 {
                        3
                    } else {
                        4
                    };
                    let end = (start + len).min(self.b.len());
                    out.push_str(&String::from_utf8_lossy(&self.b[start..end]));
                    self.i = end;
                }
            }
        }
    }

    fn hex4(&mut self) -> Result<u32, String> {
        let text = self
            .b
            .get(self.i..self.i + 4)
            .ok_or_else(|| "short \\u escape".to_string())?;
        self.i += 4;
        let s = std::str::from_utf8(text).map_err(|e| e.to_string())?;
        u32::from_str_radix(s, 16).map_err(|_| format!("bad \\u escape `{}`", s))
    }
}

fn parse_json(s: &str) -> Result<Json, String> {
    let mut p = Parser {
        b: s.as_bytes(),
        i: 0,
    };
    let v = p.value()?;
    p.skip_ws();
    if p.i != p.b.len() {
        return Err(format!("trailing data at byte {}", p.i));
    }
    Ok(v)
}

// ---------------------------------------------------------------------------
// A small LSP client driving the real binary.
// ---------------------------------------------------------------------------

struct Client {
    child: Child,
    stdin: Option<ChildStdin>,
    stderr: Option<ChildStderr>,
    rx: Receiver<Json>,
    pending: VecDeque<Json>,
    next_id: i64,
    stderr_text: String,
}

fn spawn(args: &[&str]) -> Client {
    let mut child = Command::new(BIN)
        .arg("lsp")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("cannot start `cantle lsp`");
    let stdin = child.stdin.take().expect("stdin");
    let stdout = child.stdout.take().expect("stdout");
    let stderr = child.stderr.take().expect("stderr");
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        loop {
            let mut length: Option<usize> = None;
            let mut saw_header = false;
            loop {
                let mut line = String::new();
                match reader.read_line(&mut line) {
                    Ok(0) | Err(_) => return,
                    Ok(_) => {}
                }
                let trimmed = line.trim_end_matches(['\r', '\n']);
                if trimmed.is_empty() {
                    break;
                }
                saw_header = true;
                if let Some((k, v)) = trimmed.split_once(':') {
                    if k.trim().eq_ignore_ascii_case("content-length") {
                        length = v.trim().parse::<usize>().ok();
                    }
                }
            }
            let Some(len) = length else {
                if !saw_header {
                    return;
                }
                continue;
            };
            let mut buf = vec![0u8; len];
            if reader.read_exact(&mut buf).is_err() {
                return;
            }
            let text = String::from_utf8_lossy(&buf).into_owned();
            match parse_json(&text) {
                Ok(j) => {
                    if tx.send(j).is_err() {
                        return;
                    }
                }
                Err(_) => return,
            }
        }
    });
    Client {
        child,
        stdin: Some(stdin),
        stderr: Some(stderr),
        rx,
        pending: VecDeque::new(),
        next_id: 0,
        stderr_text: String::new(),
    }
}

impl Client {
    fn frame_raw(&mut self, raw_frame: &str) {
        let stdin = self.stdin.as_mut().expect("server stdin is closed");
        stdin
            .write_all(raw_frame.as_bytes())
            .expect("cannot write to server stdin");
        stdin.flush().expect("cannot flush server stdin");
    }

    fn send(&mut self, msg: &Json) {
        let body = msg.render();
        self.frame_raw(&format!("Content-Length: {}\r\n\r\n{}", body.len(), body));
    }

    fn request(&mut self, method: &str, params: Json) -> i64 {
        self.next_id += 1;
        let id = self.next_id;
        self.send(&jobj(vec![
            ("jsonrpc", jstr("2.0")),
            ("id", jnum(id)),
            ("method", jstr(method)),
            ("params", params),
        ]));
        id
    }

    fn notify(&mut self, method: &str, params: Json) {
        self.send(&jobj(vec![
            ("jsonrpc", jstr("2.0")),
            ("method", jstr(method)),
            ("params", params),
        ]));
    }

    fn recv(&mut self) -> Json {
        if let Some(m) = self.pending.pop_front() {
            return m;
        }
        match self.rx.recv_timeout(WAIT) {
            Ok(m) => m,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                let _ = self.child.kill();
                panic!("timed out waiting for a message from `cantle lsp`");
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                panic!("`cantle lsp` closed its stdout before replying")
            }
        }
    }

    fn response(&mut self, id: i64) -> Json {
        let mut stash = VecDeque::new();
        let mut found = None;
        for _ in 0..128 {
            let m = self.recv();
            if m.get("id").and_then(Json::as_i64) == Some(id) {
                found = Some(m);
                break;
            }
            stash.push_back(m);
        }
        while let Some(m) = stash.pop_back() {
            self.pending.push_front(m);
        }
        found.unwrap_or_else(|| panic!("no response with id {}", id))
    }

    fn notification(&mut self, method: &str) -> Json {
        let mut stash = VecDeque::new();
        let mut found = None;
        for _ in 0..128 {
            let m = self.recv();
            if m.get("id").is_none() && m.get("method").and_then(Json::as_str) == Some(method) {
                found = Some(m);
                break;
            }
            stash.push_back(m);
        }
        while let Some(m) = stash.pop_back() {
            self.pending.push_front(m);
        }
        found.unwrap_or_else(|| panic!("no `{}` notification", method))
    }

    fn call(&mut self, method: &str, params: Json) -> Json {
        let id = self.request(method, params);
        self.response(id)
    }

    fn initialize(&mut self) -> Json {
        let r = self.call(
            "initialize",
            jobj(vec![
                ("processId", Json::Null),
                ("rootUri", Json::Null),
                ("capabilities", jobj(vec![])),
            ]),
        );
        let result = r
            .get("result")
            .cloned()
            .unwrap_or_else(|| panic!("initialize failed: {}", r.render()));
        self.notify("initialized", jobj(vec![]));
        result
    }

    fn diagnostics(&mut self) -> Json {
        self.notification("textDocument/publishDiagnostics")
            .get("params")
            .cloned()
            .expect("publishDiagnostics params")
    }

    fn did_open(&mut self, uri: &str, text: &str) -> Json {
        self.notify(
            "textDocument/didOpen",
            jobj(vec![(
                "textDocument",
                jobj(vec![
                    ("uri", jstr(uri)),
                    ("languageId", jstr("cantle")),
                    ("version", jnum(1)),
                    ("text", jstr(text)),
                ]),
            )]),
        );
        self.diagnostics()
    }

    fn did_change(&mut self, uri: &str, version: i64, text: &str) -> Json {
        self.notify(
            "textDocument/didChange",
            jobj(vec![
                (
                    "textDocument",
                    jobj(vec![("uri", jstr(uri)), ("version", jnum(version))]),
                ),
                ("contentChanges", jarr(vec![jobj(vec![("text", jstr(text))])])),
            ]),
        );
        self.diagnostics()
    }

    fn did_change_range(
        &mut self,
        uri: &str,
        version: i64,
        start: (i64, i64),
        end: (i64, i64),
        text: &str,
    ) -> Json {
        let pos = |(line, character): (i64, i64)| {
            jobj(vec![("line", jnum(line)), ("character", jnum(character))])
        };
        self.notify(
            "textDocument/didChange",
            jobj(vec![
                (
                    "textDocument",
                    jobj(vec![("uri", jstr(uri)), ("version", jnum(version))]),
                ),
                (
                    "contentChanges",
                    jarr(vec![jobj(vec![
                        ("range", jobj(vec![("start", pos(start)), ("end", pos(end))])),
                        ("text", jstr(text)),
                    ])]),
                ),
            ]),
        );
        self.diagnostics()
    }

    fn hover(&mut self, uri: &str, line: i64, character: i64) -> Json {
        let r = self.call("textDocument/hover", position_params(uri, line, character));
        r.get("result").cloned().unwrap_or(Json::Null)
    }

    fn hover_text(&mut self, uri: &str, line: i64, character: i64) -> String {
        let res = self.hover(uri, line, character);
        assert!(
            !res.is_null(),
            "expected hover documentation at {}:{}",
            line,
            character
        );
        res.get("contents")
            .and_then(|c| c.get("value"))
            .and_then(Json::as_str)
            .unwrap_or_else(|| panic!("hover without markdown contents: {}", res.render()))
            .to_string()
    }

    fn completion_labels(&mut self, uri: &str, line: i64, character: i64) -> Vec<String> {
        let r = self.call(
            "textDocument/completion",
            position_params(uri, line, character),
        );
        let res = r
            .get("result")
            .cloned()
            .unwrap_or_else(|| panic!("completion failed: {}", r.render()));
        let items: Vec<Json> = match res.get("items").and_then(Json::as_arr) {
            Some(items) => items.to_vec(),
            None => res.as_arr().map(|a| a.to_vec()).unwrap_or_default(),
        };
        items
            .iter()
            .filter_map(|i| i.get("label").and_then(Json::as_str).map(str::to_string))
            .collect()
    }

    fn definition(&mut self, uri: &str, line: i64, character: i64) -> Json {
        let r = self.call(
            "textDocument/definition",
            position_params(uri, line, character),
        );
        r.get("result").cloned().unwrap_or(Json::Null)
    }

    fn symbols(&mut self, uri: &str) -> Json {
        let r = self.call(
            "textDocument/documentSymbol",
            jobj(vec![("textDocument", jobj(vec![("uri", jstr(uri))]))]),
        );
        r.get("result").cloned().unwrap_or(Json::Null)
    }

    fn format(&mut self, uri: &str) -> Json {
        let r = self.call(
            "textDocument/formatting",
            jobj(vec![
                ("textDocument", jobj(vec![("uri", jstr(uri))])),
                (
                    "options",
                    jobj(vec![("tabSize", jnum(4)), ("insertSpaces", Json::Bool(true))]),
                ),
            ]),
        );
        r.get("result").cloned().unwrap_or(Json::Null)
    }

    fn shutdown(&mut self) {
        let r = self.call("shutdown", Json::Null);
        assert!(
            r.get("result").map(|v| v.is_null()).unwrap_or(false),
            "shutdown must return null: {}",
            r.render()
        );
    }

    fn wait_exit(&mut self) -> i32 {
        self.stdin.take();
        let deadline = Instant::now() + WAIT;
        let code = loop {
            match self.child.try_wait().expect("try_wait") {
                Some(status) => break status.code().unwrap_or(-1),
                None => {
                    if Instant::now() > deadline {
                        let _ = self.child.kill();
                        panic!("`cantle lsp` did not exit");
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
        };
        if let Some(mut e) = self.stderr.take() {
            let mut buf = String::new();
            let _ = e.read_to_string(&mut buf);
            self.stderr_text = buf;
        }
        code
    }

    /// Shuts the server down the polite way and returns its exit code.
    fn finish(mut self) -> i32 {
        self.shutdown();
        self.notify("exit", Json::Null);
        let code = self.wait_exit();
        assert_eq!(
            self.stderr_text, "",
            "`cantle lsp` wrote to stderr during a normal session"
        );
        code
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

fn position_params(uri: &str, line: i64, character: i64) -> Json {
    jobj(vec![
        ("textDocument", jobj(vec![("uri", jstr(uri))])),
        (
            "position",
            jobj(vec![("line", jnum(line)), ("character", jnum(character))]),
        ),
    ])
}

/// A diagnostic as (severity, code, source, message, start line, start character).
fn diagnostics_of(params: &Json) -> Vec<(i64, String, String, String, i64, i64)> {
    let arr = params
        .get("diagnostics")
        .and_then(Json::as_arr)
        .unwrap_or_else(|| panic!("publishDiagnostics without diagnostics: {}", params.render()));
    arr.iter()
        .map(|d| {
            let start = d
                .get("range")
                .and_then(|r| r.get("start"))
                .cloned()
                .unwrap_or(Json::Null);
            (
                d.get("severity").and_then(Json::as_i64).unwrap_or(0),
                d.get("code")
                    .and_then(Json::as_str)
                    .unwrap_or("")
                    .to_string(),
                d.get("source")
                    .and_then(Json::as_str)
                    .unwrap_or("")
                    .to_string(),
                d.get("message")
                    .and_then(Json::as_str)
                    .unwrap_or("")
                    .to_string(),
                start.get("line").and_then(Json::as_i64).unwrap_or(-1),
                start.get("character").and_then(Json::as_i64).unwrap_or(-1),
            )
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Documents used by the tests.
// ---------------------------------------------------------------------------

const CLEAN: &str = "fn main() -> Int {\n    1\n}\n";
const BROKEN_TYPE: &str = "fn main() -> Int {\n    missing\n}\n";
const BROKEN_SYNTAX: &str = "fn main( {\n";

const HOVER_DOC: &str = "/// Adds two numbers.\n@must_use\npub fn add(a: Int, b: Int) -> Int {\n    a + b\n}\n\npub fn alloc_free(x: Int) -> Int with io {\n    let y: Int = x + 1\n    y\n}\n\npub fn show(x: Int) with io {\n    println(x)\n}\n";

const DECLS: &str = "/// Adds two numbers.\n@must_use\npub fn add(a: Int, b: Int) -> Int {\n    a + b\n}\n\n/// A point.\npub struct Point {\n    pub x: Int,\n    pub y: Int,\n}\n\nimpl Point {\n    /// Moves the point.\n    pub fn shift(self, dx: Int) -> Point {\n        Point { x: self.x + dx, y: self.y }\n    }\n}\n\npub enum Shape {\n    Circle(Float),\n    Square(Float),\n}\n\npub interface Named {\n    fn name(self) -> String\n}\n\npub const MAX: Int = 10\npub type Pair = (Int, Int)\nmod util {\n    pub fn helper() -> Int { 1 }\n}\ntest \"add works\" {\n    assert(add(1, 2) == 3)\n}\npub fn demo() -> Int {\n    add(1, 2)\n}\n";

const COMPLETION_DOC: &str = "struct Counter {\n    n: Int,\n}\n\nimpl Counter {\n    fn inc(self) -> Counter {\n        self\n    }\n\n    fn show(self) {\n        let c = self.\n    }\n}\n\nfn demo(name: String, count: Counter) {\n    let a = name.\n    let b = count.\n    let d = Option::\n    let e = List::\n    let f = Counter::\n    let g = \n}\n";

// LSP `SymbolKind` values.
const KIND_MODULE: i64 = 2;
const KIND_NAMESPACE: i64 = 3;
const KIND_METHOD: i64 = 6;
const KIND_FIELD: i64 = 8;
const KIND_ENUM: i64 = 10;
const KIND_INTERFACE: i64 = 11;
const KIND_FUNCTION: i64 = 12;
const KIND_CONSTANT: i64 = 14;
const KIND_ENUM_MEMBER: i64 = 22;
const KIND_STRUCT: i64 = 23;

fn symbol_by_name<'a>(symbols: &'a [Json], name: &str) -> Option<&'a Json> {
    symbols
        .iter()
        .find(|s| s.get("name").and_then(Json::as_str) == Some(name))
}

fn symbol_kind(s: &Json) -> i64 {
    s.get("kind").and_then(Json::as_i64).unwrap_or(0)
}

fn symbol_names(s: &Json) -> Vec<String> {
    s.get("children")
        .and_then(Json::as_arr)
        .map(|kids| {
            kids.iter()
                .filter_map(|k| k.get("name").and_then(Json::as_str).map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn start_of(node: &Json, key: &str) -> (i64, i64) {
    let start = node
        .get(key)
        .and_then(|r| r.get("start"))
        .unwrap_or_else(|| panic!("no `{}` range in {}", key, node.render()));
    (
        start.get("line").and_then(Json::as_i64).unwrap_or(-1),
        start.get("character").and_then(Json::as_i64).unwrap_or(-1),
    )
}

fn end_of(node: &Json, key: &str) -> (i64, i64) {
    let end = node
        .get(key)
        .and_then(|r| r.get("end"))
        .unwrap_or_else(|| panic!("no `{}` range in {}", key, node.render()));
    (
        end.get("line").and_then(Json::as_i64).unwrap_or(-1),
        end.get("character").and_then(Json::as_i64).unwrap_or(-1),
    )
}

// ---------------------------------------------------------------------------
// Protocol tests.
// ---------------------------------------------------------------------------

#[test]
fn initialize_reports_the_supported_capabilities() {
    let mut c = spawn(&[]);
    let result = c.initialize();
    let caps = result.get("capabilities").expect("capabilities");
    let sync = caps.get("textDocumentSync").expect("textDocumentSync");
    match sync {
        // Full document sync: `change: 1`, with open/close and save events.
        Json::Obj(_) => {
            assert_eq!(sync.get("openClose"), Some(&Json::Bool(true)));
            assert_eq!(sync.get("change").and_then(Json::as_i64), Some(1));
            assert!(sync.get("save").is_some(), "save notifications must be announced");
        }
        Json::Num(n) => assert_eq!(*n as i64, 1, "expected full document sync"),
        other => panic!("unexpected textDocumentSync: {:?}", other),
    }
    for key in [
        "hoverProvider",
        "documentSymbolProvider",
        "definitionProvider",
        "documentFormattingProvider",
    ] {
        assert_eq!(caps.get(key), Some(&Json::Bool(true)), "capability {}", key);
    }
    let completion = caps.get("completionProvider").expect("completionProvider");
    let triggers: Vec<&str> = completion
        .get("triggerCharacters")
        .and_then(Json::as_arr)
        .expect("triggerCharacters")
        .iter()
        .filter_map(Json::as_str)
        .collect();
    assert_eq!(triggers, vec![".", ":"]);
    let info = result.get("serverInfo").expect("serverInfo");
    assert_eq!(info.get("name").and_then(Json::as_str), Some("cantle-lsp"));
    assert!(info.get("version").and_then(Json::as_str).is_some());
    assert_eq!(c.finish(), 0);
}

#[test]
fn headers_are_case_insensitive_and_extra_headers_are_tolerated() {
    let mut c = spawn(&["--stdio"]);
    let body = jobj(vec![
        ("jsonrpc", jstr("2.0")),
        ("id", jnum(1)),
        ("method", jstr("initialize")),
        (
            "params",
            jobj(vec![("processId", Json::Null), ("capabilities", jobj(vec![]))]),
        ),
    ])
    .render();
    c.frame_raw(&format!(
        "content-length: {}\r\nContent-Type: application/vscode-jsonrpc; charset=utf-8\r\nX-Extra: yes\r\n\r\n{}",
        body.len(),
        body
    ));
    let m = c.recv();
    assert_eq!(m.get("id").and_then(Json::as_i64), Some(1));
    assert!(m
        .get("result")
        .and_then(|r| r.get("capabilities"))
        .is_some());
    c.notify("initialized", jobj(vec![]));
    c.shutdown();
    c.notify("exit", Json::Null);
    assert_eq!(c.wait_exit(), 0);
}

#[test]
fn malformed_json_returns_a_parse_error_and_the_server_keeps_running() {
    let mut c = spawn(&[]);
    c.initialize();
    c.frame_raw("Content-Length: 9\r\n\r\n{not json");
    let err = c.recv();
    assert_eq!(
        err.get("error").and_then(|e| e.get("code")).and_then(Json::as_i64),
        Some(-32700),
        "message: {}",
        err.render()
    );
    assert_eq!(err.get("id"), Some(&Json::Null));
    assert!(err.get("result").is_none());
    assert_eq!(c.finish(), 0);
}

#[test]
fn non_object_requests_are_rejected_as_invalid_requests() {
    let mut c = spawn(&[]);
    c.initialize();
    c.frame_raw("Content-Length: 7\r\n\r\n[1,2,3]");
    let err = c.recv();
    assert_eq!(
        err.get("error").and_then(|e| e.get("code")).and_then(Json::as_i64),
        Some(-32600),
        "message: {}",
        err.render()
    );
    assert_eq!(c.finish(), 0);
}

#[test]
fn unknown_requests_return_method_not_found() {
    let mut c = spawn(&[]);
    c.initialize();
    let id = c.request(
        "textDocument/rename",
        jobj(vec![
            ("textDocument", jobj(vec![("uri", jstr("file:///tmp/x.cnt"))])),
            ("newName", jstr("other")),
        ]),
    );
    let r = c.response(id);
    let err = r.get("error").unwrap_or_else(|| panic!("no error: {}", r.render()));
    assert_eq!(err.get("code").and_then(Json::as_i64), Some(-32601));
    let message = err.get("message").and_then(Json::as_str).unwrap_or("");
    assert!(
        message.contains("textDocument/rename"),
        "message: {}",
        message
    );
    assert!(r.get("result").is_none());
    assert_eq!(c.finish(), 0);
}

#[test]
fn unknown_notifications_are_ignored() {
    let mut c = spawn(&[]);
    c.initialize();
    let uri = "file:///tmp/cantle-lsp-unknown-notification.cnt";
    let d = c.did_open(uri, CLEAN);
    assert_eq!(diagnostics_of(&d).len(), 0);
    c.notify(
        "workspace/didChangeConfiguration",
        jobj(vec![("settings", jobj(vec![]))]),
    );
    c.notify("$/cancelRequest", jobj(vec![("id", jnum(999))]));
    let id = c.request("shutdown", Json::Null);
    let m = c.recv();
    assert_eq!(
        m.get("id").and_then(Json::as_i64),
        Some(id),
        "unexpected message: {}",
        m.render()
    );
    assert!(m.get("result").map(|v| v.is_null()).unwrap_or(false));
    c.notify("exit", Json::Null);
    assert_eq!(c.wait_exit(), 0);
}

#[test]
fn exit_without_shutdown_reports_code_one() {
    let mut c = spawn(&[]);
    c.initialize();
    c.notify("exit", Json::Null);
    assert_eq!(c.wait_exit(), 1);
}

#[test]
fn closing_stdin_ends_the_server_cleanly() {
    let mut c = spawn(&[]);
    c.initialize();
    assert_eq!(c.wait_exit(), 0);
}

// ---------------------------------------------------------------------------
// Diagnostics.
// ---------------------------------------------------------------------------

#[test]
fn clean_documents_publish_an_empty_diagnostic_list() {
    let mut c = spawn(&[]);
    c.initialize();
    let uri = "file:///tmp/cantle-lsp-clean.cnt";
    let d = c.did_open(uri, CLEAN);
    assert_eq!(d.get("uri").and_then(Json::as_str), Some(uri));
    assert_eq!(d.get("version").and_then(Json::as_i64), Some(1));
    assert_eq!(diagnostics_of(&d).len(), 0);
    assert_eq!(c.finish(), 0);
}

#[test]
fn type_errors_are_published_as_errors() {
    let mut c = spawn(&[]);
    c.initialize();
    let uri = "file:///tmp/cantle-lsp-type-error.cnt";
    let d = c.did_open(uri, BROKEN_TYPE);
    assert_eq!(d.get("version").and_then(Json::as_i64), Some(1));
    let diags = diagnostics_of(&d);
    assert_eq!(diags.len(), 1, "diagnostics: {:?}", diags);
    let (severity, code, source, message, line, character) = diags[0].clone();
    assert_eq!(severity, 1);
    assert_eq!(code, "T0101");
    assert_eq!(source, "cantle");
    assert_eq!(message, "undefined variable `missing`");
    assert_eq!((line, character), (1, 4));
    assert_eq!(c.finish(), 0);
}

#[test]
fn syntax_errors_are_published_with_error_codes() {
    let mut c = spawn(&[]);
    c.initialize();
    let uri = "file:///tmp/cantle-lsp-syntax-error.cnt";
    let d = c.did_open(uri, BROKEN_SYNTAX);
    let diags = diagnostics_of(&d);
    assert!(!diags.is_empty(), "expected syntax diagnostics");
    for (severity, code, source, message, line, _character) in &diags {
        assert_eq!(*severity, 1);
        assert_eq!(source, "cantle");
        assert!(code.starts_with('E'), "code: {}", code);
        assert!(!message.is_empty());
        assert!(*line <= 1, "diagnostic outside the document: line {}", line);
    }
    assert!(
        diags.iter().any(|d| d.4 == 0),
        "expected at least one diagnostic on the first line: {:?}",
        diags
    );
    assert_eq!(c.finish(), 0);
}

#[test]
fn full_changes_replace_and_clear_diagnostics() {
    let mut c = spawn(&[]);
    c.initialize();
    let uri = "file:///tmp/cantle-lsp-change.cnt";
    let d = c.did_open(uri, BROKEN_TYPE);
    assert_eq!(diagnostics_of(&d).len(), 1);
    let fixed = c.did_change(uri, 2, CLEAN);
    assert_eq!(fixed.get("version").and_then(Json::as_i64), Some(2));
    assert_eq!(diagnostics_of(&fixed).len(), 0);
    let broken = c.did_change(uri, 3, BROKEN_TYPE);
    assert_eq!(broken.get("version").and_then(Json::as_i64), Some(3));
    assert_eq!(diagnostics_of(&broken).len(), 1);
    assert_eq!(c.finish(), 0);
}

#[test]
fn incremental_changes_update_diagnostics() {
    let mut c = spawn(&[]);
    c.initialize();
    let uri = "file:///tmp/cantle-lsp-incremental.cnt";
    let doc = "fn main() {\n    let x: Int = 1\n    println(x)\n}\n";
    let d = c.did_open(uri, doc);
    assert_eq!(diagnostics_of(&d).len(), 0);
    // Replace the `1` on line 1 with `missing`.
    let d = c.did_change_range(uri, 2, (1, 17), (1, 18), "missing");
    assert_eq!(d.get("version").and_then(Json::as_i64), Some(2));
    let diags = diagnostics_of(&d);
    assert_eq!(diags.len(), 1, "diagnostics: {:?}", diags);
    let (severity, code, source, message, line, character) = diags[0].clone();
    assert_eq!(severity, 1);
    assert_eq!(code, "T0101");
    assert_eq!(source, "cantle");
    assert_eq!(message, "undefined variable `missing`");
    assert_eq!((line, character), (1, 17));
    // Put the number back.
    let d = c.did_change_range(uri, 3, (1, 17), (1, 24), "1");
    assert_eq!(diagnostics_of(&d).len(), 0);
    assert_eq!(c.finish(), 0);
}

#[test]
fn did_save_republishes_and_did_close_clears_diagnostics() {
    let mut c = spawn(&[]);
    c.initialize();
    let uri = "file:///tmp/cantle-lsp-close.cnt";
    c.did_open(uri, BROKEN_TYPE);
    c.notify(
        "textDocument/didSave",
        jobj(vec![("textDocument", jobj(vec![("uri", jstr(uri))]))]),
    );
    let saved = c.diagnostics();
    assert_eq!(saved.get("version").and_then(Json::as_i64), Some(1));
    assert_eq!(diagnostics_of(&saved).len(), 1);
    c.notify(
        "textDocument/didClose",
        jobj(vec![("textDocument", jobj(vec![("uri", jstr(uri))]))]),
    );
    let closed = c.diagnostics();
    assert_eq!(closed.get("uri").and_then(Json::as_str), Some(uri));
    assert_eq!(diagnostics_of(&closed).len(), 0);
    assert!(closed.get("version").is_none(), "closed doc has no version");
    // A closed document is unknown to the server.
    assert!(c.symbols(uri).is_null());
    assert!(c.hover(uri, 1, 4).is_null());
    assert_eq!(c.finish(), 0);
}

// ---------------------------------------------------------------------------
// Hover.
// ---------------------------------------------------------------------------

#[test]
fn hover_documents_keywords_attributes_effects_builtins_and_symbols() {
    let mut c = spawn(&[]);
    c.initialize();
    let uri = "file:///tmp/cantle-lsp-hover.cnt";
    c.did_open(uri, HOVER_DOC);

    let attr = c.hover_text(uri, 1, 3);
    assert!(attr.starts_with("```cantle\n@must_use\n```"), "hover: {}", attr);
    assert!(attr.contains("Warns when the return value"), "hover: {}", attr);

    let kw = c.hover_text(uri, 2, 4);
    assert!(kw.contains("Declares a function"), "hover: {}", kw);

    let pub_kw = c.hover_text(uri, 2, 0);
    assert!(
        pub_kw.contains("Marks an item as visible outside its module"),
        "hover: {}",
        pub_kw
    );

    let func = c.hover_text(uri, 2, 8);
    assert!(func.contains("fn add(a: Int, b: Int) -> Int"), "hover: {}", func);
    assert!(func.contains("Adds two numbers"), "hover: {}", func);

    let effect = c.hover_text(uri, 6, 38);
    assert!(effect.contains("with io"), "hover: {}", effect);
    assert!(effect.contains("Performs input/output"), "hover: {}", effect);

    let builtin = c.hover_text(uri, 12, 6);
    assert!(builtin.contains("println("), "hover: {}", builtin);
    assert!(
        builtin.contains("Built-in function from the Cantle standard library"),
        "hover: {}",
        builtin
    );

    let ty = c.hover_text(uri, 7, 11);
    assert!(ty.contains("The default signed integer"), "hover: {}", ty);

    let local_decl = c.hover_text(uri, 7, 8);
    assert!(local_decl.contains("let y: Int"), "hover: {}", local_decl);
    assert!(local_decl.contains("Local binding"), "hover: {}", local_decl);

    let local_use = c.hover_text(uri, 8, 4);
    assert!(local_use.contains("let y: Int"), "hover: {}", local_use);

    // A parameter, both at its declaration and where it is used.
    let param_decl = c.hover_text(uri, 2, 11);
    assert!(param_decl.contains("a: Int"), "hover: {}", param_decl);
    assert!(param_decl.contains("Parameter of `add`"), "hover: {}", param_decl);
    let param_use = c.hover_text(uri, 3, 4);
    assert!(param_use.contains("a: Int"), "hover: {}", param_use);
    assert!(param_use.contains("Parameter of `add`"), "hover: {}", param_use);
    let other_param = c.hover_text(uri, 3, 8);
    assert!(other_param.contains("b: Int"), "hover: {}", other_param);
    let param_x = c.hover_text(uri, 7, 17);
    assert!(param_x.contains("x: Int"), "hover: {}", param_x);
    assert!(
        param_x.contains("Parameter of `alloc_free`"),
        "hover: {}",
        param_x
    );

    // Nothing useful to say about comments, blank lines and unknown names.
    assert!(c.hover(uri, 0, 5).is_null(), "hover on a comment must be null");
    assert!(c.hover(uri, 5, 0).is_null(), "hover on a blank line must be null");
    assert!(c.hover(uri, 99, 0).is_null(), "hover past the end must be null");

    assert_eq!(c.finish(), 0);
}

#[test]
fn positions_are_counted_in_utf16_code_units() {
    let mut c = spawn(&[]);
    c.initialize();
    let uri = "file:///tmp/cantle-lsp-utf16.cnt";
    let doc = "/* \u{1F600} */ fn add(a: Int) -> Int { a }\n";
    c.did_open(uri, doc);
    // `/* ` is 3 units, the emoji is 2 units (4 bytes), ` */ ` is 4 units.
    let fn_col = "/* \u{1F600} */ ".encode_utf16().count() as i64;
    let add_col = fn_col + 3;
    let kw = c.hover_text(uri, 0, fn_col);
    assert!(kw.contains("Declares a function"), "hover: {}", kw);
    let res = c.hover(uri, 0, add_col);
    let text = res
        .get("contents")
        .and_then(|c| c.get("value"))
        .and_then(Json::as_str)
        .unwrap_or("");
    assert!(text.contains("fn add(a: Int) -> Int"), "hover: {}", text);
    assert_eq!(
        start_of(&res, "range"),
        (0, add_col),
        "the returned range must use UTF-16 columns: {}",
        res.render()
    );
    assert_eq!(end_of(&res, "range"), (0, add_col + 3));
    assert_eq!(c.finish(), 0);
}

// ---------------------------------------------------------------------------
// Completion.
// ---------------------------------------------------------------------------

#[test]
fn completion_lists_keywords_types_and_document_symbols() {
    let mut c = spawn(&[]);
    c.initialize();
    let uri = "file:///tmp/cantle-lsp-completion.cnt";
    c.did_open(uri, COMPLETION_DOC);
    let labels = c.completion_labels(uri, 20, 12);
    for expected in [
        "fn", "let", "struct", "enum", "interface", "impl", "pub", "match", "Counter", "demo",
        "inc", "Tensor", "Option", "Int", "String", "List",
    ] {
        assert!(
            labels.iter().any(|l| l == expected),
            "completion is missing `{}`: {:?}",
            expected,
            labels
        );
    }
    assert!(labels.len() > 40, "expected a rich list, got {}", labels.len());
    assert_eq!(c.finish(), 0);
}

#[test]
fn completion_after_a_dot_lists_methods_of_the_receiver_type() {
    let mut c = spawn(&[]);
    c.initialize();
    let uri = "file:///tmp/cantle-lsp-members.cnt";
    c.did_open(uri, COMPLETION_DOC);

    // `name: String`
    let string_methods = c.completion_labels(uri, 15, 17);
    assert!(string_methods.iter().any(|l| l == "trim"), "{:?}", string_methods);
    assert!(string_methods.iter().any(|l| l == "clone"), "{:?}", string_methods);
    assert!(string_methods.iter().any(|l| l == "len"), "{:?}", string_methods);
    assert!(
        !string_methods.iter().any(|l| l == "push"),
        "String has no `push`: {:?}",
        string_methods
    );

    // `count: Counter` picks up the methods of `impl Counter`.
    let counter_methods = c.completion_labels(uri, 16, 18);
    assert!(counter_methods.iter().any(|l| l == "inc"), "{:?}", counter_methods);
    assert!(counter_methods.iter().any(|l| l == "show"), "{:?}", counter_methods);
    assert!(
        !counter_methods.iter().any(|l| l == "trim"),
        "Counter is not a String: {:?}",
        counter_methods
    );

    // `self.` inside `impl Counter`.
    let self_methods = c.completion_labels(uri, 10, 21);
    assert!(self_methods.iter().any(|l| l == "inc"), "{:?}", self_methods);
    assert!(self_methods.iter().any(|l| l == "show"), "{:?}", self_methods);

    assert_eq!(c.finish(), 0);
}

#[test]
fn completion_after_a_path_separator_lists_associated_items() {
    let mut c = spawn(&[]);
    c.initialize();
    let uri = "file:///tmp/cantle-lsp-assoc.cnt";
    c.did_open(uri, COMPLETION_DOC);

    let option = c.completion_labels(uri, 17, 20);
    assert_eq!(option, vec!["Some".to_string(), "None".to_string()]);

    let list = c.completion_labels(uri, 18, 18);
    for expected in ["new", "filled", "from"] {
        assert!(list.iter().any(|l| l == expected), "{:?}", list);
    }

    let counter = c.completion_labels(uri, 19, 21);
    assert!(counter.iter().any(|l| l == "inc"), "{:?}", counter);
    assert!(counter.iter().any(|l| l == "show"), "{:?}", counter);

    assert_eq!(c.finish(), 0);
}

#[test]
fn completion_after_at_lists_attributes() {
    let mut c = spawn(&[]);
    c.initialize();
    let uri = "file:///tmp/cantle-lsp-attributes.cnt";
    c.did_open(uri, "fn demo() {\n    @\n}\n");
    let labels = c.completion_labels(uri, 1, 5);
    for expected in ["@must_use", "@noalloc", "@derive", "@fmt", "@deprecated"] {
        assert!(
            labels.iter().any(|l| l == expected),
            "completion is missing `{}`: {:?}",
            expected,
            labels
        );
    }
    assert_eq!(c.finish(), 0);
}

// ---------------------------------------------------------------------------
// Document symbols and definitions.
// ---------------------------------------------------------------------------

#[test]
fn document_symbols_describe_the_declarations_of_a_file() {
    let mut c = spawn(&[]);
    c.initialize();
    let uri = "file:///tmp/cantle-lsp-symbols.cnt";
    c.did_open(uri, DECLS);
    let res = c.symbols(uri);
    let symbols = res
        .as_arr()
        .unwrap_or_else(|| panic!("documentSymbol must return an array: {}", res.render()));
    let names: Vec<&str> = symbols
        .iter()
        .filter_map(|s| s.get("name").and_then(Json::as_str))
        .collect();
    assert_eq!(
        names,
        vec![
            "add",
            "Point",
            "impl Point",
            "Shape",
            "Named",
            "MAX",
            "Pair",
            "util",
            "add works",
            "demo"
        ],
        "symbols: {:?}",
        names
    );

    let add = symbol_by_name(symbols, "add").expect("add symbol");
    assert_eq!(symbol_kind(add), KIND_FUNCTION);
    assert_eq!(
        add.get("detail").and_then(Json::as_str),
        Some("fn add(a: Int, b: Int) -> Int")
    );
    assert_eq!(start_of(add, "selectionRange"), (2, 7));
    assert_eq!(end_of(add, "selectionRange"), (2, 10));
    assert_eq!(start_of(add, "range"), (1, 0), "the doc attribute belongs to the item");
    assert_eq!(end_of(add, "range"), (4, 1));

    let point = symbol_by_name(symbols, "Point").expect("Point symbol");
    assert_eq!(symbol_kind(point), KIND_STRUCT);
    assert_eq!(start_of(point, "selectionRange"), (7, 11));
    let fields = point.get("children").and_then(Json::as_arr).expect("Point fields");
    assert_eq!(symbol_names(point), vec!["x", "y"]);
    assert_eq!(symbol_kind(&fields[0]), KIND_FIELD);
    assert_eq!(start_of(&fields[0], "selectionRange"), (8, 8));

    let impl_point = symbol_by_name(symbols, "impl Point").expect("impl symbol");
    assert_eq!(symbol_kind(impl_point), KIND_NAMESPACE);
    assert_eq!(symbol_names(impl_point), vec!["shift"]);
    let shift = &impl_point
        .get("children")
        .and_then(Json::as_arr)
        .expect("impl children")[0];
    assert_eq!(symbol_kind(shift), KIND_METHOD);
    assert_eq!(start_of(shift, "selectionRange"), (14, 11));

    let shape = symbol_by_name(symbols, "Shape").expect("Shape symbol");
    assert_eq!(symbol_kind(shape), KIND_ENUM);
    assert_eq!(symbol_names(shape), vec!["Circle", "Square"]);
    let variants = shape.get("children").and_then(Json::as_arr).expect("variants");
    assert_eq!(symbol_kind(&variants[0]), KIND_ENUM_MEMBER);

    let named = symbol_by_name(symbols, "Named").expect("Named symbol");
    assert_eq!(symbol_kind(named), KIND_INTERFACE);
    assert_eq!(symbol_names(named), vec!["name"]);

    let max = symbol_by_name(symbols, "MAX").expect("MAX symbol");
    assert_eq!(symbol_kind(max), KIND_CONSTANT);
    assert_eq!(start_of(max, "selectionRange"), (28, 10));

    let util = symbol_by_name(symbols, "util").expect("util symbol");
    assert_eq!(symbol_kind(util), KIND_MODULE);
    assert_eq!(symbol_names(util), vec!["helper"]);

    let test = symbol_by_name(symbols, "add works").expect("test symbol");
    assert_eq!(symbol_kind(test), KIND_FUNCTION);
    assert_eq!(start_of(test, "selectionRange"), (33, 5));

    let demo = symbol_by_name(symbols, "demo").expect("demo symbol");
    assert_eq!(symbol_kind(demo), KIND_FUNCTION);

    // An unopened document has no symbols.
    assert!(c.symbols("file:///tmp/cantle-lsp-unknown.cnt").is_null());
    assert_eq!(c.finish(), 0);
}

#[test]
fn definition_resolves_declarations_inside_the_same_file() {
    let mut c = spawn(&[]);
    c.initialize();
    let uri = "file:///tmp/cantle-lsp-definition.cnt";
    c.did_open(uri, DECLS);

    // `add(1, 2)` inside `demo` jumps to the `add` declaration.
    let def = c.definition(uri, 37, 6);
    assert_eq!(def.get("uri").and_then(Json::as_str), Some(uri));
    assert_eq!(start_of(&def, "range"), (2, 7));
    assert_eq!(end_of(&def, "range"), (2, 10));

    // `Point` in the body of `shift` jumps to the struct.
    let def = c.definition(uri, 15, 10);
    assert_eq!(start_of(&def, "range"), (7, 11));
    assert_eq!(end_of(&def, "range"), (7, 16));

    // `MAX` in an expression would jump to the constant; literals and
    // keywords have no definition.
    assert!(c.definition(uri, 37, 12).is_null(), "a literal has no definition");
    assert!(c.definition(uri, 36, 5).is_null(), "a keyword has no definition");
    assert!(c.definition(uri, 0, 5).is_null(), "a comment has no definition");
    assert!(c.definition("file:///tmp/cantle-lsp-unknown.cnt", 0, 0).is_null());
    assert_eq!(c.finish(), 0);
}

// ---------------------------------------------------------------------------
// Formatting.
// ---------------------------------------------------------------------------

#[test]
fn formatting_returns_a_single_edit_for_an_unformatted_document() {
    let mut c = spawn(&[]);
    c.initialize();
    let uri = "file:///tmp/cantle-lsp-format.cnt";
    let messy = "fn main() {\n  let x = 1\n      x\n}\n";
    let tidy = "fn main() {\n    let x = 1\n    x\n}\n";
    c.did_open(uri, messy);
    let res = c.format(uri);
    let edits = res
        .as_arr()
        .unwrap_or_else(|| panic!("formatting must return an array: {}", res.render()));
    assert_eq!(edits.len(), 1, "edits: {}", res.render());
    let edit = &edits[0];
    assert_eq!(edit.get("newText").and_then(Json::as_str), Some(tidy));
    assert_eq!(start_of(edit, "range"), (0, 0));
    assert_eq!(end_of(edit, "range"), (4, 0));

    // An already formatted document needs no edits.
    let uri2 = "file:///tmp/cantle-lsp-format-clean.cnt";
    c.did_open(uri2, tidy);
    let res = c.format(uri2);
    assert_eq!(res, Json::Arr(Vec::new()), "result: {}", res.render());

    // Formatting never changes the document stored by the server.
    let res = c.format(uri);
    assert_eq!(res.as_arr().map(|a| a.len()), Some(1));
    assert!(c.format("file:///tmp/cantle-lsp-unknown.cnt").is_null());
    assert_eq!(c.finish(), 0);
}

// ---------------------------------------------------------------------------
// Command line handling of `cantle lsp`.
// ---------------------------------------------------------------------------

#[test]
fn help_exits_zero() {
    let out = Command::new(BIN)
        .args(["lsp", "--help"])
        .output()
        .expect("cannot run cantle");
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stdout.contains("USAGE"), "help:\n{}", stdout);
    assert!(stdout.contains("cantle lsp"), "help:\n{}", stdout);
    assert!(stdout.contains("Content-Length"), "help:\n{}", stdout);
    assert_eq!(stderr, "");
}

#[test]
fn unknown_options_exit_with_code_two() {
    let out = Command::new(BIN)
        .args(["lsp", "--bogus"])
        .output()
        .expect("cannot run cantle");
    assert_eq!(out.status.code(), Some(2));
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stdout.is_empty(), "stdout: {}", stdout);
    assert!(stderr.contains("unknown option `--bogus`"), "stderr: {}", stderr);
    assert!(stderr.contains("usage:"), "stderr: {}", stderr);
}
