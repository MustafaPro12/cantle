# Server-side Cantle

Cantle can be used to write real network servers without leaving the language:
the interpreter ships TCP, UDP, HTTP/1.1 (server and client), cryptography,
synchronisation cells and raw operating-system access as standard modules, and
three packages (`http`, `auth`, `db`) build a small web stack on top of them.

Everything in this document is implemented in the interpreter and runs with
`cantle run` (or its alias `cantle serve`). Nothing needs a compiler or a
build step.

```cantle
use std.http.*
use std.io.println

fn main() {
    std.http.serve("127.0.0.1:8080", |req| {
        std.http.text("hello from Cantle, you asked for {req.path}")
    })
}
```

```
$ cantle serve hello.cnt
listening on http://127.0.0.1:8080
$ curl -i http://127.0.0.1:8080/
HTTP/1.1 200 OK
Content-Type: text/plain; charset=utf-8
Content-Length: 34
Connection: keep-alive

hello from Cantle, you asked for /
```

## Contents

- [std.net](#stdnet) — TCP listeners and streams, UDP sockets
- [std.http](#stdhttp) — HTTP/1.1 server, request and response values, client
- [std.crypto](#stdcrypto) — hashes, HMAC, PBKDF2, base64, hex, random bytes
- [std.cell](#stdcell) — shared mutable state for closures and handlers
- [std.sys, std.fs, std.io, std.process, std.time, std.env](#system-access) — the systems programming additions
- [Packages: http, auth, db](#packages)
- [Examples](#examples)
- [Limits](#limits)

## Conventions

Every fallible operation returns a `Result`: `Ok(value)` or `Err("message")`,
with an English message. `match` on the result, or the `?`-free helpers of the
packages, decide what to do. Functions that take a byte buffer accept either a
`String` (its UTF-8 bytes are used) or a `List<Int>` with values `0..=255`.
Binary results come back as `List<Int>`; the `*_decode` variants that end in
`_bytes` return `List<Int>`, the plain ones return a `String` and fail when the
bytes are not valid UTF-8.

Sockets and other OS handles are reference-counted values. Dropping the last
reference closes the socket; `close()` closes it eagerly and every later call
on that handle returns an `Err("... is closed")`.

## std.net

Functions are called by their full name (`std.net.tcp_listen(...)`) or after
`use std.net.*` / `use std.net.tcp_listen`.

| Function | Returns | Notes |
| --- | --- | --- |
| `std.net.tcp_listen(addr)` | `Result<TcpListener, String>` | Binds and listens. `addr` is `"127.0.0.1:8080"`, `"[::1]:8080"` or `"0.0.0.0:80"`. |
| `std.net.tcp_connect(addr)` | `Result<TcpStream, String>` | Connects, waiting as long as the OS allows. |
| `std.net.tcp_connect_timeout(addr, ms)` | `Result<TcpStream, String>` | Same with a connect timeout of 1 to 86 400 000 ms. |
| `std.net.udp_bind(addr)` | `Result<UdpSocket, String>` | Binds a UDP socket. |
| `std.net.resolve(host)` | `Result<List<String>, String>` | Resolves `"example.com"` or `"example.com:80"` to socket addresses. |

**TcpListener**

| Method | Returns | Notes |
| --- | --- | --- |
| `accept()` | `Result<TcpStream, String>` | Blocks until a client connects. |
| `accept_timeout(ms)` | `Result<Option<TcpStream>, String>` | `None` on timeout. |
| `local_addr()` / `port()` | `Result<String, String>` / `Result<Int, String>` | Address the listener is bound to. |
| `set_nonblocking(bool)` | `Result<Unit, String>` | |
| `close()` / `is_closed()` | `Unit` / `Bool` | |

**TcpStream**

| Method | Returns | Notes |
| --- | --- | --- |
| `read(max)` | `Result<String, String>` | Reads up to `max` bytes as UTF-8 text; `Ok("")` at end of stream. |
| `read_bytes(max)` | `Result<List<Int>, String>` | Same without UTF-8 validation. |
| `read_line()` | `Result<Option<String>, String>` | One line without the newline; `None` at end of stream. |
| `read_all()` | `Result<String, String>` | Reads until the peer closes. |
| `write(s)` / `write_all(s)` | `Result<Int, String>` | Writes text or bytes; `write_all` loops until everything is sent. |
| `shutdown()` | `Result<Unit, String>` | Half-closes the write side. |
| `peer_addr()` / `local_addr()` | `Result<String, String>` | |
| `set_read_timeout(ms)` / `set_write_timeout(ms)` | `Result<Unit, String>` | `0` disables the timeout. |
| `set_nodelay(bool)` | `Result<Unit, String>` | |
| `close()` / `is_closed()` | `Unit` / `Bool` | |

**UdpSocket**

| Method | Returns | Notes |
| --- | --- | --- |
| `send_to(data, addr)` | `Result<Int, String>` | Bytes sent. |
| `recv_from(max)` | `Result<{data: List<Int>, addr: String}, String>` | One datagram and its sender. |
| `local_addr()` | `Result<String, String>` | |
| `set_read_timeout(ms)` | `Result<Unit, String>` | |
| `close()` / `is_closed()` | `Unit` / `Bool` | |

```cantle
use std.net.*
use std.io.println

fn main() {
    let listener = match std.net.tcp_listen("127.0.0.1:7000") {
        Ok(l) => l
        Err(e) => { println("cannot listen: {e}"); return }
    }
    println("echo server on {listener.local_addr()}")
    loop {
        match listener.accept() {
            Ok(stream) => {
                let line = stream.read_line()
                match line {
                    Ok(Some(text)) => { stream.write_all("echo: {text}\n") }
                    _ => {}
                }
                stream.close()
            }
            Err(e) => println("accept failed: {e}")
        }
    }
}
```

## std.http

Functions are called by their full name (`std.http.text(...)`) or after
`use std.http.*`.

`Request` and `Response` are ordinary struct values, so field access and
pattern matching work on them.

| Request field | Type | Meaning |
| --- | --- | --- |
| `method` | `String` | Upper-case method, e.g. `"GET"`. |
| `path` | `String` | Decoded path without the query string. |
| `query_string` | `String` | Raw text after `?`. |
| `version` | `String` | `"HTTP/1.1"` or `"HTTP/1.0"`. |
| `headers` | `Map<String, String>` | Header names lower-cased. |
| `body` | `String` | Request body (see `max_body` below). |
| `params` | `Map<String, String>` | Values captured by `:name` and `*rest` route segments. |
| `remote_addr` | `String` | Peer address. |

| Response field | Type |
| --- | --- |
| `status` | `Int` |
| `headers` | `Map<String, String>` |
| `body` | `String` |

Request methods: `req.header(name)` (`Option<String>`), `req.query(name)`,
`req.form(name)`, `req.param(name)`, `req.cookie(name)`, `req.query_map()`,
`req.form_map()`, `req.params()`, `req.target()` (path plus query string).

Response methods (each returns a new `Response`; structs have value
semantics): `with_status(code)`, `with_header(name, value)`,
`with_headers(map)`, `with_body(text)`, `with_content_type(type)`,
`with_cookie(name, value)`, `with_cookie_attrs(name, value, attrs)`. Readers:
`resp.header(name)`, `resp.has_header(name)`, `resp.body()`, `resp.status()`,
`resp.headers()`, `resp.is_success()`.

**Constructors**

| Function | Result |
| --- | --- |
| `std.http.text(body)` | `200` with `text/plain; charset=utf-8` |
| `std.http.html(body)` | `200` with `text/html; charset=utf-8` |
| `std.http.json(text)` | `200` with `application/json; charset=utf-8` from a JSON string |
| `std.http.status(code)` | A response with that status and an empty body (chain `with_body`) |
| `std.http.response(status, content_type, body)` | Full control |
| `std.http.redirect(location)` / `std.http.redirect_with(status, location)` | `302` / custom |
| `std.http.file(path)` | Reads a file and guesses its content type; an unreadable file becomes a 404 text response |
| `std.http.not_found(body)` / `std.http.error(status, message)` | Plain 404 / error text |

The constructors return `200` responses; change the status with
`with_status(code)` (for example `std.http.text("missing").with_status(404)`)
or start from `std.http.status(code).with_body(text)`.

**Parsing and encoding helpers**

`std.http.parse_request(raw)` turns the bytes of a request into a `Request`
(used by the server loop; handy in tests), `std.http.new_request(method,
target, body)` builds one (`target` is the path plus optional query string). `std.http.url_encode(s)` / `std.http.url_decode(s)`,
`std.http.parse_query(qs)` → `Map<String, String>`, `std.http.parse_form(body)`,
`std.http.build_query(map)`, `std.http.cookie(name, value)`,
`std.http.parse_cookies(header)`, `std.http.parse_multipart(body,
content_type)` → `List<{name, filename, body}>`,
`std.http.content_type_for(path)`.

**Servers**

| Function | Notes |
| --- | --- |
| `std.http.serve(addr, handler)` | Binds `addr` and serves every request with `\|req\| -> Response`. Returns `Result<Unit, String>` when the listener closes or fails. |
| `std.http.server()` | An empty `Server` value for routing. |

`Server` methods: `get/post/put/delete/patch/options/head(path, handler)`,
`route(method, pattern, handler)`, `before(hook)` (`|req| -> Option<Response>`;
`Some(resp)` short-circuits), `after(hook)` (`|req, resp| -> Response`),
`not_found(handler)`, `static_files(prefix, dir)`, `keep_alive(bool)`,
`handle(req)` (runs the pipeline without a socket, returns a `Response`),
`serve(listener)` / `serve(addr)` (blocking accept loop), `routes()`,
`route_count()`.

Patterns support `:name` parameters (`/users/:id`) and a trailing `*rest`
wildcard (`/files/*path`). A `GET` route also answers `HEAD`. `..` in static
paths is rejected. The server is single-threaded: one request is handled at a
time, in order.

**Client** (plain HTTP/1.1 only; `https://` returns an error)

| Function | Returns |
| --- | --- |
| `std.http.get(url)` | `Result<Response, String>` |
| `std.http.post(url, body)` | `Result<Response, String>` |
| `std.http.send(method, url, headers, body)` | `Result<Response, String>` |

```cantle
use std.http.*
use std.io.println

fn main() {
    match std.http.get("http://example.com/") {
        Ok(resp) => println("status {resp.status}, {resp.body.len()} bytes")
        Err(e) => println("request failed: {e}")
    }
}
```

## std.crypto

Functions are called by their full name (`std.crypto.sha256(...)`) or after
`use std.crypto.*`. Digests return lower-case hex strings. Inputs may be a
`String` or a `List<Int>` of bytes.

| Function | Returns | Notes |
| --- | --- | --- |
| `sha256(data)` / `sha1(data)` / `md5(data)` | `String` | Lower-case hex digest. |
| `hmac_sha256(key, data)` | `String` | Lower-case hex. |
| `pbkdf2_sha256(password, salt, iterations, dk_len)` | `Result<String, String>` | Hex key; iterations 1..=10 000 000. |
| `base64_encode(data)` / `base64_decode(text)` | `String` / `Result<String, String>` | Standard alphabet with padding. |
| `base64_decode_bytes(text)` | `Result<List<Int>, String>` | No UTF-8 requirement. |
| `base64url_encode(data)` / `base64url_decode(text)` / `base64url_decode_bytes(text)` | | URL-safe alphabet, padding optional. |
| `hex_encode(data)` / `hex_decode(text)` / `hex_decode_bytes(text)` | | Even length required. |
| `ct_eq(a, b)` | `Bool` | Constant-time comparison. |
| `random_bytes(n)` | `Result<List<Int>, String>` | From the OS (`/dev/urandom`, `getrandom`); 0 to 1 MiB. |
| `random_hex(n)` | `Result<String, String>` | `n` random bytes as `2n` hex characters. |
| `random_token(n)` | `Result<String, String>` | Standard base64 of `n` random bytes (`n` from 1 to 4096). |
| `to_bytes(text)` / `from_bytes(bytes)` | `List<Int>` / `Result<String, String>` | UTF-8 conversion helpers. |

## std.cell

Closures capture variables **by value**, so a handler cannot mutate a local
`var` of the enclosing function. A `Cell` is a small shared box that closes the
gap: the handle is copied with the closure, the value inside is shared.

```cantle
use std.cell.*

fn main() {
    let count = std.cell.new(0)
    let bump = || count.update(|n| n + 1)
    bump()
    bump()
    println(count.get())   // 2
}
```

| Method | Notes |
| --- | --- |
| `std.cell.new(value)` | Creates a cell holding `value`. |
| `cell.get()` | Current value. |
| `cell.set(value)` / `cell.swap(value)` | Stores `value`, returns the previous one. |
| `cell.update(fn)` / `cell.modify(fn)` | Calls `fn(current)` and stores the result; returns the new value. |

`update` never holds the cell borrowed while `fn` runs, so `fn` may read or
update the same cell again. A cell is not thread-safe (see [Limits](#limits)).

## System access

Call these by their full names (`std.fs.list_dir(...)`, `std.time.sleep_ms(50)`, ...)
or after `use std.sys.*`, `use std.fs.*`, `use std.io.*`, `use std.process.*`,
`use std.time.*`, `use std.env.*`.

**std.sys** — raw operating-system access (Linux and macOS; elsewhere the
calls return a clear `Err`):

| Function | Notes |
| --- | --- |
| `std.sys.syscall(nr, a1, a2, a3, a4, a5, a6)` | Raw syscall; returns the raw result (negative errno on failure). |
| `std.sys.mmap(addr, length, prot, flags, fd, offset)` | Returns `Result<Int, String>` with the mapped address. `PROT_*` and `MAP_*` constants are provided (`std.sys.PROT_READ`, `std.sys.MAP_ANONYMOUS`, ...). |
| `std.sys.munmap(addr, length)` / `std.sys.mprotect(addr, length, prot)` | |
| `std.sys.fork()` / `std.sys.exec(path, argv)` / `std.sys.waitpid(pid)` | Process control. |
| `std.sys.exit_status(status)` | Decodes a wait status: exit code, or `128 + signal`. |
| `std.sys.getpid()` / `std.sys.getuid()` / `std.sys.geteuid()` | |
| `std.sys.kill(pid, signal)` | `std.sys.SIGTERM`, `std.sys.SIGKILL`, ... |
| `std.sys.strerror(errno)` | English description of an errno (0..=4095). |

**std.fs additions**: `list_dir(dir)` → `Result<List<String>, String>`,
`remove(path)`, `remove_dir_all(path)`, `create_dir(path)`,
`create_dir_all(path)`, `rename(from, to)`, `copy(from, to)`,
`metadata(path)` → `Result<{size: Int, is_dir: Bool, is_file: Bool}, String>`,
`size(path)`, `read_bytes(path)` → `Result<List<Int>, String>`,
`write_bytes(path, bytes)`.

**std.io additions**: `flush()`, `eprint(text)` (stderr, no newline),
`read_stdin_bytes(max)` → `Result<List<Int>, String>`.

**std.process**: `run(program, args)` → `Result<{status: Int, stdout: String,
stderr: String}, String>`; `run_with_env(program, args, env)` adds or replaces
environment variables (`Map<String, String>`). The program is searched on
`PATH`; a non-zero exit is still `Ok` with `status` set.

**std.time**: `sleep_ms(ms)` (0 to 3 600 000), plus the existing `now_ms`,
`now_ns`, `now_s`.

**std.env**: `set_var(name, value)`, `remove_var(name)`, `vars()` →
`Map<String, String>`, plus the existing `args`, `cwd`, `var`, `exit`.

## Packages

Three Cantle-written packages (in `packages/`, installed with
`cantle add http`, `cantle add auth`, `cantle add db` or imported by path)
build a complete small web stack:

| Package | What it gives you | Docs |
| --- | --- | --- |
| `http` | `App` with routes, `:params` and `*wildcards`, middleware (`before`/`after`), static files, logging, CORS, JSON/HTML/text responses, HTML templates and escaping, error pages, request helpers (`query`, `form`, `param`, `cookie`, `bearer`, `json_body`). | [packages/http/README.md](../packages/http/README.md) |
| `auth` | PBKDF2-HMAC-SHA256 password hashing (`hash_password`, `verify_password`, `needs_rehash`, `password_problems`), an in-memory `SessionStore` with expiring tokens, JWT HS256 (`jwt_sign`, `jwt_verify`, `jwt_decode`). | [packages/auth/README.md](../packages/auth/README.md) |
| `db` | A JSON collection file with atomic writes: `db.open(dir, name)` → `Db`; `collection(name)` → `Collection` with `insert`, `insert_with_id`, `get`, `get_at`, `update`, `update_at`, `delete`, `delete_at`, `all`, `count`, `find`, `reload`. | [packages/db/README.md](../packages/db/README.md) |

```cantle
use http
use json

fn main() {
    var app = http.new("greeter")
    app.log(true)
    app.get("/hello/:name", |req| {
        let name = http.param(req, "name")
        http.text(200, "Hello, {name}!")
    })
    app.get("/api/items/:id", |req| {
        let id = http.param(req, "id")
        http.json(200, json.object([("id", json.of_string(id))]))
    })
    app.post("/echo", |req| {
        match http.json_body(req) {
            Ok(body) => http.ok(body)
            Err(e) => http.json_error(400, "invalid JSON: {e}")
        }
    })
    app.serve("127.0.0.1:8080")
}
```

See `packages/http/README.md` for the full `App` reference (templates, static
files, CORS, cookies, `before`/`after` hooks).

## Examples

All three live under `examples/server/` and run with `cantle serve <dir>`:

| Example | Port | Shows |
| --- | --- | --- |
| `examples/server/rest_api` | 8080 | CRUD over JSON with routing parameters, query strings, validation and error statuses. |
| `examples/server/static_site` | 8081 | Static files, templates and an HTML error page. |
| `examples/server/sse` | 8082 | Server-sent events over a raw `std.net` connection. |

```
cantle serve examples/server/rest_api
curl -i http://127.0.0.1:8080/tasks
curl -i -X POST http://127.0.0.1:8080/tasks -H 'Content-Type: application/json' -d '{"title":"write docs"}'
```

`cantle serve` is an alias for `cantle run`: given a file it runs that file,
given a project directory it runs the `entry` named in the directory's
`Cantle.toml`.

## Limits

- **No TLS.** `std.http` and `std.net` speak plain TCP. The HTTP client rejects
  `https://` URLs with an error. Terminate TLS in a reverse proxy (nginx, Caddy,
  a cloud load balancer) in front of a Cantle server when you need it.
- **Single-threaded, one request at a time.** There is no thread module:
  interpreter values are reference-counted (`Rc`) and not `Send`, so
  `std.thread` is deliberately not provided. A slow client blocks the accept
  loop; use `accept_timeout`/`set_read_timeout` on raw sockets if you need to
  bound that. `std.sys.fork` can be used to spread work across processes on
  POSIX systems, at the cost of separate memory.
- **Sessions are in memory** (`packages/auth`): restarting the server logs
  everyone out. Persist them with `packages/db` if that matters.
- **`packages/db` is single-process.** The whole collection lives in memory and
  is rewritten atomically (temp file + rename) on every mutation. It is meant
  for thousands of entries, not millions, and assumes one process owns a
  collection at a time.
- **Closures capture by value.** Use `std.cell` for state that handlers share
  and mutate.
- **HTTP/1.1 features:** keep-alive is supported; `Transfer-Encoding: chunked`
  request bodies and request pipelining are not. Request bodies are capped
  (1 MiB by default in the server loop). Only plain `http://` in the client.
- **`std.sys`** is Linux/macOS only; in the browser build (`wasm32`) and on
  other platforms the calls return a clear "not available" error, and so do the
  socket functions of `std.net`.
