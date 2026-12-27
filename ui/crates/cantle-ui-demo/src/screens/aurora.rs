//! Animated aurora: a continuously moving night-sky light field drawn by an
//! immediate-mode canvas and driven by a signal the host advances on every
//! [`cantle_ui_core::Ui::tick`].
//!
//! The screen is the live animation showcase for the native window and web
//! backends. The host ticks the engine at display rate while
//! `ui.is_animating()` is true and marks only the canvas node paint-dirty, so
//! the engine reports damage for the canvas rect alone and the `Surface`
//! re-rasterises just the tiles that rect covers; the rest of the page is
//! replayed from the paint cache.

use cantle_ui::prelude::*;

use super::{brand_mark, caption, overline};

/// Key of the animated canvas node. Hosts look the node up with
/// `ui.find_by_key(CANVAS_KEY)` and mark it paint-dirty after each tick.
pub const CANVAS_KEY: &str = "aurora-canvas";

/// Flat card: surface, rounded border, no drop shadow. Shadows are the most
/// expensive software effect, and the animated screen keeps its chrome flat so
/// the frame budget goes to the canvas.
fn flat(theme: &Theme, padding: f32, gap: f32) -> Element {
    column().gap(gap).padding(padding).style(Style::new().background(theme.surface).radius(theme.radius_lg).border(1.0, theme.border))
}

/// Canvas size in logical pixels (fits the 1200 × 800 demo frame).
pub const CANVAS_W: f32 = 826.0;
/// Canvas height in logical pixels.
pub const CANVAS_H: f32 = 430.0;

const STARS: usize = 64;

fn hash(n: u32) -> f32 {
    // Deterministic 0..1 hash (no rand dependency, identical on every host).
    let mut x = n.wrapping_mul(2_654_435_761);
    x ^= x >> 15;
    x = x.wrapping_mul(2_246_822_519);
    x ^= x >> 13;
    (x & 0x00ff_ffff) as f32 / 16_777_215.0
}

/// Draw one frame of the aurora at time `t` (seconds).
///
/// The scene is built from primitives that stay cheap on a software
/// rasterizer: a banded solid sky (each band is an axis-aligned fill), radial
/// glow fields (evaluated on the gradient fast path), glow strokes for the
/// curtains and small circles for the stars and the comet. A plain rectangle
/// clip keeps every draw on the axis-aligned fast path.
fn draw_aurora(g: &mut DrawCtx, t: f32) {
    let w = g.width;
    let h = g.height;
    if w <= 1.0 || h <= 1.0 {
        return;
    }
    g.push_clip(0.0, 0.0, w, h);

    // Night sky: 28 solid bands through three anchor colours (top, horizon,
    // bottom). Solid bands cost a fraction of a per-pixel gradient and the
    // step between neighbouring bands is below one colour level.
    let top = [3.0f32, 6.0, 22.0];
    let mid = [11.0f32, 17.0, 48.0];
    let bot = [4.0f32, 8.0, 26.0];
    let bands = 28usize;
    let band_h = h / bands as f32;
    for i in 0..bands {
        let u = (i as f32 + 0.5) / bands as f32;
        let (a, b, k) = if u < 0.5 { (top, mid, u * 2.0) } else { (mid, bot, (u - 0.5) * 2.0) };
        let mix = |j: usize| (a[j] + (b[j] - a[j]) * k).round() as u8;
        let color = Color::rgb(mix(0), mix(1), mix(2));
        g.rect(0.0, i as f32 * band_h, w, band_h + 0.5, color, 0.0);
    }

    // Twinkling stars.
    for i in 0..STARS {
        let sx = hash(i as u32 * 3 + 1) * w;
        let sy = hash(i as u32 * 3 + 2) * h * 0.82;
        let size = 0.55 + hash(i as u32 * 3 + 3) * 1.15;
        let twinkle = 0.35 + 0.65 * (0.5 + 0.5 * (t * (0.9 + hash(i as u32 + 7) * 1.8) + i as f32 * 1.7).sin());
        let a = (twinkle * 210.0) as u8;
        g.circle(sx, sy, size, Color::rgba(226, 232, 255, a));
    }

    // Three aurora curtains: a soft wide glow stroke under a bright thin core.
    let curtains: [(Color, f32, f32, f32, f32); 3] = [
        (Color::rgb(56, 189, 248), 0.34, 0.16, 0.70, 0.0),
        (Color::rgb(139, 92, 246), 0.52, 0.20, 0.55, 1.9),
        (Color::rgb(52, 211, 153), 0.66, 0.13, 0.45, 3.7),
    ];
    for (k, (color, base, amp, speed, shift)) in curtains.iter().enumerate() {
        let wave = |u: f32| {
            h * base
                + (u * 6.3 + t * speed + shift).sin() * h * amp
                + (u * 13.0 - t * speed * 0.6 + k as f32).sin() * h * amp * 0.28
        };
        // Wide glow: fewer, longer segments.
        let glow: Vec<(f32, f32)> = (0..=24).map(|i| { let u = i as f32 / 24.0; (u * w, wave(u)) }).collect();
        g.polyline(&glow, color.fade(0.09), 18.0);
        // Bright core.
        let core: Vec<(f32, f32)> = (0..=56).map(|i| { let u = i as f32 / 56.0; (u * w, wave(u)) }).collect();
        g.polyline(&core, color.fade(0.62), 2.2);
    }

    // Drifting glow fields (radial gradients fading to transparent).
    let blobs: [(Color, f32, f32, f32, f32, f32); 4] = [
        (Color::rgb(99, 102, 241), 0.20, 0.36, 0.58, 0.23, 0.30),
        (Color::rgb(34, 211, 238), 0.78, 0.30, 0.61, 0.19, 0.27),
        (Color::rgb(168, 85, 247), 0.52, 0.70, 0.44, 0.27, 0.25),
        (Color::rgb(244, 114, 182), 0.86, 0.74, 0.73, 0.21, 0.20),
    ];
    for (i, (color, cx, cy, sx, sy, size)) in blobs.iter().enumerate() {
        let fi = i as f32;
        let px = w * (cx + sx * 0.34 * (t * sy + fi * 1.3).sin());
        let py = h * (cy + sy * 0.30 * (t * sx * 0.9 + fi * 2.1).cos());
        let r = h * size * (1.0 + 0.08 * (t * 0.6 + fi).sin());
        g.gradient_rect(
            px - r,
            py - r,
            r * 2.0,
            r * 2.0,
            r,
            // The gradient radius is half the rect width, so the glow reaches
            // zero alpha exactly at the circular edge instead of being cut off.
            Gradient::radial_stops(
                0.5,
                0.5,
                0.5,
                vec![
                    GradientStop::new(0.0, color.fade(0.42)),
                    GradientStop::new(0.55, color.fade(0.13)),
                    GradientStop::new(1.0, color.fade(0.0)),
                ],
            ),
        );
    }

    // Orbit guide (faint ellipse) and the comet travelling along it.
    let orbit_cx = w * 0.5;
    let orbit_cy = h * 0.48;
    let orbit_rx = w * 0.36;
    let orbit_ry = h * 0.27;
    let ring: Vec<(f32, f32)> = (0..=40)
        .map(|i| { let a = i as f32 / 40.0 * std::f32::consts::TAU; (orbit_cx + a.cos() * orbit_rx, orbit_cy + a.sin() * orbit_ry) })
        .collect();
    g.polyline(&ring, Color::rgba(148, 163, 184, 30), 1.0);
    let angle = t * 0.55;
    let (hx, hy) = (orbit_cx + angle.cos() * orbit_rx, orbit_cy + angle.sin() * orbit_ry);
    let mut tail: Vec<(f32, f32)> = Vec::with_capacity(16);
    for i in 0..16 {
        let a = angle - i as f32 * 0.04;
        tail.push((orbit_cx + a.cos() * orbit_rx, orbit_cy + a.sin() * orbit_ry));
    }
    for i in 0..15 {
        let alpha = (1.0 - i as f32 / 15.0) * 0.5;
        g.line(tail[i].0, tail[i].1, tail[i + 1].0, tail[i + 1].1, Color::rgba(224, 242, 254, (alpha * 255.0) as u8), 2.0 - i as f32 * 0.09);
    }
    g.circle(hx, hy, 10.0, Color::rgba(125, 211, 252, 26));
    g.circle(hx, hy, 4.5, Color::rgba(224, 242, 254, 90));
    g.circle(hx, hy, 2.0, Color::rgb(248, 250, 255));

    // Pulsing horizon line.
    let pulse = 0.5 + 0.5 * (t * 1.4).sin();
    g.line(0.0, h - 1.0, w, h - 1.0, Color::rgba(125, 211, 252, (40.0 + pulse * 80.0) as u8), 1.5);

    g.pop_clip();
}

/// Build the aurora screen and return the phase signal (seconds) its canvas
/// reads. The host registers a driver that writes the signal and marks the
/// canvas node paint-dirty after each tick.
pub fn aurora_with_phase(theme: Theme) -> (Element, Signal<f32>) {
    let phase = Signal::new(0.0f32);
    let clock = reactive(&phase, |p| format!("{p:6.2} s"));
    let beat = reactive(&phase, |p| format!("frame phase {:.0}°", (p * 60.0) % 360.0));

    let draw_phase = phase.clone();
    let canvas_el = canvas(CANVAS_W, CANVAS_H, move |g| {
        let t = draw_phase.get();
        draw_aurora(g, t);
    })
    .key(CANVAS_KEY)
    .style(Style::new().radius(0.0));

    let header = row()
        .fill_width()
        .align_items(Align::Center)
        .gap(12.0)
        .child(brand_mark(&theme, 36.0))
        .child(
            column()
                .gap(1.0)
                .child(text("Animated aurora").text_style(TextStyle::Title).color(theme.text))
                .child(caption(&theme, "A light field driven by Ui::tick(dt) — the host ticks at display rate only while something animates")),
        )
        .child(spacer())
        .child(badge("tick-driven").tone(Tone::Accent))
        .child(badge("damage-tracked").tone(Tone::Success));

    let stage = column().gap(0.0).padding(10.0).style(Style::new().background(theme.surface).radius(theme.radius_lg).border(1.0, theme.border)).grow(1.0).align_items(Align::Center).justify(Justify::Center).child(canvas_el);

    let clock_card = flat(&theme, 18.0, 8.0)
        .width(296.0)
        .child(overline(&theme, "LIVE CLOCK"))
        .child(
            row()
                .fill_width()
                .align_items(Align::End)
                .gap(8.0)
                .child(text(clock).font_size(34.0).font_weight(Weight::Bold).color(theme.accent))
                .child(text(beat).text_style(TextStyle::Caption).color(theme.text_faint)),
        )
        .child(caption(&theme, "The driver writes one signal per tick. The canvas reads it while painting, so the host marks just that node paint-dirty."));

    let layer_row = |color: Color, title: &str, hint: &str| {
        row()
            .gap(10.0)
            .align_items(Align::Center)
            .child(stack().width(10.0).height(10.0).style(Style::new().background(color).radius(5.0)))
            .child(
                column()
                    .gap(0.0)
                    .child(text(title.to_string()).text_style(TextStyle::Label).color(theme.text))
                    .child(text(hint.to_string()).text_style(TextStyle::Caption).color(theme.text_faint)),
            )
    };
    let layers_card = flat(&theme, 18.0, 12.0)
        .width(296.0)
        .child(overline(&theme, "WHAT IS ANIMATED"))
        .child(layer_row(Color::rgb(56, 189, 248), "Three sine curtains", "glow strokes, 64 points each"))
        .child(layer_row(Color::rgb(99, 102, 241), "Four drifting glow fields", "radial gradients fading to zero alpha"))
        .child(layer_row(Color::rgb(226, 232, 255), "64 twinkling stars", "hash-placed, phase-shifted alpha"))
        .child(layer_row(Color::rgb(244, 114, 182), "One orbiting comet", "18-segment fading tail"));

    let note = alert("Only the canvas is damaged")
        .hint("Sibling cards are replayed from the paint cache; the Surface re-rasterises just the tiles the canvas covers and the backend blits those rectangles.")
        .tone(Tone::Accent);

    let sidebar = column().width(296.0).gap(14.0).child(clock_card).child(layers_card).child(note);

    let footer = row()
        .fill_width()
        .gap(14.0)
        .child(
            flat(&theme, 14.0, 2.0)
                .grow(1.0)
                .child(text("Software raster").text_style(TextStyle::Label).color(theme.text))
                .child(caption(&theme, "CPU only — no GPU, no shaders, identical pixels on desktop and in the browser")),
        )
        .child(
            flat(&theme, 14.0, 2.0)
                .grow(1.0)
                .child(text("Tiles, not frames").text_style(TextStyle::Label).color(theme.text))
                .child(caption(&theme, "Damage is quantised to 64 px tiles; untouched tiles keep their pixels between frames")),
        )
        .child(
            flat(&theme, 14.0, 2.0)
                .grow(1.0)
                .child(text("Idle means idle").text_style(TextStyle::Label).color(theme.text))
                .child(caption(&theme, "When the last animation ends the host stops ticking and sleeps until the next input")),
        );

    let body = row().fill_width().grow(1.0).gap(14.0).align_items(Align::Stretch).child(stage).child(sidebar);

    let root = column()
        .fill_width()
        .fill_height()
        .padding(22.0)
        .gap(14.0)
        .style(Style::new().background(theme.bg))
        .child(header)
        .child(body)
        .child(footer);
    (root, phase)
}

/// The aurora screen without its phase handle (for registries and snapshots).
pub fn aurora(theme: Theme) -> Element {
    aurora_with_phase(theme).0
}
