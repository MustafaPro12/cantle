//! A small CSS-like text syntax for [`Style`].
//!
//! Rust builders stay the primary API; this parser is for themes, presets and
//! tools that want to describe style tweaks as text:
//!
//! ```text
//! bg: linear(120, #4f46e5, #06b6d4);
//! fg: #ffffff;
//! radius: 16;
//! border: 1 #ffffff33;
//! shadow: 0 12 32 -8 #00000055, inset 0 1 0 #ffffff22;
//! padding: 12 20;
//! font-size: 15;
//! font-weight: 600;
//! transform: translate(0, -4) scale(1.05);
//! transition: 220 ease-out;
//! backdrop-blur: 18;
//! backdrop-tint: #ffffff22;
//! ```
//!
//! Colors can also be theme tokens (`accent`, `surface`, `text-muted`,
//! `danger-soft`, …) when parsed with [`Style::parse_with_theme`].

use crate::animation::{Easing, Transition};
use crate::layout::EdgeInsets;
use crate::render_cmd::{BoxShadow, Gradient, GradientKind, GradientStop, Transform};
use crate::theme::{Border, Color, Style, Theme, Weight};

impl Style {
    /// Parse a CSS-like style string without theme tokens.
    pub fn parse(input: &str) -> Result<Style, String> {
        Style::parse_with_theme(input, None)
    }

    /// Parse a CSS-like style string, resolving theme color tokens against
    /// `theme` when provided.
    pub fn parse_with_theme(input: &str, theme: Option<&Theme>) -> Result<Style, String> {
        let mut style = Style::new();
        for decl in split_top(input, ';') {
            let decl = decl.trim();
            if decl.is_empty() {
                continue;
            }
            let Some((key, value)) = decl.split_once(':') else {
                return Err(format!("expected `property: value`, got `{decl}`"));
            };
            let key = key.trim().to_ascii_lowercase();
            let value = value.trim();
            apply_decl(&mut style, &key, value, theme)?;
        }
        Ok(style)
    }
}

fn apply_decl(style: &mut Style, key: &str, value: &str, theme: Option<&Theme>) -> Result<(), String> {
    match key {
        "bg" | "background" => {
            if value.starts_with("linear(") || value.starts_with("radial(") || value.starts_with("conic(") {
                style.gradient = Some(parse_gradient(value, theme)?);
            } else {
                style.background = Some(parse_color(value, theme)?);
            }
        }
        "gradient" => style.gradient = Some(parse_gradient(value, theme)?),
        "fg" | "color" | "foreground" => style.foreground = Some(parse_color(value, theme)?),
        "border" => {
            let parts: Vec<&str> = value.split_whitespace().filter(|p| !p.eq_ignore_ascii_case("solid")).collect();
            if parts.len() != 2 {
                return Err(format!("border expects `width color`, got `{value}`"));
            }
            let width = parse_number(parts[0])?;
            let color = parse_color(parts[1], theme)?;
            style.border = Some(Border::new(width, color));
        }
        "radius" => style.radius = Some(parse_number(value)?),
        "clip-radius" => style.clip_radius = Some(parse_number(value)?),
        "shadow" | "shadows" => {
            let mut list = Vec::new();
            for part in split_top(value, ',') {
                let part = part.trim();
                if !part.is_empty() {
                    list.push(parse_shadow(part, theme)?);
                }
            }
            if list.is_empty() {
                return Err("shadow expects at least one shadow".to_string());
            }
            style.shadows = Some(list);
        }
        "padding" => style.padding = Some(parse_padding(value)?),
        "font-size" => style.font_size = Some(parse_number(value)?),
        "font-weight" => style.font_weight = Some(parse_weight(value)?),
        "opacity" => style.opacity = Some(parse_number(value)?.clamp(0.0, 1.0)),
        "transform" => style.transform = Some(parse_transform(value)?),
        "transform-origin" => style.transform_origin = Some(parse_origin(value)?),
        "blur" => style.blur = Some(parse_number(value)?.max(0.0)),
        "backdrop-blur" => style.backdrop_blur = Some(parse_number(value)?.max(0.0)),
        "backdrop-tint" => style.backdrop_tint = Some(parse_color(value, theme)?),
        "transition" => style.transition = Some(parse_transition(value)?),
        other => return Err(format!("unknown style property `{other}`")),
    }
    Ok(())
}

/// Split on `sep` while ignoring separators inside parentheses.
/// Split on whitespace while ignoring whitespace inside parentheses.
fn split_ws_top(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut start: Option<usize> = None;
    for (i, c) in s.char_indices() {
        match c {
            '(' => {
                depth += 1;
                start.get_or_insert(i);
            }
            ')' => {
                depth -= 1;
                start.get_or_insert(i);
            }
            c if c.is_whitespace() && depth <= 0 => {
                if let Some(st) = start.take() {
                    out.push(&s[st..i]);
                }
            }
            _ => {
                start.get_or_insert(i);
            }
        }
    }
    if let Some(st) = start {
        out.push(&s[st..]);
    }
    out
}

fn split_top(s: &str, sep: char) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut start = 0;
    for (i, c) in s.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            c if c == sep && depth <= 0 => {
                out.push(&s[start..i]);
                start = i + c.len_utf8();
            }
            _ => {}
        }
    }
    out.push(&s[start..]);
    out
}

fn strip_unit(s: &str) -> &str {
    let s = s.trim();
    for suffix in ["px", "ms", "deg", "%", "s"] {
        if let Some(v) = s.strip_suffix(suffix) {
            // Do not strip the `s` of a word like "ease-out".
            if suffix == "s" && v.chars().last().map(|c| c.is_ascii_alphabetic()).unwrap_or(false) {
                continue;
            }
            return v.trim();
        }
    }
    s
}

fn parse_number(s: &str) -> Result<f32, String> {
    let raw = s.trim();
    let unit = if raw.ends_with('%') {
        0.01
    } else if raw.ends_with("deg") {
        1.0
    } else {
        1.0
    };
    let stripped = strip_unit(raw);
    stripped.parse::<f32>().map(|n| n * unit).map_err(|_| format!("invalid number `{s}`"))
}

fn parse_weight(s: &str) -> Result<Weight, String> {
    match s.trim().to_ascii_lowercase().as_str() {
        "regular" | "normal" | "400" => Ok(Weight::Regular),
        "medium" | "500" => Ok(Weight::Medium),
        "bold" | "600" | "700" => Ok(Weight::Bold),
        other => Err(format!("invalid font weight `{other}`")),
    }
}

fn parse_color(s: &str, theme: Option<&Theme>) -> Result<Color, String> {
    let t = s.trim();
    let lower = t.to_ascii_lowercase();
    if let Some(hex) = t.strip_prefix('#') {
        let expanded = if hex.len() == 3 {
            let mut out = String::new();
            for c in hex.chars() {
                out.push(c);
                out.push(c);
            }
            Some(out)
        } else if hex.len() == 4 {
            let mut out = String::new();
            for c in hex.chars() {
                out.push(c);
                out.push(c);
            }
            Some(out)
        } else {
            None
        };
        if let Some(e) = expanded {
            return Color::hex(&e).ok_or_else(|| format!("invalid color `{s}`"));
        }
        return Color::hex(hex).ok_or_else(|| format!("invalid color `{s}`"));
    }
    if lower.starts_with("rgba(") || lower.starts_with("rgb(") {
        let inner = t[t.find('(').unwrap() + 1..t.rfind(')').ok_or_else(|| format!("invalid color `{s}`"))?].trim();
        let parts: Vec<&str> = inner.split(',').map(|p| p.trim()).collect();
        if parts.len() != 3 && parts.len() != 4 {
            return Err(format!("invalid color `{s}`"));
        }
        let ch = |p: &str| -> Result<u8, String> { p.parse::<f32>().map(|v| v.round().clamp(0.0, 255.0) as u8).map_err(|_| format!("invalid color `{s}`")) };
        let a = if parts.len() == 4 {
            let av = parts[3].trim_end_matches('%').parse::<f32>().map_err(|_| format!("invalid color `{s}`"))?;
            let af = if parts[3].ends_with('%') { av / 100.0 } else { av };
            (af.clamp(0.0, 1.0) * 255.0).round() as u8
        } else {
            255
        };
        return Ok(Color::rgba(ch(parts[0])?, ch(parts[1])?, ch(parts[2])?, a));
    }
    let named = match lower.as_str() {
        "transparent" => Some(Color::TRANSPARENT),
        "white" => Some(Color::WHITE),
        "black" => Some(Color::BLACK),
        "red" => Some(Color::rgb(0xDC, 0x26, 0x26)),
        "green" => Some(Color::rgb(0x16, 0xA3, 0x4A)),
        "blue" => Some(Color::rgb(0x25, 0x63, 0xEB)),
        "orange" => Some(Color::rgb(0xEA, 0x58, 0x0C)),
        "yellow" => Some(Color::rgb(0xCA, 0x8A, 0x04)),
        "purple" => Some(Color::rgb(0x7C, 0x3A, 0xED)),
        _ => None,
    };
    if let Some(c) = named {
        return Ok(c);
    }
    if let Some(theme) = theme {
        if let Some(c) = theme_color(theme, &lower) {
            return Ok(c);
        }
        // `primary-500`, `danger-700`, … resolve against the palette ramps.
        if let Some((ramp_name, step)) = lower.rsplit_once('-') {
            if let Ok(step) = step.parse::<u16>() {
                let ramp = match ramp_name {
                    "primary" | "accent" => Some(&theme.palette.primary),
                    "secondary" => Some(&theme.palette.secondary),
                    "success" => Some(&theme.palette.success),
                    "warning" => Some(&theme.palette.warning),
                    "danger" => Some(&theme.palette.danger),
                    "neutral" => Some(&theme.palette.neutral),
                    _ => None,
                };
                if let Some(r) = ramp {
                    return Ok(r.shade(step));
                }
            }
        }
    }
    Err(format!("unknown color `{s}`"))
}

fn theme_color(theme: &Theme, name: &str) -> Option<Color> {
    Some(match name {
        "bg" => theme.bg,
        "surface" => theme.surface,
        "surface-alt" => theme.surface_alt,
        "surface-raised" => theme.surface_raised,
        "border" => theme.border,
        "border-strong" => theme.border_strong,
        "text" => theme.text,
        "text-muted" => theme.text_muted,
        "text-faint" => theme.text_faint,
        "accent" => theme.accent,
        "accent-hover" => theme.accent_hover,
        "accent-pressed" => theme.accent_pressed,
        "accent-soft" => theme.accent_soft,
        "on-accent" => theme.on_accent,
        "success" => theme.success,
        "success-soft" => theme.success_soft,
        "warning" => theme.warning,
        "warning-soft" => theme.warning_soft,
        "danger" => theme.danger,
        "danger-soft" => theme.danger_soft,
        "focus-ring" => theme.focus_ring,
        "shadow" => theme.shadow,
        "scrim" => theme.scrim,
        _ => return None,
    })
}

fn parse_gradient(s: &str, theme: Option<&Theme>) -> Result<Gradient, String> {
    let s = s.trim();
    let open = s.find('(').ok_or_else(|| format!("invalid gradient `{s}`"))?;
    let close = s.rfind(')').ok_or_else(|| format!("invalid gradient `{s}`"))?;
    let kind_name = s[..open].trim().to_ascii_lowercase();
    let inner = &s[open + 1..close];
    let parts: Vec<&str> = split_top(inner, ',').into_iter().map(|p| p.trim()).filter(|p| !p.is_empty()).collect();
    let (kind, stop_parts): (GradientKind, &[&str]) = match kind_name.as_str() {
        "linear" => {
            if parts.is_empty() {
                return Err(format!("linear gradient needs an angle: `{s}`"));
            }
            let angle = parse_number(parts[0])?;
            (GradientKind::Linear { angle_deg: angle }, &parts[1..])
        }
        "radial" => {
            if parts.len() < 3 {
                return Err(format!("radial gradient expects `cx, cy, radius, stops…`: `{s}`"));
            }
            let cx = parse_number(parts[0])?;
            let cy = parse_number(parts[1])?;
            let radius = parse_number(parts[2])?;
            (GradientKind::Radial { cx, cy, radius }, &parts[3..])
        }
        "conic" => {
            if parts.is_empty() {
                return Err(format!("conic gradient needs a start angle: `{s}`"));
            }
            let start = parse_number(parts[0])?;
            (GradientKind::Conic { start_deg: start }, &parts[1..])
        }
        other => return Err(format!("unknown gradient kind `{other}`")),
    };
    if stop_parts.is_empty() {
        return Err(format!("gradient needs at least one color stop: `{s}`"));
    }
    let mut stops = Vec::new();
    for (i, part) in stop_parts.iter().enumerate() {
        let tokens: Vec<&str> = split_ws_top(part);
        let color = parse_color(tokens[0], theme)?;
        let offset = if tokens.len() > 1 {
            parse_number(tokens[1])?
        } else if stop_parts.len() == 1 {
            0.0
        } else {
            i as f32 / (stop_parts.len() - 1) as f32
        };
        stops.push(GradientStop::new(offset, color));
    }
    Ok(Gradient::new(kind, stops).normalized())
}

fn parse_shadow(s: &str, theme: Option<&Theme>) -> Result<BoxShadow, String> {
    let mut inset = false;
    let mut numbers: Vec<f32> = Vec::new();
    let mut color = Color::rgba(0, 0, 0, 64);
    for tok in s.split_whitespace() {
        if tok.eq_ignore_ascii_case("inset") {
            inset = true;
        } else if let Ok(n) = parse_number(tok) {
            numbers.push(n);
        } else {
            color = parse_color(tok, theme)?;
        }
    }
    if numbers.len() < 2 || numbers.len() > 4 {
        return Err(format!("shadow expects `x y [blur [spread]] color`, got `{s}`"));
    }
    let x = numbers[0];
    let y = numbers[1];
    let blur = numbers.get(2).copied().unwrap_or(0.0);
    let spread = numbers.get(3).copied().unwrap_or(0.0);
    Ok(BoxShadow { x, y, blur, spread, color, inset })
}

fn parse_padding(s: &str) -> Result<EdgeInsets, String> {
    let nums: Result<Vec<f32>, String> = s.split_whitespace().map(parse_number).collect();
    let n = nums?;
    Ok(match n.len() {
        1 => EdgeInsets::all(n[0]),
        2 => EdgeInsets::symmetric(n[1], n[0]),
        3 => EdgeInsets::new(n[0], n[1], n[2], n[1]),
        4 => EdgeInsets::new(n[0], n[1], n[2], n[3]),
        _ => return Err(format!("padding expects 1–4 lengths, got `{s}`")),
    })
}

fn parse_transform(s: &str) -> Result<Transform, String> {
    let mut t = Transform::identity();
    let mut rest = s.trim();
    while !rest.is_empty() {
        let open = rest.find('(').ok_or_else(|| format!("invalid transform `{s}`"))?;
        let name = rest[..open].trim().to_ascii_lowercase();
        let close = rest[open..].find(')').map(|i| i + open).ok_or_else(|| format!("invalid transform `{s}`"))?;
        let args: Result<Vec<f32>, String> = split_top(&rest[open + 1..close], ',').into_iter().map(|a| parse_number(a.trim())).collect();
        let args = args?;
        let step = match name.as_str() {
            "translate" => match args.as_slice() {
                [x] => Transform::translate(*x, 0.0),
                [x, y] => Transform::translate(*x, *y),
                _ => return Err(format!("translate expects 1–2 args in `{s}`")),
            },
            "scale" => match args.as_slice() {
                [f] => Transform::scale(*f, *f),
                [x, y] => Transform::scale(*x, *y),
                _ => return Err(format!("scale expects 1–2 args in `{s}`")),
            },
            "rotate" => match args.as_slice() {
                [deg] => Transform::rotate(*deg),
                _ => return Err(format!("rotate expects one angle in `{s}`")),
            },
            "skew" => match args.as_slice() {
                [x] => Transform::skew(*x, 0.0),
                [x, y] => Transform::skew(*x, *y),
                _ => return Err(format!("skew expects 1–2 args in `{s}`")),
            },
            "matrix" => match args.as_slice() {
                [a, b, c, d, e, f] => Transform { a: *a, b: *b, c: *c, d: *d, e: *e, f: *f },
                _ => return Err(format!("matrix expects 6 args in `{s}`")),
            },
            other => return Err(format!("unknown transform function `{other}`")),
        };
        // Functions compose left to right: `translate(...) rotate(...)`
        // translates first, then rotates around the (already moved) origin.
        t = t.then(step);
        rest = rest[close + 1..].trim();
        if let Some(stripped) = rest.strip_prefix(',') {
            rest = stripped.trim();
        }
    }
    Ok(t)
}

fn parse_origin(s: &str) -> Result<(f32, f32), String> {
    let parts: Vec<&str> = s.split_whitespace().collect();
    if parts.len() != 2 {
        return Err(format!("transform-origin expects `x y`, got `{s}`"));
    }
    let axis = |p: &str| -> Result<f32, String> {
        Ok(match p.to_ascii_lowercase().as_str() {
            "left" | "top" => 0.0,
            "center" => 0.5,
            "right" | "bottom" => 1.0,
            other => {
                if let Some(pct) = other.strip_suffix('%') {
                    pct.parse::<f32>().map_err(|_| format!("invalid transform-origin `{s}`"))? / 100.0
                } else {
                    other.parse::<f32>().map_err(|_| format!("invalid transform-origin `{s}`"))?
                }
            }
        })
    };
    Ok((axis(parts[0])?, axis(parts[1])?))
}

fn parse_duration_ms(s: &str) -> Result<f32, String> {
    let s = s.trim();
    if let Some(v) = s.strip_suffix("ms") {
        v.trim().parse::<f32>().map_err(|_| format!("invalid duration `{s}`"))
    } else if let Some(v) = s.strip_suffix('s') {
        v.trim().parse::<f32>().map(|n| n * 1000.0).map_err(|_| format!("invalid duration `{s}`"))
    } else {
        s.parse::<f32>().map_err(|_| format!("invalid duration `{s}`"))
    }
}

fn parse_easing(s: &str) -> Result<Easing, String> {
    let s = s.trim();
    let lower = s.to_ascii_lowercase();
    if let Some(inner) = lower.strip_prefix("cubic-bezier(").and_then(|v| v.strip_suffix(')')) {
        let n: Result<Vec<f32>, String> = inner.split(',').map(|p| p.trim().parse::<f32>().map_err(|_| format!("invalid easing `{s}`"))).collect();
        let n = n?;
        return match n.as_slice() {
            [x1, y1, x2, y2] => Ok(Easing::CubicBezier(*x1, *y1, *x2, *y2)),
            _ => Err(format!("cubic-bezier expects 4 numbers in `{s}`")),
        };
    }
    if let Some(inner) = lower.strip_prefix("spring(").and_then(|v| v.strip_suffix(')')) {
        let n: Result<Vec<f32>, String> = inner.split(',').map(|p| p.trim().parse::<f32>().map_err(|_| format!("invalid easing `{s}`"))).collect();
        let n = n?;
        return match n.as_slice() {
            [stiffness, damping] => Ok(Easing::Spring { stiffness: *stiffness, damping: *damping, mass: 1.0 }),
            [stiffness, damping, mass] => Ok(Easing::Spring { stiffness: *stiffness, damping: *damping, mass: *mass }),
            _ => Err(format!("spring expects 2–3 numbers in `{s}`")),
        };
    }
    match lower.as_str() {
        "linear" => Ok(Easing::Linear),
        "ease" | "ease-out" => Ok(Easing::EaseOut),
        "ease-in" => Ok(Easing::EaseIn),
        "ease-in-out" => Ok(Easing::EaseInOut),
        "bounce" => Ok(Easing::Bounce),
        "elastic" => Ok(Easing::Elastic),
        "spring" => Ok(Easing::Spring { stiffness: 180.0, damping: 18.0, mass: 1.0 }),
        other => Err(format!("unknown easing `{other}`")),
    }
}

fn parse_transition(s: &str) -> Result<Transition, String> {
    let parts: Vec<&str> = split_ws_top(s);
    if parts.is_empty() {
        return Err("transition expects `duration [easing] [delay]`".to_string());
    }
    let duration_ms = parse_duration_ms(parts[0])?;
    let mut easing = Easing::EaseOut;
    let mut delay_ms = 0.0;
    if parts.len() > 1 {
        easing = parse_easing(parts[1])?;
    }
    if parts.len() > 2 {
        delay_ms = parse_duration_ms(parts[2])?;
    }
    Ok(Transition { duration_ms, easing, delay_ms })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Theme;

    #[test]
    fn parse_basic_declarations() {
        let s = Style::parse("bg: #112233; fg: rgba(255, 0, 0, 0.5); radius: 12px; border: 2 solid #ffffff; padding: 8 16; font-size: 15; font-weight: 600; opacity: 0.8").unwrap();
        assert_eq!(s.background, Some(Color::rgb(0x11, 0x22, 0x33)));
        assert_eq!(s.foreground, Some(Color::rgba(255, 0, 0, 128)));
        assert_eq!(s.radius, Some(12.0));
        assert_eq!(s.border, Some(Border::new(2.0, Color::WHITE)));
        assert_eq!(s.padding, Some(EdgeInsets::new(8.0, 16.0, 8.0, 16.0)));
        assert_eq!(s.font_size, Some(15.0));
        assert_eq!(s.font_weight, Some(Weight::Bold));
        assert_eq!(s.opacity, Some(0.8));
    }

    #[test]
    fn parse_theme_tokens_and_palette_steps() {
        let theme = Theme::from_seed(Color::rgb(0x10, 0x9A, 0x70));
        let s = Style::parse_with_theme("bg: surface; fg: text-muted; border: 1 accent; shadow: 0 4 12 primary-500", Some(&theme)).unwrap();
        assert_eq!(s.background, Some(theme.surface));
        assert_eq!(s.foreground, Some(theme.text_muted));
        assert_eq!(s.border, Some(Border::new(1.0, theme.accent)));
        assert_eq!(s.shadows.as_ref().unwrap()[0].color, theme.palette.primary.shade(500));
        assert!(Style::parse_with_theme("bg: accent", None).is_err());
    }

    #[test]
    fn parse_gradients() {
        let s = Style::parse("bg: linear(90, #ff0000, #0000ff)").unwrap();
        let g = s.gradient.unwrap();
        assert_eq!(g.kind, GradientKind::Linear { angle_deg: 90.0 });
        assert_eq!(g.stops.len(), 2);
        assert_eq!(g.stops[1].offset, 1.0);

        let s = Style::parse("bg: linear(120, #f00 0%, #0f0 25%, #00f 100%)").unwrap();
        let g = s.gradient.unwrap();
        assert_eq!(g.stops.len(), 3);
        assert_eq!(g.stops[1].offset, 0.25);

        let s = Style::parse("gradient: radial(0.3, 0.4, 0.5, #ffffff, #000000)").unwrap();
        assert_eq!(s.gradient.unwrap().kind, GradientKind::Radial { cx: 0.3, cy: 0.4, radius: 0.5 });

        let s = Style::parse("gradient: conic(45, #ff0000, #00ff00)").unwrap();
        assert_eq!(s.gradient.unwrap().kind, GradientKind::Conic { start_deg: 45.0 });
        assert!(Style::parse("bg: linear(#fff)").is_err());
    }

    #[test]
    fn parse_multi_layer_and_inset_shadows() {
        let s = Style::parse("shadow: 0 2 4 -1 #00000040, 0 12 32 -8 #00000055, inset 0 1 0 #ffffff33").unwrap();
        let list = s.shadows.unwrap();
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].spread, -1.0);
        assert!(!list[0].inset);
        assert_eq!(list[1].blur, 32.0);
        assert!(list[2].inset);
    }

    #[test]
    fn parse_transform_chain_and_origin() {
        let s = Style::parse("transform: translate(10, -4) rotate(30) scale(1.5); transform-origin: center bottom").unwrap();
        let t = s.transform.unwrap();
        let (x, y) = t.apply(0.0, 0.0);
        // translate then rotate then scale: (10,-4) rotated by 30° around the
        // origin, then scaled by 1.5 (which leaves the origin fixed).
        let (ex, ey) = Transform::rotate(30.0).apply(10.0, -4.0);
        assert!((x - ex * 1.5).abs() < 1e-3 && (y - ey * 1.5).abs() < 1e-3);
        assert_eq!(s.transform_origin, Some((0.5, 1.0)));
        let s = Style::parse("transform: matrix(1, 0, 0, 1, 5, 6)").unwrap();
        assert_eq!(s.transform.unwrap().e, 5.0);
        assert!(Style::parse("transform: warp(3)").is_err());
    }

    #[test]
    fn parse_effects_and_transition() {
        let s = Style::parse("blur: 4; backdrop-blur: 18; backdrop-tint: #ffffff22; clip-radius: 10; transition: 240 cubic-bezier(0.2, 0.8, 0.2, 1) 20").unwrap();
        assert_eq!(s.blur, Some(4.0));
        assert_eq!(s.backdrop_blur, Some(18.0));
        assert_eq!(s.backdrop_tint, Some(Color::rgba(255, 255, 255, 0x22)));
        assert_eq!(s.clip_radius, Some(10.0));
        let tr = s.transition.unwrap();
        assert_eq!(tr.duration_ms, 240.0);
        assert_eq!(tr.easing, Easing::CubicBezier(0.2, 0.8, 0.2, 1.0));
        assert_eq!(tr.delay_ms, 20.0);

        let s = Style::parse("transition: 0.3s spring(200, 14, 1)").unwrap();
        let tr = s.transition.unwrap();
        assert_eq!(tr.duration_ms, 300.0);
        assert_eq!(tr.easing, Easing::Spring { stiffness: 200.0, damping: 14.0, mass: 1.0 });
        assert!(Style::parse("transition: fast").is_err());
    }

    #[test]
    fn parse_errors_are_reported() {
        assert!(Style::parse("nope: 1").is_err());
        assert!(Style::parse("bg").is_err());
        assert!(Style::parse("radius: abc").is_err());
        assert!(Style::parse("padding: 1 2 3 4 5").is_err());
        assert!(Style::parse("").unwrap() == Style::new());
    }
}
