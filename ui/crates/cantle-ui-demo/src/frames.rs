//! Animated frame sequence: a scene driven entirely by `Ui::tick(dt_ms)`.
//!
//! Tweens move three progress rings, five staggered bars and a counting
//! number; an immediate-mode easing canvas draws four curves with a marker
//! that follows the timeline. Every frame is rasterized through the
//! incremental `Surface` using the damage rectangles reported by the engine,
//! then written as `frame_NNN.png` for the web-demo animation player.

use std::fs;
use std::path::Path;

use cantle_ui::prelude::*;
use cantle_ui::FontdueMeasure;

use super::screens::{brand_mark, caption, overline, panel};

/// Logical width of a frame.
pub const FRAME_W: f32 = 1200.0;
/// Logical height of a frame.
pub const FRAME_H: f32 = 800.0;
/// Number of frames in the loop.
pub const FRAME_COUNT: usize = 24;
/// Time between two frames, in milliseconds.
pub const FRAME_MS: f32 = 40.0;
/// Device pixel ratio of the rendered frames.
pub const FRAME_SCALE: f32 = 1.0;

/// File name of frame `index` inside the frames directory.
pub fn frame_file(index: usize) -> String {
    format!("frame_{index:03}.png")
}

/// Every frame file name in playback order.
pub fn frame_files() -> Vec<String> {
    (0..FRAME_COUNT).map(frame_file).collect()
}

/// Format an integer with thousands separators (`4820` → `4,820`).
pub fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// The four curves drawn by the easing lab.
pub const LAB_CURVES: [(&str, Easing, Tone); 4] = [
    ("EaseInOut", Easing::EaseInOut, Tone::Accent),
    ("CubicBezier", Easing::CubicBezier(0.2, 0.9, 0.1, 1.0), Tone::Success),
    ("Spring", Easing::Spring { stiffness: 180.0, damping: 12.0, mass: 1.0 }, Tone::Warning),
    ("Elastic", Easing::Elastic, Tone::Danger),
];

/// The animated scene: the `Ui` plus the signals its drivers write to.
pub struct FrameScene {
    /// The engine, mounted and ready for `frame_into`.
    pub ui: Ui,
    /// Global timeline progress `0..=1` over the whole loop.
    pub progress: Signal<f32>,
    /// Values of the three gauges.
    pub rings: [Signal<f32>; 3],
    /// Values of the five staggered bars.
    pub bars: Vec<Signal<f32>>,
    /// Counting number.
    pub counter: Signal<f32>,
    /// Index of the last rendered frame.
    pub frame: Signal<usize>,
    /// Elapsed animation time in milliseconds.
    pub elapsed: Signal<f32>,
}

const BAR_LABELS: [&str; 5] = ["Render", "Layout", "Paint", "Raster", "Present"];
const BAR_TARGETS: [f32; 5] = [0.88, 0.74, 0.66, 0.57, 0.49];
const BAR_TONES: [Tone; 5] = [Tone::Accent, Tone::Accent, Tone::Success, Tone::Warning, Tone::Neutral];

impl FrameScene {
    /// Build the scene for `theme` and register its animation drivers.
    pub fn new(theme: Theme) -> FrameScene {
        let progress = Signal::new(0.0f32);
        let rings = [Signal::new(0.0f32), Signal::new(0.0f32), Signal::new(0.0f32)];
        let bars: Vec<Signal<f32>> = (0..BAR_LABELS.len()).map(|_| Signal::new(0.0f32)).collect();
        let counter = Signal::new(0.0f32);
        let frame = Signal::new(0usize);
        let elapsed = Signal::new(0.0f32);

        let tree = scene_tree(&theme, &progress, &rings, &bars, &counter, &frame, &elapsed);
        let mut ui = Ui::new(theme, FRAME_W, FRAME_H);
        ui.set_measure(std::rc::Rc::new(FontdueMeasure::new()));
        ui.mount(tree);

        // One linear master timeline drives the canvas marker, and each
        // gauge, bar and counter gets its own easing so the differences are
        // visible side by side.
        let total = (FRAME_COUNT as f32 - 1.0) * FRAME_MS;
        ui.tween(progress.clone(), 0.0, 1.0, total, Easing::Linear);
        ui.tween(rings[0].clone(), 0.0, 0.92, 900.0, Easing::EaseInOut);
        ui.tween(rings[1].clone(), 0.0, 0.68, 1100.0, Easing::Spring { stiffness: 180.0, damping: 12.0, mass: 1.0 });
        ui.tween(rings[2].clone(), 0.0, 0.41, 900.0, Easing::Bounce);
        let stagger = Stagger::new(70.0).base(60.0);
        for (i, sig) in bars.iter().enumerate() {
            let target = BAR_TARGETS[i];
            let sig = sig.clone();
            ui.animate(720.0, stagger.delay(i), Easing::EaseOut, move |t| {
                sig.set(target * t);
                true
            });
        }
        ui.tween(counter.clone(), 0.0, 4820.0, 1000.0, Easing::EaseOut);

        FrameScene { ui, progress, rings, bars, counter, frame, elapsed }
    }

    /// Advance the animation clock by `dt_ms` and mark the canvas for repaint.
    pub fn advance(&mut self, dt_ms: f32) -> bool {
        let changed = self.ui.tick(dt_ms);
        self.elapsed.set(self.elapsed.get() + dt_ms);
        self.frame.set(self.frame.get() + 1);
        // The easing canvas reads the timeline signal inside its draw
        // closure, so the host asks for a repaint explicitly.
        self.ui.invalidate_paint();
        changed
    }
}

/// Tone → stroke colour for the easing lab.
fn tone_color(tone: Tone, theme: &Theme) -> Color {
    match tone {
        Tone::Accent => theme.accent,
        Tone::Success => theme.success,
        Tone::Warning => theme.warning,
        Tone::Danger => theme.danger,
        Tone::Neutral => theme.text_muted,
    }
}

/// Immediate-mode easing lab: four curves with a marker at the current
/// timeline position.
fn easing_lab(theme: &Theme, progress: Signal<f32>) -> Element {
    let theme = theme.clone();
    let w = 448.0;
    let h = 196.0;
    canvas(w, h, move |g| {
        let p = progress.get().clamp(0.0, 1.0);
        let left = 10.0;
        let right = g.width - 10.0;
        let top = 12.0;
        let bottom = g.height - 26.0;
        let pw = right - left;
        let ph = bottom - top;
        // Headroom for spring and elastic overshoot: value range -0.3..1.3.
        let y_at = |v: f32| top + ph * (1.0 - (v + 0.3) / 1.6);
        let x_at = |t: f32| left + pw * t;

        // Baseline (value 0) and target line (value 1).
        g.line(left, y_at(0.0), right, y_at(0.0), theme.border, 1.0);
        g.line(left, y_at(1.0), right, y_at(1.0), theme.border.fade(0.6), 1.0);
        g.text(right - 34.0, y_at(1.0) - 15.0, "1.0", 9.5, Weight::Regular, theme.text_faint);
        g.text(right - 30.0, y_at(0.0) + 3.0, "0.0", 9.5, Weight::Regular, theme.text_faint);

        // Timeline playhead.
        let px = x_at(p);
        g.line(px, top, px, bottom, theme.text_faint.fade(0.5), 1.0);

        let samples = 72usize;
        for (name, easing, tone) in LAB_CURVES {
            let color = tone_color(tone, &theme);
            let pts: Vec<(f32, f32)> = (0..=samples)
                .map(|i| {
                    let t = i as f32 / samples as f32;
                    (x_at(t), y_at(easing.ease(t)))
                })
                .collect();
            g.polyline(&pts, color.fade(0.9), 2.0);
            // Marker that follows the timeline on this curve.
            let v = easing.ease(p);
            let my = y_at(v);
            g.circle(px, my, 6.5, theme.surface);
            g.circle(px, my, 4.2, color);
            // Legend row along the bottom edge.
            let idx = LAB_CURVES.iter().position(|(n, _, _)| *n == name).unwrap_or(0);
            let lx = left + idx as f32 * (pw / 4.0);
            g.circle(lx + 4.0, g.height - 9.0, 3.5, color);
            g.text(lx + 12.0, g.height - 18.0, name, 10.5, Weight::Medium, theme.text_muted);
        }
    })
}

/// Build the scene tree from the live signals.
fn scene_tree(
    theme: &Theme,
    timeline: &Signal<f32>,
    rings: &[Signal<f32>; 3],
    bars: &[Signal<f32>],
    counter: &Signal<f32>,
    frame: &Signal<usize>,
    elapsed: &Signal<f32>,
) -> Element {
    let frame_label = {
        let refs: Vec<&dyn Track> = vec![frame, elapsed];
        let frame = frame.clone();
        let elapsed = elapsed.clone();
        computed(&refs, move || {
            format!("frame {:02} / {FRAME_COUNT} · {:.0} ms", (frame.get() + 1).min(FRAME_COUNT), elapsed.get())
        })
    };
    let counter_label = {
        let refs: Vec<&dyn Track> = vec![counter];
        let counter = counter.clone();
        computed(&refs, move || thousands(counter.get().max(0.0).round() as u64))
    };

    let header = row()
        .fill_width()
        .align_items(Align::Center)
        .gap(12.0)
        .child(brand_mark(theme, 36.0))
        .child(
            column()
                .gap(1.0)
                .child(text("Cantle Motion").text_style(TextStyle::Title).color(theme.text))
                .child(caption(theme, "24 frames · 40 ms steps · every value driven by tick(dt) and incremental frames")),
        )
        .child(spacer())
        .child(badge(frame_label).tone(Tone::Accent))
        .child(badge("Surface · damaged blit").tone(Tone::Neutral));

    // ------------------------------------------------------------- Gauges
    let gauge = |sig: &Signal<f32>, label: &str, note: &str, tone: Tone| {
        column()
            .grow(1.0)
            .align_items(Align::Center)
            .gap(4.0)
            .child(circular_progress(sig.clone()).size(104.0).thickness(9.0).tone(tone))
            .child(text(label.to_string()).text_style(TextStyle::Label).color(theme.text))
            .child(caption(theme, note))
    };
    let rings_card = panel(theme, 18.0, 10.0)
        .grow(1.0)
        .height(310.0)
        .child(overline(theme, "TWEENED GAUGES"))
        .child(text("Same duration, different easing").text_style(TextStyle::Subheading).color(theme.text))
        .child(
            row()
                .fill_width()
                .grow(1.0)
                .gap(14.0)
                .align_items(Align::Center)
                .child(gauge(&rings[0], "EaseInOut", "900 ms · smooth both ends", Tone::Accent))
                .child(gauge(&rings[1], "Spring", "1100 ms · overshoots, settles", Tone::Warning))
                .child(gauge(&rings[2], "Bounce", "900 ms · three decaying hops", Tone::Success)),
        )
        .child(caption(theme, "Rings are bound to signals with BoundF32: a tween writes the signal, only the ring repaints."));

    let lab_card = panel(theme, 18.0, 10.0)
        .width(484.0)
        .height(310.0)
        .child(overline(theme, "EASING LAB"))
        .child(text("Four curves, one playhead").text_style(TextStyle::Subheading).color(theme.text))
        .child(easing_lab(theme, timeline.clone()))
        .child(caption(theme, "Spring and elastic leave 0..1 on purpose; layout never does."));

    // ------------------------------------------------------ Staggered bars
    let mut bars_col = column().fill_width().gap(14.0);
    for (i, sig) in bars.iter().enumerate() {
        let pct = {
            let refs: Vec<&dyn Track> = vec![sig];
            let sig = sig.clone();
            computed(&refs, move || format!("{:.0}%", sig.get().clamp(0.0, 1.0) * 100.0))
        };
        bars_col = bars_col.child(
            column()
                .fill_width()
                .gap(6.0)
                .child(
                    row()
                        .fill_width()
                        .align_items(Align::Center)
                        .child(text(BAR_LABELS[i].to_string()).text_style(TextStyle::Label).color(theme.text))
                        .child(spacer())
                        .child(text(pct).text_style(TextStyle::Caption).color(theme.text_muted).font_weight(Weight::Medium)),
                )
                .child(progress(sig.clone()).tone(BAR_TONES[i]).height(10.0)),
        );
    }
    let bars_card = panel(theme, 18.0, 12.0)
        .grow(1.0)
        .child(overline(theme, "STAGGER"))
        .child(text("Five bars, 70 ms apart").text_style(TextStyle::Subheading).color(theme.text))
        .child(bars_col)
        .child(caption(theme, "Stagger::delay(i) offsets each tween; the sequence reads as one motion."));

    // --------------------------------------------------------- Counters
    let counters_card = panel(theme, 18.0, 10.0)
        .width(340.0)
        .child(overline(theme, "COUNTER"))
        .child(text("Counted up by a tween").text_style(TextStyle::Subheading).color(theme.text))
        .child(text(counter_label).font_size(46.0).font_weight(Weight::Bold).color(theme.text))
        .child(caption(theme, "requests per second · EaseOut over 1000 ms"))
        .child(spacer())
        .child(
            row()
                .fill_width()
                .gap(8.0)
                .child(badge("tick(dt)").tone(Tone::Accent))
                .child(badge("tween").tone(Tone::Success))
                .child(badge("BoundF32").tone(Tone::Warning)),
        )
        .child(caption(theme, "The host calls tick(40) then frame_into(): idle frames cost nothing."));

    column()
        .fill_width()
        .fill_height()
        .padding(24.0)
        .gap(14.0)
        .style(Style::new().background(theme.bg))
        .child(header)
        .child(row().fill_width().gap(14.0).child(rings_card).child(lab_card))
        .child(row().fill_width().grow(1.0).gap(14.0).align_items(Align::Stretch).child(bars_card).child(counters_card))
}

/// Render the whole sequence into `dir` as `frame_000.png` … and return the
/// number of frames written.
///
/// Each frame is painted incrementally (`frame_into`) and rasterized into a
/// persistent `Surface` through `render_damaged`, so only the rectangles the
/// engine reported as damaged are redrawn.
pub fn render_frames(dir: &Path) -> Result<usize, String> {
    fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let theme = Theme::by_mode(ThemeMode::Dark);
    let mut scene = FrameScene::new(theme);
    let mut surface = Surface::new(FRAME_W, FRAME_H, FRAME_SCALE);
    let mut cmds: Vec<RenderCommand> = Vec::new();
    for i in 0..FRAME_COUNT {
        scene.ui.frame_into(&mut cmds);
        let damage: Vec<Rect> = scene.ui.last_damage().to_vec();
        let canvas = surface.render_damaged(&cmds, &damage);
        let path = dir.join(frame_file(i));
        save_png(canvas, &path).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        if i + 1 < FRAME_COUNT {
            scene.advance(FRAME_MS);
        }
    }
    Ok(FRAME_COUNT)
}
