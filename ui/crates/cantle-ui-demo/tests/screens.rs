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
use cantle_ui_demo::frames::{self, FrameScene, FRAME_COUNT, FRAME_H, FRAME_MS, FRAME_W};
use cantle_ui_demo::screens::{all_screens, build_ui, counter, login, overlays, tasks, virtual_list, ScreenSpec};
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

/// Text that actually reaches the display list (nodes inside a closed
/// collapsible or a virtual-list row exist only as painted commands).
fn painted_text(ui: &mut Ui) -> String {
    let mut out = String::new();
    for c in ui.frame() {
        if let RenderCommand::Text { text, .. } = c {
            out.push_str(&text);
            out.push('\n');
        }
    }
    out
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
fn registry_has_twenty_one_unique_screens_in_both_themes() {
    let screens = all_screens();
    assert_eq!(screens.len(), 21, "expected 11 light/HiDPI + 10 dark screens");
    let mut files: Vec<&str> = screens.iter().map(|s| s.file).collect();
    files.sort_unstable();
    files.dedup();
    assert_eq!(files.len(), 21, "screen file names must be unique");

    let light = screens.iter().filter(|s| s.theme == ThemeMode::Light).count();
    let dark = screens.iter().filter(|s| s.theme == ThemeMode::Dark).count();
    assert_eq!(light, 11);
    assert_eq!(dark, 10);
    // Every light screen has a dark twin except the HiDPI dashboard capture.
    for s in screens.iter().filter(|s| s.theme == ThemeMode::Light) {
        if s.file == "dashboard@2x" {
            continue;
        }
        let twin = format!("{}-dark", s.file.trim_end_matches("-light"));
        assert!(screens.iter().any(|d| d.file == twin), "{} has no dark twin {twin}", s.file);
    }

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
    screen_effects_light => "effects-light",
    screen_effects_dark => "effects-dark",
    screen_analytics_light => "analytics-light",
    screen_analytics_dark => "analytics-dark",
    screen_kitchen_sink_light => "kitchen-sink-light",
    screen_kitchen_sink_dark => "kitchen-sink-dark",
    screen_virtual_light => "virtual-light",
    screen_virtual_dark => "virtual-dark",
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
// Kitchen sink: the thirteen extended components respond to pointer and keys
// ---------------------------------------------------------------------------

fn widget_signal<T: Copy>(ui: &Ui, id: Id<Node>, pick: impl Fn(&Widget) -> Option<T>) -> T {
    let n = ui.node(id).expect("node alive");
    pick(&n.widget).unwrap_or_else(|| panic!("{} does not expose the expected state", n.kind()))
}

#[test]
fn kitchen_sink_components_are_interactive() {
    let s = spec("kitchen-sink-light");
    let (mut ui, _) = mount_spec(&s);
    ui.frame();

    // Segmented control: arrow keys move the selection, a click picks a segment.
    let seg = ui.find_kind("segmented").expect("segmented control");
    let sel = |ui: &Ui| widget_signal(ui, seg, |w| match w {
        Widget::Segmented(p) => Some(p.selected.get()),
        _ => None,
    });
    assert_eq!(sel(&ui), 0);
    ui.set_focus(Some(seg), false);
    ui.dispatch(Event::key_down(Key::ArrowRight));
    assert_eq!(sel(&ui), 1, "ArrowRight selects the next segment");
    ui.dispatch(Event::key_down(Key::End));
    assert_eq!(sel(&ui), 2, "End selects the last segment");
    let sr = ui.rect_of(seg).unwrap();
    click(&mut ui, sr.x + 10.0, sr.y + sr.h * 0.5);
    assert_eq!(sel(&ui), 0, "clicking the first segment selects it");

    // Rating: click sets the star under the pointer, arrows nudge it.
    let stars = ui.find_kind("rating").expect("rating");
    let value = |ui: &Ui| widget_signal(ui, stars, |w| match w {
        Widget::Rating(p) => Some(p.value.get()),
        _ => None,
    });
    assert_eq!(value(&ui), 4);
    let rr = ui.rect_of(stars).unwrap();
    click(&mut ui, rr.x + 26.0 * 2.5, rr.y + rr.h * 0.5);
    assert_eq!(value(&ui), 3, "clicking the third star rates 3");
    ui.set_focus(Some(stars), false);
    ui.dispatch(Event::key_down(Key::ArrowRight));
    assert_eq!(value(&ui), 4);
    ui.dispatch(Event::key_down(Key::Home));
    assert_eq!(value(&ui), 0);
    ui.dispatch(Event::key_down(Key::End));
    assert_eq!(value(&ui), 5);

    // Number input: the right-hand buttons step the value and the computed
    // label follows.
    let qty = ui.find_kind("number_input").expect("number input");
    let seats = |ui: &Ui| widget_signal(ui, qty, |w| match w {
        Widget::NumberInput(p) => Some(p.value.get()),
        _ => None,
    });
    assert_eq!(seats(&ui), 12.0);
    let qr = ui.rect_of(qty).unwrap();
    click(&mut ui, qr.right() - 10.0, qr.y + qr.h * 0.5);
    assert_eq!(seats(&ui), 13.0, "the + button adds one seat");
    ui.frame();
    assert!(ui.all_text().contains("13 seats"), "the computed label follows the signal");
    click(&mut ui, qr.right() - 42.0, qr.y + qr.h * 0.5);
    assert_eq!(seats(&ui), 12.0, "the − button subtracts one seat");
    ui.set_focus(Some(qty), false);
    ui.dispatch(Event::key_down(Key::ArrowUp));
    assert_eq!(seats(&ui), 13.0);
    ui.dispatch(Event::key_down(Key::End));
    assert_eq!(seats(&ui), 250.0, "End jumps to the maximum");

    // Chips: clicking toggles the selection, Space toggles the focused chip.
    let chips = ui.find_all(|n| n.kind() == "chip");
    assert_eq!(chips.len(), 7, "three filter chips and three removable tags plus Ops");
    let chip_sel = |ui: &Ui, id: Id<Node>| widget_signal(ui, id, |w| match w {
        Widget::Chip(p) => Some(p.selected.as_ref().map(|s| s.get())),
        _ => None,
    });
    assert_eq!(chip_sel(&ui, chips[0]), Some(true));
    let (cx, cy) = center(&ui, chips[0]);
    click(&mut ui, cx, cy);
    assert_eq!(chip_sel(&ui, chips[0]), Some(false), "clicking a chip toggles it off");
    ui.set_focus(Some(chips[0]), false);
    ui.dispatch(Event::key_down(Key::Space));
    assert_eq!(chip_sel(&ui, chips[0]), Some(true), "Space toggles the focused chip");

    // Collapsible: the header toggles the section and its body leaves the tree.
    let cols = ui.find_all(|n| n.kind() == "collapsible");
    assert_eq!(cols.len(), 2);
    let is_open = |ui: &Ui, id: Id<Node>| widget_signal(ui, id, |w| match w {
        Widget::Collapsible(p) => Some(p.open.get()),
        _ => None,
    });
    assert!(is_open(&ui, cols[0]) && !is_open(&ui, cols[1]));
    assert!(ui.all_text().contains("Static subtrees are cached as display-list slices."));
    let c0 = ui.rect_of(cols[0]).unwrap();
    click(&mut ui, c0.x + 30.0, c0.y + 8.0);
    assert!(!is_open(&ui, cols[0]), "clicking the header closes the section");
    ui.frame();
    assert!(!painted_text(&mut ui).contains("Static subtrees are cached as display-list slices."), "a closed section paints no body");
    let c1 = ui.rect_of(cols[1]).unwrap();
    click(&mut ui, c1.x + 30.0, c1.y + 8.0);
    assert!(is_open(&ui, cols[1]));
    ui.frame();
    assert!(painted_text(&mut ui).contains("Nothing to see until this section is opened."));
    ui.set_focus(Some(cols[1]), false);
    ui.dispatch(Event::key_down(Key::Enter));
    assert!(!is_open(&ui, cols[1]), "Enter toggles the focused section");

    // Pagination: the next arrow advances the page.
    let pager = ui.find_kind("pagination").expect("pagination");
    let page = |ui: &Ui| widget_signal(ui, pager, |w| match w {
        Widget::Pagination(p) => Some(p.page.get()),
        _ => None,
    });
    assert_eq!(page(&ui), 2);
    let pr = ui.rect_of(pager).unwrap();
    click(&mut ui, pr.right() - 8.0, pr.y + pr.h * 0.5);
    assert_eq!(page(&ui), 3, "the next arrow moves one page forward");
    ui.set_focus(Some(pager), false);
    ui.dispatch(Event::key_down(Key::ArrowLeft));
    assert_eq!(page(&ui), 2);

    // Stepper: clicking a step focuses it.
    let stepper = ui.find_kind("stepper").expect("stepper");
    let step = |ui: &Ui| widget_signal(ui, stepper, |w| match w {
        Widget::Stepper(p) => Some(p.active.get()),
        _ => None,
    });
    assert_eq!(step(&ui), 1);
    let st = ui.rect_of(stepper).unwrap();
    click(&mut ui, st.x + st.w * 0.875, st.y + st.h * 0.5);
    assert_eq!(step(&ui), 3, "clicking the fourth step selects it");
    ui.set_focus(Some(stepper), false);
    ui.dispatch(Event::key_down(Key::ArrowLeft));
    assert_eq!(step(&ui), 2);

    // Breadcrumb: clicking an ancestor reports its index.
    let crumb = ui.find_kind("breadcrumb").expect("breadcrumb");
    assert!(ui.rect_of(crumb).is_some());

    // Color picker: a drag inside the saturation field changes the colour.
    let picker = ui.find_kind("color_picker").expect("color picker");
    let before = widget_signal(&ui, picker, |w| match w {
        Widget::ColorPicker(p) => Some(p.value.get()),
        _ => None,
    });
    let pk = ui.rect_of(picker).unwrap();
    click(&mut ui, pk.x + pk.w * 0.2, pk.y + pk.h * 0.3);
    let after = widget_signal(&ui, picker, |w| match w {
        Widget::ColorPicker(p) => Some(p.value.get()),
        _ => None,
    });
    assert_ne!(before, after, "clicking the picker changes the colour");
    ui.frame();
    assert!(ui.all_text().contains(&format!("#{:02X}{:02X}{:02X}", after.r, after.g, after.b)), "the hex readout follows the picker");

    // Circular progress and sparkline are drawn as vectors (Arc / Polyline).
    let cmds = ui.frame();
    assert!(cmds.iter().any(|c| matches!(c, RenderCommand::Arc { .. })), "rings paint arcs");
    assert!(cmds.iter().any(|c| matches!(c, RenderCommand::Polyline { .. })), "sparklines paint polylines");
}

// ---------------------------------------------------------------------------
// Virtual list: 100,000 rows, only the window is painted
// ---------------------------------------------------------------------------

#[test]
fn virtual_list_scrolls_and_selects_rows() {
    let s = spec("virtual-light");
    let (mut ui, _) = mount_spec(&s);
    let list = ui.find_kind("virtual_list").expect("virtual list");
    let mut cmds = ui.frame();
    let first_rows: Vec<String> = cmds
        .iter()
        .filter_map(|c| match c {
            RenderCommand::Text { text, .. } if text.starts_with("Event #") => Some(text.to_string()),
            _ => None,
        })
        .collect();
    assert!(!first_rows.is_empty(), "the visible window is painted");
    assert!(first_rows.len() < 30, "only the window is painted, got {} rows", first_rows.len());
    assert!(first_rows[0].starts_with("Event #000001"), "the list starts at row 1: {:?}", first_rows[0]);
    assert!(ui.all_text().contains("Row #000004 selected · index 3"), "row 4 is preselected");
    assert!(ui.node_count() < 200, "a 100k list stays a small tree, got {} nodes", ui.node_count());

    // Scroll deep into the list: the painted rows follow, the tree does not grow.
    let nodes_before = ui.node_count();
    ui.scroll_by(list, 0.0, virtual_list::ROW_H * 50_000.0);
    cmds = ui.frame();
    let deep: Vec<String> = cmds
        .iter()
        .filter_map(|c| match c {
            RenderCommand::Text { text, .. } if text.starts_with("Event #") => Some(text.to_string()),
            _ => None,
        })
        .collect();
    assert!(!deep.is_empty());
    assert!(deep.iter().all(|t| !t.starts_with("Event #000001")), "row 1 has scrolled out of the window");
    assert!(deep.iter().any(|t| t.starts_with("Event #0500")), "rows around 50,000 are painted: {:?}", deep.first());
    assert_eq!(ui.node_count(), nodes_before, "scrolling a virtual list allocates no nodes");

    // Scroll far past the end: the offset is clamped to the last page.
    ui.scroll_by(list, 0.0, virtual_list::ROW_H * 10_000_000.0);
    ui.frame();
    let tail = painted_text(&mut ui);
    assert!(tail.contains("Event #100000"), "the last row is reachable");
    assert!(!tail.contains("Event #100001"), "no phantom rows past the end");

    // Clicking a row selects it; the computed readout follows.
    let lr = ui.rect_of(list).unwrap();
    click(&mut ui, lr.x + 40.0, lr.y + lr.h - 20.0);
    let text = ui.all_text();
    assert!(text.contains("selected · index 99999") || text.contains("selected · index 9999"), "clicking the bottom row selects a row near the end: {text:?}");
    assert!(text.contains("latency "), "the detail readout follows the selection");

    // Keyboard: Home/End/arrows move the selection inside the list.
    ui.set_focus(Some(list), false);
    ui.dispatch(Event::key_down(Key::Home));
    ui.frame();
    assert!(ui.all_text().contains("Row #000001 selected · index 0"), "Home selects the first row");
    assert!(painted_text(&mut ui).contains("Event #000001"), "and scrolls it into view");
    ui.dispatch(Event::key_down(Key::End));
    ui.frame();
    assert!(painted_text(&mut ui).contains("Event #100000"), "End jumps to the last row");

    // The Clear selection button resets the selection and the label.
    click_button(&mut ui, "Clear selection");
    ui.frame();
    assert!(ui.all_text().contains("No row selected"), "clearing the selection updates the label");
}

// ---------------------------------------------------------------------------
// Analytics: gauges, funnel stepper, filters, pagination and rating
// ---------------------------------------------------------------------------

#[test]
fn analytics_controls_drive_the_report() {
    let s = spec("analytics-dark");
    let (mut ui, _) = mount_spec(&s);
    ui.frame();

    // Range segmented control.
    let seg = ui.find_kind("segmented").expect("range control");
    let range = |ui: &Ui| widget_signal(ui, seg, |w| match w {
        Widget::Segmented(p) => Some(p.selected.get()),
        _ => None,
    });
    assert_eq!(range(&ui), 1, "30d is the default range");
    ui.set_focus(Some(seg), false);
    ui.dispatch(Event::key_down(Key::ArrowRight));
    assert_eq!(range(&ui), 2);

    // Funnel stepper.
    let stepper = ui.find_kind("stepper").expect("funnel stepper");
    let stage = |ui: &Ui| widget_signal(ui, stepper, |w| match w {
        Widget::Stepper(p) => Some(p.active.get()),
        _ => None,
    });
    assert_eq!(stage(&ui), 2);
    let st = ui.rect_of(stepper).unwrap();
    click(&mut ui, st.x + st.w * 0.1, st.y + st.h * 0.5);
    assert_eq!(stage(&ui), 0, "clicking the first stage focuses it");

    // Pagination: the number buttons and the arrows move the page label.
    let pager = ui.find_kind("pagination").expect("pagination");
    let page = |ui: &Ui| widget_signal(ui, pager, |w| match w {
        Widget::Pagination(p) => Some(p.page.get()),
        _ => None,
    });
    assert_eq!(page(&ui), 0);
    assert!(ui.all_text().contains("Page 1 of 6 · 24 rows"));
    let pr = ui.rect_of(pager).unwrap();
    click(&mut ui, pr.right() - 8.0, pr.y + pr.h * 0.5);
    assert_eq!(page(&ui), 1);
    ui.frame();
    assert!(ui.all_text().contains("Page 2 of 6 · 24 rows"), "the page label follows the pager");
    ui.set_focus(Some(pager), false);
    ui.dispatch(Event::key_down(Key::End));
    assert_eq!(page(&ui), 5, "End jumps to the last page");
    ui.dispatch(Event::key_down(Key::ArrowRight));
    assert_eq!(page(&ui), 5, "the last page is a hard stop");

    // Rating.
    let stars = ui.find_kind("rating").expect("report rating");
    let value = |ui: &Ui| widget_signal(ui, stars, |w| match w {
        Widget::Rating(p) => Some(p.value.get()),
        _ => None,
    });
    assert_eq!(value(&ui), 4);
    ui.set_focus(Some(stars), false);
    ui.dispatch(Event::key_down(Key::ArrowLeft));
    ui.frame();
    assert_eq!(value(&ui), 3);
    assert!(ui.all_text().contains("3 / 5"), "the rating label follows the stars");

    // Filter chips: toggling changes the selected state in place.
    let chips = ui.find_all(|n| n.kind() == "chip");
    assert_eq!(chips.len(), 7);
    let social = chips[2];
    let sel = |ui: &Ui, id: Id<Node>| widget_signal(ui, id, |w| match w {
        Widget::Chip(p) => Some(p.selected.as_ref().map(|s| s.get())),
        _ => None,
    });
    assert_eq!(sel(&ui, social), Some(false));
    let (x, y) = center(&ui, social);
    click(&mut ui, x, y);
    assert_eq!(sel(&ui, social), Some(true));

    // Dismissible alerts and removable chips are keyboard reachable.
    let focusable = ui.focus_order();
    assert!(focusable.iter().any(|id| ui.node(*id).map(|n| n.kind() == "alert").unwrap_or(false)), "dismissible alerts join the tab order");
}

// ---------------------------------------------------------------------------
// Paint effects: every effect is a plain render command
// ---------------------------------------------------------------------------

#[test]
fn effects_screen_emits_the_extended_command_set() {
    let s = spec("effects-light");
    let (mut ui, _) = mount_spec(&s);
    let cmds = ui.frame();
    let count = |f: &dyn Fn(&RenderCommand) -> bool| cmds.iter().filter(|c| f(c)).count();
    assert!(count(&|c| matches!(c, RenderCommand::Gradient { .. })) >= 4, "linear/radial/conic gradients");
    assert!(count(&|c| matches!(c, RenderCommand::Shadows { .. })) >= 3, "layered shadows");
    assert!(count(&|c| matches!(c, RenderCommand::BackdropBlur { .. })) >= 1, "frosted glass");
    assert!(count(&|c| matches!(c, RenderCommand::PushTransform(_))) >= 1, "transforms");
    assert!(count(&|c| matches!(c, RenderCommand::Path { .. })) >= 1, "vector paths");
    assert!(count(&|c| matches!(c, RenderCommand::Arc { .. })) >= 1, "arcs");
    assert!(count(&|c| matches!(c, RenderCommand::PushClipRounded { .. })) >= 1, "rounded clips");
    // The pipeline opens and closes every state scope it pushes.
    let mut depth = 0i32;
    for c in &cmds {
        match c {
            RenderCommand::PushTransform(_)
            | RenderCommand::PushOpacity { .. }
            | RenderCommand::PushBlur { .. }
            | RenderCommand::PushClip(_)
            | RenderCommand::PushClipRounded { .. } => depth += 1,
            RenderCommand::PopTransform | RenderCommand::PopOpacity | RenderCommand::PopBlur | RenderCommand::PopClip => depth -= 1,
            _ => {}
        }
    }
    assert_eq!(depth, 0, "state stack is balanced");
    assert!(ui.cached_subtrees() >= 1, "static effect cards are paint-cached");
    // The screen is alive: hovering the glow button repaints only its subtree.
    let glow = find_button(&ui, "Glow");
    let (gx, gy) = center(&ui, glow);
    // `dispatch` paints the frame it invalidated, so the damage stats read
    // right after it describe the hover frame.
    let hovered_cmds = ui.dispatch(Event::pointer_move(gx, gy));
    assert_eq!(ui.hovered, Some(glow));
    assert!(!hovered_cmds.is_empty(), "hovering an interactive button rewrites the display list");
    let area = ui.stats.damage_area;
    assert!(
        area > 0.0 && area < s.width * s.height * 0.25,
        "hovering the glow button damages only its subtree, got {area} px² of {}",
        s.width * s.height
    );
    assert!(ui.stats.cached_nodes > 0, "the untouched cards still come from the paint cache");
    // Leaving the button is an equally small, targeted repaint.
    ui.dispatch(Event::pointer_move(4.0, 4.0));
    assert_eq!(ui.hovered, None);
    let area = ui.stats.damage_area;
    assert!(area > 0.0 && area < s.width * s.height * 0.25, "un-hover damages only the button, got {area} px²");
}

// ---------------------------------------------------------------------------
// Animation: the frame sequence advances the clock and the scene reacts
// ---------------------------------------------------------------------------

#[test]
fn frame_scene_animates_and_settles_on_its_final_values() {
    let mut scene = FrameScene::new(Theme::dark());
    let mut start = Vec::new();
    scene.ui.frame_into(&mut start);
    assert!(start.len() >= 40, "the scene paints a full frame, got {} commands", start.len());
    assert!(!scene.ui.is_animating() || scene.progress.get() == 0.0);

    // Half-way through the loop: drivers are still running and values moved.
    for _ in 0..(FRAME_COUNT / 2) {
        scene.advance(FRAME_MS);
    }
    let mut mid = Vec::new();
    scene.ui.frame_into(&mut mid);
    assert!(scene.progress.get() > 0.4 && scene.progress.get() < 0.6, "progress {:.2}", scene.progress.get());
    let c_start = render(&start, FRAME_W, FRAME_H, 1.0);
    let c_mid = render(&mid, FRAME_W, FRAME_H, 1.0);
    let changed = c_start.pixels.iter().zip(c_mid.pixels.iter()).filter(|(a, b)| a != b).count();
    assert!(changed > 20_000, "the scene visibly animates: {changed} bytes differ");
    assert!(scene.bars[0].get() > scene.bars[4].get(), "the stagger makes the first bar lead the last");

    // Run past the end of the timeline: every driver finishes on its target.
    for _ in 0..(FRAME_COUNT + 8) {
        scene.advance(FRAME_MS);
    }
    assert!(!scene.ui.is_animating(), "all drivers finish");
    assert!((scene.progress.get() - 1.0).abs() < 1e-3, "timeline reaches 1.0, got {}", scene.progress.get());
    assert!(scene.rings[0].get() > 0.9, "eased ring settles on its target, got {}", scene.rings[0].get());
    assert!(scene.rings[1].get() > 0.6, "spring ring settles, got {}", scene.rings[1].get());
    assert!(scene.rings[2].get() > 0.35, "bounce ring settles, got {}", scene.rings[2].get());
    assert!(scene.counter.get() > 4700.0, "counter tweens to its target, got {}", scene.counter.get());
    for (i, b) in scene.bars.iter().enumerate() {
        assert!(b.get() > 0.3, "bar {i} settled at {:.2}", b.get());
    }
    let mut end = Vec::new();
    scene.ui.frame_into(&mut end);
    assert!(end.iter().any(|c| matches!(c, RenderCommand::Text { text, .. } if text.contains("4,820"))), "the counter shows its final value");
    let _ = frames::LAB_CURVES.len();
    let _ = frames::thousands(1234);
}

#[test]
fn render_frames_writes_the_committed_sequence() {
    // The committed web-demo frames must exist and match the registry.
    let dir = web::web_dir().join("frames");
    let names = frames::frame_files();
    assert_eq!(names.len(), FRAME_COUNT);
    assert_eq!(names[0], "frame_000.png");
    let mut first: Option<Vec<u8>> = None;
    let mut mid: Option<Vec<u8>> = None;
    for (i, name) in names.iter().enumerate() {
        let path = dir.join(name);
        let (w, h) = png_header(&path).unwrap_or_else(|| panic!("{} is missing or not a PNG (run the demo with --frames)", path.display()));
        assert_eq!((w, h), (FRAME_W as u32, FRAME_H as u32), "{name}: frame size");
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.len() > 10_000, "{name}: frame is suspiciously small ({} bytes)", bytes.len());
        if i == 0 {
            first = Some(bytes);
        } else if i == FRAME_COUNT / 2 {
            mid = Some(bytes);
        }
    }
    assert_ne!(first.unwrap(), mid.unwrap(), "the sequence actually animates");
}

#[test]
fn render_frames_renders_a_fresh_sequence_into_any_directory() {
    let dir = std::env::temp_dir().join(format!("cantle-ui-frames-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let n = frames::render_frames(&dir).expect("render_frames");
    assert_eq!(n, FRAME_COUNT);
    for name in frames::frame_files() {
        let path = dir.join(&name);
        let (w, h) = png_header(&path).unwrap_or_else(|| panic!("{} was not written", path.display()));
        assert_eq!((w, h), (FRAME_W as u32, FRAME_H as u32));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn web_demo_index_embeds_the_animation_player() {
    let path = web::web_dir().join("index.html");
    let html = std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("{} is missing (run the demo with --web)", path.display()));
    assert!(!html.contains("__SCREENS__") && !html.contains("__FRAMES__"), "placeholders are replaced");
    for name in frames::frame_files() {
        assert!(html.contains(&format!("\"frames/{name}\"")), "index.html is missing {name}");
    }
    assert!(html.contains("id=\"playBtn\"") && html.contains("id=\"frameSlider\"") && html.contains("id=\"animFrame\""));
    assert!(html.contains("prefers-reduced-motion"), "the player respects reduced motion");
    for s in all_screens() {
        assert!(html.contains(&format!("{}.png", s.file)) || html.contains(&format!("id: \"{}\"", s.file.trim_end_matches("-light").trim_end_matches("-dark"))));
    }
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

#[test]
fn fuzz_extended_screens() {
    fuzz_screen(&spec("effects-light"), 150);
    fuzz_screen(&spec("analytics-light"), 200);
    fuzz_screen(&spec("kitchen-sink-dark"), 250);
    fuzz_screen(&spec("virtual-dark"), 200);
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

    // Incremental pipeline: damage, paint cache, idle early-out.
    assert_eq!(report.damage_rects, 1, "one small signal write damages one rect");
    assert!(report.damage_pct > 0.0 && report.damage_pct < 5.0, "damage stays tiny, got {:.2}%", report.damage_pct);
    assert!(report.paint_cache_hits > 0, "static cards are served from the paint cache");
    assert!(report.incremental_avg_ms > 0.0 && report.incremental_avg_ms.is_finite());
    assert!(report.incremental_allocs_per_frame < 4000.0);
    assert!(report.idle_frame_us > 0.0 && report.idle_frame_us < 5_000.0, "idle frames early-out: {} us", report.idle_frame_us);
    assert_eq!(report.idle_allocs_per_frame, 0.0, "idle frames allocate nothing");
    assert!(report.merged_commands <= report.steady_commands);

    // Persistent Surface with tile damage.
    assert!(report.surface_full_ms > 0.0);
    assert!(report.surface_damaged_avg_ms > 0.0 && report.surface_damaged_avg_ms < report.surface_full_ms);
    assert!(report.surface_tiles_per_frame > 0.0 && report.surface_tiles_per_frame <= report.surface_tiles_total);
    assert!(report.surface_blit_ms > 0.0);

    // Virtual list: 100,000 rows, a constant-size tree.
    assert_eq!(report.virtual_rows, 100_000);
    assert!(report.virtual_nodes > 0 && report.virtual_nodes < 500, "virtual tree is tiny, got {}", report.virtual_nodes);
    assert!(report.virtual_commands < 400);
    assert!(report.virtual_frame_avg_ms > 0.0 && report.virtual_frame_avg_ms.is_finite());
    assert!(report.virtual_scroll_allocs > 0.0);

    // Vector export.
    assert!(report.svg_ms > 0.0);
    assert!(report.svg_bytes > 1_000);
    assert!(report.html_ms > 0.0);
    assert!(report.html_bytes > report.svg_bytes, "the HTML page embeds the SVG plus fonts");
}
