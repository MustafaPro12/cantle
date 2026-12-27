//! `cantle build --target web`: compile a Cantle program into one
//! self-contained HTML page.
//!
//! The page embeds the Cantle interpreter compiled to WebAssembly (built from
//! `web-runtime/`), a small JavaScript host that implements the browser side
//! of `std.dom` / `std.web`, and the program itself: every module the loader
//! found, as a source bundle the runtime reads through a virtual file system.
//! Nothing is fetched at run time, so the page works from `file://` too
//! (local storage and some browser APIs need a real origin; see docs/WEB.md).

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use cantle_interp::{ModuleEnv, ModuleHost};

use crate::project;

/// The interpreter compiled to WebAssembly, built by `web-runtime/build.sh`.
const RUNTIME_WASM: &[u8] = include_bytes!("../../../../web-runtime/cantle_web_runtime.wasm");
/// The HTML shell with `__CANTLE_*__` placeholders.
const PAGE_TEMPLATE: &str = include_str!("../../../../web-runtime/page.html");
/// The JavaScript host that runs the wasm module and implements the DOM.
const RUNTIME_JS: &str = include_str!("../../../../web-runtime/runtime.js");

const WEB_HELP: &str = "\
WEB TARGET (browser)
    cantle build --target web [file.cnt|dir]

Builds one self-contained HTML page that runs the program in the browser: the
Cantle interpreter compiled to WebAssembly, the page's JavaScript host and the
program's sources (every module of the project) are embedded in a single file.
`main()` runs when the page loads. `print` / `println` go to the element with
id `cantle-console` when the page has one; otherwise they go to a collapsible
developer console: add `?debug` to the page URL, or press the `Cantle console`
button in the corner. Runtime errors, including ones inside event handlers,
appear in an overlay with file, line and column.

OPTIONS
    --target web | wasm32-web   Select the browser target (default: x86_64-linux)
    --title <text>              <title> of the page (default: the package or file name)
    --minify                    Compact the HTML, CSS and runtime JavaScript
    -o, --output <path>         Output HTML (default: <project>/dist/index.html
                                for a project, <name>.html for a single file)
    --runtime <file.wasm>       Use a custom web runtime module
    --print-targets             List the supported targets and exit
    -h, --help                  Print this help

The DOM API lives in `std.dom` (elements, events, attributes, classes, styles,
input values, focus) and `std.web` (timers, fetch, localStorage, location hash
and history, title, console, alert/confirm). See docs/WEB.md for the full
reference and the limits (single-threaded, 5 s budget for main and 2 s per
event handler, no threads or sockets).

EXAMPLES
    cantle build --target web examples/web/hello      # examples/web/hello/dist/index.html
    cantle build --target web app.cnt -o app.html --minify --title \"My app\"
";

/// True when `cantle build` should be handled by the web target: the target
/// option names `web` / `wasm32-web`, or the command asks for help or the
/// target list (the web target adds its own lines to both).
pub fn wants_build(args: &[String]) -> bool {
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "-h" || a == "--help" || a == "--print-targets" {
            return true;
        }
        if a == "--target" {
            match args.get(i + 1) {
                Some(v) => {
                    if is_web_target(v) {
                        return true;
                    }
                }
                // A trailing `--target` is a usage error; report it here so the
                // message points at the build options.
                None => return true,
            }
        }
        if let Some(v) = a.strip_prefix("--target=") {
            if is_web_target(v) {
                return true;
            }
        }
        i += 1;
    }
    false
}

fn is_web_target(value: &str) -> bool {
    value == "web" || value == "wasm32-web"
}

fn build_help() -> String {
    let mut out = crate::native::build_help();
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out.push('\n');
    out.push_str(WEB_HELP);
    out
}

fn target_lines() -> String {
    let mut lines: Vec<String> = cantle_codegen::Target::ALL
        .iter()
        .map(|t| format!("    {:<20} {}", t.name(), t.description()))
        .collect();
    lines.push(format!(
        "    {:<20} {}",
        "web", "Single-file HTML page that runs in the browser (alias: wasm32-web)"
    ));
    lines.join("\n")
}

fn usage_error(msg: &str) -> ExitCode {
    eprintln!("error: {}", msg);
    eprintln!("run `cantle build --help` for usage");
    ExitCode::from(2)
}

/// `cantle build --target web ...`
pub fn cmd_build(args: &[String]) -> ExitCode {
    let mut title: Option<String> = None;
    let mut output: Option<String> = None;
    let mut runtime: Option<String> = None;
    let mut input: Option<String> = None;
    let mut minify = false;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "-h" | "--help" => {
                print!("{}", build_help());
                return ExitCode::SUCCESS;
            }
            "--print-targets" => {
                println!("{}", target_lines());
                return ExitCode::SUCCESS;
            }
            "--minify" => minify = true,
            "--title" | "-o" | "--output" | "--target" | "--runtime" => {
                i += 1;
                if i >= args.len() {
                    return usage_error(&format!("`{}` needs a value", a));
                }
                let value = args[i].as_str();
                match a {
                    "--title" => title = Some(value.to_string()),
                    "-o" | "--output" => output = Some(value.to_string()),
                    "--runtime" => runtime = Some(value.to_string()),
                    _ => {
                        if !is_web_target(value) {
                            return usage_error(&format!(
                                "`--target {}` is not a web target; use `web` or `wasm32-web`",
                                value
                            ));
                        }
                    }
                }
            }
            _ if a.starts_with("--title=") => title = Some(a["--title=".len()..].to_string()),
            _ if a.starts_with("--output=") => {
                output = Some(a["--output=".len()..].to_string())
            }
            _ if a.starts_with("--runtime=") => {
                runtime = Some(a["--runtime=".len()..].to_string())
            }
            _ if a.starts_with("--target=") => {
                let value = &a["--target=".len()..];
                if !is_web_target(value) {
                    return usage_error(&format!(
                        "`--target {}` is not a web target; use `web` or `wasm32-web`",
                        value
                    ));
                }
            }
            "-" => return usage_error("`cantle build` needs a file or directory, not standard input"),
            _ if a.starts_with('-') && a.len() > 1 => {
                return usage_error(&format!(
                    "unknown option `{}` for `cantle build --target web`",
                    a
                ))
            }
            _ => {
                if input.is_some() {
                    return usage_error("`cantle build` takes one file or directory");
                }
                input = Some(a.to_string());
            }
        }
        i += 1;
    }

    let requested = match &input {
        Some(p) => PathBuf::from(p),
        None => PathBuf::from("."),
    };
    let source = match resolve_input(&requested) {
        Ok(s) => s,
        Err(code) => return code,
    };
    let Source {
        entry,
        env,
        project_root,
        default_out,
        default_title,
    } = source;

    let loaded = match ModuleHost::load(&entry, env.clone()) {
        Ok(l) => l,
        Err(failure) => {
            eprint!("{}", crate::render_load_failure(&failure));
            return ExitCode::from(1);
        }
    };

    // Collect the sources and check for `main` in the entry module.
    let (files, entry_key, has_main) = {
        let host = loaded.host.borrow();
        let entry_mod = &host.modules[loaded.entry];
        let mut files: Vec<(String, String)> = Vec::new();
        for m in &host.modules {
            let key = path_key(&m.path);
            files.push((key, m.source.to_string()));
        }
        files.sort_by(|a, b| a.0.cmp(&b.0));
        (
            files,
            path_key(&entry_mod.path),
            entry_mod.prog.fns.contains_key("main"),
        )
    };
    if !has_main {
        eprintln!(
            "error: `{}` has no `main` function; a web page starts by calling `main()`",
            entry.display()
        );
        return ExitCode::from(1);
    }

    let wasm: Vec<u8> = match &runtime {
        Some(path) => match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) => {
                eprintln!("error: cannot read runtime module `{}`: {}", path, e);
                return ExitCode::from(1);
            }
        },
        None => RUNTIME_WASM.to_vec(),
    };
    if wasm.len() < 8 || &wasm[..4] != b"\0asm" {
        eprintln!("error: the web runtime is not a WebAssembly module");
        return ExitCode::from(1);
    }

    let cwd = path_key(&std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/")));
    let bundle = encode_bundle(&cwd, &entry_key, &env, &files);

    let title_text = title.unwrap_or(default_title);
    let html = render_page(&title_text, &wasm, &bundle, minify);

    let out_path = match &output {
        Some(p) => PathBuf::from(p),
        None => default_out,
    };
    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            if let Err(e) = std::fs::create_dir_all(parent) {
                eprintln!("error: cannot create `{}`: {}", parent.display(), e);
                return ExitCode::from(1);
            }
        }
    }
    if let Err(e) = std::fs::write(&out_path, html.as_bytes()) {
        eprintln!("error: cannot write `{}`: {}", out_path.display(), e);
        return ExitCode::from(1);
    }

    let _ = project_root;
    println!(
        "built {} ({} bytes; target web, {} module{}, runtime {} bytes, program {} bytes{})",
        out_path.display(),
        html.len(),
        files.len(),
        if files.len() == 1 { "" } else { "s" },
        wasm.len(),
        bundle.len(),
        if minify { ", minified" } else { "" }
    );
    ExitCode::SUCCESS
}

struct Source {
    entry: PathBuf,
    env: ModuleEnv,
    project_root: Option<PathBuf>,
    default_out: PathBuf,
    default_title: String,
}

fn resolve_input(path: &Path) -> Result<Source, ExitCode> {
    if path.is_dir() {
        let root = absolute(path);
        let project = match project::load_project(&root) {
            Ok(Some(p)) => p,
            Ok(None) => {
                eprintln!(
                    "error: `{}` is not a Cantle project (no Cantle.toml found)",
                    path.display()
                );
                return Err(ExitCode::from(2));
            }
            Err(e) => {
                eprintln!("error: {}", e);
                return Err(ExitCode::from(1));
            }
        };
        let entry = project.entry_path();
        if !entry.is_file() {
            eprintln!(
                "error: entry file `{}` not found; set `entry` in Cantle.toml or pass a file",
                entry.display()
            );
            return Err(ExitCode::from(1));
        }
        let env = match project.module_env() {
            Ok(env) => env,
            Err(e) => {
                eprintln!("error: {}", e);
                return Err(ExitCode::from(1));
            }
        };
        let default_out = project.root.join("dist").join("index.html");
        Ok(Source {
            entry,
            env,
            default_title: project.manifest.name.clone(),
            project_root: Some(project.root),
            default_out,
        })
    } else if path.is_file() {
        let entry = absolute(path);
        let env = match crate::env_for_file(&entry) {
            Ok(env) => env,
            Err(e) => {
                eprintln!("error: {}", e);
                return Err(ExitCode::from(1));
            }
        };
        let stem = entry
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "app".to_string());
        let project_root = env.project_root.clone();
        let default_out = std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(format!("{}.html", stem));
        Ok(Source {
            entry,
            env,
            default_title: stem,
            project_root,
            default_out,
        })
    } else {
        eprintln!("error: `{}` does not exist", path.display());
        Err(ExitCode::from(1))
    }
}

/// Absolute, lexically normalized path (no symlink resolution, so the paths
/// written into the bundle are the ones the user sees).
fn absolute(path: &Path) -> PathBuf {
    project::normalize_path(path)
}

fn path_key(path: &Path) -> String {
    let p = project::normalize_path(path);
    p.to_string_lossy().replace('\\', "/")
}

// ---------------------------------------------------------------------------
// Source bundle (read by web-runtime/src/lib.rs, `Bundle::parse`)
//
//   "CWEB"  u32 version (1)
//   str cwd
//   str entry                     absolute path of the entry module
//   opt-str project_root, src_dir, package_name, entry (package entry)
//   u32 deps   (str name, str dir)*
//   u32 files  (str path, str source)*
//
// `str` = u32 little-endian byte length + UTF-8 bytes.
// ---------------------------------------------------------------------------

const BUNDLE_MAGIC: &[u8; 4] = b"CWEB";
const BUNDLE_VERSION: u32 = 1;

fn put_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn put_str(out: &mut Vec<u8>, s: &str) {
    put_u32(out, s.len() as u32);
    out.extend_from_slice(s.as_bytes());
}

fn put_opt_str(out: &mut Vec<u8>, s: &Option<String>) {
    match s {
        Some(v) => {
            out.push(1);
            put_str(out, v);
        }
        None => out.push(0),
    }
}

fn encode_bundle(cwd: &str, entry: &str, env: &ModuleEnv, files: &[(String, String)]) -> Vec<u8> {
    let mut out = Vec::with_capacity(256 + files.iter().map(|f| f.1.len() + 32).sum::<usize>());
    out.extend_from_slice(BUNDLE_MAGIC);
    put_u32(&mut out, BUNDLE_VERSION);
    put_str(&mut out, cwd);
    put_str(&mut out, entry);
    put_opt_str(
        &mut out,
        &env.project_root.as_ref().map(|p| path_key(p)),
    );
    put_opt_str(&mut out, &env.src_dir.as_ref().map(|p| path_key(p)));
    put_opt_str(&mut out, &env.package_name);
    put_opt_str(&mut out, &env.entry.as_ref().map(|p| path_key(p)));
    put_u32(&mut out, env.deps.len() as u32);
    for (name, dir) in &env.deps {
        put_str(&mut out, name);
        put_str(&mut out, &path_key(dir));
    }
    put_u32(&mut out, files.len() as u32);
    for (path, source) in files {
        put_str(&mut out, path);
        put_str(&mut out, source);
    }
    out
}

// ---------------------------------------------------------------------------
// HTML
// ---------------------------------------------------------------------------

fn render_page(title: &str, wasm: &[u8], bundle: &[u8], minify: bool) -> String {
    let template = if minify {
        minify_html(PAGE_TEMPLATE)
    } else {
        PAGE_TEMPLATE.to_string()
    };
    let runtime = if minify {
        minify_js(RUNTIME_JS)
    } else {
        RUNTIME_JS.to_string()
    };
    let wasm_b64 = base64_encode(wasm);
    let bundle_b64 = base64_encode(bundle);
    template
        .replace("__CANTLE_TITLE__", &escape_html(title))
        .replace("__CANTLE_WASM__", &wasm_b64)
        .replace("__CANTLE_BUNDLE__", &bundle_b64)
        .replace("__CANTLE_RUNTIME__", &runtime)
}

fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// Drops HTML comments, trims every line and removes empty lines. The shell
/// has no `<pre>` blocks and its CSS is one rule per line, so this is safe.
fn minify_html(html: &str) -> String {
    let mut stripped = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(start) = rest.find("<!--") {
        stripped.push_str(&rest[..start]);
        match rest[start..].find("-->") {
            Some(end) => rest = &rest[start + end + 3..],
            None => {
                rest = "";
                break;
            }
        }
    }
    stripped.push_str(rest);
    let mut out = String::with_capacity(stripped.len());
    for line in stripped.lines() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        out.push_str(t);
        out.push('\n');
    }
    out
}

/// Drops full-line `//` comments, trims indentation and removes blank lines.
/// The runtime script is written for this: no block comments, no multi-line
/// strings and no line-start `//` inside a string literal.
fn minify_js(js: &str) -> String {
    let mut out = String::with_capacity(js.len());
    for line in js.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with("//") {
            continue;
        }
        out.push_str(t);
        out.push('\n');
    }
    out
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity((bytes.len() + 2) / 3 * 4);
    let mut i = 0;
    while i + 3 <= bytes.len() {
        let n = ((bytes[i] as u32) << 16) | ((bytes[i + 1] as u32) << 8) | bytes[i + 2] as u32;
        out.push(B64[(n >> 18) as usize & 63] as char);
        out.push(B64[(n >> 12) as usize & 63] as char);
        out.push(B64[(n >> 6) as usize & 63] as char);
        out.push(B64[n as usize & 63] as char);
        i += 3;
    }
    match bytes.len() - i {
        1 => {
            let n = (bytes[i] as u32) << 16;
            out.push(B64[(n >> 18) as usize & 63] as char);
            out.push(B64[(n >> 12) as usize & 63] as char);
            out.push('=');
            out.push('=');
        }
        2 => {
            let n = ((bytes[i] as u32) << 16) | ((bytes[i + 1] as u32) << 8);
            out.push(B64[(n >> 18) as usize & 63] as char);
            out.push(B64[(n >> 12) as usize & 63] as char);
            out.push(B64[(n >> 6) as usize & 63] as char);
            out.push('=');
        }
        _ => {}
    }
    out
}
