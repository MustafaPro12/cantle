//! Tests for the server-side standard library: `std.crypto`, `std.net`,
//! `std.http`, `std.sys` and the extended `std.fs`/`std.io`/`std.time`/
//! `std.env`/`std.process` functions.
//!
//! Programs run through the same path as `cantle run`; assertions use
//! `std.test.assert_eq` so a failing check is a normal runtime error.
use std::io::{Read, Write};
use std::net::TcpListener;
use std::rc::Rc;
use cantle_interp::{show, Interpreter, Program, RunError};
use cantle_parser::{parse, parse_fragment};

fn describe(interp: &Interpreter, err: RunError) -> String {
    match err {
        RunError::Runtime(e) => interp.render_error(&e),
        RunError::Exit(code) => format!("exit({})", code),
    }
}

fn build(src: &str) -> Interpreter {
    let parsed = parse(src, "test.cnt");
    let errors: Vec<String> = parsed
        .diagnostics
        .iter()
        .filter(|d| d.is_error())
        .map(|d| d.message.clone())
        .collect();
    assert!(errors.is_empty(), "unexpected syntax errors: {:?}", errors);
    let program = Program::build(&parsed.tree.root, src);
    Interpreter::new(Rc::new(program), "test.cnt", Rc::from(src), Vec::new())
}

fn run_ok(src: &str) {
    let mut interp = build(src);
    if let Err(e) = interp.run_main() {
        panic!("program failed unexpectedly: {}", describe(&interp, e));
    }
}

fn eval(src: &str) -> String {
    let parsed = parse_fragment(src, "<eval>");
    let errors: Vec<String> = parsed
        .diagnostics
        .iter()
        .filter(|d| d.is_error())
        .map(|d| d.message.clone())
        .collect();
    assert!(errors.is_empty(), "unexpected syntax errors: {:?}", errors);
    let program = Program::build(&parsed.tree.root, src);
    let mut interp = Interpreter::new(Rc::new(program), "<eval>", Rc::from(src), Vec::new())
        .with_io_prelude();
    match interp.eval_fragment(&parsed.tree) {
        Ok(Some(v)) => show(&v),
        Ok(None) => "()".to_string(),
        Err(e) => panic!("eval failed: {}", describe(&interp, e)),
    }
}

/// A scratch directory removed when the test ends.
struct TempDir {
    path: std::path::PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> TempDir {
        let mut path = std::env::temp_dir();
        let unique = format!(
            "cantle-stdlib-{}-{}-{}",
            tag,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        path.push(unique);
        std::fs::create_dir_all(&path).unwrap();
        TempDir { path }
    }

    fn str(&self) -> String {
        self.path.to_string_lossy().into_owned()
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

// ---------------------------------------------------------------------------
// std.crypto

#[test]
fn crypto_hash_vectors() {
    assert_eq!(
        eval(r#"std.crypto.sha256("abc")"#),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        eval(r#"std.crypto.sha256("")"#),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        eval(r#"std.crypto.sha1("abc")"#),
        "a9993e364706816aba3e25717850c26c9cd0d89d"
    );
    assert_eq!(
        eval(r#"std.crypto.md5("abc")"#),
        "900150983cd24fb0d6963f7d28e17f72"
    );
}

#[test]
fn crypto_hmac_and_pbkdf2() {
    assert_eq!(
        eval(r#"std.crypto.hmac_sha256("key", "The quick brown fox jumps over the lazy dog")"#),
        "f7bc83f430538424b13298e6aa6fb143ef4d59a14946175997479dbc2d1a3cd8"
    );
    assert_eq!(
        eval(r#"std.crypto.pbkdf2_sha256("password", "salt", 1, 32)"#),
        "120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b"
    );
    assert_eq!(
        eval(r#"std.crypto.pbkdf2_sha256("password", "salt", 2, 32)"#),
        "ae4d0c95af6b46d32d0adff928f06dd02a303f8ef3c251dfd6e2d85a95474c43"
    );
}

#[test]
fn crypto_base64_and_hex() {
    assert_eq!(eval(r#"std.crypto.base64_encode("hello")"#), "aGVsbG8=");
    assert_eq!(eval(r#"std.crypto.base64_encode("")"#), "");
    assert_eq!(eval(r#"std.crypto.base64_decode("aGVsbG8=")"#), "Ok(\"hello\")");
    assert_eq!(eval(r#"std.crypto.base64_decode("***")"#).starts_with("Err("), true);
    assert_eq!(
        eval(r#"std.crypto.base64url_encode(std.crypto.to_bytes("a?"))"#),
        "YT8"
    );
    assert_eq!(eval(r#"std.crypto.base64url_decode("YT8")"#), "Ok(\"a?\")");
    assert_eq!(
        eval(r#"std.crypto.base64_decode_bytes("AAEC")"#),
        "Ok([0, 1, 2])"
    );
    assert_eq!(eval(r#"std.crypto.hex_encode("hi")"#), "6869");
    assert_eq!(eval(r#"std.crypto.hex_decode("6869")"#), "Ok(\"hi\")");
    assert_eq!(eval(r#"std.crypto.hex_decode("zz")"#).starts_with("Err("), true);
    assert_eq!(eval(r#"std.crypto.hex_decode_bytes("00ff")"#), "Ok([0, 255])");
    assert_eq!(eval(r#"std.crypto.to_bytes("ABC")"#), "[65, 66, 67]");
    assert_eq!(eval(r#"std.crypto.from_bytes([104, 105])"#), "Ok(\"hi\")");
    assert_eq!(eval(r#"std.crypto.from_bytes([255]).is_err()"#), "true");
}

#[test]
fn crypto_compare_and_random() {
    assert_eq!(eval(r#"std.crypto.ct_eq("abc", "abc")"#), "true");
    assert_eq!(eval(r#"std.crypto.ct_eq("abc", "abd")"#), "false");
    assert_eq!(eval(r#"std.crypto.ct_eq("abc", "ab")"#), "false");
    assert_eq!(eval(r#"std.crypto.random_bytes(16).unwrap().len()"#), "16");
    assert_eq!(eval(r#"std.crypto.random_hex(8).unwrap().len()"#), "16");
    assert_eq!(eval(r#"std.crypto.random_token(24).unwrap().len() > 16"#), "true");
    // Two random tokens must not be equal (probability of a collision is nil).
    assert_eq!(
        eval(r#"std.crypto.random_token(16).unwrap() != std.crypto.random_token(16).unwrap()"#),
        "true"
    );
}

#[test]
fn crypto_argument_errors_are_clean() {
    // Out-of-range arguments are ordinary runtime errors with a clear message,
    // not panics or silent truncation.
    let failed = std::panic::catch_unwind(|| eval(r#"std.crypto.random_token(0)"#)).is_err();
    assert!(failed, "out-of-range token length must be a runtime error");
    let failed = std::panic::catch_unwind(|| eval(r#"std.crypto.pbkdf2_sha256("p", "s", 0, 32)"#)).is_err();
    assert!(failed, "zero iterations must be a runtime error");
}

// ---------------------------------------------------------------------------
// std.http: parsing, encoding, responses

#[test]
fn http_parse_request() {
    run_ok(
        r#"
use std.test.assert_eq
use std.http.*
fn main() {
    let raw = "POST /items/7?sort=asc&limit=10 HTTP/1.1\r\nHost: example.com\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{{}}"
    let req = parse_request(raw).unwrap()
    assert_eq(req.method, "POST")
    assert_eq(req.path, "/items/7")
    assert_eq(req.query_string, "sort=asc&limit=10")
    assert_eq(req.version, "HTTP/1.1")
    assert_eq(req.header("host"), Some("example.com"))
    assert_eq(req.header("HOST"), Some("example.com"))
    assert_eq(req.has_header("content-type"), true)
    assert_eq(req.has_header("x-missing"), false)
    assert_eq(req.query("sort"), Some("asc"))
    assert_eq(req.query("limit"), Some("10"))
    assert_eq(req.query("none"), None)
    assert_eq(req.body, "{{}}")
    assert_eq(req.target(), "/items/7?sort=asc&limit=10")
    assert_eq(req.query_map().get("sort"), Some("asc"))
    assert_eq(parse_request("not a request").is_err(), true)
    assert_eq(parse_request("GET / HTTP/1.1\r\nbad header\r\n\r\n").is_err(), true)
}
"#,
    );
}

#[test]
fn http_url_encoding_and_query() {
    assert_eq!(eval(r#"std.http.url_encode("a b&c=d/e?")"#), "a%20b%26c%3Dd%2Fe%3F");
    assert_eq!(eval(r#"std.http.url_decode("a%20b%26c")"#), "Ok(\"a b&c\")");
    assert_eq!(eval(r#"std.http.url_decode("a+b")"#), "Ok(\"a b\")");
    assert_eq!(
        eval(r#"std.http.parse_query("a=1&b=two%20words&empty=")"#),
        "{\"a\": \"1\", \"b\": \"two words\", \"empty\": \"\"}"
    );
    assert_eq!(
        eval(r#"std.http.build_query([["b", "2"], ["a", "x y"]])"#),
        "b=2&a=x%20y"
    );
    assert_eq!(
        eval(r#"std.http.parse_form("name=Ada+Lovelace&role=admin")"#),
        "{\"name\": \"Ada Lovelace\", \"role\": \"admin\"}"
    );
    assert_eq!(eval(r#"std.http.content_type_for("app.css")"#), "text/css; charset=utf-8");
    assert_eq!(eval(r#"std.http.content_type_for("a.PNG")"#), "image/png");
    assert_eq!(eval(r#"std.http.content_type_for("x.unknown")"#), "application/octet-stream");
}

#[test]
fn http_cookies_and_multipart() {
    assert_eq!(
        eval(r#"std.http.parse_cookies("a=1; b=two; c=x%20y")"#),
        "{\"a\": \"1\", \"b\": \"two\", \"c\": \"x%20y\"}"
    );
    assert_eq!(
        eval(r#"std.http.cookie("sid", "abc")"#),
        "sid=abc; Path=/; HttpOnly"
    );
    run_ok(
        r#"
use std.test.assert_eq
use std.http.*
fn main() {
    let boundary = "X"
    let body = "--X\r\nContent-Disposition: form-data; name=\"field\"\r\n\r\nvalue\r\n--X\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a.txt\"\r\nContent-Type: text/plain\r\n\r\nhello file\r\n--X--\r\n"
    let ct = "multipart/form-data; boundary=X"
    let parts = parse_multipart(ct, body).unwrap()
    assert_eq(parts.len(), 2)
    assert_eq(parts[0].name, "field")
    assert_eq(parts[0].data, "value")
    assert_eq(parts[1].name, "file")
    assert_eq(parts[1].filename, "a.txt")
    assert_eq(parts[1].content_type, "text/plain")
    assert_eq(parts[1].data, "hello file")
    assert_eq(parse_multipart("text/plain", body).is_err(), true)
    let _ = boundary
}
"#,
    );
}

#[test]
fn http_response_builders() {
    run_ok(
        r#"
use std.test.assert_eq
use std.http.*
fn main() {
    let t = text("hi")
    assert_eq(t.status, 200)
    assert_eq(t.header("content-type"), Some("text/plain; charset=utf-8"))
    assert_eq(t.body, "hi")
    assert_eq(t.is_success(), true)

    let h = html("<p>x</p>")
    assert_eq(h.header("content-type"), Some("text/html; charset=utf-8"))

    let j = json("{{\"a\":1}}")
    assert_eq(j.header("content-type"), Some("application/json"))

    let created = response(201, "application/json", "{{\"id\":1}}")
        .with_header("X-Trace", "abc")
        .with_cookie("sid", "xyz")
    assert_eq(created.status, 201)
    assert_eq(created.header("x-trace"), Some("abc"))
    assert_eq(created.header("set-cookie"), Some("sid=xyz; Path=/; HttpOnly"))
    assert_eq(created.is_success(), true)

    let missing = not_found("gone")
    assert_eq(missing.status, 404)
    assert_eq(missing.is_success(), false)

    let bad = error(422, "invalid")
    assert_eq(bad.status, 422)

    let r = redirect("/login")
    assert_eq(r.status, 302)
    assert_eq(r.header("location"), Some("/login"))
    let r2 = redirect_with("/new", 301)
    assert_eq(r2.status, 301)

    let body_only = status(204).with_body("ignored")
    assert_eq(body_only.status, 204)

    let s = created.to_string()
    assert_eq(s.starts_with("HTTP/1.1 201 Created\r\n"), true)
    assert_eq(s.contains("Content-Length: 8\r\n"), true)
    assert_eq(s.ends_with("\r\n\r\n{{\"id\":1}}"), true)
}
"#,
    );
}

#[test]
fn http_serve_accepts_an_address_or_a_listener() {
    // An address that cannot be bound comes back as Err without blocking.
    run_ok(
        r#"
use std.test.assert_eq
use std.http.*
fn main() {
    let bad = serve("256.256.256.256:99999", |req| text("never"))
    assert_eq(bad.is_err(), true)
    match bad {
        Err(msg) => assert_eq(msg.starts_with("cannot listen on "), true)
        Ok(_) => assert_eq("serve should have failed", "")
    }
    let taken = std.net.tcp_listen("127.0.0.1:0")
    match taken {
        Ok(listener) => {
            let port = listener.port()
            match port {
                Ok(p) => {
                    let again = serve("127.0.0.1:{p}", |req| text("never"))
                    assert_eq(again.is_err(), true)
                    match again {
                        Err(msg) => assert_eq(msg.contains("cannot listen on"), true)
                        Ok(_) => assert_eq("second bind should have failed", "")
                    }
                }
                Err(e) => assert_eq(e, "")
            }
        }
        Err(e) => assert_eq(e, "")
    }
}
"#,
    );
    // Anything that is neither an address nor a listener is a clean error.
    let mut interp = build("use std.http.*\nfn main() { serve(42, |req| text(\"x\")) }");
    match interp.run_main() {
        Ok(_) => panic!("serve(42, ...) should fail"),
        Err(e) => {
            let text = describe(&interp, e);
            assert!(text.contains("expects a TcpListener from net.tcp_listen"), "{}", text);
        }
    }
}
#[test]
fn http_server_routing_params_and_middleware() {
    run_ok(
        r#"
use std.test.assert_eq
use std.http.*
fn main() {
    let app = server()
    app.before(|req| {
        if req.header("x-block") == Some("1") {
            Some(text("blocked").with_status(403))
        } else {
            None
        }
    })
    app.after(|req, resp| {
        resp.with_header("X-App", "cantle")
    })
    app.get("/", |req| { html("<h1>home</h1>") })
    app.get("/users/:id", |req| {
        let id = req.param("id").unwrap_or("?")
        text("user {id}")
    })
    app.get("/users/:id/posts/:post", |req| {
        let id = req.param("id").unwrap_or("?")
        let post = req.param("post").unwrap_or("?")
        text("user {id} post {post}")
    })
    app.post("/users", |req| {
        response(201, "text/plain", "created {req.body}")
    })
    app.get("/files/*rest", |req| {
        let rest = req.param("rest").unwrap_or("")
        text("wild:{rest}")
    })
    app.not_found(|req| { error(404, "missing {req.path}") })

    assert_eq(app.route_count(), 5)

    let home = app.handle(new_request("GET", "/"))
    assert_eq(home.status, 200)
    assert_eq(home.body, "<h1>home</h1>")
    assert_eq(home.header("x-app"), Some("cantle"))

    let user = app.handle(new_request("GET", "/users/42"))
    assert_eq(user.status, 200)
    assert_eq(user.body, "user 42")

    let post = app.handle(new_request("GET", "/users/42/posts/9"))
    assert_eq(post.body, "user 42 post 9")

    // A literal route beats a parameter route.
    let created = app.handle(new_request("POST", "/users", "ada"))
    assert_eq(created.status, 201)
    assert_eq(created.body, "created ada")

    // Wrong method falls through to the 404 handler.
    let wrong = app.handle(new_request("DELETE", "/users/42"))
    assert_eq(wrong.status, 404)
    assert_eq(wrong.body, "missing /users/42")

    let wild = app.handle(new_request("GET", "/files/a/b/c.txt"))
    assert_eq(wild.body, "wild:a/b/c.txt")

    let blocked = app.handle(new_request("GET", "/").with_header("x-block", "1"))
    assert_eq(blocked.status, 403)
    assert_eq(blocked.body, "blocked")

    // A handler that returns a plain string becomes a 200 text response.
    let plain = server()
    plain.get("/s", |req| { "just text" })
    assert_eq(plain.handle(new_request("GET", "/s")).body, "just text")

    // A handler that returns something else is a 500 with a clear message.
    let broken = server()
    broken.get("/n", |req| { 42 })
    let b = broken.handle(new_request("GET", "/n"))
    assert_eq(b.status, 500)
    assert_eq(b.body.contains("expected a Response"), true)

    // HEAD falls back to GET in direct dispatch; the wire layer omits the
    // body while keeping the Content-Length of the GET response.
    let head = app.handle(new_request("HEAD", "/"))
    assert_eq(head.status, 200)
    assert_eq(head.body, "<h1>home</h1>")
}
"#,
    );
}

#[test]
fn http_server_static_files() {
    let dir = TempDir::new("static");
    std::fs::create_dir_all(dir.path.join("sub")).unwrap();
    std::fs::write(dir.path.join("index.html"), "<h1>static home</h1>").unwrap();
    std::fs::write(dir.path.join("app.js"), "console.log(1)").unwrap();
    std::fs::write(dir.path.join("sub/data.json"), "{\"ok\":true}").unwrap();
    let program = r#"
use std.test.assert_eq
use std.http.*
fn main() {
    let app = server()
    app.static_files("/assets", "__DIR__")
    let home = app.handle(new_request("GET", "/assets"))
    assert_eq(home.status, 200)
    assert_eq(home.body, "<h1>static home</h1>")
    assert_eq(home.header("content-type"), Some("text/html; charset=utf-8"))

    let js = app.handle(new_request("GET", "/assets/app.js"))
    assert_eq(js.status, 200)
    assert_eq(js.header("content-type"), Some("text/javascript; charset=utf-8"))
    assert_eq(js.header("x-content-type-options"), Some("nosniff"))

    let data = app.handle(new_request("GET", "/assets/sub/data.json"))
    assert_eq(data.body, "{{\"ok\":true}}")
    assert_eq(data.header("content-type"), Some("application/json"))

    let missing = app.handle(new_request("GET", "/assets/nope.txt"))
    assert_eq(missing.status, 404)

    // Traversal attempts never escape the directory.
    let evil = app.handle(new_request("GET", "/assets/../../etc/passwd"))
    assert_eq(evil.status, 404)
    let encoded = app.handle(new_request("GET", "/assets/%2e%2e/%2e%2e/etc/passwd"))
    assert_eq(encoded.status, 404)
}
"#;
    let src = program.replace("__DIR__", &dir.str().replace('\\', "/"));
    run_ok(&src);
}

// ---------------------------------------------------------------------------
// std.http client + std.net

#[test]
fn http_client_talks_to_a_rust_server() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = std::thread::spawn(move || {
        for _ in 0..2 {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 4096];
            let mut req = Vec::new();
            loop {
                let n = stream.read(&mut buf).unwrap();
                if n == 0 {
                    break;
                }
                req.extend_from_slice(&buf[..n]);
                if req.windows(4).any(|w| w == b"\r\n\r\n") {
                    break;
                }
            }
            let text = String::from_utf8_lossy(&req).into_owned();
            let body = if text.starts_with("POST") {
                let len = text
                    .lines()
                    .find_map(|l| {
                        let (k, v) = l.split_once(':')?;
                        if k.eq_ignore_ascii_case("content-length") {
                            v.trim().parse::<usize>().ok()
                        } else {
                            None
                        }
                    })
                    .unwrap_or(0);
                let head_len = text.find("\r\n\r\n").map(|i| i + 4).unwrap_or(text.len());
                let have = text.len().saturating_sub(head_len);
                let mut rest = Vec::new();
                while have + rest.len() < len {
                    let n = stream.read(&mut buf).unwrap();
                    if n == 0 {
                        break;
                    }
                    rest.extend_from_slice(&buf[..n]);
                }
                let mut all = req[head_len.min(req.len())..].to_vec();
                all.extend_from_slice(&rest);
                format!("got {}", String::from_utf8_lossy(&all))
            } else {
                "hello from rust".to_string()
            };
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nX-Test: yes\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(resp.as_bytes()).unwrap();
            stream.flush().unwrap();
        }
    });
    let src = format!(
        r#"
use std.test.assert_eq
use std.http.*
fn main() {{
    let r = get("http://{addr}/hello?x=1").unwrap()
    assert_eq(r.status, 200)
    assert_eq(r.body, "hello from rust")
    assert_eq(r.header("x-test"), Some("yes"))
    assert_eq(r.header("content-type"), Some("text/plain"))
    assert_eq(r.is_success(), true)

    let p = post("http://{addr}/submit", "payload").unwrap()
    assert_eq(p.body, "got payload")

    // Connection failures are Err results, not panics.
    assert_eq(get("http://127.0.0.1:1/nothing").is_err(), true)
    // The client speaks plain HTTP only and says so.
    let https = get("https://example.com/")
    assert_eq(https.is_err(), true)
}}
"#,
        addr = addr
    );
    run_ok(&src);
    handle.join().unwrap();
}

#[test]
fn net_tcp_client_roundtrip() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let handle = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut buf = [0u8; 64];
        let n = stream.read(&mut buf).unwrap();
        let text = String::from_utf8_lossy(&buf[..n]).into_owned();
        stream.write_all(format!("echo:{}\n", text).as_bytes()).unwrap();
        stream.flush().unwrap();
    });
    let src = format!(
        r#"
use std.test.assert_eq
use std.net.*
fn main() {{
    let s = tcp_connect("{addr}").unwrap()
    assert_eq(s.peer_addr().is_ok(), true)
    assert_eq(s.local_addr().is_ok(), true)
    s.set_nodelay(true).unwrap()
    s.write_all("ping").unwrap()
    let line = s.read_line().unwrap()
    assert_eq(line, "echo:ping")
    assert_eq(s.is_closed(), false)
    s.close()
    assert_eq(s.is_closed(), true)
    // Using a closed stream is an Err, not a crash.
    assert_eq(s.write("x").is_err(), true)
    assert_eq(s.read_line().is_err(), true)
}}
"#,
        addr = addr
    );
    run_ok(&src);
    handle.join().unwrap();
}

#[test]
fn net_tcp_listener_accept_and_echo() {
    // Reserve a free port, then hand it to the Cantle program.
    let probe = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = probe.local_addr().unwrap();
    drop(probe);
    let port = addr.port();
    let handle = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(250));
        for _ in 0..40 {
            if let Ok(mut stream) = std::net::TcpStream::connect(addr) {
                stream.write_all(b"hello tcp").unwrap();
                let mut buf = [0u8; 64];
                let n = stream.read(&mut buf).unwrap();
                let reply = String::from_utf8_lossy(&buf[..n]).into_owned();
                assert_eq!(reply, "HELLO TCP");
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        panic!("could not connect to the Cantle listener");
    });
    let src = format!(
        r#"
use std.test.assert_eq
use std.net.*
fn main() {{
    let l = tcp_listen("127.0.0.1:{port}").unwrap()
    let port = l.port().unwrap()
    assert_eq(port > 0, true)
    assert_eq(l.local_addr().unwrap().starts_with("127.0.0.1:"), true)
    // No client yet: a short timeout returns Ok(None).
    let none = l.accept_timeout(30).unwrap()
    assert_eq(none.is_none(), true)
    var conn = None
    for i in 0..<200 {{
        let got = l.accept_timeout(50).unwrap()
        if got.is_some() {{
            conn = got
            break
        }}
    }}
    let stream = conn.unwrap()
    let data = stream.read(64).unwrap()
    assert_eq(data, "hello tcp")
    stream.write_all(data.to_uppercase()).unwrap()
    stream.shutdown().unwrap()
    stream.close()
    l.close()
    assert_eq(l.is_closed(), true)
    assert_eq(l.accept().is_err(), true)
}}
"#
    );
    run_ok(&src);
    handle.join().unwrap();
}

#[test]
fn net_udp_roundtrip() {
    let src = r#"
use std.test.assert_eq
use std.net.*
fn main() {
    let a = udp_bind("127.0.0.1:0").unwrap()
    let b = udp_bind("127.0.0.1:0").unwrap()
    let addr_a = a.local_addr().unwrap()
    b.set_read_timeout(2000).unwrap()
    b.send_to("ping udp", addr_a).unwrap()
    let d = a.recv_from(64).unwrap()
    assert_eq(d.data, "ping udp")
    assert_eq(d.bytes, [112, 105, 110, 103, 32, 117, 100, 112])
    a.send_to("pong", d.addr).unwrap()
    let back = b.recv_from(64).unwrap()
    assert_eq(back.data, "pong")
    a.close()
    assert_eq(a.is_closed(), true)
    assert_eq(a.recv_from(8).is_err(), true)
}
"#;
    run_ok(src);
}

#[test]
fn net_resolve_localhost() {
    let out = eval(r#"std.net.resolve("localhost").is_ok()"#);
    assert_eq!(out, "true");
    assert_eq!(eval(r#"std.net.tcp_connect("127.0.0.1:1").is_err()"#), "true");
    assert_eq!(eval(r#"std.net.tcp_connect("not an address").is_err()"#), "true");
}

// ---------------------------------------------------------------------------
// std.sys, std.fs, std.io, std.time, std.env, std.process

#[test]
fn sys_identity_and_strerror() {
    assert_eq!(eval("std.sys.getpid() > 0"), "true");
    assert_eq!(eval("std.sys.getuid() >= 0"), "true");
    assert_eq!(eval("std.sys.geteuid() >= 0"), "true");
    assert_eq!(eval("std.sys.strerror(2)"), "No such file or directory");
    assert_eq!(eval("std.sys.SIGTERM"), "15");
    assert_eq!(eval("std.sys.PROT_READ + std.sys.PROT_WRITE"), "3");
}

#[test]
fn sys_raw_syscall_matches_getpid() {
    let nr = if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        39
    } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        172
    } else {
        0
    };
    if nr == 0 {
        return;
    }
    let out = eval(&format!(
        "std.sys.syscall({}, 0, 0, 0, 0, 0, 0) == std.sys.getpid()",
        nr
    ));
    assert_eq!(out, "true");
}

#[test]
fn sys_mmap_munmap_mprotect() {
    let src = r#"
use std.test.assert_eq
use std.sys.*
fn main() {
    let len = 8192
    let p = mmap(0, len, PROT_READ + PROT_WRITE, MAP_PRIVATE + MAP_ANONYMOUS, -1, 0).unwrap()
    assert_eq(p != 0, true)
    assert_eq(mprotect(p, len, PROT_READ).is_ok(), true)
    assert_eq(munmap(p, len).is_ok(), true)
    assert_eq(mmap(0, 0, PROT_READ, MAP_PRIVATE + MAP_ANONYMOUS, -1, 0).is_err(), true)
    assert_eq(munmap(p, 0).is_err(), true)
}
"#;
    run_ok(src);
}

#[test]
fn sys_fork_waitpid_and_process_run() {
    let src = r#"
use std.test.assert_eq
use std.sys.*
use std.process.*
fn main() {
    // run: exit code, stdout and stderr of a child process.
    let ok = run("echo", ["hello", "child"]).unwrap()
    assert_eq(ok.status, 0)
    assert_eq(ok.stdout, "hello child\n")
    assert_eq(ok.stderr, "")

    let fail = run("sh", ["-c", "echo oops 1>&2; exit 3"]).unwrap()
    assert_eq(fail.status, 3)
    assert_eq(fail.stderr, "oops\n")
    assert_eq(fail.stdout, "")

    assert_eq(run("/nonexistent/program", []).is_err(), true)

    // run_with_env replaces the child environment.
    let env = run_with_env("sh", ["-c", "echo $CANTLE_TEST_VAR"], ["CANTLE_TEST_VAR=42"]).unwrap()
    assert_eq(env.stdout, "42\n")

    // fork + exec + waitpid.
    let pid = fork().unwrap()
    assert_eq(pid >= 0, true)
    if pid == 0 {
        exec("/bin/echo", ["forked"], ["PATH=/usr/bin:/bin"])
        // exec only returns on failure.
        exit_status(127)
    }
    let status = waitpid(pid)
    assert_eq(status.is_ok(), true)
    assert_eq(exit_status(status.unwrap()), 0)
}
"#;
    run_ok(src);
}

#[test]
fn fs_extras() {
    let dir = TempDir::new("fs");
    let program = r#"
use std.test.assert_eq
use std.fs.*
fn main() {
    let base = "__BASE__"
    assert_eq(create_dir("{base}/a").is_ok(), true)
    assert_eq(create_dir("{base}/a").is_err(), true)
    assert_eq(create_dir_all("{base}/b/c/d").is_ok(), true)

    write_bytes("{base}/a/data.bin", [1, 2, 3, 255]).unwrap()
    assert_eq(size("{base}/a/data.bin").unwrap(), 4)
    assert_eq(read_bytes("{base}/a/data.bin").unwrap(), [1, 2, 3, 255])

    let meta = metadata("{base}/a/data.bin").unwrap()
    assert_eq(meta.get("is_file"), Some(true))
    assert_eq(meta.get("is_dir"), Some(false))
    assert_eq(meta.get("size"), Some(4))
    let dir_meta = metadata("{base}/a").unwrap()
    assert_eq(dir_meta.get("is_dir"), Some(true))

    assert_eq(copy("{base}/a/data.bin", "{base}/a/copy.bin").is_ok(), true)
    assert_eq(rename("{base}/a/copy.bin", "{base}/a/moved.bin").is_ok(), true)
    assert_eq(exists("{base}/a/moved.bin"), true)

    let entries = list_dir("{base}/a").unwrap()
    assert_eq(entries.len(), 2)
    assert_eq(entries.contains("data.bin"), true)
    assert_eq(entries.contains("moved.bin"), true)

    assert_eq(remove("{base}/a/moved.bin").is_ok(), true)
    assert_eq(exists("{base}/a/moved.bin"), false)
    assert_eq(remove_dir_all("{base}/b").is_ok(), true)
    assert_eq(exists("{base}/b"), false)
    assert_eq(metadata("{base}/missing").is_err(), true)
    assert_eq(list_dir("{base}/missing").is_err(), true)
}
"#;
    let src = program.replace("__BASE__", &dir.str().replace('\\', "/"));
    run_ok(&src);
}

#[test]
fn time_sleep_and_env() {
    let src = r#"
use std.test.assert_eq
use std.time.sleep_ms
use std.time.now_ms
fn main() {
    let before = now_ms()
    sleep_ms(30)
    let after = now_ms()
    assert_eq(after - before >= 20, true)

    assert_eq(std.env.var("CANTLE_STDLIB_TEST_VAR"), None)
    std.env.set_var("CANTLE_STDLIB_TEST_VAR", "yes")
    assert_eq(std.env.var("CANTLE_STDLIB_TEST_VAR"), Some("yes"))
    let all = std.env.vars()
    assert_eq(all.get("CANTLE_STDLIB_TEST_VAR"), Some("yes"))
    std.env.remove_var("CANTLE_STDLIB_TEST_VAR")
    assert_eq(std.env.var("CANTLE_STDLIB_TEST_VAR"), None)
    assert_eq(std.env.cwd().is_empty(), false)
}
"#;
    run_ok(src);
}

#[test]
fn io_flush_and_eprint_are_callable() {
    let src = r#"
use std.test.assert_eq
use std.io.*
fn main() {
    flush()
    eprint("")
    assert_eq(true, true)
}
"#;
    run_ok(src);
}
// ---------------------------------------------------------------------------
// std.cell: shared mutable state
#[test]
fn cell_holds_shared_mutable_state() {
    let src = r#"
use std.test.assert_eq
fn make_counter() -> Any {
    std.cell.new(0)
}
fn main() {
    let hits = std.cell.new(0)
    assert_eq(hits.get(), 0)
    let copy = hits
    assert_eq(copy.set(5), 0)
    assert_eq(hits.get(), 5)
    assert_eq(hits.update(|n| n + 1), 6)
    assert_eq(copy.get(), 6)
    // A handle returned from a function keeps its own storage.
    let counter = make_counter()
    assert_eq(counter.update(|n| n + 1), 1)
    assert_eq(counter.update(|n| n + 1), 2)
    assert_eq(counter.get(), 2)
    // Closures capture the handle, not the storage, so updates persist.
    let bump = || { hits.update(|n| n + 1) }
    assert_eq(bump(), 7)
    assert_eq(bump(), 8)
    assert_eq(hits.get(), 8)
    // Reading the cell from inside its own update is safe.
    assert_eq(hits.update(|n| hits.get() + n), 16)
    // Any value can live in a cell, including maps that handlers mutate.
    let table = std.cell.new(Map::new())
    table.update(|m| {
        var copy = m
        copy.insert("a", 1)
        copy
    })
    assert_eq(table.get().get("a"), Some(1))
}
"#;
    run_ok(src);
}
#[test]
fn cell_method_errors_are_clean() {
    let failed = std::panic::catch_unwind(|| eval(r#"std.cell.new(1).update(42)"#)).is_err();
    assert!(failed, "updating a cell with a non-callable must be a runtime error");
    let failed = std::panic::catch_unwind(|| eval(r#"std.cell.new(1).get(2)"#)).is_err();
    assert!(failed, "get with an argument must be a runtime error");
    let failed = std::panic::catch_unwind(|| eval(r#"std.cell.new(1).set()"#)).is_err();
    assert!(failed, "set without a value must be a runtime error");
    let failed = std::panic::catch_unwind(|| eval(r#"std.cell.new(1).nope()"#)).is_err();
    assert!(failed, "unknown Cell methods must be a runtime error");
    let failed = std::panic::catch_unwind(|| eval(r#"std.cell.new()"#)).is_err();
    assert!(failed, "new without a value must be a runtime error");
    assert_eq!(eval(r#"std.cell.new("x").get()"#), "x");
}
