//! `std.http`: an HTTP/1.1 server and client layer built on `std.net`.
//!
//! `Request` and `Response` are ordinary Cantle struct values (fields:
//! `method`, `path`, `query_string`, `version`, `headers`, `body`, `params`,
//! `remote_addr` for requests; `status`, `headers`, `body` for responses), so
//! field access and pattern matching work on them directly. Builder methods
//! such as `with_status`, `with_header` and `with_cookie` return a new
//! `Response` value (structs have value semantics).
//!
//! A `Server` (created with `http.server()`) holds routes, middleware hooks
//! and static file mounts. `app.handle(request)` runs the routing pipeline
//! without any socket (useful in tests); `app.serve(listener)` runs the
//! blocking accept loop on a `TcpListener` from `std.net`.
//!
//! The client (`http.get`, `http.post`, `http.send`) speaks plain HTTP/1.1
//! only. `https://` URLs are rejected with a clear error; terminate TLS in a
//! reverse proxy in front of the server if you need it.

use std::cell::RefCell;
use std::rc::Rc;

use cantle_diag::Span;

use crate::error::Signal;
use crate::interp::{Interpreter, MethodOut};
use crate::native::{
    arg_count, native_struct, need_bool, need_bytes, need_int, need_list, need_str, need_string_map,
    string_map,
};
use crate::value::{StructVal, Value};

/// Canonical built-in names provided by this module.
pub const FNS: &[&str] = &[
    "std.http.parse_request",
    "std.http.new_request",
    "std.http.text",
    "std.http.html",
    "std.http.json",
    "std.http.status",
    "std.http.response",
    "std.http.redirect",
    "std.http.redirect_with",
    "std.http.file",
    "std.http.not_found",
    "std.http.error",
    "std.http.url_encode",
    "std.http.url_decode",
    "std.http.parse_query",
    "std.http.parse_form",
    "std.http.build_query",
    "std.http.cookie",
    "std.http.parse_cookies",
    "std.http.parse_multipart",
    "std.http.server",
    "std.http.serve",
    "std.http.get",
    "std.http.post",
    "std.http.send",
    "std.http.content_type_for",
];

// ---------------------------------------------------------------------------
// Request / Response values
// ---------------------------------------------------------------------------

/// Builds a `Request` struct value.
#[allow(clippy::too_many_arguments)]
fn request_value(
    method: &str,
    path: &str,
    query_string: &str,
    version: &str,
    headers: Vec<(String, String)>,
    body: String,
    params: Vec<(String, String)>,
    remote_addr: &str,
) -> Value {
    native_struct(
        "Request",
        vec![
            ("method", Value::string(method)),
            ("path", Value::string(path)),
            ("query_string", Value::string(query_string)),
            ("version", Value::string(version)),
            ("headers", string_map(headers)),
            ("body", Value::string(body)),
            ("params", string_map(params)),
            ("remote_addr", Value::string(remote_addr)),
        ],
    )
}

/// Builds a `Response` struct value with the given status, headers and body.
fn response_value(status: i64, headers: Vec<(String, String)>, body: String) -> Value {
    native_struct(
        "Response",
        vec![
            ("status", Value::Int(status)),
            ("headers", string_map(headers)),
            ("body", Value::string(body)),
        ],
    )
}

fn struct_field<'a>(s: &'a StructVal, name: &str) -> Option<&'a Value> {
    s.fields.iter().find(|(n, _)| &**n == name).map(|(_, v)| v)
}

fn field_str(s: &StructVal, name: &str) -> String {
    match struct_field(s, name) {
        Some(Value::Str(text)) => text.to_string(),
        _ => String::new(),
    }
}

fn field_int(s: &StructVal, name: &str) -> i64 {
    match struct_field(s, name) {
        Some(Value::Int(n)) => *n,
        _ => 0,
    }
}

/// Returns the header entries of a `Request`/`Response` struct.
fn struct_headers(s: &StructVal) -> Vec<(String, String)> {
    match struct_field(s, "headers") {
        Some(Value::Map(entries)) => entries
            .iter()
            .filter_map(|(k, v)| match (k, v) {
                (Value::Str(k), Value::Str(v)) => Some((k.to_string(), v.to_string())),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Case-insensitive header lookup.
fn header_lookup(headers: &[(String, String)], name: &str) -> Option<String> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.clone())
}

/// Sets a header, replacing any existing header with the same name
/// (case-insensitively).
fn header_set(headers: &mut Vec<(String, String)>, name: &str, value: &str) {
    if let Some(entry) = headers.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(name)) {
        entry.0 = name.to_string();
        entry.1 = value.to_string();
    } else {
        headers.push((name.to_string(), value.to_string()));
    }
}

/// Validates a header name/value pair so responses cannot be split.
fn check_header(name: &str, value: &str) -> Result<(), String> {
    if name.is_empty() || name.bytes().any(|b| b <= 32 || b >= 127 || b == b':') {
        return Err(format!("`{}` is not a valid HTTP header name", name));
    }
    if value.contains('\r') || value.contains('\n') || value.contains('\0') {
        return Err(format!(
            "the value of header `{}` contains a line break or NUL byte",
            name
        ));
    }
    Ok(())
}

fn reason_phrase(status: i64) -> &'static str {
    match status {
        100 => "Continue",
        101 => "Switching Protocols",
        200 => "OK",
        201 => "Created",
        202 => "Accepted",
        204 => "No Content",
        206 => "Partial Content",
        301 => "Moved Permanently",
        302 => "Found",
        303 => "See Other",
        304 => "Not Modified",
        307 => "Temporary Redirect",
        308 => "Permanent Redirect",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        413 => "Payload Too Large",
        415 => "Unsupported Media Type",
        422 => "Unprocessable Entity",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        _ => "Unknown",
    }
}

/// Guesses a `Content-Type` from a file extension.
pub fn content_type_for(path: &str) -> &'static str {
    let ext = path
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" => "application/json",
        "txt" | "md" => "text/plain; charset=utf-8",
        "csv" => "text/csv; charset=utf-8",
        "xml" => "application/xml",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "wasm" => "application/wasm",
        "pdf" => "application/pdf",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        _ => "application/octet-stream",
    }
}

// ---------------------------------------------------------------------------
// URL helpers
// ---------------------------------------------------------------------------

/// Percent-encodes a string for use in a URL path or query component.
pub fn url_encode(s: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => {
                out.push('%');
                out.push(HEX[(b >> 4) as usize] as char);
                out.push(HEX[(b & 15) as usize] as char);
            }
        }
    }
    out
}

/// Decodes percent-escapes; `+` becomes a space (query/form encoding).
pub fn url_decode(s: &str) -> Result<String, String> {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' => {
                if i + 2 >= bytes.len() {
                    return Err(format!("invalid percent-escape at position {} in `{}`", i, s));
                }
                let hi = hex_val(bytes[i + 1]).ok_or_else(|| {
                    format!(
                        "invalid percent-escape `%{}{}` at position {} in `{}`",
                        bytes[i + 1] as char,
                        bytes[i + 2] as char,
                        i,
                        s
                    )
                })?;
                let lo = hex_val(bytes[i + 2]).ok_or_else(|| {
                    format!(
                        "invalid percent-escape `%{}{}` at position {} in `{}`",
                        bytes[i + 1] as char,
                        bytes[i + 2] as char,
                        i,
                        s
                    )
                })?;
                out.push((hi << 4) | lo);
                i += 3;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).map_err(|_| format!("percent-decoded text is not valid UTF-8: `{}`", s))
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Parses an `application/x-www-form-urlencoded` string (`a=1&b=hello+world`)
/// into an insertion-ordered `Map<String, String>`. Later duplicates win.
/// Malformed escapes are kept verbatim.
pub fn parse_form_pairs(s: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for pair in s.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (raw_k, raw_v) = match pair.split_once('=') {
            Some((k, v)) => (k, v),
            None => (pair, ""),
        };
        let key = url_decode(raw_k).unwrap_or_else(|_| raw_k.to_string());
        let value = url_decode(raw_v).unwrap_or_else(|_| raw_v.to_string());
        if let Some(entry) = out.iter_mut().find(|(k, _)| *k == key) {
            entry.1 = value;
        } else {
            out.push((key, value));
        }
    }
    out
}

fn parse_cookie_pairs(header: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for part in header.split(';') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let (k, v) = match part.split_once('=') {
            Some((k, v)) => (k.trim(), v.trim()),
            None => (part, ""),
        };
        let value = v.trim_matches('"').to_string();
        out.push((k.to_string(), value));
    }
    out
}

// ---------------------------------------------------------------------------
// HTTP message parsing and serialization
// ---------------------------------------------------------------------------

/// Parses a raw HTTP/1.1 request (head and body) from text.
pub fn parse_raw_request(raw: &str) -> Result<Value, String> {
    let (head, body) = match raw.find("\r\n\r\n") {
        Some(pos) => (&raw[..pos], &raw[pos + 4..]),
        None => match raw.find("\n\n") {
            Some(pos) => (&raw[..pos], &raw[pos + 2..]),
            None => (raw, ""),
        },
    };
    let mut lines = head.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l));
    let request_line = lines.next().unwrap_or("").trim();
    if request_line.is_empty() {
        return Err("malformed HTTP request: empty request line".to_string());
    }
    let mut parts = request_line.split_whitespace();
    let method = parts
        .next()
        .ok_or_else(|| "malformed HTTP request: missing method".to_string())?;
    let target = parts
        .next()
        .ok_or_else(|| "malformed HTTP request: missing request target".to_string())?;
    let version = parts.next().unwrap_or("HTTP/1.1");
    if !method.bytes().all(|b| b.is_ascii_uppercase() || b == b'-') {
        return Err(format!("malformed HTTP method `{}`", method));
    }
    if !version.starts_with("HTTP/") {
        return Err(format!("unsupported HTTP version `{}`", version));
    }
    let mut headers: Vec<(String, String)> = Vec::new();
    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        let (name, value) = line
            .split_once(':')
            .ok_or_else(|| format!("malformed HTTP header line `{}`", line.trim()))?;
        let name = name.trim();
        if name.is_empty() {
            return Err(format!("malformed HTTP header line `{}`", line.trim()));
        }
        headers.push((name.to_ascii_lowercase(), value.trim().to_string()));
    }
    let (path_raw, query_string) = match target.split_once('?') {
        Some((p, q)) => (p, q),
        None => (target, ""),
    };
    let path = url_decode(path_raw).unwrap_or_else(|_| path_raw.to_string());
    Ok(request_value(
        method,
        &path,
        query_string,
        version,
        headers,
        body.to_string(),
        Vec::new(),
        "",
    ))
}

/// Serializes a `Response` struct into HTTP/1.1 wire text. `keep_alive`
/// selects the `Connection` header; `head_only` omits the body (HEAD).
fn serialize_response(resp: &StructVal, keep_alive: bool, head_only: bool) -> String {
    let status = field_int(resp, "status");
    let body = field_str(resp, "body");
    let mut headers = struct_headers(resp);
    headers.retain(|(k, _)| {
        !k.eq_ignore_ascii_case("content-length") && !k.eq_ignore_ascii_case("connection")
    });
    let mut out = String::with_capacity(body.len() + 128);
    out.push_str(&format!("HTTP/1.1 {} {}\r\n", status, reason_phrase(status)));
    for (k, v) in &headers {
        out.push_str(&format!("{}: {}\r\n", k, v));
    }
    out.push_str(&format!("Content-Length: {}\r\n", body.len()));
    out.push_str(if keep_alive {
        "Connection: keep-alive\r\n"
    } else {
        "Connection: close\r\n"
    });
    out.push_str("\r\n");
    if !head_only && status != 204 && status != 304 {
        out.push_str(&body);
    }
    out
}

/// Extracts the `boundary` parameter of a `multipart/form-data` content type.
fn multipart_boundary(content_type: &str) -> Result<String, String> {
    for part in content_type.split(';').skip(1) {
        let part = part.trim();
        if let Some((k, v)) = part.split_once('=') {
            if k.trim().eq_ignore_ascii_case("boundary") {
                let b = v.trim().trim_matches('"');
                if b.is_empty() {
                    return Err("multipart boundary is empty".to_string());
                }
                if b.len() > 70 {
                    return Err("multipart boundary is longer than 70 characters".to_string());
                }
                return Ok(b.to_string());
            }
        }
    }
    Err("content type has no multipart boundary parameter".to_string())
}

fn parse_multipart_parts(content_type: &str, body: &str) -> Result<Vec<Value>, String> {
    let boundary = multipart_boundary(content_type)?;
    let marker = format!("--{}", boundary);
    let mut parts: Vec<Value> = Vec::new();
    let mut rest = body;
    // Skip the preamble up to the first boundary.
    let Some(first) = rest.find(&marker) else {
        return Err(format!("multipart body does not contain the boundary `{}`", boundary));
    };
    rest = &rest[first + marker.len()..];
    loop {
        if let Some(after) = rest.strip_prefix("--") {
            let _ = after;
            break;
        }
        rest = rest.strip_prefix("\r\n").unwrap_or_else(|| {
            rest.strip_prefix('\n').unwrap_or(rest)
        });
        // Headers of this part end at the first blank line.
        let (head, after_head) = match rest.find("\r\n\r\n") {
            Some(p) => (&rest[..p], &rest[p + 4..]),
            None => match rest.find("\n\n") {
                Some(p) => (&rest[..p], &rest[p + 2..]),
                None => return Err("multipart part is missing its header block".to_string()),
            },
        };
        let mut name = String::new();
        let mut filename = String::new();
        let mut part_type = String::new();
        for line in head.split('\n') {
            let line = line.trim_end_matches('\r');
            if let Some((k, v)) = line.split_once(':') {
                if k.trim().eq_ignore_ascii_case("content-disposition") {
                    for piece in v.split(';').skip(1) {
                        let piece = piece.trim();
                        if let Some((pk, pv)) = piece.split_once('=') {
                            let val = pv.trim().trim_matches('"').to_string();
                            match pk.trim() {
                                "name" => name = val,
                                "filename" => filename = val,
                                _ => {}
                            }
                        }
                    }
                } else if k.trim().eq_ignore_ascii_case("content-type") {
                    part_type = v.trim().to_string();
                }
            }
        }
        let end_marker = format!("\r\n{}", marker);
        let end_marker_lf = format!("\n{}", marker);
        let (data, next) = match after_head.find(&end_marker) {
            Some(p) => (&after_head[..p], &after_head[p + end_marker.len()..]),
            None => match after_head.find(&end_marker_lf) {
                Some(p) => (&after_head[..p], &after_head[p + end_marker_lf.len()..]),
                None => return Err("multipart part is missing its closing boundary".to_string()),
            },
        };
        parts.push(native_struct(
            "Part",
            vec![
                ("name", Value::string(name)),
                ("filename", Value::string(filename)),
                ("content_type", Value::string(part_type)),
                ("data", Value::string(data.to_string())),
            ],
        ));
        rest = next;
        if parts.len() > 1000 {
            return Err("multipart body has more than 1000 parts".to_string());
        }
    }
    Ok(parts)
}

// ---------------------------------------------------------------------------
// Server state and routing
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
enum Seg {
    Literal(String),
    Param(String),
    Wildcard(String),
}

#[derive(Clone, Debug)]
struct Route {
    method: String,
    pattern: String,
    segs: Vec<Seg>,
    handler: Value,
}

/// Mutable server configuration, guarded by a `RefCell` so handlers can
/// register routes while the server is running.
#[derive(Debug)]
pub struct ServerInner {
    routes: Vec<Route>,
    before: Vec<Value>,
    after: Vec<Value>,
    not_found: Option<Value>,
    statics: Vec<(String, String)>,
    keep_alive: bool,
}

/// An HTTP server: routes, middleware hooks, static mounts.
#[derive(Debug)]
pub struct ServerState {
    pub inner: RefCell<ServerInner>,
}

fn parse_pattern(pattern: &str) -> Result<Vec<Seg>, String> {
    if !pattern.starts_with('/') {
        return Err(format!(
            "route pattern `{}` must start with `/` (for example `/users/:id`)",
            pattern
        ));
    }
    let mut segs = Vec::new();
    let trimmed = pattern.trim_matches('/');
    if trimmed.is_empty() {
        return Ok(segs);
    }
    for raw in trimmed.split('/') {
        if raw.is_empty() {
            return Err(format!(
                "route pattern `{}` contains an empty segment (double slash)",
                pattern
            ));
        }
        if let Some(rest) = raw.strip_prefix(':') {
            if rest.is_empty() || rest.contains('*') || rest.contains(':') {
                return Err(format!("invalid parameter segment `{}` in route `{}`", raw, pattern));
            }
            segs.push(Seg::Param(rest.to_string()));
        } else if let Some(rest) = raw.strip_prefix('*') {
            let name = if rest.is_empty() { "*".to_string() } else { rest.to_string() };
            segs.push(Seg::Wildcard(name));
        } else if raw.contains('*') || raw.contains(':') {
            return Err(format!(
                "invalid segment `{}` in route `{}`: `:` and `*` may only start a segment",
                raw, pattern
            ));
        } else {
            segs.push(Seg::Literal(raw.to_string()));
        }
    }
    Ok(segs)
}

/// Matches a decoded request path against a parsed pattern, returning the
/// captured parameters and a specificity score.
fn match_pattern(segs: &[Seg], path: &str) -> Option<(Vec<(String, String)>, (usize, usize, usize))> {
    let parts: Vec<&str> = path.trim_matches('/').split('/').filter(|s| !s.is_empty()).collect();
    let mut params = Vec::new();
    let mut literals = 0usize;
    let mut wildcards = 0usize;
    let mut pi = 0usize;
    for seg in segs {
        match seg {
            Seg::Literal(lit) => {
                if pi >= parts.len() || parts[pi] != lit {
                    return None;
                }
                literals += 1;
                pi += 1;
            }
            Seg::Param(name) => {
                if pi >= parts.len() {
                    return None;
                }
                params.push((name.clone(), parts[pi].to_string()));
                pi += 1;
            }
            Seg::Wildcard(name) => {
                let rest = parts[pi..].join("/");
                params.push((name.clone(), rest));
                wildcards += 1;
                pi = parts.len();
            }
        }
    }
    if pi != parts.len() {
        return None;
    }
    Some((params, (literals, segs.len() - wildcards, wildcards)))
}

fn make_request_with_params(req: &StructVal, params: Vec<(String, String)>) -> Value {
    let mut fields: Vec<(Rc<str>, Value)> = req.fields.clone();
    if let Some(entry) = fields.iter_mut().find(|(n, _)| &**n == "params") {
        entry.1 = string_map(params);
    }
    Value::Struct(Rc::new(StructVal {
        name: req.name.clone(),
        fields,
    }))
}

/// Runs `before` middleware, routing, the matched handler and `after`
/// middleware for one request. Never panics: handler failures become 500
/// responses.
pub fn handle_request(interp: &mut Interpreter, state: &ServerState, req: Value, span: Span) -> Value {
    let snapshot = {
        let inner = state.inner.borrow();
        (
            inner.routes.clone(),
            inner.before.clone(),
            inner.after.clone(),
            inner.not_found.clone(),
            inner.statics.clone(),
        )
    };
    let (routes, before, after, not_found, statics) = snapshot;
    let req_struct = match &req {
        Value::Struct(s) if &*s.name == "Request" => s.clone(),
        _ => return response_value(500, text_headers(), "internal error: not a Request".to_string()),
    };

    // 1. Before middleware: `fn(req) -> Option<Response>`.
    for hook in &before {
        match call_handler(interp, hook.clone(), vec![req.clone()], span) {
            Ok(v) => {
                if v.is_some_option() {
                    if let Some(Value::Enum(e)) = Some(&v) {
                        if let crate::value::EnumPayload::Tuple(items) = &e.payload {
                            if let Some(inner) = items.first() {
                                if let Value::Struct(r) = inner {
                                    if &*r.name == "Response" {
                                        // A short-circuit response still passes
                                        // through the `after` hooks, so CORS
                                        // headers and logging apply to it too.
                                        return run_after_hooks(
                                            interp,
                                            &after,
                                            req,
                                            Value::Struct(r.clone()),
                                            span,
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Err(sig) => return failure_response(interp, sig, span),
        }
    }

    // 2. Routing.
    let method = field_str(&req_struct, "method").to_ascii_uppercase();
    let path = field_str(&req_struct, "path");
    let mut best: Option<(usize, (usize, usize, usize), Vec<(String, String)>, Value)> = None;
    for (idx, route) in routes.iter().enumerate() {
        let method_ok = route.method == method
            || route.method == "*"
            || (method == "HEAD" && route.method == "GET");
        if !method_ok {
            continue;
        }
        if let Some((params, score)) = match_pattern(&route.segs, &path) {
            let better = match &best {
                None => true,
                Some((_, best_score, _, _)) => score > *best_score,
            };
            if better {
                best = Some((idx, score, params, route.handler.clone()));
            }
        }
    }

    let resp = if let Some((_idx, _score, params, handler)) = best {
        let req2 = make_request_with_params(&req_struct, params);
        match call_handler(interp, handler, vec![req2], span) {
            Ok(Value::Struct(s)) if &*s.name == "Response" => Value::Struct(s),
            Ok(Value::Str(text)) => response_value(200, text_headers(), text.to_string()),
            Ok(other) => response_value(
                500,
                text_headers(),
                format!(
                    "internal error: route handler returned `{}`, expected a Response",
                    other.type_name()
                ),
            ),
            Err(sig) => return failure_response(interp, sig, span),
        }
    } else {
        // Static file mounts.
        let mut served = None;
        for (prefix, dir) in &statics {
            let base = prefix.trim_end_matches('/');
            let rel = if base.is_empty() {
                Some(path.trim_start_matches('/'))
            } else if path == base {
                Some("")
            } else if let Some(rest) = path.strip_prefix(&format!("{}/", base)) {
                Some(rest)
            } else {
                None
            };
            let Some(rel) = rel else { continue };
            match serve_static(dir, rel) {
                Some(r) => {
                    served = Some(r);
                    break;
                }
                None => continue,
            }
        }
        if let Some(r) = served {
            r
        } else if let Some(handler) = &not_found {
            match call_handler(interp, handler.clone(), vec![req.clone()], span) {
                Ok(Value::Struct(s)) if &*s.name == "Response" => Value::Struct(s),
                Ok(Value::Str(text)) => response_value(404, text_headers(), text.to_string()),
                Ok(_) => response_value(404, text_headers(), "Not Found".to_string()),
                Err(sig) => return failure_response(interp, sig, span),
            }
        } else {
            response_value(
                404,
                vec![(
                    "Content-Type".to_string(),
                    "text/plain; charset=utf-8".to_string(),
                )],
                format!("404 Not Found: {} {}", method, path),
            )
        }
    };

    // 3. After middleware: `fn(req, resp) -> Response`.
    run_after_hooks(interp, &after, req, resp, span)
}

/// Runs the `after` hooks in order; each receives `(req, resp)` and returns
/// the response to send. A hook that fails turns the whole response into a
/// 500 error page.
fn run_after_hooks(
    interp: &mut Interpreter,
    after: &[Value],
    req: Value,
    mut resp: Value,
    span: Span,
) -> Value {
    for hook in after {
        match call_handler(interp, hook.clone(), vec![req.clone(), resp.clone()], span) {
            Ok(Value::Struct(s)) if &*s.name == "Response" => resp = Value::Struct(s),
            Ok(_) => {}
            Err(sig) => return failure_response(interp, sig, span),
        }
    }
    resp
}

fn text_headers() -> Vec<(String, String)> {
    vec![(
        "Content-Type".to_string(),
        "text/plain; charset=utf-8".to_string(),
    )]
}

/// Calls a Cantle handler value and converts interpreter errors into a signal
/// the caller can turn into a 500 response (process exits propagate).
fn call_handler(
    interp: &mut Interpreter,
    callee: Value,
    args: Vec<Value>,
    span: Span,
) -> Result<Value, Signal> {
    interp.call_callable(callee, args, span)
}

fn failure_response(interp: &mut Interpreter, sig: Signal, _span: Span) -> Value {
    match sig {
        Signal::Exit(code) => {
            // Propagate process exits by panicking? No: return a marker that the
            // serve loop checks is not needed; exit is rare inside handlers.
            response_value(
                500,
                text_headers(),
                format!("internal error: handler requested process exit({})", code),
            )
        }
        Signal::Throw(err) => {
            let rendered = interp.render_error(&err);
            eprintln!("error: request handler failed:\n{}", rendered);
            response_value(
                500,
                text_headers(),
                "500 Internal Server Error".to_string(),
            )
        }
        _ => response_value(
            500,
            text_headers(),
            "500 Internal Server Error".to_string(),
        ),
    }
}

/// Serves a file from `dir` for a relative request path. Returns `None` when
/// the file does not exist or the path escapes `dir`.
fn serve_static(dir: &str, rel: &str) -> Option<Value> {
    let mut clean: Vec<&str> = Vec::new();
    for part in rel.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            return None;
        }
        if part.contains('\\') || part.contains('\0') {
            return None;
        }
        clean.push(part);
    }
    let mut file = std::path::PathBuf::from(dir);
    for part in &clean {
        file.push(part);
    }
    let meta = std::fs::metadata(&file).ok()?;
    if meta.is_dir() {
        file.push("index.html");
        if !file.is_file() {
            return None;
        }
    }
    if meta.len() > 64 * 1024 * 1024 {
        return None;
    }
    let bytes = std::fs::read(&file).ok()?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let ct = content_type_for(file.to_string_lossy().as_ref());
    Some(response_value(
        200,
        vec![
            ("Content-Type".to_string(), ct.to_string()),
            ("X-Content-Type-Options".to_string(), "nosniff".to_string()),
        ],
        text,
    ))
}

// ---------------------------------------------------------------------------
// serve loop
// ---------------------------------------------------------------------------

#[cfg(not(target_arch = "wasm32"))]
fn serve_connection(
    interp: &mut Interpreter,
    state: &ServerState,
    stream: &mut std::net::TcpStream,
    addr: &str,
    span: Span,
) {
    use std::io::{Read, Write};

    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(30)));
    let _ = stream.set_write_timeout(Some(std::time::Duration::from_secs(30)));
    let mut buf: Vec<u8> = Vec::new();
    let mut tmp = [0u8; 4096];

    'conn: loop {
        // Read until the end of the header block.
        let head_end = loop {
            if let Some(pos) = find_header_end(&buf) {
                break pos;
            }
            if buf.len() > 64 * 1024 {
                let resp = response_value(431, text_headers(), "431 Request Header Fields Too Large".to_string());
                if let Some(rs) = resp_as_struct(&resp) {
                    let _ = stream.write_all(serialize_response(rs, false, false).as_bytes());
                }
                return;
            }
            match stream.read(&mut tmp) {
                Ok(0) => return,
                Ok(n) => buf.extend_from_slice(&tmp[..n]),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => return,
            }
        };
        let head = String::from_utf8_lossy(&buf[..head_end.0]).into_owned();
        buf.drain(..head_end.1);

        let req = match parse_raw_request(&head) {
            Ok(r) => r,
            Err(msg) => {
                let resp = response_value(400, text_headers(), format!("400 Bad Request: {}", msg));
                if let Some(rs) = resp_as_struct(&resp) {
                    let _ = stream.write_all(serialize_response(rs, false, false).as_bytes());
                }
                return;
            }
        };
        let req_struct = req_as_struct(&req);
        let version = field_str(&req_struct, "version");
        let mut headers = struct_headers(&req_struct);
        // Replace the (empty) body with the bytes that follow the head.
        let content_length: usize = match header_lookup(&headers, "content-length") {
            Some(v) => match v.trim().parse::<usize>() {
                Ok(n) if n <= 16 * 1024 * 1024 => n,
                _ => {
                    let resp = response_value(413, text_headers(), "413 Payload Too Large".to_string());
                    if let Some(rs) = resp_as_struct(&resp) {
                    let _ = stream.write_all(serialize_response(rs, false, false).as_bytes());
                }
                    return;
                }
            },
            None => 0,
        };
        if let Some(te) = header_lookup(&headers, "transfer-encoding") {
            if te.to_ascii_lowercase().contains("chunked") {
                let resp = response_value(
                    501,
                    text_headers(),
                    "501 Not Implemented: chunked request bodies are not supported; send Content-Length".to_string(),
                );
                if let Some(rs) = resp_as_struct(&resp) {
                    let _ = stream.write_all(serialize_response(rs, false, false).as_bytes());
                }
                return;
            }
        }
        while buf.len() < content_length {
            match stream.read(&mut tmp) {
                Ok(0) => break,
                Ok(n) => buf.extend_from_slice(&tmp[..n]),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => return,
            }
        }
        let body_bytes: Vec<u8> = buf.drain(..content_length.min(buf.len())).collect();
        let body = String::from_utf8_lossy(&body_bytes).into_owned();

        // Rebuild the request with body, remote address and lowercase headers.
        let mut fields: Vec<(Rc<str>, Value)> = req_struct.fields.clone();
        for (n, v) in fields.iter_mut() {
            match &**n {
                "body" => *v = Value::string(body.clone()),
                "remote_addr" => *v = Value::string(addr),
                "headers" => {
                    let lowered: Vec<(String, String)> = headers
                        .drain(..)
                        .map(|(k, v)| (k.to_ascii_lowercase(), v))
                        .collect();
                    *v = string_map(lowered);
                }
                _ => {}
            }
        }
        let full_req = Value::Struct(Rc::new(StructVal {
            name: req_struct.name.clone(),
            fields,
        }));

        let resp = handle_request(interp, state, full_req.clone(), span);
        let Some(resp_struct) = resp_as_struct(&resp) else { return };
        let connection = header_lookup(&struct_headers(&req_struct), "connection");
        let keep_alive = state.inner.borrow().keep_alive
            && !connection
                .as_ref()
                .map(|v| v.eq_ignore_ascii_case("close"))
                .unwrap_or(false)
            && (version == "HTTP/1.1"
                || connection
                    .as_ref()
                    .map(|v| v.eq_ignore_ascii_case("keep-alive"))
                    .unwrap_or(false));
        let method = field_str(&req_struct, "method");
        let wire = serialize_response(resp_struct, keep_alive, method == "HEAD");
        if stream.write_all(wire.as_bytes()).is_err() {
            return;
        }
        let _ = stream.flush();
        if !keep_alive {
            break 'conn;
        }
    }
}

/// Finds the end of the header block in `buf`: returns `(head_len, body_start)`.
#[cfg(not(target_arch = "wasm32"))]
fn find_header_end(buf: &[u8]) -> Option<(usize, usize)> {
    if buf.len() < 4 {
        return None;
    }
    for i in 0..=buf.len() - 4 {
        if &buf[i..i + 4] == b"\r\n\r\n" {
            return Some((i, i + 4));
        }
    }
    // Accept bare-LF header blocks too.
    for i in 0..=buf.len() - 2 {
        if &buf[i..i + 2] == b"\n\n" {
            return Some((i, i + 2));
        }
    }
    None
}

fn req_as_struct(v: &Value) -> Rc<StructVal> {
    match v {
        Value::Struct(s) => s.clone(),
        _ => Rc::new(StructVal {
            name: Rc::from("Request"),
            fields: Vec::new(),
        }),
    }
}

fn resp_as_struct(v: &Value) -> Option<&StructVal> {
    match v {
        Value::Struct(s) if &*s.name == "Response" => Some(s),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Built-in functions
// ---------------------------------------------------------------------------

/// Dispatches a `std.http.*` call.
pub fn call(interp: &mut Interpreter, name: &str, args: &[Value], span: Span) -> Result<Value, Signal> {
    match name {
        "std.http.parse_request" => {
            arg_count(name, args, 1, 1, span)?;
            let raw = need_str(name, &args[0], span)?;
            match parse_raw_request(&raw) {
                Ok(r) => Ok(Value::ok(r)),
                Err(e) => Ok(Value::err(Value::string(e))),
            }
        }
        "std.http.new_request" => {
            arg_count(name, args, 2, 3, span)?;
            let method = need_str(name, &args[0], span)?;
            let target = need_str(name, &args[1], span)?;
            let body = if args.len() == 3 {
                need_str(name, &args[2], span)?.to_string()
            } else {
                String::new()
            };
            let (path_raw, query) = match target.split_once('?') {
                Some((p, q)) => (p.to_string(), q.to_string()),
                None => (target.to_string(), String::new()),
            };
            // Same rule as a request read from the wire: the path is
            // percent-decoded, the query string is kept raw.
            let path = url_decode(&path_raw).unwrap_or_else(|_| path_raw.clone());
            Ok(request_value(
                &method.to_ascii_uppercase(),
                &path,
                &query,
                "HTTP/1.1",
                Vec::new(),
                body,
                Vec::new(),
                "127.0.0.1:0",
            ))
        }
        "std.http.text" => {
            arg_count(name, args, 1, 1, span)?;
            let body = need_str(name, &args[0], span)?;
            Ok(response_value(
                200,
                vec![(
                    "Content-Type".to_string(),
                    "text/plain; charset=utf-8".to_string(),
                )],
                body.to_string(),
            ))
        }
        "std.http.html" => {
            arg_count(name, args, 1, 1, span)?;
            let body = need_str(name, &args[0], span)?;
            Ok(response_value(
                200,
                vec![(
                    "Content-Type".to_string(),
                    "text/html; charset=utf-8".to_string(),
                )],
                body.to_string(),
            ))
        }
        "std.http.json" => {
            arg_count(name, args, 1, 1, span)?;
            let body = need_str(name, &args[0], span)?;
            Ok(response_value(
                200,
                vec![("Content-Type".to_string(), "application/json".to_string())],
                body.to_string(),
            ))
        }
        "std.http.status" => {
            arg_count(name, args, 1, 1, span)?;
            let code = check_status(name, need_int(name, &args[0], span)?, span)?;
            Ok(response_value(code, Vec::new(), String::new()))
        }
        "std.http.response" => {
            arg_count(name, args, 3, 3, span)?;
            let code = check_status(name, need_int(name, &args[0], span)?, span)?;
            let ct = need_str(name, &args[1], span)?;
            let body = need_str(name, &args[2], span)?;
            check_header("Content-Type", &ct).map_err(|e| Signal::error(e, Some(span)))?;
            let headers = if ct.is_empty() {
                Vec::new()
            } else {
                vec![("Content-Type".to_string(), ct.to_string())]
            };
            Ok(response_value(code, headers, body.to_string()))
        }
        "std.http.redirect" => {
            arg_count(name, args, 1, 1, span)?;
            let loc = need_str(name, &args[0], span)?;
            check_header("Location", &loc).map_err(|e| Signal::error(e, Some(span)))?;
            Ok(response_value(
                302,
                vec![("Location".to_string(), loc.to_string())],
                String::new(),
            ))
        }
        "std.http.redirect_with" => {
            arg_count(name, args, 2, 2, span)?;
            let loc = need_str(name, &args[0], span)?;
            let code = check_status(name, need_int(name, &args[1], span)?, span)?;
            check_header("Location", &loc).map_err(|e| Signal::error(e, Some(span)))?;
            Ok(response_value(
                code,
                vec![("Location".to_string(), loc.to_string())],
                String::new(),
            ))
        }
        "std.http.file" => {
            arg_count(name, args, 1, 1, span)?;
            let path = need_str(name, &args[0], span)?;
            match std::fs::read(&*path) {
                Ok(bytes) => {
                    let ct = content_type_for(&path);
                    Ok(response_value(
                        200,
                        vec![("Content-Type".to_string(), ct.to_string())],
                        String::from_utf8_lossy(&bytes).into_owned(),
                    ))
                }
                Err(e) => Ok(response_value(
                    404,
                    text_headers(),
                    format!("404 Not Found: cannot read {}: {}", path, e),
                )),
            }
        }
        "std.http.not_found" => {
            arg_count(name, args, 1, 1, span)?;
            let body = need_str(name, &args[0], span)?;
            Ok(response_value(404, text_headers(), body.to_string()))
        }
        "std.http.error" => {
            arg_count(name, args, 2, 2, span)?;
            let code = check_status(name, need_int(name, &args[0], span)?, span)?;
            let msg = need_str(name, &args[1], span)?;
            Ok(response_value(code, text_headers(), msg.to_string()))
        }
        "std.http.url_encode" => {
            arg_count(name, args, 1, 1, span)?;
            let s = need_str(name, &args[0], span)?;
            Ok(Value::string(url_encode(&s)))
        }
        "std.http.url_decode" => {
            arg_count(name, args, 1, 1, span)?;
            let s = need_str(name, &args[0], span)?;
            match url_decode(&s) {
                Ok(text) => Ok(Value::ok(Value::string(text))),
                Err(e) => Ok(Value::err(Value::string(e))),
            }
        }
        "std.http.parse_query" | "std.http.parse_form" => {
            arg_count(name, args, 1, 1, span)?;
            let s = need_str(name, &args[0], span)?;
            Ok(string_map(parse_form_pairs(&s)))
        }
        "std.http.build_query" => {
            arg_count(name, args, 1, 1, span)?;
            // A Map keeps insertion order in Cantle; a List of `[key, value]`
            // pairs is accepted too so callers can repeat a key
            // (`?tag=a&tag=b`).
            let pairs = match args[0].deref_ref() {
                Value::Map(_) => need_string_map(name, &args[0], span)?,
                Value::List(items) => {
                    let mut out: Vec<(String, String)> = Vec::with_capacity(items.len());
                    for item in items.iter() {
                        let pair = need_list(name, item, span)?;
                        if pair.len() != 2 {
                            return Err(Signal::error(
                                format!(
                                    "`{}`: each query pair must be a list of two Strings, found {} item(s)",
                                    name,
                                    pair.len()
                                ),
                                Some(span),
                            ));
                        }
                        let k = need_str(name, &pair[0], span)?;
                        let v = need_str(name, &pair[1], span)?;
                        out.push((k.to_string(), v.to_string()));
                    }
                    out
                }
                other => {
                    return Err(Signal::error(
                        format!(
                            "`{}` expects a Map or a list of [key, value] pairs, found `{}`",
                            name,
                            other.type_name()
                        ),
                        Some(span),
                    ))
                }
            };
            let encoded: Vec<String> = pairs
                .iter()
                .map(|(k, v)| format!("{}={}", url_encode(k), url_encode(v)))
                .collect();
            Ok(Value::string(encoded.join("&")))
        }
        "std.http.cookie" => {
            arg_count(name, args, 2, 2, span)?;
            let k = need_str(name, &args[0], span)?;
            let v = need_str(name, &args[1], span)?;
            Ok(Value::string(format!("{}={}; Path=/; HttpOnly", k, v)))
        }
        "std.http.parse_cookies" => {
            arg_count(name, args, 1, 1, span)?;
            let s = need_str(name, &args[0], span)?;
            Ok(string_map(parse_cookie_pairs(&s)))
        }
        "std.http.parse_multipart" => {
            arg_count(name, args, 2, 2, span)?;
            let ct = need_str(name, &args[0], span)?;
            let body = need_str(name, &args[1], span)?;
            match parse_multipart_parts(&ct, &body) {
                Ok(parts) => Ok(Value::ok(Value::list(parts))),
                Err(e) => Ok(Value::err(Value::string(e))),
            }
        }
        "std.http.content_type_for" => {
            arg_count(name, args, 1, 1, span)?;
            let path = need_str(name, &args[0], span)?;
            Ok(Value::str(content_type_for(&path)))
        }
        "std.http.server" => {
            arg_count(name, args, 0, 0, span)?;
            Ok(server_value(ServerInner {
                routes: Vec::new(),
                before: Vec::new(),
                after: Vec::new(),
                not_found: None,
                statics: Vec::new(),
                keep_alive: true,
            }))
        }
        "std.http.serve" => {
            arg_count(name, args, 2, 2, span)?;
            // Accept either an address (`"127.0.0.1:8080"`) or a listener that
            // is already bound with `std.net.tcp_listen`.
            let listener = match &args[0] {
                Value::Str(addr) => {
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        match std::net::TcpListener::bind(&**addr) {
                            Ok(l) => Value::Native(std::rc::Rc::new(
                                crate::native::NativeObj::TcpListener(RefCell::new(Some(l))),
                            )),
                            Err(e) => {
                                return Ok(Value::err(Value::string(format!(
                                    "cannot listen on {}: {}",
                                    addr, e
                                ))))
                            }
                        }
                    }
                    #[cfg(target_arch = "wasm32")]
                    {
                        // There are no TCP sockets in the browser: a server
                        // cannot be started, report it like a bind failure.
                        let _ = addr;
                        return Ok(Value::err(Value::string(
                            "cannot listen: web builds have no TCP sockets".to_string(),
                        )));
                    }
                }
                other => other.clone(),
            };
            let server = server_value(ServerInner {
                routes: vec![Route {
                    method: "*".to_string(),
                    pattern: "/*".to_string(),
                    segs: vec![Seg::Wildcard("*".to_string())],
                    handler: args[1].clone(),
                }],
                before: Vec::new(),
                after: Vec::new(),
                not_found: None,
                statics: Vec::new(),
                keep_alive: true,
            });
            serve_server(interp, &server, &listener, span)
        }
        "std.http.get" => {
            arg_count(name, args, 1, 1, span)?;
            let url = need_str(name, &args[0], span)?;
            client_request("GET", &url, &[], &[], span)
        }
        "std.http.post" => {
            arg_count(name, args, 2, 2, span)?;
            let url = need_str(name, &args[0], span)?;
            let body = need_str(name, &args[1], span)?;
            client_request(
                "POST",
                &url,
                &[("Content-Type".to_string(), "text/plain; charset=utf-8".to_string())],
                body.as_bytes(),
                span,
            )
        }
        "std.http.send" => {
            arg_count(name, args, 4, 4, span)?;
            let method = need_str(name, &args[0], span)?;
            let url = need_str(name, &args[1], span)?;
            let headers = need_string_map(name, &args[2], span)?;
            let body = need_bytes(name, &args[3], span)?;
            client_request(&method.to_ascii_uppercase(), &url, &headers, &body, span)
        }
        other => Err(Signal::error(
            format!("unknown built-in function `{}`", other),
            Some(span),
        )),
    }
}

fn check_status(name: &str, code: i64, span: Span) -> Result<i64, Signal> {
    if !(100..=599).contains(&code) {
        return Err(Signal::error(
            format!("`{}` expects an HTTP status code in 100..=599, got {}", name, code),
            Some(span),
        ));
    }
    Ok(code)
}

fn server_value(inner: ServerInner) -> Value {
    #[cfg(not(target_arch = "wasm32"))]
    {
        Value::Native(Rc::new(crate::native::NativeObj::HttpServer(ServerState {
            inner: RefCell::new(inner),
        })))
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = inner;
        Value::Unit
    }
}

// ---------------------------------------------------------------------------
// Server methods
// ---------------------------------------------------------------------------

/// Dispatches a method on an `HttpServer` handle.
#[cfg(not(target_arch = "wasm32"))]
pub fn server_method(
    interp: &mut Interpreter,
    obj: &Rc<crate::native::NativeObj>,
    name: &str,
    args: &[Value],
    span: Span,
) -> Result<MethodOut, Signal> {
    let crate::native::NativeObj::HttpServer(state) = &**obj else {
        return Err(Signal::error("internal error: not an HttpServer", Some(span)));
    };
    let plain = |value: Value| {
        Ok(MethodOut {
            value,
            updated_recv: None,
        })
    };
    let label = format!("HttpServer.{}", name);
    match name {
        "get" | "post" | "put" | "delete" | "patch" | "options" | "head" => {
            arg_count(&label, args, 2, 2, span)?;
            let pattern = need_str(&label, &args[0], span)?;
            let segs = parse_pattern(&pattern).map_err(|e| Signal::error(e, Some(span)))?;
            if !is_callable(&args[1]) {
                return Err(Signal::error(
                    format!(
                        "`{}` expects a handler function as its second argument, found `{}`",
                        label,
                        args[1].type_name()
                    ),
                    Some(span),
                ));
            }
            state.inner.borrow_mut().routes.push(Route {
                method: name.to_ascii_uppercase(),
                pattern: pattern.to_string(),
                segs,
                handler: args[1].clone(),
            });
            plain(Value::Unit)
        }
        "route" => {
            arg_count(&label, args, 3, 3, span)?;
            let method = need_str(&label, &args[0], span)?.to_ascii_uppercase();
            let pattern = need_str(&label, &args[1], span)?;
            let segs = parse_pattern(&pattern).map_err(|e| Signal::error(e, Some(span)))?;
            if !is_callable(&args[2]) {
                return Err(Signal::error(
                    format!(
                        "`{}` expects a handler function as its third argument, found `{}`",
                        label,
                        args[2].type_name()
                    ),
                    Some(span),
                ));
            }
            state.inner.borrow_mut().routes.push(Route {
                method,
                pattern: pattern.to_string(),
                segs,
                handler: args[2].clone(),
            });
            plain(Value::Unit)
        }
        "before" | "after" | "not_found" => {
            arg_count(&label, args, 1, 1, span)?;
            if !is_callable(&args[0]) {
                return Err(Signal::error(
                    format!(
                        "`{}` expects a function argument, found `{}`",
                        label,
                        args[0].type_name()
                    ),
                    Some(span),
                ));
            }
            let mut inner = state.inner.borrow_mut();
            match name {
                "before" => inner.before.push(args[0].clone()),
                "after" => inner.after.push(args[0].clone()),
                _ => inner.not_found = Some(args[0].clone()),
            }
            plain(Value::Unit)
        }
        "static_files" => {
            arg_count(&label, args, 2, 2, span)?;
            let prefix = need_str(&label, &args[0], span)?;
            let dir = need_str(&label, &args[1], span)?;
            if !prefix.starts_with('/') {
                return Err(Signal::error(
                    format!("`{}`: the URL prefix must start with `/`, got `{}`", label, prefix),
                    Some(span),
                ));
            }
            if !std::path::Path::new(&*dir).is_dir() {
                return Err(Signal::error(
                    format!("`{}`: `{}` is not a directory", label, dir),
                    Some(span),
                ));
            }
            state
                .inner
                .borrow_mut()
                .statics
                .push((prefix.to_string(), dir.to_string()));
            plain(Value::Unit)
        }
        "keep_alive" => {
            arg_count(&label, args, 1, 1, span)?;
            let on = need_bool(&label, &args[0], span)?;
            state.inner.borrow_mut().keep_alive = on;
            plain(Value::Unit)
        }
        "handle" => {
            arg_count(&label, args, 1, 1, span)?;
            let req = match &args[0] {
                Value::Struct(s) if &*s.name == "Request" => args[0].clone(),
                other => {
                    return Err(Signal::error(
                        format!(
                            "`{}` expects a Request (use http.new_request or http.parse_request), found `{}`",
                            label,
                            other.type_name()
                        ),
                        Some(span),
                    ))
                }
            };
            Ok(MethodOut {
                value: handle_request(interp, state, req, span),
                updated_recv: None,
            })
        }
        "serve" => {
            arg_count(&label, args, 1, 1, span)?;
            plain(serve_state(interp, state, &args[0], span)?)
        }
        "route_count" => {
            arg_count(&label, args, 0, 0, span)?;
            plain(Value::Int(state.inner.borrow().routes.len() as i64))
        }
        "routes" => {
            arg_count(&label, args, 0, 0, span)?;
            let list: Vec<Value> = state
                .inner
                .borrow()
                .routes
                .iter()
                .map(|r| Value::string(format!("{} {}", r.method, r.pattern)))
                .collect();
            plain(Value::list(list))
        }
        _ => Err(Signal::error(
            format!(
                "HttpServer has no method `{}`; available: get, post, put, delete, patch, options, head, route, before, after, not_found, static_files, keep_alive, handle, serve, route_count, routes",
                name
            ),
            Some(span),
        )),
    }
}

#[cfg(target_arch = "wasm32")]
pub fn server_method(
    _interp: &mut Interpreter,
    _obj: &Rc<crate::native::NativeObj>,
    name: &str,
    _args: &[Value],
    span: Span,
) -> Result<MethodOut, Signal> {
    Err(Signal::error(
        format!("HttpServer.{} is not available in the browser build", name),
        Some(span),
    ))
}

fn is_callable(v: &Value) -> bool {
    matches!(v.deref_ref(), Value::Closure(_) | Value::Fn(_) | Value::Builtin(_))
}

/// Runs the blocking accept loop for `server` on a `TcpListener` value.
#[cfg(not(target_arch = "wasm32"))]
fn serve_server(
    interp: &mut Interpreter,
    server: &Value,
    listener: &Value,
    span: Span,
) -> Result<Value, Signal> {
    match server {
        Value::Native(obj) => match &**obj {
            crate::native::NativeObj::HttpServer(state) => serve_state(interp, state, listener, span),
            other => Err(Signal::error(
                format!(
                    "`http.serve` expects an HttpServer, found `{}`",
                    crate::native::type_name(other)
                ),
                Some(span),
            )),
        },
        other => Err(Signal::error(
            format!("`http.serve` expects an HttpServer, found `{}`", other.type_name()),
            Some(span),
        )),
    }
}
/// Runs the blocking accept loop of `state` on a `TcpListener` value.
#[cfg(not(target_arch = "wasm32"))]
fn serve_state(
    interp: &mut Interpreter,
    state: &ServerState,
    listener: &Value,
    span: Span,
) -> Result<Value, Signal> {
    let cell = match listener {
        Value::Native(obj) => match &**obj {
            crate::native::NativeObj::TcpListener(cell) => cell,
            other => {
                return Err(Signal::error(
                    format!(
                        "`HttpServer.serve` expects a TcpListener from net.tcp_listen, found `{}`",
                        crate::native::type_name(other)
                    ),
                    Some(span),
                ))
            }
        },
        other => {
            return Err(Signal::error(
                format!(
                    "`HttpServer.serve` expects a TcpListener from net.tcp_listen, found `{}`",
                    other.type_name()
                ),
                Some(span),
            ))
        }
    };
    loop {
        let accepted = {
            let borrow = cell.borrow();
            match borrow.as_ref() {
                None => return Ok(Value::ok(Value::Unit)),
                Some(l) => l.accept(),
            }
        };
        match accepted {
            Ok((mut stream, addr)) => {
                serve_connection(interp, state, &mut stream, &addr.to_string(), span);
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => {
                return Ok(Value::err(Value::string(format!("server accept failed: {}", e))))
            }
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn serve_server(
    _interp: &mut Interpreter,
    _server: &Value,
    _listener: &Value,
    span: Span,
) -> Result<Value, Signal> {
    Err(Signal::error(
        "HTTP servers need operating-system sockets, which are not available in the browser build",
        Some(span),
    ))
}

// ---------------------------------------------------------------------------
// Request / Response methods
// ---------------------------------------------------------------------------

/// Dispatches a method call on a `Request` struct value.
pub fn request_method(s: &StructVal, name: &str, args: &[Value], span: Span) -> Result<MethodOut, Signal> {
    let plain = |value: Value| {
        Ok(MethodOut {
            value,
            updated_recv: None,
        })
    };
    let label = format!("Request.{}", name);
    match name {
        "header" => {
            arg_count(&label, args, 1, 1, span)?;
            let key = need_str(&label, &args[0], span)?;
            plain(match header_lookup(&struct_headers(s), &key) {
                Some(v) => Value::some(Value::string(v)),
                None => Value::none(),
            })
        }
        "has_header" => {
            arg_count(&label, args, 1, 1, span)?;
            let key = need_str(&label, &args[0], span)?;
            plain(Value::Bool(header_lookup(&struct_headers(s), &key).is_some()))
        }
        "query" | "form" | "param" | "cookie" => {
            arg_count(&label, args, 1, 1, span)?;
            let key = need_str(&label, &args[0], span)?;
            let found: Option<String> = match name {
                "query" => header_lookup(&parse_form_pairs(&field_str(s, "query_string")), &key),
                "param" => struct_field(s, "params").and_then(|p| match p {
                    Value::Map(entries) => entries.iter().find_map(|(k, v)| match (k, v) {
                        (Value::Str(k), Value::Str(v)) if &**k == &*key => Some(v.to_string()),
                        _ => None,
                    }),
                    _ => None,
                }),
                "cookie" => header_lookup(&struct_headers(s), "cookie")
                    .and_then(|c| header_lookup(&parse_cookie_pairs(&c), &key)),
                _ => {
                    // `form`: parse the body when it is url-encoded.
                    let ct = header_lookup(&struct_headers(s), "content-type").unwrap_or_default();
                    if ct.to_ascii_lowercase().starts_with("application/x-www-form-urlencoded") {
                        header_lookup(&parse_form_pairs(&field_str(s, "body")), &key)
                    } else {
                        None
                    }
                }
            };
            plain(match found {
                Some(v) => Value::some(Value::string(v)),
                None => Value::none(),
            })
        }
        "query_map" | "form_map" => {
            arg_count(&label, args, 0, 0, span)?;
            let source = if name == "query_map" {
                field_str(s, "query_string")
            } else {
                let ct = header_lookup(&struct_headers(s), "content-type").unwrap_or_default();
                if ct.to_ascii_lowercase().starts_with("application/x-www-form-urlencoded") {
                    field_str(s, "body")
                } else {
                    String::new()
                }
            };
            plain(string_map(parse_form_pairs(&source)))
        }
        "params" => {
            arg_count(&label, args, 0, 0, span)?;
            plain(match struct_field(s, "params") {
                Some(v) => v.clone(),
                None => string_map(Vec::new()),
            })
        }
        "target" => {
            arg_count(&label, args, 0, 0, span)?;
            let q = field_str(s, "query_string");
            let path = field_str(s, "path");
            plain(Value::string(if q.is_empty() {
                path
            } else {
                format!("{}?{}", path, q)
            }))
        }
        "with_param" | "with_header" => {
            arg_count(&label, args, 2, 2, span)?;
            let key = need_str(&label, &args[0], span)?.to_string();
            let val = need_str(&label, &args[1], span)?.to_string();
            let target_field = if name == "with_param" { "params" } else { "headers" };
            let mut fields: Vec<(Rc<str>, Value)> = s.fields.clone();
            for (n, v) in fields.iter_mut() {
                if &**n == target_field {
                    let mut entries: Vec<(String, String)> = match v {
                        Value::Map(entries) => entries
                            .iter()
                            .filter_map(|(k, val)| match (k, val) {
                                (Value::Str(k), Value::Str(val)) => {
                                    Some((k.to_string(), val.to_string()))
                                }
                                _ => None,
                            })
                            .collect(),
                        _ => Vec::new(),
                    };
                    if name == "with_header" {
                        header_set(&mut entries, &key, &val);
                    } else {
                        entries.push((key.clone(), val.clone()));
                    }
                    *v = string_map(entries);
                }
            }
            plain(Value::Struct(Rc::new(StructVal {
                name: s.name.clone(),
                fields,
            })))
        }
        _ => Err(Signal::error(
            format!(
                "Request has no method `{}`; available: header, has_header, query, query_map, form, form_map, param, params, cookie, target, with_param, with_header",
                name
            ),
            Some(span),
        )),
    }
}

/// Dispatches a method call on a `Response` struct value.
pub fn response_method(s: &StructVal, name: &str, args: &[Value], span: Span) -> Result<MethodOut, Signal> {
    let plain = |value: Value| {
        Ok(MethodOut {
            value,
            updated_recv: None,
        })
    };
    let label = format!("Response.{}", name);
    match name {
        "with_status" => {
            arg_count(&label, args, 1, 1, span)?;
            let code = check_status(&label, need_int(&label, &args[0], span)?, span)?;
            let mut fields: Vec<(Rc<str>, Value)> = s.fields.clone();
            for (n, v) in fields.iter_mut() {
                if &**n == "status" {
                    *v = Value::Int(code);
                }
            }
            plain(Value::Struct(Rc::new(StructVal {
                name: s.name.clone(),
                fields,
            })))
        }
        "with_header" => {
            arg_count(&label, args, 2, 2, span)?;
            let key = need_str(&label, &args[0], span)?;
            let val = need_str(&label, &args[1], span)?;
            check_header(&key, &val).map_err(|e| Signal::error(e, Some(span)))?;
            let mut headers = struct_headers(s);
            header_set(&mut headers, &key, &val);
            plain(rebuild_response(s, headers, None, None))
        }
        "with_headers" => {
            arg_count(&label, args, 1, 1, span)?;
            let pairs = need_string_map(&label, &args[0], span)?;
            let mut headers = struct_headers(s);
            for (k, v) in &pairs {
                check_header(k, v).map_err(|e| Signal::error(e, Some(span)))?;
                header_set(&mut headers, k, v);
            }
            plain(rebuild_response(s, headers, None, None))
        }
        "with_body" => {
            arg_count(&label, args, 1, 1, span)?;
            let body = need_str(&label, &args[0], span)?;
            plain(rebuild_response(s, struct_headers(s), None, Some(body.to_string())))
        }
        "with_content_type" => {
            arg_count(&label, args, 1, 1, span)?;
            let ct = need_str(&label, &args[0], span)?;
            check_header("Content-Type", &ct).map_err(|e| Signal::error(e, Some(span)))?;
            let mut headers = struct_headers(s);
            header_set(&mut headers, "Content-Type", &ct);
            plain(rebuild_response(s, headers, None, None))
        }
        "with_cookie" => {
            arg_count(&label, args, 2, 2, span)?;
            let k = need_str(&label, &args[0], span)?;
            let v = need_str(&label, &args[1], span)?;
            let header = format!("{}={}; Path=/; HttpOnly", k, v);
            check_header("Set-Cookie", &header).map_err(|e| Signal::error(e, Some(span)))?;
            let mut headers = struct_headers(s);
            headers.push(("Set-Cookie".to_string(), header));
            plain(rebuild_response(s, headers, None, None))
        }
        "with_cookie_attrs" => {
            arg_count(&label, args, 3, 3, span)?;
            let k = need_str(&label, &args[0], span)?;
            let v = need_str(&label, &args[1], span)?;
            let attrs = need_string_map(&label, &args[2], span)?;
            let mut parts = vec![format!("{}={}", k, v)];
            let mut path_set = false;
            for (ak, av) in &attrs {
                match ak.to_ascii_lowercase().as_str() {
                    "path" => {
                        parts.push(format!("Path={}", av));
                        path_set = true;
                    }
                    "domain" => parts.push(format!("Domain={}", av)),
                    "max_age" => parts.push(format!("Max-Age={}", av)),
                    "same_site" => parts.push(format!("SameSite={}", av)),
                    "http_only" => {
                        if av == "true" || av == "1" {
                            parts.push("HttpOnly".to_string());
                        }
                    }
                    "secure" => {
                        if av == "true" || av == "1" {
                            parts.push("Secure".to_string());
                        }
                    }
                    other => {
                        return Err(Signal::error(
                            format!(
                                "`{}`: unknown cookie attribute `{}` (use path, domain, max_age, same_site, http_only, secure)",
                                label, other
                            ),
                            Some(span),
                        ))
                    }
                }
            }
            if !path_set {
                parts.push("Path=/".to_string());
            }
            let header = parts.join("; ");
            check_header("Set-Cookie", &header).map_err(|e| Signal::error(e, Some(span)))?;
            let mut headers = struct_headers(s);
            headers.push(("Set-Cookie".to_string(), header));
            plain(rebuild_response(s, headers, None, None))
        }
        "header" => {
            arg_count(&label, args, 1, 1, span)?;
            let key = need_str(&label, &args[0], span)?;
            plain(match header_lookup(&struct_headers(s), &key) {
                Some(v) => Value::some(Value::string(v)),
                None => Value::none(),
            })
        }
        "body" => {
            arg_count(&label, args, 0, 0, span)?;
            plain(Value::string(field_str(s, "body")))
        }
        "status" => {
            arg_count(&label, args, 0, 0, span)?;
            plain(Value::Int(field_int(s, "status")))
        }
        "headers" => {
            arg_count(&label, args, 0, 0, span)?;
            plain(string_map(struct_headers(s)))
        }
        "is_success" => {
            arg_count(&label, args, 0, 0, span)?;
            let code = field_int(s, "status");
            plain(Value::Bool((200..300).contains(&code)))
        }
        "to_string" | "to_http" => {
            arg_count(&label, args, 0, 0, span)?;
            plain(Value::string(serialize_response(s, false, false)))
        }
        _ => Err(Signal::error(
            format!(
                "Response has no method `{}`; available: with_status, with_header, with_headers, with_body, with_content_type, with_cookie, with_cookie_attrs, header, body, status, headers, is_success, to_string",
                name
            ),
            Some(span),
        )),
    }
}

fn rebuild_response(s: &StructVal, headers: Vec<(String, String)>, status: Option<i64>, body: Option<String>) -> Value {
    let mut fields: Vec<(Rc<str>, Value)> = s.fields.clone();
    for (n, v) in fields.iter_mut() {
        match &**n {
            "headers" => *v = string_map(headers.clone()),
            "status" => {
                if let Some(code) = status {
                    *v = Value::Int(code);
                }
            }
            "body" => {
                if let Some(text) = &body {
                    *v = Value::string(text.clone());
                }
            }
            _ => {}
        }
    }
    Value::Struct(Rc::new(StructVal {
        name: s.name.clone(),
        fields,
    }))
}

// ---------------------------------------------------------------------------
// HTTP client
// ---------------------------------------------------------------------------

struct ParsedUrl {
    host: String,
    port: u16,
    path: String,
}

fn parse_url(url: &str) -> Result<ParsedUrl, String> {
    let lower = url.to_ascii_lowercase();
    let rest = if lower.starts_with("http://") {
        &url["http://".len()..]
    } else if lower.starts_with("https://") {
        return Err(
            "https is not supported by std.http: it speaks plain HTTP/1.1 only; use an http:// URL or put a TLS-terminating proxy in front"
                .to_string(),
        );
    } else {
        return Err(format!(
            "unsupported URL `{}`: expected an http:// URL",
            url
        ));
    };
    let (authority, path) = match rest.find('/') {
        Some(pos) => (&rest[..pos], &rest[pos..]),
        None => (rest, "/"),
    };
    if authority.is_empty() {
        return Err(format!("URL `{}` has no host", url));
    }
    let (host, port) = if authority.starts_with('[') {
        // IPv6 literal: [::1]:8080
        let close = authority
            .find(']')
            .ok_or_else(|| format!("URL `{}` has an unterminated IPv6 host", url))?;
        let host = &authority[..=close];
        let rest_port = &authority[close + 1..];
        let port = if let Some(p) = rest_port.strip_prefix(':') {
            p.parse::<u16>()
                .map_err(|_| format!("URL `{}` has an invalid port `{}`", url, p))?
        } else if rest_port.is_empty() {
            80
        } else {
            return Err(format!("URL `{}` has an invalid host", url));
        };
        (host.to_string(), port)
    } else {
        match authority.rsplit_once(':') {
            Some((h, p)) => {
                let port = p
                    .parse::<u16>()
                    .map_err(|_| format!("URL `{}` has an invalid port `{}`", url, p))?;
                (h.to_string(), port)
            }
            None => (authority.to_string(), 80),
        }
    };
    if host.is_empty() {
        return Err(format!("URL `{}` has no host", url));
    }
    if port == 0 {
        return Err(format!("URL `{}` has port 0", url));
    }
    Ok(ParsedUrl {
        host,
        port,
        path: path.to_string(),
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn client_request(
    method: &str,
    url: &str,
    extra_headers: &[(String, String)],
    body: &[u8],
    span: Span,
) -> Result<Value, Signal> {
    use std::io::{Read, Write};
    let parsed = match parse_url(url) {
        Ok(p) => p,
        Err(e) => return Ok(Value::err(Value::string(e))),
    };
    if !method.bytes().all(|b| b.is_ascii_uppercase() || b == b'-') || method.is_empty() {
        return Err(Signal::error(
            format!("`std.http.send`: `{}` is not a valid HTTP method", method),
            Some(span),
        ));
    }
    let addr = if parsed.host.starts_with('[') {
        format!("{}:{}", parsed.host, parsed.port)
    } else {
        format!("{}:{}", parsed.host, parsed.port)
    };
    let timeout = std::time::Duration::from_secs(15);
    let stream = match std::net::TcpStream::connect_timeout(
        &match addr.parse() {
            Ok(sa) => sa,
            Err(_) => match std::net::ToSocketAddrs::to_socket_addrs(&addr) {
                Ok(mut it) => match it.next() {
                    Some(sa) => sa,
                    None => {
                        return Ok(Value::err(Value::string(format!(
                            "cannot resolve host `{}`",
                            parsed.host
                        ))))
                    }
                },
                Err(e) => {
                    return Ok(Value::err(Value::string(format!(
                        "cannot resolve host `{}`: {}",
                        parsed.host, e
                    ))))
                }
            },
        },
        timeout,
    ) {
        Ok(s) => s,
        Err(e) => {
            return Ok(Value::err(Value::string(format!(
                "cannot connect to {}: {}",
                addr, e
            ))))
        }
    };
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    let mut stream = stream;
    let host_header = if parsed.port == 80 {
        parsed.host.clone()
    } else {
        format!("{}:{}", parsed.host, parsed.port)
    };
    let mut head = format!(
        "{} {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: cantle-http/0.1\r\nAccept: */*\r\nConnection: close\r\n",
        method, parsed.path, host_header
    );
    let mut seen: Vec<String> = Vec::new();
    for (k, v) in extra_headers {
        if k.eq_ignore_ascii_case("host")
            || k.eq_ignore_ascii_case("content-length")
            || k.eq_ignore_ascii_case("connection")
        {
            continue;
        }
        if let Err(e) = check_header(k, v) {
            return Err(Signal::error(e, Some(span)));
        }
        seen.push(k.to_ascii_lowercase());
        head.push_str(&format!("{}: {}\r\n", k, v));
    }
    if !body.is_empty() || method == "POST" || method == "PUT" || method == "PATCH" {
        head.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    head.push_str("\r\n");
    let mut payload = head.into_bytes();
    payload.extend_from_slice(body);
    if let Err(e) = stream.write_all(&payload) {
        return Ok(Value::err(Value::string(format!(
            "cannot send request to {}: {}",
            addr, e
        ))));
    }
    let _ = stream.flush();
    let mut buf: Vec<u8> = Vec::new();
    let mut tmp = [0u8; 8192];
    let head_end = loop {
        if let Some(pos) = find_header_end(&buf) {
            break pos;
        }
        if buf.len() > 128 * 1024 {
            return Ok(Value::err(Value::string(
                "response headers exceed 128 KiB".to_string(),
            )));
        }
        match stream.read(&mut tmp) {
            Ok(0) => {
                return Ok(Value::err(Value::string(
                    "connection closed before the response headers were complete".to_string(),
                )))
            }
            Ok(n) => buf.extend_from_slice(&tmp[..n]),
            Err(e) => {
                return Ok(Value::err(Value::string(format!(
                    "cannot read response from {}: {}",
                    addr, e
                ))))
            }
        }
    };
    let head_text = String::from_utf8_lossy(&buf[..head_end.0]).into_owned();
    buf.drain(..head_end.1);
    let mut lines = head_text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l));
    let status_line = lines.next().unwrap_or("");
    let mut sp = status_line.split_whitespace();
    let _version = sp.next().unwrap_or("");
    let status: i64 = match sp.next().and_then(|c| c.parse::<i64>().ok()) {
        Some(c) if (100..=599).contains(&c) => c,
        _ => {
            return Ok(Value::err(Value::string(format!(
                "malformed HTTP status line `{}`",
                status_line
            ))))
        }
    };
    let mut headers: Vec<(String, String)> = Vec::new();
    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim().to_string();
            if let Some(entry) = headers.iter_mut().find(|(ek, _)| *ek == key) {
                entry.1.push_str(", ");
                entry.1.push_str(&val);
            } else {
                headers.push((key, val));
            }
        }
    }
    const MAX_BODY: usize = 32 * 1024 * 1024;
    let mut body_bytes: Vec<u8> = Vec::new();
    let chunked = header_lookup(&headers, "transfer-encoding")
        .map(|v| v.to_ascii_lowercase().contains("chunked"))
        .unwrap_or(false);
    if method == "HEAD" || status == 204 || status == 304 {
        // No body.
    } else if chunked {
        // Read the rest of the stream, then decode chunks.
        loop {
            match stream.read(&mut tmp) {
                Ok(0) => break,
                Ok(n) => {
                    buf.extend_from_slice(&tmp[..n]);
                    if buf.len() > MAX_BODY {
                        return Ok(Value::err(Value::string(
                            "response body exceeds 32 MiB".to_string(),
                        )));
                    }
                }
                Err(e) => {
                    return Ok(Value::err(Value::string(format!(
                        "cannot read response body: {}",
                        e
                    ))))
                }
            }
        }
        match decode_chunked(&buf) {
            Ok(decoded) => body_bytes = decoded,
            Err(e) => return Ok(Value::err(Value::string(e))),
        }
    } else if let Some(len_text) = header_lookup(&headers, "content-length") {
        let len: usize = match len_text.trim().parse() {
            Ok(n) if n <= MAX_BODY => n,
            _ => {
                return Ok(Value::err(Value::string(format!(
                    "invalid or too large Content-Length `{}`",
                    len_text
                ))))
            }
        };
        while buf.len() < len {
            match stream.read(&mut tmp) {
                Ok(0) => break,
                Ok(n) => buf.extend_from_slice(&tmp[..n]),
                Err(e) => {
                    return Ok(Value::err(Value::string(format!(
                        "cannot read response body: {}",
                        e
                    ))))
                }
            }
        }
        body_bytes.extend_from_slice(&buf[..len.min(buf.len())]);
    } else {
        // Read until the server closes the connection.
        body_bytes.extend_from_slice(&buf);
        loop {
            match stream.read(&mut tmp) {
                Ok(0) => break,
                Ok(n) => {
                    body_bytes.extend_from_slice(&tmp[..n]);
                    if body_bytes.len() > MAX_BODY {
                        return Ok(Value::err(Value::string(
                            "response body exceeds 32 MiB".to_string(),
                        )));
                    }
                }
                Err(e) => {
                    return Ok(Value::err(Value::string(format!(
                        "cannot read response body: {}",
                        e
                    ))))
                }
            }
        }
    }
    Ok(Value::ok(response_value(
        status,
        headers,
        String::from_utf8_lossy(&body_bytes).into_owned(),
    )))
}

#[cfg(target_arch = "wasm32")]
fn client_request(
    _method: &str,
    _url: &str,
    _extra_headers: &[(String, String)],
    _body: &[u8],
    span: Span,
) -> Result<Value, Signal> {
    Err(Signal::error(
        "the HTTP client needs operating-system sockets, which are not available in the browser build",
        Some(span),
    ))
}

/// Decodes a `Transfer-Encoding: chunked` body.
fn decode_chunked(data: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut i = 0usize;
    loop {
        // Read the chunk-size line.
        let line_end = match data[i..].windows(2).position(|w| w == b"\r\n") {
            Some(p) => i + p,
            None => return Err("truncated chunked response: missing chunk size line".to_string()),
        };
        let line = String::from_utf8_lossy(&data[i..line_end]);
        let size_text = line.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(size_text, 16)
            .map_err(|_| format!("invalid chunk size `{}` in chunked response", size_text))?;
        i = line_end + 2;
        if size == 0 {
            break;
        }
        if i + size > data.len() {
            return Err("truncated chunked response: chunk shorter than announced".to_string());
        }
        out.extend_from_slice(&data[i..i + size]);
        i += size;
        if data[i..].starts_with(b"\r\n") {
            i += 2;
        }
        if out.len() > 32 * 1024 * 1024 {
            return Err("chunked response body exceeds 32 MiB".to_string());
        }
    }
    Ok(out)
}
