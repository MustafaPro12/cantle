//! Tests for the live runtime shared by the native window and web backends:
//! the screen registry, the aurora animation driver and the damage produced
//! by ticked frames.
use cantle_ui::node::Node;
use cantle_ui::prelude::*;
use cantle_ui_demo::live::{self, LiveInstance, LIVE_SCREENS};
use cantle_ui_demo::screens::aurora::{CANVAS_KEY, CANVAS_W};

fn find_key(ui: &Ui, key: &str) -> Id<Node> {
    ui.find_by_key(key).unwrap_or_else(|| panic!("no node with key {key:?}"))
}

fn inside(inner: Rect, outer: Rect, eps: f32) -> bool {
    inner.x >= outer.x - eps && inner.y >= outer.y - eps && inner.x + inner.w <= outer.x + outer.w + eps && inner.y + inner.h <= outer.y + outer.h + eps
}

#[test]
fn registry_ids_are_unique_and_findable() {
    assert!(LIVE_SCREENS.len() >= 6);
    let mut ids: Vec<&str> = LIVE_SCREENS.iter().map(|s| s.id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), LIVE_SCREENS.len(), "live screen ids must be unique");
    for s in LIVE_SCREENS {
        let found = live::find(s.id).expect("screen is findable by id");
        assert_eq!(found.id, s.id);
        assert!(s.width >= 320.0 && s.height >= 240.0);
        assert!(!s.title.is_empty() && !s.blurb.is_empty());
    }
    // The names required by the web demo are present.
    for id in ["counter", "tasks", "dashboard", "aurora", "effects", "kitchen-sink", "virtual"] {
        assert!(live::find(id).is_some(), "missing live screen {id}");
    }
    assert_eq!(live::default_screen().id, "counter");
    assert!(live::find("no-such-screen").is_none());
}

#[test]
fn every_live_screen_mounts_and_frames() {
    for screen in LIVE_SCREENS {
        for mode in [ThemeMode::Dark, ThemeMode::Light] {
            let mut inst = LiveInstance::new(screen, Theme::by_mode(mode), screen.width, screen.height);
            assert_eq!(inst.is_dark(), mode == ThemeMode::Dark);
            assert_eq!(inst.size(), (screen.width, screen.height));
            let mut cmds = Vec::new();
            assert!(inst.frame_into(&mut cmds), "{} must produce a first frame", screen.id);
            assert!(inst.ui().node_count() > 10, "{} mounted a tiny tree", screen.id);
            assert!(!cmds.is_empty());
            // Static screens settle: the first frame paints everything and a
            // second frame without input is idle.
            if !screen.animated {
                assert!(!inst.frame_into(&mut cmds), "{} must go idle after the first frame", screen.id);
                assert!(!inst.is_animating());
            } else {
                assert!(inst.is_animating(), "{} is animated", screen.id);
            }
        }
    }
}

#[test]
fn aurora_ticks_and_marks_only_the_canvas_damaged() {
    let screen = live::find("aurora").unwrap();
    let mut inst = LiveInstance::new(screen, Theme::dark(), screen.width, screen.height);
    let canvas_id = find_key(inst.ui(), CANVAS_KEY);
    let canvas_rect = inst.ui().node(canvas_id).unwrap().rect;
    assert!(canvas_rect.w > 400.0 && canvas_rect.w <= CANVAS_W + 1.0, "canvas rect {:?}", canvas_rect);
    assert!(canvas_rect.h > 200.0);

    let mut cmds = Vec::new();
    // The first frame paints the whole page and warms the paint cache.
    assert!(inst.frame_into(&mut cmds));
    assert!(!inst.frame_into(&mut cmds), "a static frame after the first one is idle");

    // Animation steps: each marks the canvas node paint-dirty, so the
    // engine reports damage for the canvas rect only.
    for step in 1..=3 {
        assert!(inst.tick(16.0), "tick {step} must advance the animation");
        assert!(inst.frame_into(&mut cmds), "tick {step} must produce a frame");
        let damage = inst.ui().last_damage().to_vec();
        assert!(!damage.is_empty(), "tick {step} produced no damage");
        let mut canvas_area = 0.0;
        let mut other_area = 0.0;
        for r in &damage {
            if inside(*r, canvas_rect, 0.5) {
                canvas_area += r.w * r.h;
            } else {
                // The two reactive readouts in the sidebar (phase clock and
                // frame angle) also change every tick; they are text-sized.
                assert!(r.w * r.h <= 12_000.0, "tick {step}: unexpected large damage {r:?} outside the canvas {canvas_rect:?}");
                other_area += r.w * r.h;
            }
        }
        let full = canvas_rect.w * canvas_rect.h;
        assert!(canvas_area >= full * 0.95, "tick {step}: canvas area must be damaged ({canvas_area} of {full})");
        assert!(other_area <= full * 0.05, "tick {step}: damage outside the canvas is too large ({other_area} vs canvas {full})");
    }
}

#[test]
fn aurora_renders_distinct_frames_and_blits_only_damage() {
    let screen = live::find("aurora").unwrap();
    let (w, h) = (screen.width, screen.height);
    let mut inst = LiveInstance::new(screen, Theme::dark(), w, h);
    let mut cmds = Vec::new();
    let mut surface = Surface::new(w, h, 1.0);
    assert!(inst.frame_into(&mut cmds));
    surface.render_full(&cmds);
    let first = surface.canvas.pixels.clone();

    inst.tick(16.0);
    assert!(inst.frame_into(&mut cmds));
    let damage = inst.ui().last_damage().to_vec();
    let redrawn_before = surface.stats.pixels_redrawn;
    surface.render_damaged(&cmds, &damage);
    let redrawn = surface.stats.pixels_redrawn - redrawn_before;
    let second = surface.canvas.pixels.clone();
    assert_eq!(first.len(), second.len());
    let changed = first.iter().zip(second.iter()).filter(|(a, b)| a != b).count();
    assert!(changed > 1000, "animated frame must change pixels (changed {changed})");
    assert_eq!(surface.stats.frames, 2);
    assert_eq!(surface.stats.full_frames, 1);
    assert_eq!(surface.stats.damaged_frames, 1);
    assert!(redrawn > 0 && redrawn < (w * h) as u64, "damaged frame redraws fewer pixels than the full frame ({redrawn} of {})", w * h);

    // The damage the backend blits is the tile-quantised set reported by the surface.
    let rects = surface.damage_rects();
    assert!(!rects.is_empty());
    let area: i64 = rects.iter().map(|r| (r[2] - r[0]) as i64 * (r[3] - r[1]) as i64).sum();
    assert!(area > 0 && area < (w * h) as i64, "damage area {area} should be a strict subset of the frame");

    // A later frame is visibly different again (the clock keeps moving).
    inst.tick(400.0);
    assert!(inst.frame_into(&mut cmds));
    surface.render_damaged(&cmds, &inst.ui().last_damage().to_vec());
    let third = surface.canvas.pixels.clone();
    assert!(third != second, "phase must keep moving");
}

#[test]
fn theme_switch_rebuilds_and_resize_relayouts() {
    let screen = live::find("aurora").unwrap();
    let mut inst = LiveInstance::new(screen, Theme::dark(), screen.width, screen.height);
    let mut cmds = Vec::new();
    inst.frame_into(&mut cmds);
    let dark_bg = inst.ui().node(inst.ui().root.unwrap()).unwrap().style.background;
    inst.set_theme(Theme::light());
    assert!(!inst.is_dark());
    assert!(inst.frame_into(&mut cmds));
    let light_bg = inst.ui().node(inst.ui().root.unwrap()).unwrap().style.background;
    assert_ne!(dark_bg, light_bg, "theme switch must repaint the root background");
    assert!(find_key(inst.ui(), CANVAS_KEY) != inst.ui().root.unwrap());

    inst.resize(900.0, 640.0);
    assert_eq!(inst.size(), (900.0, 640.0));
    assert!(inst.frame_into(&mut cmds));
    let root = inst.ui().node(inst.ui().root.unwrap()).unwrap().rect;
    assert!((root.w - 900.0).abs() < 1.0 && (root.h - 640.0).abs() < 1.0, "root rect after resize: {root:?}");
}

#[test]
fn static_live_screen_handles_pointer_input() {
    let screen = live::find("counter").unwrap();
    let mut inst = LiveInstance::new(screen, Theme::dark(), screen.width, screen.height);
    let mut cmds = Vec::new();
    inst.frame_into(&mut cmds);
    let plus = inst
        .ui()
        .find(|n| matches!(&n.widget, Widget::Button(p) if p.icon.as_deref() == Some("plus")))
        .expect("counter has an increment button");
    let r = inst.ui().node(plus).unwrap().rect;
    let (x, y) = (r.x + r.w * 0.5, r.y + r.h * 0.5);
    for e in Event::click_events(x, y) {
        inst.ui_mut().handle_event(e);
    }
    assert!(inst.frame_into(&mut cmds), "clicking the button must dirty the frame");
    let texts: Vec<String> = inst
        .ui()
        .find(|n| matches!(&n.widget, Widget::Text(p) if p.value.get() == "1"))
        .map(|_| "1".to_string())
        .into_iter()
        .collect();
    assert!(!texts.is_empty(), "the counter readout must show 1 after a click");
}
