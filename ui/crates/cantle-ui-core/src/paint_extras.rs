//! Painting for the extended component set (see `components.rs`).
//!
//! Kept in its own module so the core paint pass stays readable; the entry
//! point is [`Ui::paint_extra_content`], called from `paint_content` for the
//! widgets added after the original 25.

use std::sync::Arc;

use crate::app::Ui;
use crate::components::*;
use crate::layout::Rect;
use crate::paint::{draw_icon, paint_scrollbar, tone_colors};
use crate::render_cmd::{
    BoxShadow, Gradient, GradientKind, GradientStop, LineCap, LineJoin, Paint, PathData, RenderCommand, Stroke, TextAlign,
};
use crate::theme::{Border, Color, Style, Theme, Weight};
use crate::widget::{Tone, Widget};

#[allow(clippy::too_many_arguments)]
fn label(x: f32, y: f32, text: impl Into<Arc<str>>, size: f32, weight: Weight, color: Color, align: TextAlign, max_width: Option<f32>, lh: f32) -> RenderCommand {
    RenderCommand::Text { x, y, max_width, text: text.into(), size, weight, color, align, line_height: lh }
}

/// A five-pointed star centered at `(cx, cy)`.
pub(crate) fn star_path(cx: f32, cy: f32, r: f32) -> Arc<PathData> {
    let mut p = PathData::new();
    for i in 0..10 {
        let ang = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
        let rr = if i % 2 == 0 { r } else { r * 0.42 };
        let (x, y) = (cx + rr * ang.cos(), cy + rr * ang.sin());
        if i == 0 {
            p = p.move_to(x, y);
        } else {
            p = p.line_to(x, y);
        }
    }
    Arc::new(p.close())
}

/// Horizontal rainbow stops used by the color picker's hue strip.
fn hue_stops() -> Vec<GradientStop> {
    let hues = [0.0f32, 60.0, 120.0, 180.0, 240.0, 300.0, 360.0];
    hues.iter()
        .enumerate()
        .map(|(i, h)| {
            let (r, g, b) = hsv_to_rgb(*h, 1.0, 1.0);
            GradientStop::new(i as f32 / (hues.len() - 1) as f32, Color::rgb((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8))
        })
        .collect()
}

impl Ui {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn paint_extra_content(
        &self,
        widget: &Widget,
        rect: Rect,
        _style: &Style,
        hovered: bool,
        pressed: bool,
        _focused: bool,
        scroll: (f32, f32),
        theme: &Theme,
        out: &mut Vec<RenderCommand>,
    ) {
        match widget {
            // ------------------------------------------------------------ Segmented
            Widget::Segmented(p) => {
                let selected = p.selected.get().min(p.options.len().saturating_sub(1));
                let dim = if p.disabled { 0.5 } else { 1.0 };
                out.push(RenderCommand::fill(rect, theme.surface_alt.fade(dim), theme.radius_md));
                let mut x = rect.x + 4.0;
                for (i, opt) in p.options.iter().enumerate() {
                    let tw = self.measure.measure(opt, 13.0, Weight::Medium, None).0;
                    let w = tw + 26.0;
                    let r = Rect::new(x, rect.y + 4.0, w, rect.h - 8.0);
                    if i == selected {
                        out.push(RenderCommand::Shadows {
                            rect: r,
                            radius: theme.radius_sm.max(6.0),
                            shadows: vec![BoxShadow::drop(0.0, 1.0, 3.0, theme.shadow.fade(0.28 * dim))],
                        });
                        out.push(RenderCommand::fill(r, theme.surface.fade(dim), theme.radius_sm.max(6.0)));
                        out.push(RenderCommand::Rect {
                            rect: r,
                            color: Color::TRANSPARENT,
                            radius: theme.radius_sm.max(6.0),
                            border: Some(Border::new(1.0, theme.border)),
                            shadow: None,
                        });
                    }
                    let color = if i == selected { theme.text } else { theme.text_muted };
                    let lh = self.measure.line_height(13.0, Weight::Medium);
                    out.push(label(r.x, r.center_y() - lh * 0.5, opt.clone(), 13.0, if i == selected { Weight::Medium } else { Weight::Medium }, color.fade(dim), TextAlign::Center, Some(w), lh));
                    x += w;
                }
            }
            // ------------------------------------------------------------ Rating
            Widget::Rating(p) => {
                let value = p.value.get().min(p.max);
                let cell = p.size + 4.0;
                let dim = if p.disabled { 0.5 } else { 1.0 };
                for i in 0..p.max {
                    let cx = rect.x + i as f32 * cell + cell * 0.5;
                    let cy = rect.center_y();
                    let path = star_path(cx, cy, p.size * 0.5);
                    let filled = i < value;
                    let color = if filled {
                        if hovered && !p.disabled {
                            Color::rgb(250, 190, 40)
                        } else {
                            Color::rgb(245, 166, 35)
                        }
                    } else {
                        theme.border_strong
                    };
                    if filled {
                        out.push(RenderCommand::Path { path, fill: Some(Paint::Solid(color.fade(dim))), stroke: None });
                    } else {
                        out.push(RenderCommand::Path {
                            path,
                            fill: Some(Paint::Solid(theme.surface_alt.fade(dim))),
                            stroke: Some(Stroke::new(1.2, color.fade(dim)).join(LineJoin::Round)),
                        });
                    }
                }
            }
            // ------------------------------------------------------------ NumberInput
            Widget::NumberInput(p) => {
                let dim = if p.disabled { 0.5 } else { 1.0 };
                let btn_w = 32.0;
                let minus_r = Rect::new(rect.right() - btn_w * 2.0, rect.y + 1.0, btn_w, rect.h - 2.0);
                let plus_r = Rect::new(rect.right() - btn_w, rect.y + 1.0, btn_w, rect.h - 2.0);
                out.push(RenderCommand::fill(minus_r, if hovered && !p.disabled { theme.surface_alt } else { Color::TRANSPARENT }, 0.0));
                out.push(RenderCommand::fill(plus_r, if hovered && !p.disabled { theme.surface_alt } else { Color::TRANSPARENT }, 0.0));
                out.push(RenderCommand::fill(Rect::new(minus_r.x, rect.y + 8.0, 1.0, rect.h - 16.0), theme.border, 0.0));
                out.push(RenderCommand::fill(Rect::new(plus_r.x, rect.y + 8.0, 1.0, rect.h - 16.0), theme.border, 0.0));
                let at_min = p.value.get() <= p.min + 1e-6;
                let at_max = p.value.get() >= p.max - 1e-6;
                draw_icon(out, "minus", Rect::new(minus_r.center_x() - 7.0, minus_r.center_y() - 7.0, 14.0, 14.0), if at_min { theme.text_faint.fade(dim) } else { theme.text_muted.fade(dim) });
                draw_icon(out, "plus", Rect::new(plus_r.center_x() - 7.0, plus_r.center_y() - 7.0, 14.0, 14.0), if at_max { theme.text_faint.fade(dim) } else { theme.text_muted.fade(dim) });
                let text = format!("{:.*}", p.decimals, p.value.get());
                let lh = self.measure.line_height(14.0, Weight::Medium);
                out.push(label(rect.x + 12.0, rect.center_y() - lh * 0.5, text, 14.0, Weight::Medium, theme.text.fade(dim), TextAlign::Left, Some((rect.w - btn_w * 2.0 - 20.0).max(0.0)), lh));
                if pressed {
                    out.push(RenderCommand::Rect { rect: rect.inset(crate::layout::EdgeInsets::all(1.0)), color: Color::TRANSPARENT, radius: 0.0, border: None, shadow: None });
                }
            }
            // ------------------------------------------------------------ Collapsible
            Widget::Collapsible(p) => {
                let open = p.open.get();
                let hdr = Rect::new(rect.x, rect.y, rect.w, COLLAPSIBLE_HEADER.min(rect.h));
                let tw = self.measure.measure(&p.title, 14.0, Weight::Medium, None).0;
                let lh = self.measure.line_height(14.0, Weight::Medium);
                let ty = if p.subtitle.is_some() { hdr.center_y() - lh * 0.5 - 7.0 } else { hdr.center_y() - lh * 0.5 };
                out.push(label(hdr.x + 14.0, ty, p.title.clone(), 14.0, Weight::Medium, if hovered { theme.text } else { theme.text.mix(theme.text_muted, 0.25) }, TextAlign::Left, Some(hdr.w - 48.0), lh));
                if let Some(sub) = &p.subtitle {
                    let slh = self.measure.line_height(11.5, Weight::Regular);
                    out.push(label(hdr.x + 14.0, ty + lh + 1.0, sub.clone(), 11.5, Weight::Regular, theme.text_muted, TextAlign::Left, Some(hdr.w - 48.0), slh));
                }
                let _ = tw;
                draw_icon(out, if open { "chevron-up" } else { "chevron-down" }, Rect::new(hdr.right() - 30.0, hdr.center_y() - 8.0, 16.0, 16.0), theme.text_muted);
                out.push(RenderCommand::fill(Rect::new(hdr.x, hdr.bottom() - 1.0, hdr.w, 1.0), theme.border, 0.0));
            }
            // ------------------------------------------------------------ Alert
            Widget::Alert(p) => {
                if p.dismissed.get() {
                    return;
                }
                let (_, fg) = tone_colors(p.tone, theme);
                let icon = if matches!(p.tone, Tone::Success) { "check" } else { "bell" };
                let ic = Rect::new(rect.x + 16.0, rect.y + 14.0, 18.0, 18.0);
                out.push(RenderCommand::Circle { cx: ic.center_x(), cy: ic.center_y(), r: 11.0, color: fg.fade(0.16), border: None });
                draw_icon(out, icon, Rect::new(ic.x + 2.0, ic.y + 2.0, 14.0, 14.0), fg);
                let text_w = (rect.w - 52.0 - if p.dismissible { 32.0 } else { 14.0 }).max(40.0);
                let lh = self.measure.line_height(13.5, Weight::Medium);
                out.push(label(rect.x + 44.0, rect.y + 14.0, p.title.clone(), 13.5, Weight::Medium, theme.text, TextAlign::Left, Some(text_w), lh));
                if let Some(m) = &p.message {
                    let mlh = self.measure.line_height(13.0, Weight::Regular);
                    out.push(label(rect.x + 44.0, rect.y + 14.0 + lh + 2.0, m.clone(), 13.0, Weight::Regular, theme.text_muted, TextAlign::Left, Some(text_w), mlh));
                }
                if p.dismissible {
                    draw_icon(out, "x", Rect::new(rect.right() - 30.0, rect.y + 14.0, 14.0, 14.0), theme.text_muted);
                }
            }
            // ------------------------------------------------------------ Chip
            Widget::Chip(p) => {
                let selected = p.selected.as_ref().map(|s| s.get()).unwrap_or(false);
                let (soft, strong) = tone_colors(p.tone, theme);
                let dim = if p.disabled { 0.5 } else { 1.0 };
                let (bg, fg) = if selected {
                    (theme.accent_soft, theme.accent)
                } else if !matches!(p.tone, Tone::Neutral) {
                    (soft, strong)
                } else if hovered && !p.disabled {
                    (theme.surface_alt.mix(theme.border, 0.3), theme.text)
                } else {
                    (theme.surface_alt, theme.text_muted)
                };
                out.push(RenderCommand::Rect {
                    rect,
                    color: bg.fade(dim),
                    radius: rect.h * 0.5,
                    border: Some(Border::new(1.0, if selected { theme.accent.fade(0.5) } else { theme.border }.fade(dim))),
                    shadow: None,
                });
                let lh = self.measure.line_height(12.5, Weight::Medium);
                let text_w = rect.w - 22.0 - if p.removable { CHIP_REMOVE_W } else { 4.0 };
                out.push(label(rect.x + 11.0, rect.center_y() - lh * 0.5, p.label.clone(), 12.5, Weight::Medium, fg.fade(dim), TextAlign::Left, Some(text_w.max(0.0)), lh));
                if p.removable {
                    let xr = Rect::new(rect.right() - CHIP_REMOVE_W + 6.0, rect.center_y() - 6.0, 12.0, 12.0);
                    draw_icon(out, "x", xr, fg.fade(0.85 * dim));
                }
            }
            // ------------------------------------------------------------ Pagination
            Widget::Pagination(p) => {
                let cur = p.page.get().min(p.pages.saturating_sub(1));
                let (start, count) = pagination_window(p.pages, cur);
                let mut x = rect.x;
                let cy = rect.center_y();
                let prev_on = cur > 0;
                draw_icon(out, "chevron-left", Rect::new(x + PAGINATION_ARROW * 0.5 - 8.0, cy - 8.0, 16.0, 16.0), if prev_on { theme.text_muted } else { theme.text_faint.fade(0.5) });
                x += PAGINATION_ARROW;
                let lh = self.measure.line_height(13.0, Weight::Medium);
                for i in 0..count {
                    let idx = start + i;
                    let r = Rect::new(x + 2.0, rect.y + 2.0, PAGINATION_BTN - 4.0, rect.h - 4.0);
                    if idx == cur {
                        out.push(RenderCommand::fill(r, theme.accent, theme.radius_sm));
                    } else if hovered {
                        out.push(RenderCommand::fill(r, theme.surface_alt, theme.radius_sm));
                    }
                    let color = if idx == cur { theme.on_accent } else { theme.text_muted };
                    out.push(label(r.x, r.center_y() - lh * 0.5, (idx + 1).to_string(), 13.0, Weight::Medium, color, TextAlign::Center, Some(r.w), lh));
                    x += PAGINATION_BTN;
                }
                let next_on = cur + 1 < p.pages;
                draw_icon(out, "chevron-right", Rect::new(x + PAGINATION_ARROW * 0.5 - 8.0, cy - 8.0, 16.0, 16.0), if next_on { theme.text_muted } else { theme.text_faint.fade(0.5) });
            }
            // ------------------------------------------------------------ Breadcrumb
            Widget::Breadcrumb(p) => {
                let mut x = rect.x;
                let lh = self.measure.line_height(13.5, Weight::Medium);
                let n = p.items.len();
                for (i, item) in p.items.iter().enumerate() {
                    let last = i + 1 == n;
                    let w = self.measure.measure(item, 13.5, Weight::Medium, None).0;
                    let color = if last { theme.text } else if hovered && !last { theme.accent } else { theme.text_muted };
                    out.push(label(x, rect.center_y() - lh * 0.5, item.clone(), 13.5, if last { Weight::Medium } else { Weight::Medium }, color, TextAlign::Left, Some(w + 1.0), lh));
                    x += w;
                    if !last {
                        draw_icon(out, "chevron-right", Rect::new(x + BREADCRUMB_GAP * 0.5 - 6.0, rect.center_y() - 6.0, 12.0, 12.0), theme.text_faint);
                        x += BREADCRUMB_GAP;
                    }
                }
            }
            // ------------------------------------------------------------ ColorPicker
            Widget::ColorPicker(p) => {
                let c = p.value.get();
                let (hue, sat, val) = rgb_to_hsv(c.r as f32 / 255.0, c.g as f32 / 255.0, c.b as f32 / 255.0);
                let strip_h = HUE_STRIP_H.min(rect.h * 0.4);
                let sv = Rect::new(rect.x, rect.y, rect.w, rect.h - strip_h - 8.0);
                let (hr, hg, hb) = hsv_to_rgb(hue, 1.0, 1.0);
                let hue_col = Color::rgb((hr * 255.0) as u8, (hg * 255.0) as u8, (hb * 255.0) as u8);
                out.push(RenderCommand::fill(sv, hue_col, theme.radius_sm));
                out.push(RenderCommand::Gradient {
                    rect: sv,
                    radius: theme.radius_sm,
                    gradient: Gradient::linear(0.0, Color::rgba(255, 255, 255, 255), Color::rgba(255, 255, 255, 0)),
                    border: None,
                });
                out.push(RenderCommand::Gradient {
                    rect: sv,
                    radius: theme.radius_sm,
                    gradient: Gradient::linear(90.0, Color::rgba(0, 0, 0, 0), Color::rgba(0, 0, 0, 255)),
                    border: None,
                });
                let tx = sv.x + sat.clamp(0.0, 1.0) * sv.w;
                let ty = sv.y + (1.0 - val.clamp(0.0, 1.0)) * sv.h;
                out.push(RenderCommand::Circle { cx: tx, cy: ty, r: 7.0, color: Color::TRANSPARENT, border: Some(Border::new(3.0, Color::WHITE)) });
                out.push(RenderCommand::Circle { cx: tx, cy: ty, r: 8.5, color: Color::TRANSPARENT, border: Some(Border::new(1.0, Color::rgba(0, 0, 0, 140))) });
                let strip = Rect::new(rect.x, rect.y + rect.h - strip_h, rect.w, strip_h);
                out.push(RenderCommand::Gradient {
                    rect: strip,
                    radius: strip_h * 0.5,
                    gradient: Gradient::new(GradientKind::Linear { angle_deg: 0.0 }, hue_stops()),
                    border: Some(Border::new(1.0, theme.border)),
                });
                let hx = strip.x + (hue / 360.0) * strip.w;
                out.push(RenderCommand::Circle { cx: hx, cy: strip.center_y(), r: strip_h * 0.5 + 1.5, color: Color::TRANSPARENT, border: Some(Border::new(2.5, Color::WHITE)) });
                out.push(RenderCommand::Circle { cx: hx, cy: strip.center_y(), r: strip_h * 0.5 + 3.0, color: Color::TRANSPARENT, border: Some(Border::new(1.0, Color::rgba(0, 0, 0, 110))) });
            }
            // ------------------------------------------------------------ Stepper
            Widget::Stepper(p) => {
                let n = p.steps.len();
                if n == 0 {
                    return;
                }
                let active = p.active.get().min(n - 1);
                let seg = rect.w / n as f32;
                let cy = rect.y + 18.0;
                for i in 0..n {
                    let cx = rect.x + seg * (i as f32 + 0.5);
                    if i + 1 < n {
                        let x1 = cx + 16.0;
                        let x2 = cx + seg - 16.0;
                        out.push(RenderCommand::fill(Rect::new(x1, cy - 1.5, (x2 - x1).max(0.0), 3.0), if i < active { theme.accent } else { theme.border }, 1.5));
                    }
                }
                for i in 0..n {
                    let cx = rect.x + seg * (i as f32 + 0.5);
                    let (bg, fg, border) = if i < active {
                        (theme.accent, theme.on_accent, None)
                    } else if i == active {
                        (theme.accent, theme.on_accent, Some(Border::new(4.0, theme.accent_soft)))
                    } else {
                        (theme.surface_alt, theme.text_muted, Some(Border::new(1.5, theme.border_strong)))
                    };
                    if let Some(b) = border {
                        out.push(RenderCommand::Circle { cx, cy, r: 15.0, color: Color::TRANSPARENT, border: Some(b) });
                    }
                    out.push(RenderCommand::Circle { cx, cy, r: 12.0, color: bg, border: None });
                    if i < active {
                        draw_icon(out, "check", Rect::new(cx - 7.0, cy - 7.0, 14.0, 14.0), fg);
                    } else {
                        let lh = self.measure.line_height(12.0, Weight::Medium);
                        out.push(label(cx - 10.0, cy - lh * 0.5, (i + 1).to_string(), 12.0, Weight::Medium, fg, TextAlign::Center, Some(20.0), lh));
                    }
                    let lh = self.measure.line_height(12.0, Weight::Medium);
                    let color = if i == active { theme.text } else { theme.text_muted };
                    out.push(label(cx - seg * 0.5, cy + 22.0, p.steps[i].clone(), 12.0, if i == active { Weight::Medium } else { Weight::Medium }, color, TextAlign::Center, Some(seg), lh));
                }
            }
            // ------------------------------------------------------------ VirtualList
            Widget::VirtualList(p) => {
                let row_h = p.row_height.max(1.0);
                let (first, last) = virtual_range(p.count, row_h, scroll.1, rect.h, 2);
                let selected = p.selected.get();
                let hover_row = if hovered {
                    let ly = self.pointer.1 - rect.y + scroll.1;
                    if ly >= 0.0 && self.pointer.0 >= rect.x && self.pointer.0 <= rect.right() {
                        Some((ly / row_h) as usize)
                    } else {
                        None
                    }
                } else {
                    None
                };
                out.push(RenderCommand::PushClip(rect));
                for i in first..last {
                    let y = rect.y + i as f32 * row_h - scroll.1;
                    if y + row_h < rect.y - 1.0 || y > rect.bottom() + 1.0 {
                        continue;
                    }
                    let row = Rect::new(rect.x, y, rect.w - if p.show_scrollbar { 8.0 } else { 0.0 }, row_h);
                    if selected == Some(i) {
                        out.push(RenderCommand::fill(row, theme.accent_soft, 0.0));
                        out.push(RenderCommand::fill(Rect::new(row.x, row.y, 3.0, row.h), theme.accent, 0.0));
                    } else if hover_row == Some(i) {
                        out.push(RenderCommand::fill(row, theme.surface_alt.fade(0.85), 0.0));
                    } else if i % 2 == 1 {
                        out.push(RenderCommand::fill(row, theme.surface_alt.fade(0.35), 0.0));
                    }
                    let text = (p.label)(i);
                    let color = if selected == Some(i) { theme.text } else { theme.text.mix(theme.text_muted, 0.35) };
                    match &p.subtitle {
                        Some(sub) if row_h >= 34.0 => {
                            let lh = self.measure.line_height(13.0, Weight::Medium);
                            out.push(label(row.x + 14.0, row.y + row_h * 0.5 - lh - 1.0, text, 13.0, if selected == Some(i) { Weight::Medium } else { Weight::Medium }, color, TextAlign::Left, Some(row.w - 24.0), lh));
                            let slh = self.measure.line_height(11.0, Weight::Regular);
                            out.push(label(row.x + 14.0, row.y + row_h * 0.5 + 1.0, sub(i), 11.0, Weight::Regular, theme.text_muted, TextAlign::Left, Some(row.w - 24.0), slh));
                        }
                        _ => {
                            let lh = self.measure.line_height(13.0, Weight::Medium);
                            out.push(label(row.x + 14.0, row.y + row_h * 0.5 - lh * 0.5, text, 13.0, if selected == Some(i) { Weight::Medium } else { Weight::Medium }, color, TextAlign::Left, Some(row.w - 24.0), lh));
                        }
                    }
                    out.push(RenderCommand::fill(Rect::new(row.x + 12.0, row.bottom() - 1.0, (row.w - 12.0).max(0.0), 1.0), theme.border.fade(0.55), 0.0));
                }
                out.push(RenderCommand::PopClip);
                if p.show_scrollbar && p.count as f32 * row_h > rect.h + 0.5 {
                    paint_scrollbar(out, rect, p.count as f32 * row_h, scroll.1, theme);
                }
            }
            // ------------------------------------------------------------ CircularProgress
            Widget::CircularProgress(p) => {
                let v = p.value.get().clamp(0.0, 1.0);
                let (_, fg) = tone_colors(p.tone, theme);
                let color = if matches!(p.tone, Tone::Accent) { theme.accent } else { fg };
                let cx = rect.center_x();
                let cy = rect.center_y();
                let r = (rect.w.min(rect.h) * 0.5 - p.thickness * 0.5).max(1.0);
                out.push(RenderCommand::Circle { cx, cy, r, color: Color::TRANSPARENT, border: Some(Border::new(p.thickness, theme.surface_alt)) });
                if v > 0.001 {
                    out.push(RenderCommand::Arc { cx, cy, r, start_deg: -90.0, sweep_deg: 360.0 * v, color, width: p.thickness });
                }
                if p.show_label {
                    let size = (rect.w.min(rect.h) * 0.26).clamp(10.0, 18.0);
                    let lh = self.measure.line_height(size, Weight::Medium);
                    out.push(label(rect.x, cy - lh * 0.5, format!("{:.0}%", v * 100.0), size, Weight::Medium, theme.text, TextAlign::Center, Some(rect.w), lh));
                }
            }
            // ------------------------------------------------------------ Sparkline
            Widget::Sparkline(p) => {
                if p.values.len() < 2 {
                    return;
                }
                let (_, fg) = tone_colors(p.tone, theme);
                let color = if matches!(p.tone, Tone::Accent) { theme.accent } else { fg };
                let min = p.values.iter().cloned().fold(f32::INFINITY, f32::min);
                let max = p.values.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
                let span = (max - min).max(1e-4);
                let n = p.values.len();
                let pad = 3.0;
                let x0 = rect.x + pad;
                let w = (rect.w - pad * 2.0).max(1.0);
                let h = (rect.h - pad * 2.0).max(1.0);
                let pt = |i: usize| -> (f32, f32) {
                    let v = p.values[i];
                    (x0 + w * i as f32 / (n - 1) as f32, rect.y + pad + h * (1.0 - (v - min) / span))
                };
                let mut line = PathData::new();
                let (fx, fy) = pt(0);
                line = line.move_to(fx, fy);
                for i in 1..n {
                    let (x, y) = pt(i);
                    line = line.line_to(x, y);
                }
                if p.filled {
                    let (lx, _ly) = pt(n - 1);
                    let (sx, _) = pt(0);
                    let mut fillp = line.clone().line_to(lx, rect.bottom() - pad).line_to(sx, rect.bottom() - pad).close();
                    let _ = &mut fillp;
                    let grad = Gradient::new(
                        GradientKind::Linear { angle_deg: 90.0 },
                        vec![GradientStop::new(0.0, color.fade(0.32)), GradientStop::new(1.0, color.fade(0.0))],
                    );
                    out.push(RenderCommand::Path { path: Arc::new(fillp), fill: Some(Paint::Gradient(grad)), stroke: None });
                }
                out.push(RenderCommand::Path {
                    path: Arc::new(line),
                    fill: None,
                    stroke: Some(Stroke::new(2.0, color).cap(LineCap::Round).join(LineJoin::Round)),
                });
                let (dx, dy) = pt(n - 1);
                out.push(RenderCommand::Circle { cx: dx, cy: dy, r: 3.0, color: color, border: Some(Border::new(1.5, theme.surface)) });
            }
            _ => {}
        }
    }
}
