//! SVG snapshot renderer: turns a [`RenderCommand`] list into a standalone
//! `<svg>` document. Used by the HTML renderer and the web demo.

use std::collections::HashMap;
use std::fmt::Write as _;

use cantle_ui_core::{Border, Color, RenderCommand, Rect, Shadow, TextAlign, Weight};

use crate::font::with_fonts;

/// Escape text for XML character data and attribute values.
pub fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c if (c as u32) < 0x20 && c != '\n' && c != '\t' => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

fn paint_attr(color: Color) -> String {
    if color.a == 255 {
        color.css()
    } else {
        format!("rgba({},{},{},{:.3})", color.r, color.g, color.b, color.a as f32 / 255.0)
    }
}

fn font_weight_css(w: Weight) -> u16 {
    w.numeric()
}

/// Render a display list as a standalone `<svg>` element string.
///
/// The SVG uses the embedded Roboto family through the `font-family` stack
/// `Roboto, system-ui, sans-serif`; the HTML renderer declares `@font-face`
/// rules for it.
pub fn render_svg(commands: &[RenderCommand], width: f32, height: f32) -> String {
    let mut defs = String::new();
    let mut body = String::new();
    let mut filters: HashMap<(u32, u32, u32), usize> = HashMap::new();
    let mut clip_depth: usize = 0;
    let mut clip_count: usize = 0;

    for cmd in commands {
        match cmd {
            RenderCommand::Rect { rect, color, radius, border, shadow } => {
                let filter = shadow.map(|sh| {
                    let key = (sh.blur.to_bits(), sh.y.to_bits(), sh.x.to_bits());
                    let next_id = filters.len();
                    let id = *filters.entry(key).or_insert_with(|| {
                        let id = next_id;
                        let _ = write!(
                            defs,
                            r##"<filter id="sh{id}" x="-40%" y="-40%" width="180%" height="180%"><feDropShadow dx="{dx}" dy="{dy}" stdDeviation="{sd}" flood-color="#{r:02x}{g:02x}{b:02x}" flood-opacity="{o:.3}"/></filter>"##,
                            dx = sh.x,
                            dy = sh.y,
                            sd = sh.blur * 0.5,
                            r = sh.color.r,
                            g = sh.color.g,
                            b = sh.color.b,
                            o = sh.color.a as f32 / 255.0
                        );
                        id
                    });
                    format!(" filter=\"url(#sh{id})\"")
                });
                let fill = if color.a == 0 { "none".to_string() } else { paint_attr(*color) };
                let stroke = match border {
                    Some(b) if b.color.a > 0 && b.width > 0.0 => format!(
                        " stroke=\"{}\" stroke-width=\"{}\"",
                        paint_attr(b.color),
                        b.width
                    ),
                    _ => String::new(),
                };
                let _ = writeln!(
                    body,
                    "    <rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" rx=\"{:.2}\" fill=\"{}\"{}{}{}/>",
                    rect.x, rect.y, rect.w, rect.h, radius.min(rect.w * 0.5).min(rect.h * 0.5), fill, stroke, filter.unwrap_or_default(), ""
                );
            }
            RenderCommand::Circle { cx, cy, r, color, border } => {
                let fill = if color.a == 0 { "none".to_string() } else { paint_attr(*color) };
                let stroke = match border {
                    Some(b) if b.color.a > 0 && b.width > 0.0 => format!(
                        " stroke=\"{}\" stroke-width=\"{}\"",
                        paint_attr(b.color),
                        b.width
                    ),
                    _ => String::new(),
                };
                let _ = writeln!(
                    body,
                    "    <circle cx=\"{cx:.2}\" cy=\"{cy:.2}\" r=\"{r:.2}\" fill=\"{fill}\"{stroke}/>"
                );
            }
            RenderCommand::Line { x1, y1, x2, y2, color, width } => {
                let _ = writeln!(
                    body,
                    "    <line x1=\"{x1:.2}\" y1=\"{y1:.2}\" x2=\"{x2:.2}\" y2=\"{y2:.2}\" stroke=\"{}\" stroke-width=\"{width:.2}\" stroke-linecap=\"round\"/>",
                    paint_attr(*color)
                );
            }
            RenderCommand::Polyline { points, color, width } => {
                if points.len() < 2 {
                    continue;
                }
                let mut pts = String::new();
                for (x, y) in points {
                    let _ = write!(pts, "{x:.2},{y:.2} ");
                }
                let _ = writeln!(
                    body,
                    "    <polyline points=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{width:.2}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>",
                    pts.trim_end(),
                    paint_attr(*color)
                );
            }
            RenderCommand::Arc { cx, cy, r, start_deg, sweep_deg, color, width } => {
                let steps = ((sweep_deg.abs() / 3.0).ceil() as usize).clamp(4, 180);
                let mut pts = String::new();
                for i in 0..=steps {
                    let t = i as f32 / steps as f32;
                    let a = (start_deg + sweep_deg * t).to_radians();
                    let _ = write!(pts, "{:.2},{:.2} ", cx + r * a.cos(), cy + r * a.sin());
                }
                let _ = writeln!(
                    body,
                    "    <polyline points=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{width:.2}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>",
                    pts.trim_end(),
                    paint_attr(*color)
                );
            }
            RenderCommand::Text { x, y, max_width, text, size, weight, color, align, line_height } => {
                let lines = with_fonts(|f| f.wrap(text, *size, *weight, *max_width));
                let (ascent, descent) = with_fonts(|f| f.vertical_metrics(*size, *weight));
                let baseline_off = (*line_height - (ascent - descent)) * 0.5 + ascent;
                let anchor = match align {
                    TextAlign::Left => "start",
                    TextAlign::Center => "middle",
                    TextAlign::Right => "end",
                };
                let tx = match align {
                    TextAlign::Left => *x,
                    TextAlign::Center => *x + max_width.unwrap_or(0.0) * 0.5,
                    TextAlign::Right => *x + max_width.unwrap_or(0.0),
                };
                let fill = paint_attr(*color);
                let first = *y + baseline_off;
                let _ = write!(
                    body,
                    "    <text x=\"{tx:.2}\" y=\"{first:.2}\" font-family=\"Roboto, 'Segoe UI', system-ui, sans-serif\" font-size=\"{size:.2}\" font-weight=\"{}\" fill=\"{fill}\" text-anchor=\"{anchor}\">",
                    font_weight_css(*weight)
                );
                for (i, line) in lines.iter().enumerate() {
                    let dy = if i == 0 { 0.0 } else { *line_height };
                    let _ = write!(
                        body,
                        "<tspan x=\"{tx:.2}\" dy=\"{dy:.2}\">{}</tspan>",
                        xml_escape(line)
                    );
                }
                body.push_str("</text>\n");
            }
            RenderCommand::PushClip(rect) => {
                let id = clip_count;
                clip_count += 1;
                let _ = write!(
                    defs,
                    "<clipPath id=\"cp{id}\"><rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\"/></clipPath>",
                    rect.x.max(0.0),
                    rect.y.max(0.0),
                    rect.w,
                    rect.h
                );
                let _ = writeln!(body, "    <g clip-path=\"url(#cp{id})\">");
                clip_depth += 1;
            }
            RenderCommand::PopClip => {
                if clip_depth > 0 {
                    body.push_str("    </g>\n");
                    clip_depth -= 1;
                }
            }
        }
    }
    for _ in 0..clip_depth {
        body.push_str("    </g>\n");
    }
    let mut out = String::with_capacity(body.len() + defs.len() + 256);
    let _ = write!(
        out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\" role=\"img\">\n"
    );
    if !defs.is_empty() {
        let _ = write!(out, "  <defs>{defs}</defs>\n");
    }
    out.push_str(&body);
    out.push_str("</svg>\n");
    out
}

/// Convenience: one rounded rectangle as SVG (used in docs and tests).
pub fn rect_svg(rect: Rect, color: Color, radius: f32, border: Option<Border>, shadow: Option<Shadow>) -> String {
    render_svg(&[RenderCommand::boxed(rect, color, radius, border, shadow)], 200.0, 120.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svg_contains_shapes_and_escaped_text() {
        let cmds = vec![
            RenderCommand::fill(Rect::new(0.0, 0.0, 100.0, 60.0), Color::WHITE, 8.0),
            RenderCommand::Circle { cx: 20.0, cy: 20.0, r: 8.0, color: Color::BLACK, border: Some(Border::new(2.0, Color::WHITE)) },
            RenderCommand::Line { x1: 0.0, y1: 0.0, x2: 10.0, y2: 10.0, color: Color::BLACK, width: 1.0 },
            RenderCommand::Polyline { points: vec![(0.0, 0.0), (5.0, 5.0), (10.0, 0.0)], color: Color::BLACK, width: 1.5 },
            RenderCommand::Arc { cx: 50.0, cy: 30.0, r: 10.0, start_deg: 0.0, sweep_deg: 180.0, color: Color::BLACK, width: 2.0 },
            RenderCommand::PushClip(Rect::new(0.0, 0.0, 50.0, 50.0)),
            RenderCommand::text(4.0, 4.0, "a < b & \"c\"", 12.0, Weight::Regular, Color::BLACK, 17.0),
            RenderCommand::PopClip,
        ];
        let svg = render_svg(&cmds, 100.0, 60.0);
        assert!(svg.starts_with("<svg xmlns"));
        assert!(svg.contains("<rect x=\"0.00\" y=\"0.00\" width=\"100.00\" height=\"60.00\" rx=\"8.00\""));
        assert!(svg.contains("<circle cx=\"20.00\" cy=\"20.00\" r=\"8.00\""));
        assert!(svg.contains("<line "));
        assert!(svg.contains("<polyline "));
        assert!(svg.contains("clipPath"));
        assert!(svg.contains("a &lt; b &amp; &quot;c&quot;"));
        assert!(svg.contains("</g>"));
        assert!(svg.trim_end().ends_with("</svg>"));
    }

    #[test]
    fn shadow_gets_a_filter() {
        let svg = render_svg(
            &[RenderCommand::boxed(
                Rect::new(10.0, 10.0, 80.0, 40.0),
                Color::WHITE,
                6.0,
                None,
                Some(Shadow { x: 0.0, y: 2.0, blur: 8.0, color: Color::rgba(0, 0, 0, 50) }),
            )],
            100.0,
            60.0,
        );
        assert!(svg.contains("feDropShadow"));
        assert!(svg.contains("filter=\"url(#sh0)\""));
    }
}
