//! End-to-end tests of `cantle build --target web` (the browser target).
//!
//! Every test runs the real binary (`CARGO_BIN_EXE_cantle`), builds an HTML
//! page and inspects what was embedded in it: the WebAssembly runtime, the
//! source bundle, the title and the options that shape the output. The pages
//! themselves are executed in headless Chromium by `examples/web/verify/verify.mjs`;
//! these tests check the build side only and need no browser.
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const BIN: &str = env!("CARGO_BIN_EXE_cantle");

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn run_in(dir: &Path, args: &[&str]) -> Output {
    Command::new(BIN)
        .current_dir(dir)
        .args(args)
        .output()
        .expect("cannot run cantle")
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn code(o: &Output) -> i32 {
    o.status.code().unwrap_or(-1)
}

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "cantle-web-test-{}-{}-{}",
        tag,
        std::process::id(),
        nanos
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, text).unwrap();
}

/// The base64 payload of `<script id="cantle-…" type="application/octet-stream">`.
fn embedded(html: &str, id: &str) -> String {
    let open = format!("<script id=\"{}\" type=\"application/octet-stream\">", id);
    let start = html
        .find(&open)
        .unwrap_or_else(|| panic!("missing script tag for {}", id))
        + open.len();
    let end = html[start..]
        .find("</script>")
        .unwrap_or_else(|| panic!("unterminated script tag for {}", id))
        + start;
    html[start..end].trim().to_string()
}

fn b64_decode(text: &str) -> Vec<u8> {
    fn value(c: u8) -> Option<u32> {
        match c {
            b'A'..=b'Z' => Some((c - b'A') as u32),
            b'a'..=b'z' => Some((c - b'a') as u32 + 26),
            b'0'..=b'9' => Some((c - b'0') as u32 + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let bytes: Vec<u8> = text.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    let mut acc: u32 = 0;
    let mut bits = 0;
    for &b in &bytes {
        if b == b'=' {
            break;
        }
        let v = value(b).unwrap_or_else(|| panic!("bad base64 byte {:?}", b as char));
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    out
}

fn u32_le(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

const HELLO: &str = "use std.io.println\n\nfn main() {\n    println(\"hello from the web\")\n}\n";

// ---------------------------------------------------------------------------
// Help and target list
// ---------------------------------------------------------------------------

#[test]
fn help_lists_the_web_target_next_to_the_native_one() {
    let out = run_in(&repo_root(), &["build", "--help"]);
    assert_eq!(code(&out), 0, "{}", stderr(&out));
    let text = stdout(&out);
    // The native help is still there, in its original shape.
    assert!(text.starts_with("cantle build — compile Cantle to native x86 code"), "{}", text);
    assert!(text.contains("USAGE\n    cantle build [options] [file.cnt|dir]"), "{}", text);
    assert!(text.contains("cantle build --target i686-unknown-none os"));
    assert!(text.contains("qemu-system-x86_64 -kernel kernel.bin -nographic"));
    // And the web section follows it.
    assert!(text.contains("WEB TARGET (browser)"), "{}", text);
    assert!(text.contains("cantle build --target web [file.cnt|dir]"));
    assert!(text.contains("--target web | wasm32-web"));
    assert!(text.contains("--title <text>"));
    assert!(text.contains("--minify"));
    assert!(text.contains("-o, --output <path>"));
    assert!(text.contains("--runtime <file.wasm>"));
    assert!(text.contains("cantle-console"));
    assert!(text.contains("docs/WEB.md"));
    // Short help works too.
    let short = run_in(&repo_root(), &["build", "-h"]);
    assert_eq!(code(&short), 0);
    assert!(stdout(&short).contains("WEB TARGET (browser)"));
}

#[test]
fn print_targets_includes_web() {
    let out = run_in(&repo_root(), &["build", "--print-targets"]);
    assert_eq!(code(&out), 0, "{}", stderr(&out));
    let text = stdout(&out);
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines[0].trim_start().starts_with("x86_64-linux"), "{:?}", lines);
    assert!(text.contains("i686-unknown-none"), "{}", text);
    assert!(lines.iter().any(|l| l.trim_start().starts_with("web ")), "{:?}", lines);
    assert!(text.contains("wasm32-web"), "{}", text);
}

// ---------------------------------------------------------------------------
// Building
// ---------------------------------------------------------------------------

#[test]
fn single_file_builds_one_self_contained_page() {
    let dir = temp_dir("single");
    write(&dir.join("hello.cnt"), HELLO);
    let out = run_in(&dir, &["build", "--target", "web", "hello.cnt"]);
    assert_eq!(code(&out), 0, "{}", stderr(&out));
    let log = stdout(&out);
    assert!(log.contains("built"), "{}", log);
    assert!(log.contains("hello.html"), "{}", log);
    assert!(log.contains("target web"), "{}", log);
    assert!(log.contains("1 module"), "{}", log);
    let runtime_len = std::fs::read(repo_root().join("web-runtime/cantle_web_runtime.wasm")).unwrap().len();
    assert!(log.contains(&format!("runtime {} bytes", runtime_len)), "{}", log);

    // The default output for a single file is <stem>.html in the working dir.
    let html = std::fs::read_to_string(dir.join("hello.html")).unwrap();
    assert!(html.starts_with("<!doctype html>"), "{}", &html[..40.min(html.len())]);
    assert!(html.contains("<title>hello</title>"), "default title is the file stem");
    assert!(html.contains("<div id=\"app\"></div>"));
    assert!(html.contains("cantle-wasm"));
    assert!(html.contains("cantle-bundle"));
    assert!(html.contains("cantle-devtools"));
    assert!(html.contains("cantle-console"));
    assert!(html.contains("wb_dispatch"), "the JS host is embedded");
    assert!(!html.contains("__CANTLE_"), "no template placeholder is left behind");
    assert!(!html.contains("http://") && !html.contains("https://"), "the page loads nothing from the network");
}

#[test]
fn page_embeds_the_runtime_and_the_program_bundle() {
    let dir = temp_dir("embed");
    write(&dir.join("hello.cnt"), HELLO);
    let out = run_in(&dir, &["build", "--target", "web", "hello.cnt", "-o", "out/page.html"]);
    assert_eq!(code(&out), 0, "{}", stderr(&out));
    let html = std::fs::read_to_string(dir.join("out/page.html")).unwrap();

    // The runtime is the committed wasm module, byte for byte.
    let wasm = b64_decode(&embedded(&html, "cantle-wasm"));
    assert_eq!(&wasm[..4], b"\0asm", "wasm magic");
    assert_eq!(u32_le(&wasm, 4), 1, "wasm version");
    let committed = std::fs::read(repo_root().join("web-runtime/cantle_web_runtime.wasm")).unwrap();
    assert_eq!(wasm, committed, "the page embeds web-runtime/cantle_web_runtime.wasm");

    // The bundle is CWEB v1 and carries the entry source.
    let bundle = b64_decode(&embedded(&html, "cantle-bundle"));
    assert_eq!(&bundle[..4], b"CWEB", "bundle magic");
    assert_eq!(u32_le(&bundle, 4), 1, "bundle version");
    let text = String::from_utf8_lossy(&bundle);
    assert!(text.contains("hello.cnt"), "entry path is in the bundle");
    assert!(text.contains("hello from the web"), "source is in the bundle");
}

#[test]
fn project_with_modules_bundles_every_module() {
    let dir = temp_dir("project");
    let out_html = dir.join("counter.html");
    let out = run_in(
        &repo_root(),
        &[
            "build",
            "--target",
            "web",
            "examples/web/counter",
            "-o",
            out_html.to_str().unwrap(),
        ],
    );
    assert_eq!(code(&out), 0, "{}", stderr(&out));
    let log = stdout(&out);
    assert!(log.contains("3 modules"), "{}", log);
    let html = std::fs::read_to_string(&out_html).unwrap();
    assert!(html.contains("<title>counter</title>"), "default title is the package name");
    let bundle = String::from_utf8_lossy(&b64_decode(&embedded(&html, "cantle-bundle"))).into_owned();
    assert!(bundle.contains("examples/web/counter/src/main.cnt"), "entry module");
    assert!(bundle.contains("examples/web/counter/src/counter.cnt"), "local module");
    assert!(bundle.contains("examples/web/counter/src/temperature.cnt"), "local module");
    assert!(bundle.contains("use counter"), "module source text");
    assert!(bundle.contains("package_name") || bundle.contains("counter"), "package metadata");
}

#[test]
fn project_with_a_package_dependency_bundles_the_package() {
    let dir = temp_dir("dep");
    let out_html = dir.join("todo.html");
    let out = run_in(
        &repo_root(),
        &[
            "build",
            "--target",
            "wasm32-web",
            "examples/web/todo",
            "-o",
            out_html.to_str().unwrap(),
        ],
    );
    assert_eq!(code(&out), 0, "{}", stderr(&out));
    assert!(stdout(&out).contains("2 modules"), "{}", stdout(&out));
    let html = std::fs::read_to_string(&out_html).unwrap();
    let bundle = String::from_utf8_lossy(&b64_decode(&embedded(&html, "cantle-bundle"))).into_owned();
    assert!(bundle.contains("packages/json/src/json.cnt"), "the json package is inlined");
    assert!(bundle.contains("pub fn pretty"), "package source text");
    assert!(bundle.contains("cantle.todo.v1"), "the program source");
}

#[test]
fn title_is_escaped() {
    let dir = temp_dir("title");
    write(&dir.join("t.cnt"), HELLO);
    let out = run_in(
        &dir,
        &["build", "--target", "web", "t.cnt", "--title", "A <b> & \"c\" 'd'"],
    );
    assert_eq!(code(&out), 0, "{}", stderr(&out));
    let html = std::fs::read_to_string(dir.join("t.html")).unwrap();
    assert!(
        html.contains("<title>A &lt;b&gt; &amp; &quot;c&quot; &#39;d&#39;</title>"),
        "{}",
        &html[..300]
    );
    assert!(!html.contains("<title>A <b>"));
}

#[test]
fn equals_forms_and_minify() {
    let dir = temp_dir("minify");
    write(&dir.join("m.cnt"), HELLO);
    let plain = run_in(&dir, &["build", "--target", "web", "m.cnt", "--output=plain.html", "--title=Plain"]);
    assert_eq!(code(&plain), 0, "{}", stderr(&plain));
    let small = run_in(
        &dir,
        &["build", "--target=wasm32-web", "m.cnt", "--output=small.html", "--title=Small", "--minify"],
    );
    assert_eq!(code(&small), 0, "{}", stderr(&small));
    assert!(stdout(&small).contains("minified"), "{}", stdout(&small));

    let plain_html = std::fs::read_to_string(dir.join("plain.html")).unwrap();
    let small_html = std::fs::read_to_string(dir.join("small.html")).unwrap();
    assert!(small_html.len() < plain_html.len(), "minified page must be smaller");
    assert!(plain_html.contains("<title>Plain</title>"));
    assert!(small_html.contains("<title>Small</title>"));
    // The embedded payloads are identical; only the shell and the host shrink.
    assert_eq!(embedded(&plain_html, "cantle-wasm"), embedded(&small_html, "cantle-wasm"));
    assert_eq!(embedded(&plain_html, "cantle-bundle"), embedded(&small_html, "cantle-bundle"));
    assert!(small_html.contains("wb_dispatch"), "the minified host still has the wasm entry point");
    assert!(!small_html.contains("    "), "indentation is gone");
    assert!(
        plain_html.lines().any(|l| l.trim_start().starts_with("// ")),
        "the plain page keeps the host's comments"
    );
    assert!(
        !small_html.lines().any(|l| l.trim_start().starts_with("//")),
        "the minified page has no full-line comments"
    );
}

#[test]
fn output_is_deterministic() {
    let dir = temp_dir("deterministic");
    write(&dir.join("d.cnt"), HELLO);
    let first = run_in(&dir, &["build", "--target", "web", "d.cnt", "-o", "a.html"]);
    assert_eq!(code(&first), 0, "{}", stderr(&first));
    let second = run_in(&dir, &["build", "--target", "web", "d.cnt", "-o", "b.html"]);
    assert_eq!(code(&second), 0, "{}", stderr(&second));
    let a = std::fs::read(dir.join("a.html")).unwrap();
    let b = std::fs::read(dir.join("b.html")).unwrap();
    assert_eq!(a, b, "two builds in the same directory must be identical");
}

#[test]
fn output_directory_is_created() {
    let dir = temp_dir("mkdir");
    write(&dir.join("k.cnt"), HELLO);
    let out = run_in(&dir, &["build", "--target", "web", "k.cnt", "-o", "deep/nested/dir/k.html"]);
    assert_eq!(code(&out), 0, "{}", stderr(&out));
    assert!(dir.join("deep/nested/dir/k.html").is_file());
}

#[test]
fn custom_runtime_is_embedded() {
    let dir = temp_dir("runtime");
    write(&dir.join("r.cnt"), HELLO);
    let wasm = repo_root().join("web-runtime/cantle_web_runtime.wasm");
    let out = run_in(
        &dir,
        &["build", "--target", "web", "r.cnt", "--runtime", wasm.to_str().unwrap(), "-o", "r.html"],
    );
    assert_eq!(code(&out), 0, "{}", stderr(&out));
    let runtime_len = std::fs::read(&wasm).unwrap().len();
    assert!(stdout(&out).contains(&format!("runtime {} bytes", runtime_len)), "{}", stdout(&out));
    let html = std::fs::read_to_string(dir.join("r.html")).unwrap();
    let decoded = b64_decode(&embedded(&html, "cantle-wasm"));
    assert_eq!(decoded, std::fs::read(&wasm).unwrap());
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[test]
fn file_without_main_is_rejected() {
    let dir = temp_dir("nomain");
    write(&dir.join("lib.cnt"), "pub fn helper() -> Int {\n    1\n}\n");
    let out = run_in(&dir, &["build", "--target", "web", "lib.cnt"]);
    assert_eq!(code(&out), 1);
    let err = stderr(&out);
    assert!(err.contains("has no `main` function"), "{}", err);
    assert!(!dir.join("lib.html").exists(), "nothing is written on failure");
}

#[test]
fn syntax_errors_are_reported_with_position() {
    let dir = temp_dir("syntax");
    write(&dir.join("bad.cnt"), "fn main() {\n    let x = \n}\n");
    let out = run_in(&dir, &["build", "--target", "web", "bad.cnt"]);
    assert_eq!(code(&out), 1);
    let err = stderr(&out);
    assert!(err.contains("error[E"), "{}", err);
    assert!(err.contains("bad.cnt:3"), "position is reported: {}", err);
    assert!(!dir.join("bad.html").exists());
}

#[test]
fn usage_errors_exit_with_code_two() {
    let dir = temp_dir("usage");
    write(&dir.join("ok.cnt"), HELLO);
    write(&dir.join("two.cnt"), HELLO);
    let cases: Vec<(Vec<&str>, &str)> = vec![
        (vec!["build", "--target", "web", "ok.cnt", "--frobnicate"], "unknown option `--frobnicate`"),
        (vec!["build", "--target", "web", "ok.cnt", "--target", "x86_64-linux"], "not a web target"),
        (
            vec!["build", "--target=riscv64"],
            "unknown target `riscv64`; supported targets: x86_64-linux, i686-unknown-none, web (alias wasm32-web)",
        ),
        (vec!["build", "--target", "web", "ok.cnt", "two.cnt"], "takes one file or directory"),
        (vec!["build", "--target", "web", "-"], "not standard input"),
        (vec!["build", "--target"], "needs a value"),
        (vec!["build", "--target", "web", "ok.cnt", "--title"], "`--title` needs a value"),
        (vec!["build", "--target", "web", "ok.cnt", "-o"], "`-o` needs a value"),
        (vec!["build", "--target", "web", "ok.cnt", "--runtime"], "`--runtime` needs a value"),
    ];
    for (args, needle) in cases {
        let out = run_in(&dir, &args);
        assert_eq!(code(&out), 2, "{:?}: {}", args, stderr(&out));
        let err = stderr(&out);
        assert!(err.contains(needle), "{:?}: expected {:?} in {:?}", args, needle, err);
        assert!(err.contains("cantle build --help"), "{:?}: {}", args, err);
        assert!(stdout(&out).is_empty(), "{:?}: usage errors print nothing to stdout", args);
    }
    assert!(!dir.join("ok.html").exists(), "no page is written by a usage error");
}

#[test]
fn missing_inputs_are_reported() {
    let dir = temp_dir("missing");
    let out = run_in(&dir, &["build", "--target", "web", "nope.cnt"]);
    assert_eq!(code(&out), 1);
    assert!(stderr(&out).contains("does not exist"), "{}", stderr(&out));

    let empty = dir.join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    let out = run_in(&dir, &["build", "--target", "web", "empty"]);
    assert_eq!(code(&out), 2);
    assert!(stderr(&out).contains("no Cantle.toml found"), "{}", stderr(&out));

    // A project whose entry file is missing.
    let broken = dir.join("broken");
    write(
        &broken.join("Cantle.toml"),
        "[package]\nname = \"broken\"\nversion = \"0.1.0\"\nentry = \"src/main.cnt\"\n",
    );
    let out = run_in(&dir, &["build", "--target", "web", "broken"]);
    assert_eq!(code(&out), 1);
    assert!(stderr(&out).contains("entry file"), "{}", stderr(&out));
}

#[test]
fn bad_runtime_modules_are_rejected() {
    let dir = temp_dir("badruntime");
    write(&dir.join("ok.cnt"), HELLO);
    let out = run_in(&dir, &["build", "--target", "web", "ok.cnt", "--runtime", "nope.wasm"]);
    assert_eq!(code(&out), 1);
    assert!(stderr(&out).contains("cannot read runtime module"), "{}", stderr(&out));

    write(&dir.join("notwasm.bin"), "this is not a wasm module\n");
    let out = run_in(&dir, &["build", "--target", "web", "ok.cnt", "--runtime", "notwasm.bin", "-o", "x.html"]);
    assert_eq!(code(&out), 1);
    assert!(stderr(&out).contains("not a WebAssembly module"), "{}", stderr(&out));
    assert!(!dir.join("x.html").exists());
}

#[test]
fn default_input_is_the_current_project() {
    let dir = temp_dir("cwd");
    write(&dir.join("Cantle.toml"), "[package]\nname = \"cwdapp\"\nversion = \"0.1.0\"\nentry = \"src/main.cnt\"\n");
    write(&dir.join("src/main.cnt"), HELLO);
    let out = run_in(&dir, &["build", "--target", "web"]);
    assert_eq!(code(&out), 0, "{}", stderr(&out));
    let html = std::fs::read_to_string(dir.join("dist/index.html")).expect("project default output is dist/index.html");
    assert!(html.contains("<title>cwdapp</title>"));
    assert!(stdout(&out).contains("dist/index.html"), "{}", stdout(&out));
}

// ---------------------------------------------------------------------------
// The committed examples
// ---------------------------------------------------------------------------

#[test]
fn committed_examples_are_self_contained_pages() {
    for name in ["hello", "counter", "todo", "spa", "fetch_demo"] {
        let dir = repo_root().join("examples/web").join(name);
        assert!(dir.join("Cantle.toml").is_file(), "{} has a manifest", name);
        assert!(dir.join("src/main.cnt").is_file(), "{} has a main module", name);
        let html = std::fs::read_to_string(dir.join("dist/index.html"))
            .unwrap_or_else(|e| panic!("examples/web/{}/dist/index.html: {}", name, e));
        assert!(html.contains("cantle-wasm"), "{} embeds the runtime", name);
        assert!(html.contains("cantle-bundle"), "{} embeds its sources", name);
        assert!(!html.contains("__CANTLE_"), "{} has no leftover placeholder", name);
        let wasm = b64_decode(&embedded(&html, "cantle-wasm"));
        assert_eq!(&wasm[..4], b"\0asm", "{}: wasm magic", name);
        let bundle = b64_decode(&embedded(&html, "cantle-bundle"));
        assert_eq!(&bundle[..4], b"CWEB", "{}: bundle magic", name);
    }
}

#[test]
fn committed_examples_build_from_source() {
    // Rebuilding an example into a temp file must work for each project and
    // produce a page with the same structure as the committed one.
    let dir = temp_dir("examples");
    for name in ["hello", "counter", "todo", "spa", "fetch_demo"] {
        let out_html = dir.join(format!("{}.html", name));
        let out = run_in(
            &repo_root(),
            &[
                "build",
                "--target",
                "web",
                &format!("examples/web/{}", name),
                "-o",
                out_html.to_str().unwrap(),
            ],
        );
        assert_eq!(code(&out), 0, "{}: {}", name, stderr(&out));
        let html = std::fs::read_to_string(&out_html).unwrap();
        assert!(html.contains("cantle-bundle"), "{}", name);
        assert!(!html.contains("__CANTLE_"), "{}", name);
    }
}
