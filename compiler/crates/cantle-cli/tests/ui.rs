//! End-to-end tests for `cantle ui`: a Cantle program that describes an
//! interface with `std.ui` is run headlessly and rendered to PNG, SVG and
//! HTML files.
//!
//! Every test starts the real binary (`CARGO_BIN_EXE_cantle`) in a scratch
//! directory, checks its exit code and output, and decodes the PNG files it
//! writes to prove that the image is well formed and not blank.
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

const BIN: &str = env!("CARGO_BIN_EXE_cantle");

/// The `compiler/` directory (the Cargo workspace root).
fn compiler_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The repository `examples/` directory (a sibling of `compiler/`).
fn examples_dir() -> PathBuf {
    compiler_dir().join("../examples")
}

fn example(rel: &str) -> String {
    examples_dir()
        .join(rel)
        .to_str()
        .expect("example path is UTF-8")
        .to_string()
}

/// A scratch directory removed when the test ends.
struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> TempDir {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!(
            "cantle-ui-test-{}-{}-{}",
            std::process::id(),
            tag,
            n
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("cannot create the scratch directory");
        TempDir { path }
    }

    fn write(&self, name: &str, content: &str) -> String {
        let p = self.path.join(name);
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent).expect("cannot create the scratch directory");
        }
        fs::write(&p, content).expect("cannot write the scratch file");
        p.to_str().expect("scratch path is UTF-8").to_string()
    }

    fn join(&self, name: &str) -> String {
        self.path
            .join(name)
            .to_str()
            .expect("scratch path is UTF-8")
            .to_string()
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// Runs `cantle <args>` in `dir` and returns the captured output.
fn cantle_in(dir: &TempDir, args: &[&str]) -> Output {
    Command::new(BIN)
        .args(args)
        .current_dir(&dir.path)
        .stdin(Stdio::null())
        .output()
        .expect("cannot start the cantle binary")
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

/// A decoded PNG: its size, the distinct colours it uses and whether it has
/// more than one colour (a blank image would not).
struct PngInfo {
    width: u32,
    height: u32,
    colours: usize,
}

fn read_png(path: &str) -> PngInfo {
    let file = fs::File::open(path).unwrap_or_else(|e| panic!("cannot open {path}: {e}"));
    let mut dec = png::Decoder::new(std::io::BufReader::new(file));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().unwrap_or_else(|e| panic!("{path} is not a PNG: {e}"));
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).unwrap_or_else(|e| panic!("{path} cannot be decoded: {e}"));
    let bytes = &buf[..info.buffer_size()];
    let bpp = match info.color_type {
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        other => panic!("unexpected colour type {other:?} in {path}"),
    };
    // A small deterministic sample of pixels is enough to tell a drawn
    // interface from a single flat colour.
    let mut seen: Vec<[u8; 4]> = Vec::new();
    for px in bytes.chunks_exact(bpp) {
        let key = match bpp {
            1 => [px[0], px[0], px[0], 255],
            2 => [px[0], px[0], px[0], px[1]],
            3 => [px[0], px[1], px[2], 255],
            _ => [px[0], px[1], px[2], px[3]],
        };
        if !seen.contains(&key) {
            seen.push(key);
            if seen.len() > 64 {
                break;
            }
        }
    }
    PngInfo { width: info.width, height: info.height, colours: seen.len() }
}

/// Asserts that `path` is a well-formed PNG of the given size with drawn
/// content (more than one distinct colour).
fn assert_png(path: &str, width: u32, height: u32) -> PngInfo {
    let info = read_png(path);
    assert_eq!((info.width, info.height), (width, height), "{path}: unexpected size");
    assert!(info.colours > 1, "{path}: the image is blank (a single colour)");
    info
}

const COUNTER: &str = r#"use std.ui

fn main() {
    let app = ui.app(480.0, 320.0)
    let count = ui.signal(app, 0)
    ui.update(app, ui.column().fill().padding(24.0).gap(12.0)
        .child(ui.title("Counter"))
        .child(ui.bound(app, count, "Count: \{v\}"))
        .child(ui.button("Add").id("add").on_click(app, || {
            ui.add(app, count, 1)
        })))
    ui.run(app)
}
"#;

#[test]
fn help_lists_the_ui_command() {
    let dir = TempDir::new("help");
    let o = cantle_in(&dir, &["ui", "--help"]);
    assert_eq!(code(&o), 0);
    let out = stdout(&o);
    assert!(out.contains("cantle ui run"), "{out}");
    assert!(out.contains("--screenshot"), "{out}");
    assert!(out.contains("--theme"), "{out}");
    assert!(out.contains("--app"), "{out}");
    // `cantle ui` without a subcommand prints the help as a usage error.
    let o = cantle_in(&dir, &["ui"]);
    assert_eq!(code(&o), 2);
    assert!(stderr(&o).contains("cantle ui run"));
}

#[test]
fn renders_an_example_to_png() {
    let dir = TempDir::new("example");
    let out = dir.join("counter.png");
    let o = cantle_in(
        &dir,
        &["ui", "run", &example("ui/counter.cnt"), "--screenshot", &out],
    );
    assert_eq!(code(&o), 0, "stderr: {}", stderr(&o));
    assert!(stdout(&o).contains("wrote"), "{}", stdout(&o));
    assert_png(&out, 560, 520);
}

#[test]
fn screenshot_size_follows_the_program_and_the_flags() {
    let dir = TempDir::new("size");
    let src = dir.write("app.cnt", COUNTER);

    let plain = dir.join("plain.png");
    let o = cantle_in(&dir, &["ui", "run", &src, "--screenshot", &plain]);
    assert_eq!(code(&o), 0, "stderr: {}", stderr(&o));
    assert_png(&plain, 480, 320);

    let sized = dir.join("sized.png");
    let o = cantle_in(
        &dir,
        &["ui", "run", &src, "--screenshot", &sized, "--size", "640x400"],
    );
    assert_eq!(code(&o), 0, "stderr: {}", stderr(&o));
    assert_png(&sized, 640, 400);

    let scaled = dir.join("scaled.png");
    let o = cantle_in(
        &dir,
        &["ui", "run", &src, "--screenshot", &scaled, "--scale", "2"],
    );
    assert_eq!(code(&o), 0, "stderr: {}", stderr(&o));
    assert_png(&scaled, 960, 640);
}

#[test]
fn light_and_dark_themes_render_different_images() {
    let dir = TempDir::new("theme");
    let src = dir.write("app.cnt", COUNTER);
    let light = dir.join("light.png");
    let dark = dir.join("dark.png");
    let o = cantle_in(&dir, &["ui", "run", &src, "--screenshot", &light, "--theme", "light"]);
    assert_eq!(code(&o), 0, "stderr: {}", stderr(&o));
    let o = cantle_in(&dir, &["ui", "run", &src, "--screenshot", &dark, "--theme", "dark"]);
    assert_eq!(code(&o), 0, "stderr: {}", stderr(&o));
    assert_png(&light, 480, 320);
    assert_png(&dark, 480, 320);
    let a = fs::read(&light).expect("light.png");
    let b = fs::read(&dark).expect("dark.png");
    assert_ne!(a, b, "the dark theme must not produce the same image as the light theme");

    // A generated theme is accepted too.
    let seeded = dir.join("seeded.png");
    let o = cantle_in(
        &dir,
        &["ui", "run", &src, "--screenshot", &seeded, "--theme", "from_seed:#7c3aed"],
    );
    assert_eq!(code(&o), 0, "stderr: {}", stderr(&o));
    assert_png(&seeded, 480, 320);
    let c = fs::read(&seeded).expect("seeded.png");
    assert_ne!(a, c, "a generated theme must change the colours");
}

#[test]
fn render_writes_png_svg_and_html() {
    let dir = TempDir::new("render");
    let src = dir.write("app.cnt", COUNTER);
    let png = dir.join("out.png");
    let svg = dir.join("out.svg");
    let html = dir.join("out.html");
    let o = cantle_in(
        &dir,
        &["ui", "render", &src, "-o", &png, "--svg", &svg, "--html", &html],
    );
    assert_eq!(code(&o), 0, "stderr: {}", stderr(&o));
    assert_png(&png, 480, 320);
    let s = fs::read_to_string(&svg).expect("out.svg");
    assert!(s.contains("<svg"), "{}", &s[..s.len().min(200)]);
    assert!(s.contains("Counter"), "the SVG should contain the drawn text");
    let h = fs::read_to_string(&html).expect("out.html");
    assert!(h.contains("<!DOCTYPE html>") || h.contains("<html"), "{}", &h[..h.len().min(200)]);
    assert!(h.contains("Counter"), "the HTML page should contain the interface");
}

#[test]
fn render_requires_an_output() {
    let dir = TempDir::new("render-no-out");
    let src = dir.write("app.cnt", COUNTER);
    let o = cantle_in(&dir, &["ui", "render", &src]);
    assert_eq!(code(&o), 2);
    assert!(stderr(&o).contains("-o out.png"), "{}", stderr(&o));
}

#[test]
fn usage_errors_exit_with_code_two() {
    let dir = TempDir::new("usage");
    let src = dir.write("app.cnt", COUNTER);

    let o = cantle_in(&dir, &["ui", "run", &src, "--screenshot", &dir.join("a.png"), "--theme", "neon"]);
    assert_eq!(code(&o), 2);
    assert!(stderr(&o).contains("--theme"), "{}", stderr(&o));

    let o = cantle_in(&dir, &["ui", "run", &src, "--screenshot", &dir.join("a.png"), "--size", "wide"]);
    assert_eq!(code(&o), 2);
    assert!(stderr(&o).contains("--size"), "{}", stderr(&o));

    let o = cantle_in(&dir, &["ui", "run", &src, "--screenshot", &dir.join("a.png"), "--scale", "0"]);
    assert_eq!(code(&o), 2);

    let o = cantle_in(&dir, &["ui", "run", &src, "--bogus"]);
    assert_eq!(code(&o), 2);
    assert!(stderr(&o).contains("--bogus"), "{}", stderr(&o));

    let o = cantle_in(&dir, &["ui", "run", &dir.join("missing.cnt"), "--screenshot", &dir.join("a.png")]);
    assert_eq!(code(&o), 2);
    assert!(stderr(&o).contains("missing.cnt"), "{}", stderr(&o));
}

#[test]
fn a_program_without_an_interface_is_reported() {
    let dir = TempDir::new("no-app");
    let src = dir.write(
        "plain.cnt",
        "use std.io.println\nfn main() {\n    println(\"no interface here\")\n}\n",
    );
    let o = cantle_in(&dir, &["ui", "run", &src, "--screenshot", &dir.join("a.png")]);
    assert_eq!(code(&o), 1, "stderr: {}", stderr(&o));
    let err = stderr(&o);
    assert!(err.contains("did not create a UI app"), "{err}");
    assert!(err.contains("ui.app"), "{err}");
    assert!(!PathBuf::from(dir.join("a.png")).exists());
}

#[test]
fn a_runtime_error_is_reported_with_exit_code_one() {
    let dir = TempDir::new("runtime");
    let src = dir.write(
        "boom.cnt",
        "use std.ui\nuse std.io.println\nfn main() {\n    let app = ui.app(320.0, 200.0)\n    let x = 1 / 0\n    println(x)\n}\n",
    );
    let o = cantle_in(&dir, &["ui", "run", &src, "--screenshot", &dir.join("a.png")]);
    assert_ne!(code(&o), 0);
    assert!(!PathBuf::from(dir.join("a.png")).exists());
}

#[test]
fn reads_the_program_from_standard_input() {
    let dir = TempDir::new("stdin");
    let out = dir.join("stdin.png");
    let mut child = Command::new(BIN)
        .args(["ui", "run", "-", "--screenshot", &out])
        .current_dir(&dir.path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("cannot start the cantle binary");
    child
        .stdin
        .take()
        .expect("stdin is piped")
        .write_all(COUNTER.as_bytes())
        .expect("cannot write the program to stdin");
    let o = child.wait_with_output().expect("cannot wait for cantle");
    assert_eq!(code(&o), 0, "stderr: {}", stderr(&o));
    assert_png(&out, 480, 320);
}

#[test]
fn a_project_directory_is_run_through_its_manifest() {
    let dir = TempDir::new("project");
    let proj = dir.path.join("hello_ui");
    fs::create_dir_all(proj.join("src")).expect("cannot create the project");
    fs::write(
        proj.join("Cantle.toml"),
        "[package]\nname = \"hello_ui\"\nversion = \"1.0.0\"\nentry = \"src/main.cnt\"\n",
    )
    .expect("cannot write Cantle.toml");
    fs::write(proj.join("src/main.cnt"), COUNTER).expect("cannot write the entry");
    let out = dir.join("project.png");
    let o = cantle_in(&dir, &["ui", "run", &proj.to_str().expect("utf-8").to_string(), "--screenshot", &out]);
    assert_eq!(code(&o), 0, "stderr: {}", stderr(&o));
    assert_png(&out, 480, 320);

    // A directory without a manifest is a usage error.
    let empty = dir.path.join("not-a-project");
    fs::create_dir_all(&empty).expect("cannot create the directory");
    let o = cantle_in(&dir, &["ui", "run", &empty.to_str().expect("utf-8").to_string(), "--screenshot", &out]);
    assert_eq!(code(&o), 2);
    assert!(stderr(&o).contains("Cantle.toml"), "{}", stderr(&o));
}

#[test]
fn the_settings_example_project_renders() {
    let dir = TempDir::new("settings");
    let out = dir.join("settings.png");
    let o = cantle_in(
        &dir,
        &["ui", "run", &example("ui/settings"), "--screenshot", &out],
    );
    assert_eq!(code(&o), 0, "stderr: {}", stderr(&o));
    let info = assert_png(&out, 900, 660);
    assert!(info.colours >= 4, "the settings screen should use several colours");
}

#[test]
fn every_example_renders_in_light_and_dark() {
    let dir = TempDir::new("examples");
    for name in ["counter", "todo", "login", "dashboard"] {
        for theme in ["light", "dark"] {
            let out = dir.join(&format!("{name}-{theme}.png"));
            let o = cantle_in(
                &dir,
                &[
                    "ui",
                    "run",
                    &example(&format!("ui/{name}.cnt")),
                    "--screenshot",
                    &out,
                    "--theme",
                    theme,
                ],
            );
            assert_eq!(code(&o), 0, "{name} ({theme}): stderr: {}", stderr(&o));
            let info = read_png(&out);
            assert!(info.width >= 320 && info.height >= 200, "{name}: too small");
            assert!(info.colours >= 3, "{name} ({theme}): image looks blank");
        }
    }
}

#[test]
fn window_mode_without_a_display_explains_how_to_render_a_screenshot() {
    let headless = std::env::var_os("DISPLAY").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_none();
    if !headless {
        // With a display the window would really open and wait for the user;
        // this behaviour is covered by the bridge crate's window tests.
        return;
    }
    let dir = TempDir::new("window");
    let src = dir.write("app.cnt", COUNTER);
    let o = cantle_in(&dir, &["ui", "run", &src]);
    assert_eq!(code(&o), 1, "stderr: {}", stderr(&o));
    let err = stderr(&o);
    assert!(err.contains("cannot open a window"), "{err}");
    assert!(err.contains("--screenshot"), "{err}");
}
