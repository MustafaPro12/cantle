//! Native tests for the web backend: the same [`WebApp`] code the wasm
//! exports wrap, exercised without a browser.
use cantle_ui::prelude::*;
use cantle_ui_demo::live::LIVE_SCREENS;
use cantle_ui_web::{screens_json, WebApp};

fn app(id: &str, dark: bool) -> WebApp {
    let theme = if dark { Theme::dark() } else { Theme::light() };
    WebApp::new(id, theme, 1200.0, 800.0, 1.0).expect("known screen id")
}

fn dirty_area(app: &WebApp) -> u64 {
    app.dirty().chunks_exact(4).map(|r| r[2] as u64 * r[3] as u64).sum()
}

#[test]
fn screens_json_lists_every_live_screen() {
    let json = screens_json();
    assert!(json.starts_with('[') && json.ends_with(']'), "must be a JSON array: {json}");
    for s in LIVE_SCREENS {
        assert!(json.contains(&format!("\"id\":\"{}\"", s.id)), "missing id {}: {json}", s.id);
        assert!(json.contains(&format!("\"title\":\"{}\"", s.title)), "missing title {}", s.title);
        assert!(json.contains(&format!("\"animated\":{}", s.animated)), "missing animated flag");
    }
    assert_eq!(json.matches("\"id\":").count(), LIVE_SCREENS.len());
    // Blurbs are embedded as single-line strings.
    assert!(!json.contains('\n'));
}

#[test]
fn first_frame_covers_the_whole_canvas_then_goes_idle() {
    let mut app = app("counter", true);
    assert_eq!(app.pixel_size(), (1200, 800));
    assert!(app.frame(), "the first frame must rasterise the whole screen");
    assert_eq!(app.dirty(), &[0, 0, 1200, 800]);
    assert!(!app.frame(), "a static screen must be idle on the second frame");
    assert!(app.dirty().is_empty(), "an idle frame has no damage");
    // The canvas is not blank: the theme background is opaque.
    assert_eq!(&app.pixels()[..4], &app.pixels()[..4]);
    assert_eq!(app.pixels()[3], 255);
}

#[test]
fn clicking_the_plus_button_updates_the_counter_and_damages_a_small_area() {
    let mut app = app("counter", true);
    assert!(app.frame());
    let plus = app
        .instance()
        .ui()
        .find(|n| matches!(&n.widget, Widget::Button(p) if p.icon.as_deref() == Some("plus")))
        .expect("counter has an increment button");
    let r = app.instance().ui().node(plus).unwrap().rect;
    let (x, y) = (r.x + r.w * 0.5, r.y + r.h * 0.5);
    app.pointer_move(x, y);
    app.pointer_down(x, y, 0);
    app.pointer_up(x, y, 0);
    assert!(app.frame(), "the click must produce a frame");
    let area = dirty_area(&app);
    assert!(area > 0 && area < 1200 * 800, "the click must repaint part of the screen, got {area}");
    let has_one = app.instance().ui().find(|n| matches!(&n.widget, Widget::Text(p) if p.value.get() == "1")).is_some();
    assert!(has_one, "the readout must show 1 after the click");
    assert!(!app.frame(), "nothing left to do after the click frame");
}

#[test]
fn scroll_events_reach_the_virtual_list() {
    let mut app = app("virtual", true);
    assert!(app.frame());
    // Scroll inside the list viewport: the middle of the screen.
    for _ in 0..5 {
        app.scroll(600.0, 400.0, 0.0, 240.0);
    }
    assert!(app.frame(), "scrolling must produce a frame");
    let area = dirty_area(&app);
    assert!(area > 0 && area < 1200 * 800, "only the list area should be damaged, got {area}");
}

#[test]
fn hi_dpi_scales_the_backing_store_and_the_dirty_rectangles() {
    let theme = Theme::dark();
    let mut app = WebApp::new("dashboard", theme, 1200.0, 800.0, 2.0).unwrap();
    assert_eq!(app.dpr(), 2.0);
    assert_eq!(app.pixel_size(), (2400, 1600));
    assert_eq!(app.pixels().len(), 2400 * 1600 * 4);
    assert!(app.frame());
    assert_eq!(app.dirty(), &[0, 0, 2400, 1600]);
}

#[test]
fn resize_rebuilds_the_surface_and_repaints_everything() {
    let mut app = app("tasks", true);
    assert!(app.frame());
    app.resize(900.0, 640.0, 1.5);
    assert_eq!(app.pixel_size(), (1350, 960));
    assert!(app.frame(), "a resize must repaint");
    assert_eq!(app.dirty(), &[0, 0, 1350, 960]);
    assert!(!app.frame());
}

#[test]
fn theme_switch_repaints_with_the_new_background() {
    let mut app = app("dashboard", true);
    assert!(app.frame());
    let dark_px = app.pixels()[..3].to_vec();
    app.set_theme(false);
    assert!(app.frame(), "a theme switch must repaint");
    assert_eq!(app.dirty(), &[0, 0, 1200, 800]);
    let light_px = app.pixels()[..3].to_vec();
    assert_ne!(dark_px, light_px, "background pixel must change with the theme");
    assert!(light_px.iter().all(|&c| c > 180), "the light theme background is light: {light_px:?}");
}

#[test]
fn aurora_ticks_and_repaints_only_its_canvas_tiles() {
    let mut app = app("aurora", true);
    assert!(app.is_animating());
    assert!(app.frame());
    let before: Vec<u8> = app.pixels().to_vec();
    for _ in 0..4 {
        assert!(app.tick(16.0), "the aurora driver always wants another frame");
        assert!(app.frame(), "an animated frame must rasterise");
        // The canvas is 826 x 430 logical pixels inside a 1200 x 800 frame;
        // tile quantisation grows its damage to roughly 1152 x 512.
        let area = dirty_area(&app);
        assert!(area > 0 && area < 1200 * 800 * 7 / 10, "damage must stay near the canvas, got {area}");
    }
    assert_ne!(before, app.pixels(), "the canvas pixels must change between frames");
    assert!(app.commands_drawn() > 0);
    // Every dirty rect lies inside the canvas.
    let (w, h) = app.pixel_size();
    for r in app.dirty().chunks_exact(4) {
        assert!(r[0] + r[2] <= w && r[1] + r[3] <= h, "dirty rect out of bounds: {r:?}");
    }
}

#[test]
fn text_and_key_events_reach_a_focused_input() {
    let mut app = app("login", true);
    assert!(app.frame());
    // Focus the first text input by clicking it.
    let input = app
        .instance()
        .ui()
        .find(|n| matches!(&n.widget, Widget::TextInput(_)))
        .expect("login screen has a text input");
    let r = app.instance().ui().node(input).unwrap().rect;
    let (x, y) = (r.x + r.w * 0.5, r.y + r.h * 0.5);
    app.pointer_down(x, y, 0);
    app.pointer_up(x, y, 0);
    app.text("ada@cantle.dev");
    assert!(app.frame());
    let value = app
        .instance()
        .ui()
        .node(input)
        .and_then(|n| match &n.widget {
            Widget::TextInput(p) => Some(p.value.get()),
            _ => None,
        })
        .unwrap_or_default();
    assert!(value.ends_with("ada@cantle.dev"), "typed text must reach the focused input: {value}");
    // Tab moves focus to the next widget and produces damage.
    app.key(1, true, false, false);
    app.key(1, false, false, false);
    assert!(app.frame(), "a focus move must repaint the focus ring");
}

#[test]
fn c_abi_handles_round_trip() {
    unsafe {
        // Screen metadata is readable through the exports.
        let len = cantle_ui_web::cantle_ui_screens_len();
        let ptr = cantle_ui_web::cantle_ui_screens_ptr();
        assert!(len > 2 && !ptr.is_null());
        let json = std::str::from_utf8(std::slice::from_raw_parts(ptr, len)).unwrap();
        assert!(json.contains("\"id\":\"aurora\""));

        // Unknown ids return handle 0.
        let bad = b"nope";
        assert_eq!(cantle_ui_web::cantle_ui_app_new(bad.as_ptr(), bad.len(), 1200.0, 800.0, 1.0, 1), 0);

        let id = b"counter";
        let h = cantle_ui_web::cantle_ui_app_new(id.as_ptr(), id.len(), 1200.0, 800.0, 1.0, 1);
        assert!(h > 0);
        assert_eq!(cantle_ui_web::cantle_ui_width(h), 1200);
        assert_eq!(cantle_ui_web::cantle_ui_height(h), 800);
        assert_eq!(cantle_ui_web::cantle_ui_dpr(h), 1.0);
        assert_eq!(cantle_ui_web::cantle_ui_frame(h), 1);
        assert!(!cantle_ui_web::cantle_ui_pixels(h).is_null());
        let dlen = cantle_ui_web::cantle_ui_dirty_len(h);
        assert_eq!(dlen, 4);
        let dptr = cantle_ui_web::cantle_ui_dirty_ptr(h);
        let rect = std::slice::from_raw_parts(dptr, 4);
        assert_eq!(rect, &[0, 0, 1200, 800]);
        assert_eq!(cantle_ui_web::cantle_ui_frame(h), 0);
        assert!(cantle_ui_web::cantle_ui_nodes(h) > 10);
        assert_eq!(cantle_ui_web::cantle_ui_animating(h), 0);

        // Strings travel through cantle_ui_alloc / cantle_ui_text.
        let buf = cantle_ui_web::cantle_ui_alloc(5);
        assert!(!buf.is_null());
        std::ptr::copy_nonoverlapping(b"hello".as_ptr(), buf, 5);
        cantle_ui_web::cantle_ui_text(h, buf, 5);
        cantle_ui_web::cantle_ui_free(buf, 5);
        cantle_ui_web::cantle_ui_app_free(h);
        assert_eq!(cantle_ui_web::cantle_ui_frame(h), 0, "a freed handle is inert");

        // A second app reuses the slot.
        let h2 = cantle_ui_web::cantle_ui_app_new(id.as_ptr(), id.len(), 1200.0, 800.0, 2.0, 0);
        assert_eq!(h2, h);
        assert_eq!(cantle_ui_web::cantle_ui_width(h2), 2400);
        cantle_ui_web::cantle_ui_app_free(h2);
    }
}
