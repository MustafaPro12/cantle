//! Paint effects showcase: gradients (linear, radial, conic), layered
//! shadows, glow, glass (backdrop blur), transforms, vector paths, dashed
//! strokes and generated images — every effect is one display-list command,
//! so the same tree renders identically to PNG, SVG and HTML.
use cantle_ui::prelude::*;
use super::{brand_mark, caption, chip as tag, overline, panel};
fn hero(theme: &Theme) -> Element {
    let pill = |label: &str| {
        row()
            .padding_each(10.0, 6.0, 10.0, 6.0)
            .style(Style::new().background(Color::rgba(255, 255, 255, 26)).radius(theme.radius_pill).border(1.0, Color::rgba(255, 255, 255, 46)))
            .child(text(label.to_string()).font_size(12.0).font_weight(Weight::Medium).color(Color::WHITE))
    };
    column()
        .grow(1.4)
        .height(252.0)
        .padding(24.0)
        .gap(10.0)
        .justify(Justify::SpaceBetween)
        .style(
            Style::new()
                .gradient_stops(
                    122.0,
                    vec![
                        GradientStop::new(0.0, theme.accent),
                        GradientStop::new(0.55, theme.palette.primary.shade(600)),
                        GradientStop::new(1.0, theme.palette.secondary.shade(500)),
                    ],
                )
                .radius(22.0)
                .shadows(vec![
                    BoxShadow::new(0.0, 18.0, 34.0, -8.0, theme.accent.fade(0.55)),
                    BoxShadow::new(0.0, 2.0, 4.0, 0.0, Color::rgba(0, 0, 0, 40)),
                ]),
        )
        .child(
            row()
                .fill_width()
                .align_items(Align::Center)
                .gap(8.0)
                .child(brand_mark(theme, 28.0))
                .child(text("CANTLE UI · PAINT ENGINE").font_size(11.0).font_weight(Weight::Bold).color(Color::rgba(255, 255, 255, 220)))
                .child(spacer())
                .child(pill("CPU raster · SVG · HTML")),
        )
        .child(
            column()
                .gap(6.0)
                .child(text("One display list,").font_size(34.0).font_weight(Weight::Bold).color(Color::WHITE))
                .child(text("every effect.").font_size(34.0).font_weight(Weight::Bold).color(Color::rgba(255, 255, 255, 215)))
                .child(
                    text("Gradients, soft shadows, glow, frosted glass, transforms and anti-aliased vectors are plain commands — no shaders, no GPU.")
                        .font_size(13.5)
                        .color(Color::rgba(255, 255, 255, 205))
                        .max_width(520.0),
                ),
        )
        .child(row().gap(8.0).child(pill("Linear + radial + conic")).child(pill("4× supersampled paths")).child(pill("Backdrop blur")))

}
fn glass_stage(theme: &Theme) -> Element {
    let blob = |x: f32, y: f32, size: f32, color: Color| {
        column()
            .absolute(Some(y), None, None, Some(x))
            .width(size)
            .height(size)
            .style(Style::new().background(color).radius(size * 0.5))
    };
    stack()
        .width(340.0)
        .height(252.0)
        .style(
            Style::new()
                .gradient_linear(140.0, theme.palette.primary.shade(400), theme.palette.secondary.shade(500))
                .radius(22.0)
                .clip_radius(22.0)
                .shadows(theme.elevation(Elevation::Lg)),
        )
        .child(blob(150.0, 18.0, 150.0, theme.palette.primary.shade(300).fade(0.85)))
        .child(blob(24.0, 120.0, 120.0, theme.success.fade(0.75)))
        .child(blob(206.0, 140.0, 96.0, theme.warning.fade(0.8)))
        .child(
            column()
                .absolute(Some(46.0), Some(30.0), Some(46.0), Some(30.0))
                .padding(16.0)
                .gap(6.0)
                .style(
                    Style::new()
                        .glass(16.0, theme.surface.with_alpha(if theme.mode == ThemeMode::Dark { 150 } else { 168 }))
                        .radius(16.0)
                        .border(1.0, Color::rgba(255, 255, 255, 120)),
                )
                .child(text("Frosted glass").font_size(16.0).font_weight(Weight::Bold).color(theme.text))
                .child(text("backdrop-blur 16px with a tinted fill").font_size(12.0).color(theme.text_muted))
                .child(spacer())
                .child(
                    row()
                        .gap(6.0)
                        .align_items(Align::Center)
                        .child(icon("sparkles", 14.0).color(theme.accent))
                        .child(text("Blurs only what is behind it").font_size(11.5).color(theme.text_muted)),
                ),
        )
}
fn shadow_card(theme: &Theme) -> Element {
    let step = |label: &str, level: Elevation| {
        column()
            .grow(1.0)
            .height(100.0)
            .align_items(Align::Center)
            .justify(Justify::Center)
            .gap(2.0)
            .style(Style::new().background(theme.surface).radius(14.0).shadows(theme.elevation(level)))
            .child(text(label.to_string()).font_size(12.0).font_weight(Weight::Medium).color(theme.text_muted))
            .child(text(format!("{level:?}")).font_size(15.0).font_weight(Weight::Bold).color(theme.text))
    };
    panel(theme, 18.0, 10.0)
        .grow(1.0)
        .height(236.0)
        .child(overline(theme, "SHADOWS"))
        .child(text("Layered elevation").text_style(TextStyle::Subheading).color(theme.text))
        .child(
            row()
                .fill_width()
                .gap(14.0)
                .padding(14.0)
                .style(Style::new().background(theme.surface_alt).radius(theme.radius_lg))
                .child(step("Ambient", Elevation::Sm))
                .child(step("Floating", Elevation::Md))
                .child(step("Modal", Elevation::Lg)),
        )
        .child(caption(theme, "Each level stacks an ambient, a contact and an inset highlight shadow."))

}
fn transform_card(theme: &Theme) -> Element {
    let tile = |angle: f32, scale: f32, color: Color, label: &str| {
        column()
            .width(84.0)
            .height(84.0)
            .align_items(Align::Center)
            .justify(Justify::Center)
            .style(
                Style::new()
                    .gradient_linear(135.0, color, color.fade(0.65))
                    .radius(16.0)
                    .shadow(Shadow::new(12.0, 6.0, 0.22).with_color(theme.shadow))
                    .rotate(angle)
                    .scale(scale),
            )
            .child(text(label.to_string()).font_size(13.0).font_weight(Weight::Bold).color(Color::WHITE))
    };
    panel(theme, 18.0, 10.0)
        .grow(1.0)
        .height(236.0)
        .child(overline(theme, "TRANSFORMS"))
        .child(text("Rotate & scale").text_style(TextStyle::Subheading).color(theme.text))
        .child(
            row()
                .grow(1.0)
                .fill_width()
                .gap(18.0)
                .align_items(Align::Center)
                .justify(Justify::Center)
                .child(tile(-9.0, 1.0, theme.accent, "−9°"))
                .child(tile(0.0, 1.1, theme.success, "1.1×"))
                .child(tile(8.0, 1.0, theme.warning, "+8°")),
        )
        .child(caption(theme, "Transforms pivot on the node centre and hit-testing follows the matrix."))

}
fn vector_card(theme: &Theme) -> Element {
    let t = theme.clone();
    panel(theme, 18.0, 8.0)
        .grow(1.0)
        .height(236.0)
        .child(overline(theme, "VECTORS"))
        .child(text("Paths & strokes").text_style(TextStyle::Subheading).color(theme.text))
        .child(canvas(250.0, 136.0, move |g| {
            // Soft backdrop panel.
            g.gradient_rect(0.0, 0.0, 250.0, 136.0, 14.0, Gradient::linear(160.0, t.surface_alt, t.bg));
            // Star: filled with a gradient, outlined with a soft glow colour.
            let (cx, cy) = (58.0, 68.0);
            let mut star = PathData::new();
            for i in 0..10 {
                let r = if i % 2 == 0 { 44.0 } else { 19.0 };
                let a = (-90.0 + i as f32 * 36.0).to_radians();
                let (x, y) = (cx + a.cos() * r, cy + a.sin() * r);
                if i == 0 {
                    star = star.move_to(x, y);
                } else {
                    star = star.line_to(x, y);
                }
            }
            let star = star.close();
            g.path(
                star,
                Some(Paint::Gradient(Gradient::linear(120.0, t.warning, t.accent))),
                Some(Stroke::new(2.0, t.surface).join(LineJoin::Round)),
            );
            // Blob built from cubic Béziers, translucent fill + dashed outline.
            let blob = PathData::new()
                .move_to(120.0, 40.0)
                .cubic_to(150.0, 28.0, 178.0, 52.0, 170.0, 80.0)
                .cubic_to(164.0, 106.0, 132.0, 118.0, 114.0, 98.0)
                .cubic_to(98.0, 80.0, 98.0, 50.0, 120.0, 40.0)
                .close();
            g.path(blob.clone(), Some(Paint::Solid(t.success.fade(0.28))), Some(Stroke::new(2.4, t.success).cap(LineCap::Round).dash(&[7.0, 6.0], 0.0)));
            // Quadratic wave: stroked polyline with a round cap.
            let mut wave: Vec<(f32, f32)> = Vec::new();
            for i in 0..=40 {
                let x = 186.0 + i as f32 * 1.55;
                let y = 78.0 + (i as f32 * 0.32).sin() * 22.0;
                wave.push((x, y));
            }
            g.polyline(&wave, t.accent, 2.6);
            // Rings.
            g.ring(206.0, 44.0, 16.0, t.accent.fade(0.35), 5.0);
            g.arc(206.0, 44.0, 16.0, -90.0, 220.0, t.accent, 5.0);
            g.text(12.0, 112.0, "4× supersampled · SDF strokes", 10.5, Weight::Medium, t.text_muted);
        }))
}
fn gradient_card(theme: &Theme) -> Element {
    let t = theme.clone();
    panel(theme, 18.0, 8.0)
        .grow(1.0)
        .height(206.0)
        .child(overline(theme, "GRADIENTS"))
        .child(text("Linear · radial · conic").text_style(TextStyle::Subheading).color(theme.text))
        .child(canvas(380.0, 122.0, move |g| {
            let stops = |a: Color, b: Color, c: Color| vec![GradientStop::new(0.0, a), GradientStop::new(0.5, b), GradientStop::new(1.0, c)];
            // Linear bar.
            g.gradient_rect(0.0, 0.0, 118.0, 46.0, 12.0, Gradient::new(GradientKind::Linear { angle_deg: 90.0 }, stops(t.accent, t.palette.secondary.shade(500), t.success)));
            g.text(0.0, 52.0, "linear 90°", 10.5, Weight::Medium, t.text_faint);
            // Radial spotlight.
            g.gradient_rect(132.0, 0.0, 118.0, 46.0, 12.0, Gradient::radial_stops(0.5, 0.45, 0.75, stops(t.warning, t.danger.fade(0.85), t.surface_alt)));
            g.text(132.0, 52.0, "radial", 10.5, Weight::Medium, t.text_faint);
            // Conic hue wheel clipped to a rounded tile.
            g.push_clip_rounded(264.0, 0.0, 116.0, 46.0, 12.0);
            g.gradient_rect(264.0, 0.0, 116.0, 46.0, 0.0, Gradient::new(GradientKind::Conic { start_deg: 0.0 }, vec![
                GradientStop::new(0.0, t.accent),
                GradientStop::new(0.35, t.success),
                GradientStop::new(0.65, t.warning),
                GradientStop::new(1.0, t.accent),
            ]));
            g.pop_clip();
            g.text(264.0, 52.0, "conic", 10.5, Weight::Medium, t.text_faint);
            // Opacity stack.
            for i in 0..6 {
                g.rect(8.0 + i as f32 * 22.0, 78.0, 40.0, 34.0, t.accent.fade(0.14 + i as f32 * 0.15), 9.0);
            }
            g.text(160.0, 88.0, "alpha steps · clip · rounded", 10.5, Weight::Medium, t.text_faint);
        }))
}
fn glow_card(theme: &Theme) -> Element {
    panel(theme, 18.0, 12.0)
        .grow(1.0)
        .height(206.0)
        .child(overline(theme, "GLOW & GLASS"))
        .child(text("Buttons that lift").text_style(TextStyle::Subheading).color(theme.text))
        .child(
            row()
                .gap(12.0)
                .align_items(Align::Center)
                .child(
                    button("Glow")
                        .variant(ButtonVariant::Primary)
                        .icon("bolt")
                        .style(Style::new().gradient_linear(120.0, theme.accent, theme.palette.secondary.shade(500)).radius(12.0).shadows(vec![theme.glow(theme.accent, 26.0), BoxShadow::new(0.0, 6.0, 14.0, -4.0, theme.accent.fade(0.5))]))
                        .on_click(|| {}),
                )
                .child(button("Success").variant(ButtonVariant::Soft).icon("check"))
                .child(button("Ghost").variant(ButtonVariant::Ghost).icon("arrow-right")),
        )
        .child(
            row()
                .gap(8.0)
                .align_items(Align::Center)
                .child(tag("Gradient", Tone::Accent))
                .child(tag("Glow", Tone::Warning))
                .child(tag("Glass", Tone::Success)),
        )
        .child(caption(theme, "Glow is a zero-offset coloured shadow; gradients fill any rounded box."))
}
/// The effects screen.
pub fn effects(theme: Theme) -> Element {
    let header = row()
        .fill_width()
        .align_items(Align::Center)
        .gap(12.0)
        .child(
            column()
                .gap(2.0)
                .child(text("Paint effects").text_style(TextStyle::Title).color(theme.text))
                .child(caption(&theme, "Cantle paint primitives — gradients, shadows, blur and vectors, drawn by the CPU renderer")),
        )
        .child(spacer())
        .child(badge("CPU only").tone(Tone::Success))
        .child(button("Export").icon("arrow-up-right").variant(ButtonVariant::Secondary));
    column()
        .fill_width()
        .fill_height()
        .padding(24.0)
        .gap(16.0)
        .style(Style::new().background(theme.bg))
        .child(header)
        .child(row().fill_width().gap(16.0).child(hero(&theme)).child(glass_stage(&theme)))
        .child(row().fill_width().gap(16.0).child(shadow_card(&theme)).child(transform_card(&theme)).child(vector_card(&theme)))
        .child(row().fill_width().gap(16.0).child(gradient_card(&theme)).child(glow_card(&theme)))
}
