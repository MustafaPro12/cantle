//! `std.py`: the Python bridge.
//!
//! A Cantle program reaches Python — the standard library, installed packages
//! such as NumPy, or project code — through one persistent Python session.
//! The session is a `python3` process that the interpreter starts on first use
//! and keeps alive until the program ends or `py.close()` is called: imports,
//! variables and objects live in Python, and values cross the boundary as
//! JSON-compatible data.
//!
//! | Function | Effect |
//! |---|---|
//! | `py.eval(code)` | Evaluates a Python expression and returns its value |
//! | `py.exec(code)` | Runs Python statements; returns `()` |
//! | `py.import(module)` | Imports a module into the session (`numpy`, `math`, ...) |
//! | `py.call(name, args)` | Calls `name(*args)`; `name` is a Python expression such as `math.sqrt` |
//! | `py.close()` | Ends the session; the next call starts a fresh one |
//!
//! Values: `Int`, `Float`, `Bool`, `String`, `List`, `Map` with `String` keys,
//! `null` and tensors (as nested lists) are converted in both directions.
//! A Python object with a `tolist()` method — NumPy arrays and scalars, for
//! example — is converted through it. Anything else that Python returns is an
//! error that names the Python type: keep such an object in Python and reach
//! it by name, or convert it to a list or a number first.
//!
//! The interpreter is `python3` from `PATH` (then `python`); set
//! `CANTLE_PYTHON` to use a specific executable. Python's `print` output goes
//! to standard error so it cannot corrupt the protocol on standard output. In
//! the browser runtime (`wasm32`) there is no subprocess, so every call reports
//! that the bridge is unavailable.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::rc::Rc;

use cantle_diag::Span;

use crate::error::{EvalResult, Signal};
use crate::interp::Interpreter;
use crate::value::{StructVal, Value};

/// Names of the built-in functions provided by the bridge.
pub const FNS: &[&str] = &[
    "std.py.eval",
    "std.py.exec",
    "std.py.import",
    "std.py.call",
    "std.py.close",
];

/// The `std.py` namespace value bound by `use std.py`: a struct whose fields
/// are the bridge functions, so Cantle code writes `py.eval(...)`,
/// `py.import("math")` and so on (the same shape as `std.ui`).
pub fn namespace() -> Value {
    let fields: Vec<(Rc<str>, Value)> = FNS
        .iter()
        .map(|full| {
            let short = full.strip_prefix("std.py.").unwrap_or(full);
            (Rc::from(short), Value::Builtin(Rc::from(*full)))
        })
        .collect();
    Value::Struct(Rc::new(StructVal {
        name: Rc::from("py"),
        fields,
    }))
}

/// The Python side of the bridge: a line-oriented JSON request/response loop
/// over the process's standard streams.
///
/// `proto` is the real standard output; `sys.stdout` is pointed at standard
/// error so that `print` inside user code cannot corrupt the protocol.
const PY_SCRIPT: &str = r#"
import sys, json, importlib

proto = sys.stdout
sys.stdout = sys.stderr
ns = {"__name__": "__cantle__"}

def _enc(v, depth=0):
    if depth > 64:
        raise TypeError("value is nested too deeply to convert")
    if v is None or isinstance(v, (bool, int, float, str)):
        return v
    if isinstance(v, (list, tuple)):
        return [_enc(x, depth + 1) for x in v]
    if isinstance(v, dict):
        return {str(k): _enc(x, depth + 1) for k, x in v.items()}
    tolist = getattr(v, "tolist", None)
    if callable(tolist):
        # NumPy arrays and scalars (and anything else with a tolist() method)
        # are converted through it: a.ndarray -> nested lists, np.int64 -> int.
        return _enc(tolist(), depth + 1)
    raise TypeError("cannot convert Python " + type(v).__name__ + " to a Cantle value")

def _send(out):
    proto.write(json.dumps(out) + "\n")
    proto.flush()

for line in sys.stdin:
    line = line.strip()
    if not line:
        continue
    try:
        req = json.loads(line)
        op = req.get("op")
        if op == "eval":
            out = {"ok": True, "value": _enc(eval(req["code"], ns))}
        elif op == "exec":
            exec(req["code"], ns)
            out = {"ok": True, "value": None}
        elif op == "import":
            name = req["name"]
            importlib.import_module(name)
            ns[name.split(".")[0]] = importlib.import_module(name.split(".")[0])
            out = {"ok": True, "value": None}
        elif op == "call":
            fn = eval(req["name"], ns)
            out = {"ok": True, "value": _enc(fn(*req.get("args", [])))}
        elif op == "close":
            _send({"ok": True, "value": None})
            break
        else:
            out = {"ok": False, "error": "unknown bridge operation"}
    except BaseException as e:
        out = {"ok": False, "error": type(e).__name__ + ": " + str(e)}
    _send(out)
"#;

/// A live Python session: the child process and the two pipes of the protocol.
pub struct Session {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl Drop for Session {
    fn drop(&mut self) {
        // The Python process is a child of this program only; closing its
        // stdin ends the loop, and kill() makes sure it cannot outlive us.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The outcome of one request: a converted value, or an error raised inside
/// Python (which leaves the session usable).
enum Reply {
    Value(Json),
    PyError(String),
}

impl Session {
    /// Starts a Python process running the bridge loop.
    fn start(span: Span) -> Result<Session, Signal> {
        let candidates: Vec<String> = match std::env::var("CANTLE_PYTHON") {
            Ok(p) if !p.trim().is_empty() => vec![p],
            _ => vec!["python3".to_string(), "python".to_string()],
        };
        let mut last_error = String::new();
        for program in &candidates {
            let spawned = Command::new(program)
                .arg("-u")
                .arg("-c")
                .arg(PY_SCRIPT)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::inherit())
                .spawn();
            match spawned {
                Ok(mut child) => {
                    let stdin = child.stdin.take().expect("piped stdin");
                    let stdout = BufReader::new(child.stdout.take().expect("piped stdout"));
                    return Ok(Session {
                        child,
                        stdin,
                        stdout,
                    });
                }
                Err(e) => last_error = format!("{}: {}", program, e),
            }
        }
        Err(Signal::error(
            format!(
                "`std.py` could not start a Python interpreter ({}); install Python 3 or set CANTLE_PYTHON to its path",
                last_error
            ),
            Some(span),
        ))
    }

    /// Sends one request line and reads the reply line.
    fn request(&mut self, line: &str, span: Span) -> Result<Reply, Signal> {
        if let Err(e) = self
            .stdin
            .write_all(line.as_bytes())
            .and_then(|_| self.stdin.write_all(b"\n"))
            .and_then(|_| self.stdin.flush())
        {
            return Err(Signal::error(
                format!("python bridge: could not send a request to Python: {}", e),
                Some(span),
            ));
        }
        let mut reply = String::new();
        match self.stdout.read_line(&mut reply) {
            Ok(0) => Err(Signal::error(
                "python bridge: the Python process exited before answering (did it call os._exit or crash?)",
                Some(span),
            )),
            Ok(_) => {
                let json = Json::parse(reply.trim()).map_err(|e| {
                    Signal::error(
                        format!("python bridge: malformed reply from Python: {}", e),
                        Some(span),
                    )
                })?;
                let Json::Object(fields) = &json else {
                    return Err(Signal::error(
                        "python bridge: malformed reply from Python: expected an object",
                        Some(span),
                    ));
                };
                let ok = fields
                    .iter()
                    .find(|(k, _)| k == "ok")
                    .map(|(_, v)| matches!(v, Json::Bool(true)))
                    .unwrap_or(false);
                if ok {
                    let value = fields
                        .iter()
                        .find(|(k, _)| k == "value")
                        .map(|(_, v)| v.clone())
                        .unwrap_or(Json::Null);
                    Ok(Reply::Value(value))
                } else {
                    let msg = fields
                        .iter()
                        .find(|(k, _)| k == "error")
                        .and_then(|(_, v)| match v {
                            Json::Str(s) => Some(s.clone()),
                            _ => None,
                        })
                        .unwrap_or_else(|| "unknown Python error".to_string());
                    Ok(Reply::PyError(msg))
                }
            }
            Err(e) => Err(Signal::error(
                format!("python bridge: could not read Python's reply: {}", e),
                Some(span),
            )),
        }
    }
}

/// Dispatches a `std.py.*` call.
pub fn call(interp: &mut Interpreter, name: &str, args: &[Value], span: Span) -> EvalResult {
    if cfg!(target_arch = "wasm32") {
        return Err(Signal::error(
            "`std.py` needs a Python interpreter process, which the browser runtime cannot start",
            Some(span),
        ));
    }
    match name {
        "std.py.eval" => {
            expect_args(name, args, 1, 1, span)?;
            let code = expect_str(name, &args[0], span)?;
            let req = Json::Object(vec![
                ("op".to_string(), Json::Str("eval".to_string())),
                ("code".to_string(), Json::Str(code)),
            ]);
            let value = exchange(interp, &req, span)?;
            from_json(value, span)
        }
        "std.py.exec" => {
            expect_args(name, args, 1, 1, span)?;
            let code = expect_str(name, &args[0], span)?;
            let req = Json::Object(vec![
                ("op".to_string(), Json::Str("exec".to_string())),
                ("code".to_string(), Json::Str(code)),
            ]);
            exchange(interp, &req, span)?;
            Ok(Value::Unit)
        }
        "std.py.import" => {
            expect_args(name, args, 1, 1, span)?;
            let module = expect_str(name, &args[0], span)?;
            let req = Json::Object(vec![
                ("op".to_string(), Json::Str("import".to_string())),
                ("name".to_string(), Json::Str(module)),
            ]);
            exchange(interp, &req, span)?;
            Ok(Value::Unit)
        }
        "std.py.call" => {
            expect_args(name, args, 2, 2, span)?;
            let func = expect_str(name, &args[0], span)?;
            let items = match &args[1] {
                Value::List(items) => items.clone(),
                other => {
                    return Err(Signal::error(
                        format!(
                            "`{}` expects a List of arguments, found `{}`",
                            name,
                            other.type_name()
                        ),
                        Some(span),
                    ))
                }
            };
            let mut json_args = Vec::with_capacity(items.len());
            for item in items.iter() {
                json_args.push(to_json(interp, item, span)?);
            }
            let req = Json::Object(vec![
                ("op".to_string(), Json::Str("call".to_string())),
                ("name".to_string(), Json::Str(func)),
                ("args".to_string(), Json::Array(json_args)),
            ]);
            let value = exchange(interp, &req, span)?;
            from_json(value, span)
        }
        "std.py.close" => {
            expect_args(name, args, 0, 0, span)?;
            if let Some(mut session) = interp.py.take() {
                let _ = session.request(r#"{"op":"close"}"#, span);
            }
            Ok(Value::Unit)
        }
        _ => Err(Signal::error(
            format!("unknown built-in function `{}`", name),
            Some(span),
        )),
    }
}

/// Sends `req` to the session (starting it on first use) and returns the
/// decoded value. A dead session is dropped so the next call starts a new one.
fn exchange(interp: &mut Interpreter, req: &Json, span: Span) -> Result<Json, Signal> {
    let line = req.encode();
    let reply = {
        if interp.py.is_none() {
            interp.py = Some(Session::start(span)?);
        }
        interp.py.as_mut().expect("session").request(&line, span)
    };
    match reply {
        Ok(Reply::Value(value)) => Ok(value),
        Ok(Reply::PyError(msg)) => Err(Signal::error(format!("Python error: {}", msg), Some(span))),
        Err(e) => {
            interp.py = None;
            Err(e)
        }
    }
}

fn expect_args(name: &str, args: &[Value], min: usize, max: usize, span: Span) -> Result<(), Signal> {
    let n = args.len();
    if n < min || n > max {
        let expect = if min == max {
            format!("{}", min)
        } else {
            format!("{} to {}", min, max)
        };
        return Err(Signal::error(
            format!("`{}` expects {} argument(s), got {}", name, expect, n),
            Some(span),
        ));
    }
    Ok(())
}

fn expect_str(name: &str, v: &Value, span: Span) -> Result<String, Signal> {
    match v {
        Value::Str(s) => Ok(s.to_string()),
        other => Err(Signal::error(
            format!(
                "`{}` expects a String argument, found `{}`",
                name,
                other.type_name()
            ),
            Some(span),
        )),
    }
}

/// Converts a Cantle value into the JSON form the bridge sends to Python.
fn to_json(interp: &mut Interpreter, v: &Value, span: Span) -> Result<Json, Signal> {
    match v {
        Value::Unit | Value::Null => Ok(Json::Null),
        Value::Bool(b) => Ok(Json::Bool(*b)),
        Value::Int(i) => Ok(Json::Int(*i)),
        Value::Float(f) => {
            if f.is_finite() {
                Ok(Json::Float(*f))
            } else {
                Err(Signal::error(
                    "cannot pass a non-finite Float (NaN or infinity) to Python: JSON numbers are finite",
                    Some(span),
                ))
            }
        }
        Value::Char(c) => Ok(Json::Str(c.to_string())),
        Value::Str(s) => Ok(Json::Str(s.to_string())),
        Value::List(items) | Value::Tuple(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items.iter() {
                out.push(to_json(interp, item, span)?);
            }
            Ok(Json::Array(out))
        }
        Value::Map(entries) => {
            let mut out = Vec::with_capacity(entries.len());
            for (k, val) in entries.iter() {
                let Value::Str(key) = k else {
                    return Err(Signal::error(
                        format!(
                            "cannot pass a Map with a `{}` key to Python: Python dictionaries from Cantle need String keys",
                            k.type_name()
                        ),
                        Some(span),
                    ));
                };
                out.push((key.to_string(), to_json(interp, val, span)?));
            }
            Ok(Json::Object(out))
        }
        Value::Shared(inner) | Value::Boxed(inner) => to_json(interp, inner, span),
        Value::Native(obj) if crate::native::type_name(obj) == "Tensor" => {
            // Tensors cross as nested lists; zero-copy sharing (DLPack) is not
            // part of the bridge yet.
            let list = crate::tensor::call(interp, "std.tensor.to_list", &[v.clone()], span)?;
            to_json(interp, &list, span)
        }
        other => Err(Signal::error(
            format!(
                "cannot pass a `{}` value to Python: Int, Float, Bool, String, List, Map with String keys, null and tensors cross the bridge",
                other.type_name()
            ),
            Some(span),
        )),
    }
}

/// Converts a JSON reply from Python into a Cantle value.
fn from_json(j: Json, span: Span) -> Result<Value, Signal> {
    Ok(match j {
        Json::Null => Value::Null,
        Json::Bool(b) => Value::Bool(b),
        Json::Int(i) => Value::Int(i),
        Json::Float(f) => Value::Float(f),
        Json::Str(s) => Value::string(s),
        Json::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(from_json(item, span)?);
            }
            Value::List(Rc::new(out))
        }
        Json::Object(fields) => {
            let mut out = Vec::with_capacity(fields.len());
            for (k, v) in fields {
                out.push((Value::string(k), from_json(v, span)?));
            }
            Value::Map(Rc::new(out))
        }
    })
}

/// A JSON value: the data format of the bridge protocol.
#[derive(Clone, Debug, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    /// Encodes the value as one line of JSON.
    fn encode(&self) -> String {
        let mut out = String::new();
        self.write(&mut out);
        out
    }

    fn write(&self, out: &mut String) {
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(true) => out.push_str("true"),
            Json::Bool(false) => out.push_str("false"),
            Json::Int(i) => out.push_str(&i.to_string()),
            Json::Float(f) => {
                // `{:?}` prints the shortest representation that round-trips
                // and always includes a `.` or an exponent, which JSON accepts.
                out.push_str(&format!("{:?}", f));
            }
            Json::Str(s) => out.push_str(&cantle_diag::json_string(s)),
            Json::Array(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    item.write(out);
                }
                out.push(']');
            }
            Json::Object(fields) => {
                out.push('{');
                for (i, (k, v)) in fields.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    out.push_str(&cantle_diag::json_string(k));
                    out.push(':');
                    v.write(out);
                }
                out.push('}');
            }
        }
    }

    /// Parses one JSON document. Python's `json` module emits `NaN` and
    /// `Infinity` for non-finite floats, so those are accepted too.
    fn parse(text: &str) -> Result<Json, String> {
        let mut p = Parser {
            bytes: text.as_bytes(),
            pos: 0,
        };
        p.skip_ws();
        let value = p.value()?;
        p.skip_ws();
        if p.pos != p.bytes.len() {
            return Err(format!("trailing characters at byte {}", p.pos));
        }
        Ok(value)
    }
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn skip_ws(&mut self) {
        while let Some(b) = self.bytes.get(self.pos) {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn expect(&mut self, lit: &str) -> Result<(), String> {
        if self.bytes[self.pos..].starts_with(lit.as_bytes()) {
            self.pos += lit.len();
            Ok(())
        } else {
            Err(format!("expected `{}` at byte {}", lit, self.pos))
        }
    }

    fn value(&mut self) -> Result<Json, String> {
        match self.peek() {
            None => Err("unexpected end of input".to_string()),
            Some(b'n') => {
                self.expect("null")?;
                Ok(Json::Null)
            }
            Some(b't') => {
                self.expect("true")?;
                Ok(Json::Bool(true))
            }
            Some(b'f') => {
                self.expect("false")?;
                Ok(Json::Bool(false))
            }
            Some(b'N') => {
                self.expect("NaN")?;
                Ok(Json::Float(f64::NAN))
            }
            Some(b'I') => {
                self.expect("Infinity")?;
                Ok(Json::Float(f64::INFINITY))
            }
            Some(b'"') => Ok(Json::Str(self.string()?)),
            Some(b'[') => self.array(),
            Some(b'{') => self.object(),
            Some(b'-') if self.bytes[self.pos..].starts_with(b"-Infinity") => {
                self.expect("-Infinity")?;
                Ok(Json::Float(f64::NEG_INFINITY))
            }
            Some(b'-') | Some(b'0'..=b'9') => self.number(),
            Some(other) => Err(format!(
                "unexpected character `{}` at byte {}",
                other as char, self.pos
            )),
        }
    }

    fn array(&mut self) -> Result<Json, String> {
        self.pos += 1; // '['
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(Json::Array(items));
        }
        loop {
            self.skip_ws();
            items.push(self.value()?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(Json::Array(items));
                }
                _ => return Err(format!("expected `,` or `]` at byte {}", self.pos)),
            }
        }
    }

    fn object(&mut self) -> Result<Json, String> {
        self.pos += 1; // '{'
        let mut fields = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(Json::Object(fields));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some(b'"') {
                return Err(format!("expected a string key at byte {}", self.pos));
            }
            let key = self.string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err(format!("expected `:` at byte {}", self.pos));
            }
            self.pos += 1;
            self.skip_ws();
            let value = self.value()?;
            fields.push((key, value));
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(Json::Object(fields));
                }
                _ => return Err(format!("expected `,` or `}}` at byte {}", self.pos)),
            }
        }
    }

    fn number(&mut self) -> Result<Json, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        let mut float = false;
        while let Some(b) = self.peek() {
            match b {
                b'0'..=b'9' => self.pos += 1,
                b'.' | b'e' | b'E' => {
                    float = true;
                    self.pos += 1;
                    if matches!(b, b'e' | b'E') && matches!(self.peek(), Some(b'+') | Some(b'-')) {
                        self.pos += 1;
                    }
                }
                _ => break,
            }
        }
        let text = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| "number is not valid UTF-8".to_string())?;
        if float {
            text.parse::<f64>()
                .map(Json::Float)
                .map_err(|_| format!("invalid number `{}` at byte {}", text, start))
        } else {
            match text.parse::<i64>() {
                Ok(i) => Ok(Json::Int(i)),
                // Integers outside the i64 range come back as floats rather
                // than failing the whole call.
                Err(_) => text
                    .parse::<f64>()
                    .map(Json::Float)
                    .map_err(|_| format!("invalid number `{}` at byte {}", text, start)),
            }
        }
    }

    fn string(&mut self) -> Result<String, String> {
        self.pos += 1; // opening quote
        let mut out = String::new();
        loop {
            let Some(b) = self.peek() else {
                return Err("unterminated string".to_string());
            };
            self.pos += 1;
            match b {
                b'"' => return Ok(out),
                b'\\' => {
                    let Some(esc) = self.peek() else {
                        return Err("unterminated escape".to_string());
                    };
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let hi = self.hex4()?;
                            let code = if (0xD800..0xDC00).contains(&hi) {
                                // Surrogate pair: the low half must follow.
                                if self.peek() == Some(b'\\')
                                    && self.bytes.get(self.pos + 1) == Some(&b'u')
                                {
                                    self.pos += 2;
                                    let lo = self.hex4()?;
                                    if !(0xDC00..0xE000).contains(&lo) {
                                        return Err("invalid surrogate pair".to_string());
                                    }
                                    0x10000 + ((hi - 0xD800) << 10) + (lo - 0xDC00)
                                } else {
                                    return Err("lone surrogate in string".to_string());
                                }
                            } else {
                                hi
                            };
                            match char::from_u32(code) {
                                Some(c) => out.push(c),
                                None => return Err("invalid \\u escape".to_string()),
                            }
                        }
                        other => {
                            return Err(format!("invalid escape `\\{}`", other as char));
                        }
                    }
                }
                _ => {
                    // Copy one whole UTF-8 scalar: multi-byte sequences start
                    // with a byte >= 0x80.
                    let start = self.pos - 1;
                    let len = if b < 0x80 {
                        1
                    } else if b >> 5 == 0b110 {
                        2
                    } else if b >> 4 == 0b1110 {
                        3
                    } else {
                        4
                    };
                    let end = start + len;
                    if end > self.bytes.len() {
                        return Err("truncated UTF-8 sequence in string".to_string());
                    }
                    let s = std::str::from_utf8(&self.bytes[start..end])
                        .map_err(|_| "invalid UTF-8 in string".to_string())?;
                    out.push_str(s);
                    self.pos = end;
                }
            }
        }
    }

    fn hex4(&mut self) -> Result<u32, String> {
        if self.pos + 4 > self.bytes.len() {
            return Err("truncated \\u escape".to_string());
        }
        let text = std::str::from_utf8(&self.bytes[self.pos..self.pos + 4])
            .map_err(|_| "invalid \\u escape".to_string())?;
        let value = u32::from_str_radix(text, 16)
            .map_err(|_| format!("invalid \\u escape `{}`", text))?;
        self.pos += 4;
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::Json;

    #[test]
    fn round_trips_nested_values() {
        let json = Json::Object(vec![
            (
                "list".to_string(),
                Json::Array(vec![Json::Int(1), Json::Float(1.5), Json::Null, Json::Bool(true)]),
            ),
            ("text".to_string(), Json::Str("a\"b\\c\nd\u{1F600}".to_string())),
        ]);
        let text = json.encode();
        assert_eq!(Json::parse(&text).unwrap(), json);
    }

    #[test]
    fn parses_escapes_and_surrogates() {
        let parsed = Json::parse(r#""\u00e9\u4e2d\ud83d\ude00\n\t\"\\""#).unwrap();
        assert_eq!(parsed, Json::Str("é中😀\n\t\"\\".to_string()));
    }

    #[test]
    fn parses_non_finite_numbers() {
        assert!(matches!(Json::parse("NaN").unwrap(), Json::Float(f) if f.is_nan()));
        assert_eq!(Json::parse("Infinity").unwrap(), Json::Float(f64::INFINITY));
        assert_eq!(Json::parse("-Infinity").unwrap(), Json::Float(f64::NEG_INFINITY));
        assert_eq!(Json::parse("-12").unwrap(), Json::Int(-12));
        assert_eq!(Json::parse("1e3").unwrap(), Json::Float(1000.0));
    }

    #[test]
    fn rejects_malformed_json() {
        assert!(Json::parse("{").is_err());
        assert!(Json::parse("[1,]").is_err());
        assert!(Json::parse("{\"a\" 1}").is_err());
        assert!(Json::parse("\"abc").is_err());
        assert!(Json::parse("1 2").is_err());
    }
}
