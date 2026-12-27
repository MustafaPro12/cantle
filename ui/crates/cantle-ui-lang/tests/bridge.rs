//! End-to-end tests: Cantle source → `std.ui` scene → `cantle-ui` engine →
//! PNG / SVG / HTML / interaction.

use std::cell::RefCell;
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;
use std::rc::Rc;

use cantle_interp::ui::{self as scene, Handle};
use cantle_interp::{Interpreter, Program, RunError};
use cantle_ui::prelude::Event;
use cantle_ui_lang::{install, UiRuntime};

const COUNTER: &str = r#"
use std.ui

fn view(app: Int, count: Int) -> Int {
    ui.column()
        .gap(8.0)
        .padding(16.0)
        .id("root")
        .child(ui.heading("Counter"))
        .child(ui.bound(app, count, "Count: \{v\}").id("count"))
        .child(ui.row()
            .gap(8.0)
            .child(ui.button("-1").id("dec").variant("secondary").on_click(app, || { ui.add(app, count, -1) }))
            .child(ui.button("+1").id("inc").on_click(app, || { ui.add(app, count, 1) })))
}

fn main() {
    let app = ui.app(360.0, 220.0)
    let count = ui.signal(app, 0)
    ui.window_title(app, "Counter")
    ui.mount(app, view(app, count))
}
"#;

fn temp_path(name: &str) -> String {
    let mut p = PathBuf::from(std::env::temp_dir());
    p.push(format!("cantle-ui-lang-{}-{}.png", std::process::id(), name));
    p.to_string_lossy().into_owned()
}

fn run_app(src: &str) -> (Rc<RefCell<Interpreter>>, Handle) {
    scene::reset();
    let parsed = cantle_parser::parse(src, "test.cnt");
    let errors: Vec<String> = parsed
        .diagnostics
        .iter()
        .filter(|d| d.is_error())
        .map(|d| format!("{}: {}", d.code, d.message))
        .collect();
    assert!(errors.is_empty(), "unexpected syntax errors: {errors:?}");
    let program = Program::build(&parsed.tree.root, src);
    let interp = Rc::new(RefCell::new(Interpreter::new(
        Rc::new(program),
        "test.cnt",
        Rc::from(src),
        Vec::new(),
    )));
    match interp.borrow_mut().run_main() {
        Ok(()) => {}
        Err(RunError::Runtime(e)) => panic!("program failed: {}", interp.borrow().render_error(&e)),
        Err(RunError::Exit(c)) => panic!("program exited with code {c}"),
    }
    let app = scene::take_run_request()
        .or_else(scene::last_app)
        .expect("program created a UI app");
    (interp, app)
}

/// Decodes a PNG file and returns `(width, height, distinct_colors)`.
fn png_stats(path: &str) -> (u32, u32, usize) {
    let file = File::open(path).unwrap_or_else(|e| panic!("cannot open {path}: {e}"));
    let mut decoder = png::Decoder::new(BufReader::new(file));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().expect("png header");
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).expect("png frame");
    let channels = info.color_type.samples();
    let mut colors = std::collections::HashSet::new();
    for px in buf[..info.buffer_size()].chunks_exact(channels) {
        colors.insert(px.to_vec());
    }
    (info.width, info.height, colors.len())
}

fn assert_png_rendered(path: &str, width: u32, height: u32) {
    let (w, h, colors) = png_stats(path);
    assert_eq!((w, h), (width, height), "unexpected PNG size for {path}");
    assert!(colors > 2, "PNG {path} looks blank ({colors} distinct color(s))");
}

#[test]
fn counter_renders_png_and_clicks_update_the_signal() {
    install();
    let (interp, app) = run_app(COUNTER);
    let mut rt = UiRuntime::new(app, Some(interp.clone())).expect("runtime");

    let path = temp_path("counter");
    rt.save_png(&path, 1.0).expect("save png");
    assert_png_rendered(&path, 360, 220);
    assert!(rt.all_text().contains("Count: 0"), "text: {}", rt.all_text());

    // Click "+1" twice through the real layout and input dispatch.
    assert!(rt.click_id("inc"), "the +1 button is laid out");
    assert!(rt.click_id("inc"));
    assert_eq!(scene::signal_value(app, first_int_signal(app)).unwrap(), scene::UiValue::Int(2));
    assert!(rt.all_text().contains("Count: 2"), "text: {}", rt.all_text());

    // Clicking "-1" goes back down.
    assert!(rt.click_id("dec"));
    assert!(rt.all_text().contains("Count: 1"), "text: {}", rt.all_text());

    let path2 = temp_path("counter-after");
    rt.save_png(&path2, 2.0).expect("save png at 2x");
    assert_png_rendered(&path2, 720, 440);
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(&path2);
}

fn first_int_signal(app: Handle) -> Handle {
    let snap = scene::snapshot(app).unwrap();
    let mut keys: Vec<Handle> = snap
        .signals
        .iter()
        .filter_map(|(k, v)| matches!(v, scene::UiValue::Int(_)).then_some(*k))
        .collect();
    keys.sort_unstable();
    keys[0]
}

#[test]
fn light_and_dark_themes_produce_different_images() {
    install();
    let src = r#"
use std.ui

fn main() {
    let app = ui.app(320.0, 200.0)
    ui.theme(app, "dark")
    ui.mount(app, ui.card()
        .padding(16.0)
        .child(ui.heading("Themes"))
        .child(ui.text("Same scene, two palettes.").tone("accent")))
}
"#;
    let (interp, app) = run_app(src);
    let mut rt = UiRuntime::new(app, Some(interp.clone())).expect("runtime");
    let dark = temp_path("dark");
    rt.save_png(&dark, 1.0).expect("dark png");

    // Switch the theme through the host API and rebuild.
    scene::host_set_theme(app, "light").unwrap();
    scene::mark_dirty(app);
    assert!(rt.sync(), "theme change marks the scene dirty");
    let light = temp_path("light");
    rt.save_png(&light, 1.0).expect("light png");

    assert_png_rendered(&dark, 320, 200);
    assert_png_rendered(&light, 320, 200);
    let a = std::fs::read(&dark).unwrap();
    let b = std::fs::read(&light).unwrap();
    assert_ne!(a, b, "dark and light renders should differ");
    let _ = std::fs::remove_file(&dark);
    let _ = std::fs::remove_file(&light);
}

#[test]
fn program_driven_screenshot_svg_and_html_exports() {
    install();
    let png = temp_path("builtin");
    let svg = png.replace(".png", ".svg");
    let html = png.replace(".png", ".html");
    let src = format!(
        r##"
use std.ui

fn main() {{
    let app = ui.app(300.0, 180.0)
    ui.window_title(app, "Export demo")
    let count = ui.signal(app, 3)
    ui.mount(app, ui.column()
        .padding(12.0)
        .child(ui.title("Exported"))
        .child(ui.bound(app, count, "Items: \{{v\}}"))
        .child(ui.button("Save").id("save")))
    ui.screenshot(app, "{png}", 1.0)
    ui.export_svg(app, "{svg}")
    ui.export_html(app, "{html}")
}}
"##,
        png = png,
        svg = svg,
        html = html
    );
    let (_interp, _app) = run_app(&src);
    assert_png_rendered(&png, 300, 180);
    let svg_text = std::fs::read_to_string(&svg).expect("svg written");
    assert!(svg_text.contains("<svg"), "svg export looks wrong: {}", &svg_text[..svg_text.len().min(120)]);
    assert!(svg_text.contains("Exported"), "svg should contain the title text");
    let html_text = std::fs::read_to_string(&html).expect("html written");
    assert!(html_text.to_ascii_lowercase().contains("<html") || html_text.to_ascii_lowercase().contains("<!doctype"));
    assert!(html_text.contains("Exported"), "html should contain the title text");
    assert!(html_text.contains("Export demo"), "html should use the window title");
    for p in [&png, &svg, &html] {
        let _ = std::fs::remove_file(p);
    }
}

#[test]
fn checkbox_and_text_input_round_trip_through_the_engine() {
    install();
    let src = r#"
use std.ui

fn main() {
    let app = ui.app(340.0, 240.0)
    let name = ui.signal(app, "")
    let remember = ui.signal(app, false)
    let log = ui.signal(app, "")
    ui.mount(app, ui.column()
        .padding(16.0)
        .gap(10.0)
        .child(ui.text_input(name, "Your name").id("name")
            .on_change(app, || { ui.set(app, log, "changed") }))
        .child(ui.bound(app, name, "Hello, \{v\}").id("greeting"))
        .child(ui.checkbox(remember, "Remember me").id("remember"))
        .child(ui.bound(app, remember, "remember = \{v\}").id("remember-state")))
}
"#;
    let (interp, app) = run_app(src);
    let mut rt = UiRuntime::new(app, Some(interp.clone())).expect("runtime");

    // Focus the text field by clicking it, then type through the engine.
    assert!(rt.click_id("name"), "text input is laid out");
    for ch in ["A", "d", "a"] {
        rt.dispatch(Event::text_input(ch));
    }
    assert!(rt.all_text().contains("Hello, Ada"), "text: {}", rt.all_text());
    assert!(scene::snapshot(app)
        .unwrap()
        .signals
        .values()
        .any(|v| *v == scene::UiValue::Str("Ada".into())));
    assert!(scene::snapshot(app)
        .unwrap()
        .signals
        .values()
        .any(|v| *v == scene::UiValue::Str("changed".into())), "on_change fired");

    // Toggle the checkbox.
    assert!(rt.click_id("remember"), "checkbox is laid out");
    assert!(rt.all_text().contains("remember = true"), "text: {}", rt.all_text());
    assert!(scene::snapshot(app)
        .unwrap()
        .signals
        .values()
        .any(|v| *v == scene::UiValue::Bool(true)));

    // The runtime keeps one adapter signal per widget-bound Cantle signal
    // (`name` and `remember`) across rebuilds.
    assert_eq!(rt.adapter_count(), 2);
}

#[test]
fn headless_select_and_submit_helpers_drive_callbacks() {
    install();
    let src = r#"
use std.ui

fn main() {
    let app = ui.app(360.0, 260.0)
    let tab = ui.signal(app, 0)
    let picked = ui.signal(app, 0)
    let query = ui.signal(app, "")
    let submitted = ui.signal(app, 0)
    ui.mount(app, ui.column()
        .padding(16.0)
        .gap(10.0)
        .child(ui.tabs(tab, ["Overview", "Members", "Billing"]).id("tabs")
            .on_select(app, |i| { ui.set(app, picked, i) }))
        .child(ui.bound(app, picked, "selected \{v\}").id("picked"))
        .child(ui.text_input(query, "Search").id("query")
            .on_submit(app, || { ui.add(app, submitted, 1) }))
        .child(ui.bound(app, submitted, "submitted \{v\}").id("submitted"))
        .child(ui.segmented(ui.signal(app, 0), ["Day", "Week", "Month"]).id("range")))
    ui.select(app, "tabs", 2)
    ui.set_text(app, "query", "cantle")
    ui.submit(app, "query")
}
"#;
    let (interp, app) = run_app(src);
    let rt = UiRuntime::new(app, Some(interp.clone())).expect("runtime");
    assert!(rt.all_text().contains("selected 2"), "text: {}", rt.all_text());
    assert!(rt.all_text().contains("submitted 1"), "text: {}", rt.all_text());
    assert!(scene::snapshot(app)
        .unwrap()
        .signals
        .values()
        .any(|v| *v == scene::UiValue::Str("cantle".into())));
}

#[test]
fn runtime_without_interpreter_renders_static_snapshots() {
    install();
    let (interp, app) = run_app(COUNTER);
    // Dropping the interpreter reference gives a static render (what
    // `ui.screenshot` does inside a running program).
    drop(interp);
    let mut rt = UiRuntime::new(app, None).expect("runtime");
    let path = temp_path("static");
    rt.save_png(&path, 1.0).expect("save png");
    assert_png_rendered(&path, 360, 220);
    let svg = rt.svg();
    assert!(svg.contains("Counter"));
    let html = rt.html();
    assert!(html.contains("Counter"));
    let _ = std::fs::remove_file(&path);
}
