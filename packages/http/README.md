# http

A small web framework for Cantle, built on the `std.http` standard module and
the `json` package. It gives you one `App` value that owns the routes,
middleware, static files and error pages, plus helpers for the things every
server needs: JSON responses, HTML templates, cookies, request logging and
CORS.

```cantle
use http
use json

fn main() {
    var app = http.new("demo")
    app.log(true)

    app.get("/", |req| http.html(200, http.page("Home", "<h1>Hello from Cantle</h1>")))

    app.get("/hello/:name", |req| {
        let name = http.param(req, "name")
        http.text(200, "Hello, {name}!")
    })

    app.get("/api/items/:id", |req| {
        let id = http.param(req, "id")
        http.json(200, json.object([("id", json.of_string(id))]))
    })

    app.serve("127.0.0.1:8080")
}
```

Run it with `cantle run main.cnt` and open `http://127.0.0.1:8080/`.

## App

| Method | What it does |
| --- | --- |
| `http.new(name)` / `http.new_app()` | Create an `App`. The default 404 handler renders the built-in HTML error page. |
| `app.get/post/put/patch/delete/options/head(path, handler)` | Register a route. Handlers are `\|req\| { ... }` closures returning a `Response`; returning a `String` sends it as `200 text/plain`. |
| `app.route(method, path, handler)` | Register a route for any method name. |
| `app.before(hook)` | `\|req\| -> Option<Response>`; returning `Some(resp)` short-circuits the request (the response still passes through `after` hooks). |
| `app.after(hook)` | `\|req, resp\| -> Response`; rewrites the response of every request. |
| `app.not_found(handler)` | Replace the 404 handler. |
| `app.static_files(prefix, dir)` | Serve files from `dir` under `prefix`; `..` traversal is rejected. |
| `app.keep_alive(bool)` | Turn HTTP keep-alive on or off (on by default). |
| `app.log(bool)` | Print one line per request: `[name] GET /path -> 200 (12 bytes)`. |
| `app.cors(origin)` | Answer `OPTIONS` preflight with `204` and add `Access-Control-Allow-Origin` to every response. |
| `app.handle(req)` | Run the whole pipeline without a socket (great for tests). |
| `app.serve(addr)` | Bind `addr`, print a startup line and serve until the process exits. |
| `app.serve_listener(listener)` | Serve on an already bound `std.net.TcpListener`. |
| `app.routes()` / `app.route_count()` | Inspect the route table. |

Route patterns support `:name` parameters (`/users/:id`) and a trailing `*rest`
wildcard (`/files/*path`). A `GET` route also answers `HEAD`.

## Responses

| Function | Result |
| --- | --- |
| `http.text(status, body)` | `text/plain; charset=utf-8` |
| `http.html(status, body)` | `text/html; charset=utf-8` |
| `http.json(status, value)` | `application/json; charset=utf-8` from a `json.Json` value |
| `http.ok(value)` / `http.created(value)` | `200` / `201` JSON |
| `http.no_content()` | `204` with an empty body |
| `http.json_error(status, message)` | `{"error": "<message>"}` |
| `http.redirect(location)` / `http.redirect_with(status, location)` | `302` / custom redirect |
| `http.error_page(status, title, detail)` | HTML error page (detail is escaped) |
| `http.error_response(status)` | HTML error page with the standard reason phrase |
| `http.status_title(status)` | Reason phrase for a status code |
| `http.escape_html(s)` | Escape `& < > " '` |

## Request helpers

`http.query(req, name)`, `http.query_or(req, name, fallback)`,
`http.query_int(req, name)`, `http.param(req, name)`,
`http.param_or(req, name, fallback)`, `http.form(req, name)`,
`http.header(req, name)`, `http.cookie(req, name)`, `http.bearer(req)` (the
token of `Authorization: Bearer ...`), `http.json_body(req)` (parsed body as
`Result<Json, String>`) and `http.wants_json(req)` (`Accept` prefers JSON).

Route parameters and query values are percent-decoded for you.

## Templates and pages

```cantle
var vars = Map::new()
vars.insert("user", "<b>Ada</b>")
http.template_html("<p>Hi {{user}}</p>", vars)   // "<p>Hi &lt;b&gt;Ada&lt;/b&gt;</p>"
http.template("Hi {{user}}", vars)               // "Hi <b>Ada</b>" (raw)
http.page("Title", "<h1>Body</h1>")              // full HTML document with a small stylesheet
```

`template` replaces `{{key}}` placeholders (spaces around the key are
ignored) and leaves unknown placeholders untouched so typos stay visible.
`template_html` escapes every substituted value; use it for pages built from
user data.

## Middleware building blocks

`http.log_hook(name)` is the `after` hook used by `app.log(true)`.
`http.cors_preflight(origin)` and `http.cors_headers(origin)` are the hooks
used by `app.cors(origin)`; register them yourself when you need a custom
origin rule.

## Notes

- Plain HTTP/1.1 only. Put a reverse proxy (nginx, Caddy) in front for TLS.
- A handler that throws or panics produces a `500 Internal Server Error`
  response; the error is printed to stderr.
- There is no `405 Method Not Allowed` yet: a path that exists with another
  method answers `404`.

## Tests

```sh
cantle test packages/http/tests
```
