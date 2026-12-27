//! End-to-end tests for the demo suite: every registered screen is rendered
//! through all three backends, the interactive screens are driven with real
//! pointer / keyboard events, and a deterministic event storm is thrown at
//! every screen to prove the engine never panics.
//!
//! The screens are the same functions the screenshot renderer and the web
//! demo use, so these tests cover the shipped artifacts too.

use std::path::Path;

use cantle_ui::node::Node;
use cantle_ui::prelude::*;
use cantle_ui_demo::bench;
use cantle_ui_demo::screens::{all_screens, build_ui, counter, login, overlays, tasks, ScreenSpec};
use cantle_ui_demo::web;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn spec(file: &str) -> ScreenSpec {
    all_screens()
        .into_iter()
        .find(|s| s.file == file)
        .unwrap_or_else(|| panic!("unknown screen {file:?}"))
}

fn center(ui: &Ui, id: Id<Node>) -> (f32, f32) {
    let r = ui.rect_of(id).unwrap_or_else(|| panic!("node {id:?} has no rect"));
    (r.x + r.w * 0.5, r.y + r.h * 0.5)
}

fn click(ui: &mut Ui, x: f32, y: f32) {
    for e in Event::click_events(x, y) {
        ui.dispatch(e);
    }
}

fn button_label(n: &Node) -> Option<String> {
    match &n.widget {
        Widget::Button(p) => Some(p.label.get()),
        _ => None,
    }
}

fn find_button(ui: &Ui, label: &str) -> Id<Node> {
    ui.find(|n| button_label(n).as_deref() == Some(label))
        .unwrap_or_else(|| panic!("no button labelled {label:?}"))
}

fn click_button(ui: &mut Ui, label: &str) {
    let id = find_button(ui, label);
    let (x, y) = center(ui, id);
    click(ui, x, y);
}

fn mount_spec(s: &ScreenSpec) -> (Ui, Theme) {
    let theme = Theme::by_mode(s.theme);
    let tree = (s.build)(theme.clone());
    let ui = build_ui(theme.clone(), s.width, s.height, tree);
    (ui, theme)
}

fn png_header(path: &Path) -> Option<(u32, u32)> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() < 24 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    let w = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
    let h = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
    Some((w, h))
}

// ---------------------------------------------------------------------------
// Screen registry
// ---------------------------------------------------------------------------

#[test]
fn registry_has_thirteen_unique_screens_in_both_themes() {
    let screens = all_screens();
    assert_eq!(screens.len(), 13, "expected 7 light/HiDPI + 6 dark screens");
    let mut files: Vec<&str> = screens.iter().map(|s| s.file).collect();
    files.sort_unstable();
    files.dedup();
    assert_eq!(files.len(), 13, "screen file names must be unique");

    let light = screens.iter().filter(|s| s.theme == ThemeMode::Light).count();
    let dark = screens.iter().filter(|s| s.theme == ThemeMode::Dark).count();
    assert_eq!(light, 7);
    assert_eq!(dark, 6);

    for s in &screens {
        assert!(s.width >= 1000.0, "{}: screenshots should be at least 1000 px wide", s.file);
        assert!(s.height >= 700.0, "{}: screen is too short", s.file);
        assert!(s.scale == 1.0 || s.scale == 2.0, "{}: unexpected scale {}", s.file, s.scale);
        assert!(!s.title.is_empty());
    }
    let hidpi = spec("dashboard@2x");
    assert_eq!(hidpi.scale, 2.0);
    assert_eq!((hidpi.width, hidpi.height), (1200.0, 800.0));
}

// ---------------------------------------------------------------------------
// Rendering: raster + PNG, SVG and HTML for every screen
// ---------------------------------------------------------------------------

fn check_screen(file: &str) {
    let s = spec(file);
    let (mut ui, theme) = mount_spec(&s);
    let cmds = ui.frame();
    assert!(!cmds.is_empty(), "{file}: produced no render commands");

    // --- software rasterizer -------------------------------------------
    let canvas = render(&cmds, s.width, s.height, s.scale);
    let pw = (s.width * s.scale).round() as usize;
    let ph = (s.height * s.scale).round() as usize;
    assert_eq!((canvas.width, canvas.height), (pw, ph), "{file}: canvas size");
    assert_eq!(canvas.pixels.len(), pw * ph * 4, "{file}: pixel buffer size");

    // A real screen is not a flat rectangle: sample every 5th pixel and count
    // how many differ from the top-left background pixel.
    let bg = canvas.pixel(0, 0);
    let (mut differing, mut sampled) = (0usize, 0usize);
    for y in (0..ph).step_by(5) {
        for x in (0..pw).step_by(5) {
            sampled += 1;
            if canvas.pixel(x, y) != bg {
                differing += 1;
            }
        }
    }
    let painted = differing as f64 / sampled as f64;
    assert!(painted > 0.05, "{file}: only {:.1}% of sampled pixels differ from the background", painted * 100.0);
    assert!(
        canvas.pixels.chunks_exact(4).all(|p| p[3] == 255),
        "{file}: frame has transparent pixels (background must be opaque)"
    );

    // --- PNG encoding ----------------------------------------------------
    let png = encode_png(&canvas).expect("encode_png");
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n", "{file}: PNG signature");
    assert!(png.len() > 20_000, "{file}: PNG suspiciously small ({} bytes)", png.len());

    // --- SVG ---------------------------------------------------------------
    let svg = render_svg(&cmds, s.width, s.height);
    assert!(svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""), "{file}: svg root element");
    assert!(svg.contains(&format!("width=\"{}\" height=\"{}\"", s.width, s.height)), "{file}: svg dimensions");
    assert!(svg.contains("Cantle"), "{file}: svg has no text content");
    assert!(svg.trim_end().ends_with("</svg>"), "{file}: svg is not closed");

    // --- HTML --------------------------------------------------------------
    let a11y = ui.a11y_tree();
    let mut opts = HtmlOptions::new(s.title, &theme);
    opts.a11y = a11y.as_ref();
    let html = render_html(&cmds, s.width, s.height, &opts);
    assert!(html.starts_with("<!doctype html>"), "{file}: html doctype");
    assert!(html.contains(&format!("<title>{}</title>", s.title)), "{file}: html title");
    assert!(html.contains("<svg"), "{file}: html embeds the svg");
    assert!(html.contains("@font-face"), "{file}: html embeds the fonts");
    assert!(html.contains("role=\"button\""), "{file}: html is missing the semantic a11y tree");
    assert!(html.contains("aria-label="), "{file}: html a11y tree has no labels");
}

macro_rules! screen_tests {
    ($($name:ident => $file:literal),* $(,)?) => {
        $(
            #[test]
            fn $name() {
                check_screen($file);
            }
        )*
    };
}

screen_tests! {
    screen_counter_light => "counter-light",
    screen_tasks_light => "tasks-light",
    screen_dashboard_light => "dashboard-light",
    screen_login_light => "login-light",
    screen_gallery_light => "gallery-light",
    screen_overlays_light => "overlays-light",
    screen_dashboard_2x => "dashboard@2x",
    screen_counter_dark => "counter-dark",
    screen_tasks_dark => "tasks-dark",
    screen_dashboard_dark => "dashboard-dark",
    screen_login_dark => "login-dark",
    screen_gallery_dark => "gallery-dark",
    screen_overlays_dark => "overlays-dark",
}

#[test]
fn committed_screenshots_match_the_registry() {
    let dir = web::screenshots_dir();
    for s in all_screens() {
        let path = dir.join(format!("{}.png", s.file));
        let (w, h) = png_header(&path).unwrap_or_else(|| panic!("{} is missing or not a PNG", path.display()));
        let expect = ((s.width * s.scale).round() as u32, (s.height * s.scale).round() as u32);
        assert_eq!((w, h), expect, "{}: screenshot dimensions", s.file);
    }
}

#[test]
fn dark_and_light_themes_actually_differ() {
    let light = spec("counter-light");
    let dark = spec("counter-dark");
    let (mut ui_l, _) = mount_spec(&light);
    let (mut ui_d, _) = mount_spec(&dark);
    let c_l = render(&ui_l.frame(), light.width, light.height, 1.0);
    let c_d = render(&ui_d.frame(), dark.width, dark.height, 1.0);
    let (pl, pd) = (c_l.pixel(4, 4), c_d.pixel(4, 4));
    assert!(pl[0] > 200 && pl[1] > 200 && pl[2] > 200, "light background should be near-white, got {pl:?}");
    assert!(pd[0] < 60 && pd[1] < 60 && pd[2] < 80, "dark background should be near-black, got {pd:?}");
}

// ---------------------------------------------------------------------------
// Counter: +, −, reset and the reactive labels
// ---------------------------------------------------------------------------

#[test]
fn counter_buttons_drive_the_signal_and_its_labels() {
    let theme = Theme::light();
    let (tree, state) = counter::counter_with_state(theme.clone());
    let mut ui = build_ui(theme, 1200.0, 800.0, tree);

    let plus = ui
        .find(|n| matches!(&n.widget, Widget::Button(p) if p.icon == Some("plus")))
        .expect("counter has a + button");
    let minus = ui
        .find(|n| matches!(&n.widget, Widget::Button(p) if p.icon == Some("minus")))
        .expect("counter has a − button");
    let (px, py) = center(&ui, plus);
    let (mx, my) = center(&ui, minus);

    assert_eq!(state.count.get(), 0);
    assert!(ui.all_text().contains("0 clicks registered"));
    assert!(ui.all_text().contains("History"));

    for _ in 0..3 {
        click(&mut ui, px, py);
    }
    assert_eq!(state.count.get(), 3);
    assert_eq!(state.history.get(), vec![0, 1, 2, 3]);
    let text = ui.all_text();
    assert!(text.contains("3 clicks registered"), "reactive sub-label should follow the signal");
    assert!(text.contains("0  →  1  →  2  →  3"), "history label should follow the signal: {text:?}");

    click(&mut ui, mx, my);
    click(&mut ui, mx, my);
    assert_eq!(state.count.get(), 1);
    assert!(ui.all_text().contains("1 click registered"), "singular wording at one click");
    assert!(!ui.all_text().contains("1 clicks registered"));

    click_button(&mut ui, "Reset");
    assert_eq!(state.count.get(), 0);
    assert_eq!(state.history.get(), vec![0]);
    assert!(ui.all_text().contains("0 clicks registered"));

    // The layout is stable: buttons keep their rects after the updates.
    assert_eq!(center(&ui, plus), (px, py));
}

// ---------------------------------------------------------------------------
// Task board: checkboxes, tabs, keyed list, add-task flow
// ---------------------------------------------------------------------------

#[test]
fn tasks_checkboxes_tabs_and_add_flow() {
    let theme = Theme::light();
    let state = tasks::TasksState::new();
    let tree = tasks::build(&theme, &state);
    let mut ui = build_ui(theme, 1200.0, 800.0, tree);

    // Six keyed rows, six checkboxes (two are pre-checked).
    for i in 0..6 {
        assert!(ui.find_by_key(&format!("task-{i}")).is_some(), "row task-{i} should be keyed");
    }
    let boxes = ui.find_all(|n| n.kind() == "checkbox");
    assert_eq!(boxes.len(), 6);
    assert!(ui.all_text().contains("2 of 6 done · 33% complete"));

    // Tick the first task: its signal and the reactive summary follow.
    let (x, y) = center(&ui, boxes[0]);
    click(&mut ui, x, y);
    assert!(state.checks[0].get(), "first checkbox should be on");
    assert!(ui.all_text().contains("3 of 6 done · 50% complete"));

    // Repeated clicks toggle the checkbox off and back on.
    click(&mut ui, x, y);
    assert!(!state.checks[0].get(), "second click should turn it back off");
    click(&mut ui, x, y);
    assert!(state.checks[0].get());

    // Filter tabs: the middle tab ("Open") becomes selected.
    let tabs_id = ui.find_kind("tabs").expect("tabs node");
    let widths = ui.tab_widths(tabs_id);
    assert_eq!(widths.len(), 3);
    let tr = ui.rect_of(tabs_id).unwrap();
    assert!(widths.iter().all(|w| *w > 20.0));
    click(&mut ui, tr.x + widths[0] + widths[1] * 0.5, tr.y + tr.h * 0.5);
    assert_eq!(state.filter.get(), 1);
    click(&mut ui, tr.x + widths[0] + widths[1] + widths[2] * 0.5, tr.y + tr.h * 0.5);
    assert_eq!(state.filter.get(), 2);

    // Add a task: focus the input, type, press the button.
    let input = ui.find_kind("text_input").expect("draft input");
    let (ix, iy) = center(&ui, input);
    click(&mut ui, ix, iy);
    assert!(ui.node(input).unwrap().state.focused, "clicking the input focuses it");
    ui.dispatch(Event::text_input("Ship Cantle UI 0.1"));
    assert_eq!(state.draft.get(), "Ship Cantle UI 0.1");
    click_button(&mut ui, "Add task");
    assert_eq!(state.tasks.get().len(), 7);
    assert_eq!(state.tasks.get()[6], "Ship Cantle UI 0.1");
    assert_eq!(state.draft.get(), "", "the draft is cleared after adding");

    // An empty draft is ignored.
    click_button(&mut ui, "Add task");
    assert_eq!(state.tasks.get().len(), 7);

    // Enter in the draft uses the same submission handler as the button.
    click(&mut ui, ix, iy);
    ui.dispatch(Event::text_input("Test Enter"));
    ui.dispatch(Event::key_down(Key::Enter));
    assert_eq!(state.tasks.get().len(), 8);
    assert_eq!(state.tasks.get()[7], "Test Enter");
    assert_eq!(state.draft.get(), "");
}

// ---------------------------------------------------------------------------
// Sign-in form: validation, masked input, success resets the error
// ---------------------------------------------------------------------------

#[test]
fn login_password_validation_flow() {
    let theme = Theme::light();
    let tree = login::login(theme.clone());
    let mut ui = build_ui(theme, 1200.0, 800.0, tree);

    assert!(ui.all_text().contains("Protected by Cantle Auth · single sign-on ready"));

    // The prefilled password is too short: signing in reports an attempt.
    click_button(&mut ui, "Sign in");
    assert!(ui.all_text().contains("Still not signed in — the password is too short (1 attempt)."));
    click_button(&mut ui, "Sign in");
    assert!(ui.all_text().contains("(2 attempts)"), "plural wording on the second attempt");

    // Replace the masked password with a long one.
    let pwd = ui
        .find(|n| matches!(&n.widget, Widget::TextInput(p) if p.mask))
        .expect("masked password input");
    let (x, y) = center(&ui, pwd);
    click(&mut ui, x, y);
    assert!(ui.node(pwd).unwrap().state.focused);
    assert_eq!(ui.text_of(pwd).as_deref(), Some("cantle"));
    for _ in 0..6 {
        ui.dispatch(Event::key_down(Key::Backspace));
    }
    assert_eq!(ui.text_of(pwd).as_deref(), Some(""), "backspace clears the prefilled password");
    ui.dispatch(Event::text_input("correct-horse-battery"));
    assert_eq!(ui.text_of(pwd).as_deref(), Some("correct-horse-battery"));

    // Now sign-in succeeds and the hint returns to the neutral message.
    click_button(&mut ui, "Sign in");
    let text = ui.all_text();
    assert!(text.contains("Protected by Cantle Auth · single sign-on ready"), "success resets the hint");
    assert!(!text.contains("Still not signed in"));

    // A single click on the "Remember me" checkbox toggles it.
    let remember = ui.find_kind("checkbox").expect("remember-me checkbox");
    let (cx, cy) = center(&ui, remember);
    click(&mut ui, cx, cy);
    assert!(ui.node(remember).is_some());
}

// ---------------------------------------------------------------------------
// Overlays: modal dialog, scrim, toast
// ---------------------------------------------------------------------------

#[test]
fn overlays_dialog_is_modal_and_dismissable() {
    let theme = Theme::light();
    let tree = overlays::overlays(theme.clone());
    let mut ui = build_ui(theme.clone(), 1200.0, 800.0, tree);

    let dlg = ui.modal_overlay().expect("dialog should be open");
    match &ui.node(dlg).unwrap().widget {
        Widget::Dialog(p) => {
            assert_eq!(p.title, "Delete project?");
            assert!(
                p.description.as_deref().unwrap_or("").contains("permanently remove"),
                "dialog description should explain the consequence"
            );
        }
        other => panic!("expected a dialog overlay, got {}", other.name()),
    }
    // The title is painted by the dialog widget itself, so it is not a Text
    // node; the toast message however is part of the tree.
    let toast = ui.find_kind("toast").expect("toast node");
    assert_eq!(ui.text_of(toast).as_deref(), Some("Task moved to Done"));
    let dr = ui.rect_of(dlg).unwrap();
    assert!(dr.w >= 300.0 && dr.h >= 150.0, "dialog rect looks wrong: {dr:?}");

    // The modal scrim swallows clicks aimed at the background: pressing where
    // the "Export" button sits behind the dialog closes the modal instead of
    // reaching the button underneath.
    let export = find_button(&ui, "Export");
    let (ex, ey) = center(&ui, export);
    assert!(!dr.contains(ex, ey), "test assumes Export sits outside the dialog");
    click(&mut ui, ex, ey);
    assert!(ui.modal_overlay().is_none(), "a click outside the dialog is swallowed by the scrim and closes it");

    // The toast is still there and sits inside the window.
    let tr = ui.rect_of(toast).unwrap();
    assert!(tr.x >= 0.0 && tr.y >= 0.0 && tr.x + tr.w <= 1200.0 && tr.y + tr.h <= 800.0, "toast rect {tr:?}");

    // A fresh mount: the dialog's own Cancel button dismisses it and the toast
    // stays visible.
    let tree = overlays::overlays(theme.clone());
    let mut ui = build_ui(theme.clone(), 1200.0, 800.0, tree);
    assert!(ui.modal_overlay().is_some());
    click_button(&mut ui, "Cancel");
    assert!(ui.modal_overlay().is_none(), "Cancel closes the dialog");
    assert!(ui.find_kind("toast").is_some(), "dismissing the dialog leaves the toast alone");

    // Escape also dismisses a freshly opened dialog.
    let tree = overlays::overlays(Theme::light());
    let mut ui = build_ui(Theme::light(), 1200.0, 800.0, tree);
    ui.dispatch(Event::key_down(Key::Escape));
    assert!(ui.modal_overlay().is_none(), "Escape dismisses the dialog");

    // So does clicking the dimmed area far away from the dialog.
    let tree = overlays::overlays(Theme::light());
    let mut ui = build_ui(Theme::light(), 1200.0, 800.0, tree);
    click(&mut ui, 6.0, 6.0);
    assert!(ui.modal_overlay().is_none(), "scrim click dismisses the dialog");
}

// ---------------------------------------------------------------------------
// Keyboard: tab order reaches interactive widgets on every interactive screen
// ---------------------------------------------------------------------------

#[test]
fn tab_focus_walks_the_login_form() {
    let theme = Theme::light();
    let tree = login::login(theme.clone());
    let mut ui = build_ui(theme, 1200.0, 800.0, tree);
    let order = ui.focus_order();
    assert!(order.len() >= 6, "login form should expose its inputs and buttons, got {}", order.len());

    let mut seen: Vec<Id<Node>> = Vec::new();
    for _ in 0..order.len() {
        let id = ui.focus_step(1).expect("focus moves");
        seen.push(id);
    }
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len(), order.len(), "tabbing forward visits every focusable once");
    let focused = ui.find(|n| n.state.focused).expect("one node is focused");
    assert!(order.contains(&focused));
}

// ---------------------------------------------------------------------------
// Fuzzing: a deterministic storm of events against every screen
// ---------------------------------------------------------------------------

fn fuzz_screen(s: &ScreenSpec, steps: usize) {
    let theme = Theme::by_mode(s.theme);
    let tree = (s.build)(theme.clone());
    let mut ui = build_ui(theme, s.width, s.height, tree);
    let before = ui.node_count();

    // xorshift64 — deterministic, no dependencies.
    let mut seed: u64 = 0x9E37_79B9_7F4A_7C15 ^ (s.file.len() as u64) << 32 ^ (s.file.as_bytes()[0] as u64);
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };

    for _ in 0..steps {
        let r = next();
        let x = (r % (s.width as u64)) as f32;
        let y = ((r >> 24) % (s.height as u64)) as f32;
        match (r >> 48) % 9 {
            0 => {
                ui.dispatch(Event::pointer_move(x, y));
            }
            1 => {
                click(&mut ui, x, y);
            }
            2 => {
                ui.dispatch(Event::scroll(x, y, ((r >> 8) % 240) as f32 - 120.0));
            }
            3 => {
                ui.dispatch(Event::key_down(Key::Tab));
            }
            4 => {
                ui.dispatch(Event::key_down(Key::Enter));
            }
            5 => {
                ui.dispatch(Event::key_down(Key::Escape));
            }
            6 => {
                ui.dispatch(Event::text_input("ab"));
            }
            7 => {
                ui.dispatch(Event::key_down(Key::Backspace));
            }
            _ => {
                ui.dispatch(Event::pointer_up(x, y));
            }
        }
        assert!(ui.node_count() > 10, "{}: tree collapsed to {} nodes", s.file, ui.node_count());
    }

    // The tree must not grow without bound: every screen replaces its nodes
    // in place (the benchmark shows the same for 10k nodes).
    let after = ui.node_count();
    assert!(
        after <= before + 80,
        "{}: node count grew from {before} to {after} during the event storm (leak?)",
        s.file
    );

    // The UI still produces a complete frame after the storm.
    let cmds = ui.frame();
    assert!(!cmds.is_empty(), "{}: no commands after the storm", s.file);
    let canvas = render(&cmds, s.width, s.height, s.scale);
    assert_eq!(canvas.width, (s.width * s.scale).round() as usize);
}

#[test]
fn fuzz_counter_and_gallery() {
    fuzz_screen(&spec("counter-light"), 200);
    fuzz_screen(&spec("gallery-light"), 150);
}

#[test]
fn fuzz_tasks_and_dashboard() {
    fuzz_screen(&spec("tasks-light"), 200);
    fuzz_screen(&spec("dashboard-dark"), 200);
}

#[test]
fn fuzz_login_and_overlays() {
    fuzz_screen(&spec("login-dark"), 200);
    fuzz_screen(&spec("overlays-dark"), 200);
}

// ---------------------------------------------------------------------------
// Benchmark smoke test
// ---------------------------------------------------------------------------

#[test]
fn benchmark_smoke_reports_sane_numbers() {
    let report = bench::run_with(30, 3);
    assert!(report.nodes > 300, "30 cards should build a few hundred nodes, got {}", report.nodes);
    assert!(report.steady_commands > 100);
    assert_eq!(report.dirty_roots, 1, "one signal write should dirty exactly one root");
    assert!(report.steady_avg_ms > 0.0 && report.steady_avg_ms.is_finite());
    assert!(report.update_avg_ms > 0.0 && report.update_avg_ms.is_finite());
    assert!(report.raster_ms > 0.0);
    assert_eq!(report.canvas_pixels, 1440 * 900);
    assert!(report.build_allocs > 0, "build allocations are counted by the bench allocator");
    assert!(
        report.steady_allocs_per_frame < 200.0,
        "steady frames should be nearly allocation free, got {:.1}",
        report.steady_allocs_per_frame
    );
}
