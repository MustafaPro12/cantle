//! Colors, style tokens and the light/dark themes.
//!
//! The default look is deliberately quiet: soft neutral surfaces, hairline
//! borders, one indigo accent, generous spacing and medium-radius corners.
//! Every widget resolves its default style from a [`Theme`]; apps can override
//! any part with a [`Style`] (typed fields, no CSS strings — plan §12.3).

use std::fmt;
use crate::animation::{Animatable, Transition};
use crate::render_cmd::{BoxShadow, Gradient, GradientKind, GradientStop, Transform};

/// 8-bit sRGB color with straight (non-premultiplied) alpha.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const TRANSPARENT: Color = Color { r: 0, g: 0, b: 0, a: 0 };
    pub const WHITE: Color = Color { r: 255, g: 255, b: 255, a: 255 };
    pub const BLACK: Color = Color { r: 0, g: 0, b: 0, a: 255 };

    /// Opaque color from RGB components.
    pub const fn rgb(r: u8, g: u8, b: u8) -> Color {
        Color { r, g, b, a: 255 }
    }

    /// Color from RGBA components.
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color {
        Color { r, g, b, a }
    }

    /// Parse `#RRGGBB` or `#RRGGBBAA` (the leading `#` is optional).
    /// Returns `None` on malformed input.
    pub fn hex(s: &str) -> Option<Color> {
        let h = s.strip_prefix('#').unwrap_or(s);
        let byte = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
        match h.len() {
            6 => Some(Color::rgb(byte(0)?, byte(2)?, byte(4)?)),
            8 => Some(Color::rgba(byte(0)?, byte(2)?, byte(4)?, byte(6)?)),
            _ => None,
        }
    }

    /// Same color with a new alpha.
    pub const fn with_alpha(self, a: u8) -> Color {
        Color { a, ..self }
    }

    /// Same color with alpha scaled by `factor` in `0.0..=1.0`.
    pub fn fade(self, factor: f32) -> Color {
        let f = factor.clamp(0.0, 1.0);
        Color { a: (self.a as f32 * f).round() as u8, ..self }
    }

    /// Linear blend: `t = 0` gives `self`, `t = 1` gives `other`.
    pub fn mix(self, other: Color, t: f32) -> Color {
        let t = t.clamp(0.0, 1.0);
        let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        Color { r: m(self.r, other.r), g: m(self.g, other.g), b: m(self.b, other.b), a: m(self.a, other.a) }
    }

    /// Perceived luminance in `0.0..=1.0` (Rec. 709 weights).
    /// WCAG 2.x relative luminance (0 = black, 1 = white).
    pub fn luminance(self) -> f32 {
        fn lin(c: u8) -> f32 {
            let c = c as f32 / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * lin(self.r) + 0.7152 * lin(self.g) + 0.0722 * lin(self.b)
    }

    /// CSS `#rrggbb` or `rgba(...)` string.
    pub fn css(self) -> String {
        if self.a == 255 {
            format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
        } else {
            format!("rgba({},{},{},{:.3})", self.r, self.g, self.b, self.a as f32 / 255.0)
        }
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.css())
    }
}

/// Font weight (Roboto ships Regular/Medium/Bold).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Weight {
    Regular,
    Medium,
    Bold,
}

impl Weight {
    pub fn numeric(self) -> u16 {
        match self {
            Weight::Regular => 400,
            Weight::Medium => 500,
            Weight::Bold => 700,
        }
    }
}

/// Semantic text roles (the Rust counterpart of `style: .heading` etc.).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TextStyle {
    Display,
    Title,
    Heading,
    Subheading,
    Body,
    Label,
    Caption,
    Overline,
}

impl TextStyle {
    /// (font size, weight, line height multiplier) for this role.
    pub fn metrics(self) -> (f32, Weight, f32) {
        match self {
            TextStyle::Display => (34.0, Weight::Bold, 1.15),
            TextStyle::Title => (26.0, Weight::Bold, 1.2),
            TextStyle::Heading => (19.0, Weight::Medium, 1.3),
            TextStyle::Subheading => (16.0, Weight::Medium, 1.35),
            TextStyle::Body => (14.5, Weight::Regular, 1.45),
            TextStyle::Label => (13.5, Weight::Medium, 1.3),
            TextStyle::Caption => (12.0, Weight::Regular, 1.35),
            TextStyle::Overline => (11.0, Weight::Bold, 1.3),
        }
    }
}

/// Theme mode.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ThemeMode {
    Light,
    Dark,
}

/// Convert RGB to HSL: hue in degrees `0..360`, saturation and lightness in
/// `0..=1`.
pub fn rgb_to_hsl(c: Color) -> (f32, f32, f32) {
    let r = c.r as f32 / 255.0;
    let g = c.g as f32 / 255.0;
    let b = c.b as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) * 0.5;
    let d = max - min;
    if d < 1e-6 {
        return (0.0, 0.0, l);
    }
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let h = if max == r {
        ((g - b) / d + if g < b { 6.0 } else { 0.0 }) * 60.0
    } else if max == g {
        ((b - r) / d + 2.0) * 60.0
    } else {
        ((r - g) / d + 4.0) * 60.0
    };
    (h.rem_euclid(360.0), s.clamp(0.0, 1.0), l.clamp(0.0, 1.0))
}

/// Convert HSL (`h` degrees, `s`/`l` in `0..=1`) back to sRGB.
pub fn hsl_to_rgb(h: f32, s: f32, l: f32) -> Color {
    let h = h.rem_euclid(360.0);
    let s = s.clamp(0.0, 1.0);
    let l = l.clamp(0.0, 1.0);
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = h / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r1, g1, b1) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c * 0.5;
    let to = |v: f32| (v + m).clamp(0.0, 1.0).mul_add(255.0, 0.5) as u8;
    Color { r: to(r1), g: to(g1), b: to(b1), a: 255 }
}

/// A 11-step color ramp (`50, 100, 200, …, 900, 950`) like a design-system
/// palette. Shades are derived in HSL space from one seed color so every hue
/// stays perceptually consistent.
#[derive(Clone, Debug, PartialEq)]
pub struct Ramp {
    pub shades: [Color; 11],
}

impl Ramp {
    /// Step numbers matching [`Ramp::shades`].
    pub const STEPS: [u16; 11] = [50, 100, 200, 300, 400, 500, 600, 700, 800, 900, 950];
    const LIGHTNESS: [f32; 11] = [0.965, 0.93, 0.86, 0.77, 0.67, 0.575, 0.49, 0.41, 0.33, 0.25, 0.15];

    /// Build a ramp from a seed color (its hue and saturation drive the ramp).
    pub fn from_seed(seed: Color) -> Ramp {
        let (h, s, l) = rgb_to_hsl(seed);
        // Greys keep their neutral character; saturated seeds get a boost so
        // the mid shades stay vivid.
        let sat = if s < 0.08 { s } else { (s * 1.08).clamp(0.0, 0.95) };
        let mut shades = [seed; 11];
        for (i, step) in Self::LIGHTNESS.iter().enumerate() {
            let target = *step;
            // Keep some of the seed's own lightness bias for the middle step.
            let lightness = if i == 5 { (target + l) * 0.5 } else { target };
            let sat_here = if i <= 1 {
                sat * 0.72
            } else if i >= 9 {
                sat * 0.82
            } else {
                sat
            };
            shades[i] = hsl_to_rgb(h, sat_here, lightness);
        }
        Ramp { shades }
    }

    /// Nearest shade for a design-token step (`50`, `100`, …, `950`).
    pub fn shade(&self, step: u16) -> Color {
        let mut best = 0;
        let mut best_d = u16::MAX;
        for (i, s) in Self::STEPS.iter().enumerate() {
            let d = s.abs_diff(step);
            if d < best_d {
                best_d = d;
                best = i;
            }
        }
        self.shades[best]
    }

    /// Shade by index `0..=10` (clamped).
    pub fn get(&self, index: usize) -> Color {
        self.shades[index.min(self.shades.len() - 1)]
    }
}

/// A full color palette: primary and secondary brand ramps plus semantic and
/// neutral ramps.
#[derive(Clone, Debug, PartialEq)]
pub struct Palette {
    pub primary: Ramp,
    pub secondary: Ramp,
    pub success: Ramp,
    pub warning: Ramp,
    pub danger: Ramp,
    pub neutral: Ramp,
}

impl Palette {
    /// Generate a complete palette from one seed color.
    pub fn from_seed(seed: Color) -> Palette {
        let (h, s, l) = rgb_to_hsl(seed);
        let secondary_hue = h + 148.0;
        let secondary_seed = hsl_to_rgb(secondary_hue, s.clamp(0.45, 0.85), l.clamp(0.35, 0.65));
        Palette {
            primary: Ramp::from_seed(seed),
            secondary: Ramp::from_seed(secondary_seed),
            success: Ramp::from_seed(Color::rgb(0x16, 0xA3, 0x4A)),
            warning: Ramp::from_seed(Color::rgb(0xD9, 0x77, 0x06)),
            danger: Ramp::from_seed(Color::rgb(0xDC, 0x26, 0x26)),
            neutral: Ramp::from_seed(Color::rgb(0x64, 0x74, 0x8B)),
        }
    }
}

/// Spacing density preset. Multiplies the spacing scale and sizes controls.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Density {
    /// Tight spacing for data-dense tools.
    Compact,
    /// The default balanced density.
    #[default]
    Comfortable,
    /// Roomier spacing for touch and marketing surfaces.
    Spacious,
}

impl Density {
    /// Multiplier applied to the theme's spacing scale.
    pub fn factor(self) -> f32 {
        match self {
            Density::Compact => 0.8,
            Density::Comfortable => 1.0,
            Density::Spacious => 1.2,
        }
    }
    /// Default height of buttons and inputs in logical pixels.
    pub fn control_height(self) -> f32 {
        match self {
            Density::Compact => 30.0,
            Density::Comfortable => 36.0,
            Density::Spacious => 42.0,
        }
    }
    /// Row height of list items and table rows.
    pub fn row_height(self) -> f32 {
        match self {
            Density::Compact => 30.0,
            Density::Comfortable => 38.0,
            Density::Spacious => 46.0,
        }
    }
}

/// Elevation presets resolved to layered shadows from a theme.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Elevation {
    Xs,
    Sm,
    Md,
    Lg,
    Xl,
}

/// A complete set of design tokens.
#[derive(Clone, Debug)]
pub struct Theme {
    pub mode: ThemeMode,

    // Surfaces
    pub bg: Color,
    pub surface: Color,
    pub surface_alt: Color,
    pub surface_raised: Color,
    pub border: Color,
    pub border_strong: Color,

    // Text
    pub text: Color,
    pub text_muted: Color,
    pub text_faint: Color,

    // Accent
    pub accent: Color,
    pub accent_hover: Color,
    pub accent_pressed: Color,
    pub accent_soft: Color,
    pub on_accent: Color,

    // Status
    pub success: Color,
    pub success_soft: Color,
    pub warning: Color,
    pub warning_soft: Color,
    pub danger: Color,
    pub danger_soft: Color,
    pub focus_ring: Color,
    pub shadow: Color,
    pub scrim: Color,

    // Radii
    pub radius_sm: f32,
    pub radius_md: f32,
    pub radius_lg: f32,
    pub radius_xl: f32,
    pub radius_pill: f32,

    // Spacing scale
    pub space_xs: f32,
    pub space_sm: f32,
    pub space_md: f32,
    pub space_lg: f32,
    pub space_xl: f32,
    pub space_xxl: f32,

    // Type scale
    pub font_caption: f32,
    pub font_small: f32,
    pub font_body: f32,
    pub font_label: f32,
    pub font_h3: f32,
    pub font_h2: f32,
    pub font_h1: f32,
    pub font_display: f32,

    /// Full generated color palette (primary/secondary/semantic/neutral ramps).
    pub palette: Palette,
    /// Spacing density preset.
    pub density: Density,
    /// Global animation speed multiplier (`1.0` = normal, `0.0` = instant).
    pub motion_scale: f32,
    /// Per-component style overrides keyed by widget name (`"Button"`,
    /// `"Card"`, …). Applied by the paint pass on top of widget defaults.
    pub components: Vec<(String, Style)>,
}

impl Theme {
    /// Light theme: warm-neutral greys, white cards, indigo accent.
    pub fn light() -> Theme {
        Theme {
            mode: ThemeMode::Light,
            bg: Color::rgb(0xF3, 0xF4, 0xF7),
            surface: Color::rgb(0xFF, 0xFF, 0xFF),
            surface_alt: Color::rgb(0xF0, 0xF2, 0xF6),
            surface_raised: Color::rgb(0xFF, 0xFF, 0xFF),
            border: Color::rgb(0xE1, 0xE4, 0xEB),
            border_strong: Color::rgb(0xC9, 0xCE, 0xD9),
            text: Color::rgb(0x12, 0x14, 0x1A),
            text_muted: Color::rgb(0x5B, 0x62, 0x72),
            text_faint: Color::rgb(0x8A, 0x91, 0xA2),
            accent: Color::rgb(0x4F, 0x46, 0xE5),
            accent_hover: Color::rgb(0x43, 0x38, 0xCA),
            accent_pressed: Color::rgb(0x37, 0x30, 0xA3),
            accent_soft: Color::rgb(0xEC, 0xEE, 0xFD),
            on_accent: Color::rgb(0xFF, 0xFF, 0xFF),
            success: Color::rgb(0x15, 0x8A, 0x4A),
            success_soft: Color::rgb(0xE3, 0xF5, 0xEA),
            warning: Color::rgb(0xB4, 0x5D, 0x09),
            warning_soft: Color::rgb(0xFD, 0xF0, 0xDD),
            danger: Color::rgb(0xD1, 0x2A, 0x2A),
            danger_soft: Color::rgb(0xFC, 0xE8, 0xE8),
            focus_ring: Color::rgb(0x81, 0x8C, 0xF8),
            shadow: Color::rgba(0x0F, 0x17, 0x2A, 0x1F),
            scrim: Color::rgba(0x0F, 0x17, 0x2A, 0x73),
            radius_sm: 6.0,
            radius_md: 10.0,
            radius_lg: 14.0,
            radius_xl: 20.0,
            radius_pill: 999.0,
            space_xs: 4.0,
            space_sm: 8.0,
            space_md: 12.0,
            space_lg: 16.0,
            space_xl: 24.0,
            space_xxl: 32.0,
            font_caption: 12.0,
            font_small: 13.0,
            font_body: 14.5,
            font_label: 13.5,
            font_h3: 18.0,
            font_h2: 22.0,
            font_h1: 28.0,
            font_display: 34.0,
            palette: Palette::from_seed(Color::rgb(0x4F, 0x46, 0xE5)),
            density: Density::Comfortable,
            motion_scale: 1.0,
            components: Vec::new(),
        }
    }

    /// Dark theme: deep blue-black surfaces, lifted cards, brighter indigo.
    pub fn dark() -> Theme {
        Theme {
            mode: ThemeMode::Dark,
            bg: Color::rgb(0x0B, 0x0D, 0x12),
            surface: Color::rgb(0x14, 0x17, 0x1F),
            surface_alt: Color::rgb(0x1B, 0x1F, 0x2A),
            surface_raised: Color::rgb(0x1F, 0x24, 0x31),
            border: Color::rgb(0x27, 0x2D, 0x3B),
            border_strong: Color::rgb(0x3A, 0x42, 0x55),
            text: Color::rgb(0xEE, 0xF1, 0xF7),
            text_muted: Color::rgb(0x9C, 0xA5, 0xB8),
            text_faint: Color::rgb(0x6E, 0x77, 0x8C),
            accent: Color::rgb(0x63, 0x66, 0xF1),
            accent_hover: Color::rgb(0x7B, 0x7E, 0xF7),
            accent_pressed: Color::rgb(0x4F, 0x52, 0xE0),
            accent_soft: Color::rgb(0x20, 0x24, 0x45),
            on_accent: Color::rgb(0xFF, 0xFF, 0xFF),
            success: Color::rgb(0x34, 0xD3, 0x99),
            success_soft: Color::rgb(0x10, 0x2A, 0x21),
            warning: Color::rgb(0xFB, 0xBF, 0x24),
            warning_soft: Color::rgb(0x2E, 0x25, 0x10),
            danger: Color::rgb(0xF8, 0x71, 0x71),
            danger_soft: Color::rgb(0x33, 0x1A, 0x1C),
            focus_ring: Color::rgb(0xA5, 0xB4, 0xFC),
            shadow: Color::rgba(0x00, 0x00, 0x00, 0x66),
            scrim: Color::rgba(0x02, 0x04, 0x0A, 0x9E),
            radius_sm: 6.0,
            radius_md: 10.0,
            radius_lg: 14.0,
            radius_xl: 20.0,
            radius_pill: 999.0,
            space_xs: 4.0,
            space_sm: 8.0,
            space_md: 12.0,
            space_lg: 16.0,
            space_xl: 24.0,
            space_xxl: 32.0,
            font_caption: 12.0,
            font_small: 13.0,
            font_body: 14.5,
            font_label: 13.5,
            font_h3: 18.0,
            font_h2: 22.0,
            font_h1: 28.0,
            font_display: 34.0,
            palette: Palette::from_seed(Color::rgb(0x63, 0x66, 0xF1)),
            density: Density::Comfortable,
            motion_scale: 1.0,
            components: Vec::new(),
        }
    }

    /// Pick a theme by mode.
    pub fn by_mode(mode: ThemeMode) -> Theme {
        match mode {
            ThemeMode::Light => Theme::light(),
            ThemeMode::Dark => Theme::dark(),
        }
    }

    /// The theme for the opposite mode (used by theme toggles).
    pub fn flipped(&self) -> Theme {
        match self.mode {
            ThemeMode::Light => Theme::dark(),
            ThemeMode::Dark => Theme::light(),
        }
    }

    /// Resolve a text role to `(size, weight, line_height)`.
    pub fn text_metrics(&self, style: TextStyle) -> (f32, Weight, f32) {
        style.metrics()
    }

    /// Standard card shadow.
    pub fn card_shadow(&self) -> Shadow {
        match self.mode {
            ThemeMode::Light => Shadow { x: 0.0, y: 2.0, blur: 14.0, color: Color::rgba(0x0F, 0x17, 0x2A, 0x14) },
            ThemeMode::Dark => Shadow { x: 0.0, y: 2.0, blur: 16.0, color: Color::rgba(0x00, 0x00, 0x00, 0x40) },
        }
    }

    /// Build a theme around a custom seed color in the light palette family.
    /// The accent, soft tints, focus ring and full `palette` ramps are derived
    /// from the seed while surfaces and text stay neutral and readable.
    pub fn from_seed(seed: Color) -> Theme {
        Theme::from_seed_mode(seed, ThemeMode::Light)
    }

    /// Like [`Theme::from_seed`], choosing the surface family explicitly.
    pub fn from_seed_mode(seed: Color, mode: ThemeMode) -> Theme {
        let mut theme = Theme::by_mode(mode);
        let palette = Palette::from_seed(seed);
        let accent = match mode {
            ThemeMode::Light => palette.primary.shade(600),
            ThemeMode::Dark => palette.primary.shade(400),
        };
        theme.accent = accent;
        theme.accent_hover = match mode {
            ThemeMode::Light => palette.primary.shade(700),
            ThemeMode::Dark => palette.primary.shade(300),
        };
        theme.accent_pressed = match mode {
            ThemeMode::Light => palette.primary.shade(800),
            ThemeMode::Dark => palette.primary.shade(500),
        };
        theme.accent_soft = match mode {
            ThemeMode::Light => palette.primary.shade(50),
            ThemeMode::Dark => theme.surface.mix(palette.primary.shade(600), 0.28),
        };
        theme.focus_ring = match mode {
            ThemeMode::Light => palette.primary.shade(400),
            ThemeMode::Dark => palette.primary.shade(300),
        };
        // Pick the on-accent ink by contrast so custom seeds stay legible.
        let light_ink = Color::rgb(0x0B, 0x0D, 0x12);
        let dark_ink = Color::WHITE;
        let contrast = |a: Color, b: Color| {
            let (la, lb) = (a.luminance(), b.luminance());
            (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
        };
        theme.on_accent = if contrast(accent, dark_ink) >= contrast(accent, light_ink) { dark_ink } else { light_ink };
        // Tint the status colors from the generated ramps so the whole theme
        // shares one color system.
        theme.success = match mode {
            ThemeMode::Light => palette.success.shade(600),
            ThemeMode::Dark => palette.success.shade(400),
        };
        theme.warning = match mode {
            ThemeMode::Light => palette.warning.shade(600),
            ThemeMode::Dark => palette.warning.shade(400),
        };
        theme.danger = match mode {
            ThemeMode::Light => palette.danger.shade(600),
            ThemeMode::Dark => palette.danger.shade(400),
        };
        theme.palette = palette;
        theme
    }

    /// Layered shadows for an elevation preset, tinted with the theme's shadow
    /// color. Lower layers are tighter/darker, upper layers are softer.
    pub fn elevation(&self, level: Elevation) -> Vec<BoxShadow> {
        let base = self.shadow;
        let mk = |x: f32, y: f32, blur: f32, spread: f32, alpha: f32| {
            BoxShadow::new(x, y, blur, spread, base.with_alpha((base.a as f32 * alpha).round().clamp(0.0, 255.0) as u8))
        };
        match level {
            Elevation::Xs => vec![mk(0.0, 1.0, 2.0, 0.0, 0.7)],
            Elevation::Sm => vec![mk(0.0, 1.0, 3.0, 0.0, 0.7), mk(0.0, 1.0, 2.0, -1.0, 0.5)],
            Elevation::Md => vec![mk(0.0, 2.0, 4.0, -1.0, 0.65), mk(0.0, 4.0, 8.0, -2.0, 0.45)],
            Elevation::Lg => vec![mk(0.0, 4.0, 8.0, -2.0, 0.55), mk(0.0, 12.0, 24.0, -4.0, 0.4)],
            Elevation::Xl => vec![mk(0.0, 8.0, 16.0, -4.0, 0.5), mk(0.0, 24.0, 48.0, -8.0, 0.38)],
        }
    }

    /// A colored glow shadow around `color` (used for focus halos and hero
    /// accents).
    pub fn glow(&self, color: Color, blur: f32) -> BoxShadow {
        BoxShadow::new(0.0, 0.0, blur, 0.0, color.fade(0.55))
    }

    /// Multi-layer version of [`Theme::card_shadow`]: a soft ambient shadow
    /// plus a hairline contact shadow and a subtle inset top highlight.
    pub fn card_shadows(&self) -> Vec<BoxShadow> {
        let ambient = BoxShadow::from_shadow(self.card_shadow());
        let contact = BoxShadow::new(0.0, 1.0, 2.0, 0.0, self.shadow.with_alpha(self.shadow.a.min(40)));
        let highlight = BoxShadow::inner(0.0, 1.0, 0.0, 0.0, Color::rgba(255, 255, 255, if self.mode == ThemeMode::Light { 200 } else { 16 }));
        vec![ambient, contact, highlight]
    }

    /// Spacing value scaled by the current [`Density`].
    pub fn space(&self, base: f32) -> f32 {
        base * self.density.factor()
    }

    /// Look up a per-component style override (e.g. `"Button"`).
    pub fn component(&self, name: &str) -> Option<&Style> {
        self.components.iter().find(|(n, _)| n == name).map(|(_, s)| s)
    }

    /// Set (or replace) the style override for a component.
    pub fn with_component(mut self, name: &str, style: Style) -> Theme {
        if let Some(entry) = self.components.iter_mut().find(|(n, _)| n == name) {
            entry.1 = style;
        } else {
            self.components.push((name.to_string(), style));
        }
        self
    }

    /// Change the spacing density, rescaling the spacing scale.
    pub fn with_density(mut self, density: Density) -> Theme {
        let old = self.density.factor();
        let new = density.factor();
        if (old - new).abs() > 1e-6 && old > 0.0 {
            let ratio = new / old;
            self.space_xs *= ratio;
            self.space_sm *= ratio;
            self.space_md *= ratio;
            self.space_lg *= ratio;
            self.space_xl *= ratio;
            self.space_xxl *= ratio;
        }
        self.density = density;
        self
    }

    /// Change the global motion speed multiplier.
    pub fn with_motion_scale(mut self, scale: f32) -> Theme {
        self.motion_scale = scale.max(0.0);
        self
    }
}

/// Soft drop shadow.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Shadow {
    pub x: f32,
    pub y: f32,
    /// Blur radius in logical pixels (the falloff distance).
    pub blur: f32,
    pub color: Color,
}

impl Shadow {
    pub fn new(blur: f32, y: f32, alpha: f32) -> Shadow {
        Shadow { x: 0.0, y, blur, color: Color::rgba(0x0F, 0x17, 0x2A, (alpha.clamp(0.0, 1.0) * 255.0) as u8) }
    }

    pub fn offset(mut self, x: f32, y: f32) -> Shadow {
        self.x = x;
        self.y = y;
        self
    }

    pub fn with_color(mut self, color: Color) -> Shadow {
        self.color = color;
        self
    }
}

/// A border stroke.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Border {
    pub width: f32,
    pub color: Color,
}

impl Border {
    pub fn new(width: f32, color: Color) -> Border {
        Border { width, color }
    }
}

/// A typed style override. `None` fields fall back to the widget/theme default.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Style {
    pub background: Option<Color>,
    pub foreground: Option<Color>,
    pub border: Option<Border>,
    pub radius: Option<f32>,
    pub shadow: Option<Shadow>,
    pub padding: Option<crate::layout::EdgeInsets>,
    pub font_size: Option<f32>,
    pub font_weight: Option<Weight>,
    pub opacity: Option<f32>,
    /// Gradient background painted instead of (or over) `background`.
    pub gradient: Option<Gradient>,
    /// Layered drop/inset shadows with spread. Replaces the single `shadow`.
    pub shadows: Option<Vec<BoxShadow>>,
    /// Affine transform applied to the node's whole subtree around
    /// `transform_origin` (hit-testing follows the transform).
    pub transform: Option<Transform>,
    /// Transform origin as fractions of the node box (`0.5, 0.5` = center).
    pub transform_origin: Option<(f32, f32)>,
    /// Clip children to a rounded rectangle with this corner radius.
    pub clip_radius: Option<f32>,
    /// Gaussian blur applied to the node's own subtree.
    pub blur: Option<f32>,
    /// Frosted-glass blur of everything behind the node.
    pub backdrop_blur: Option<f32>,
    /// Tint painted over a backdrop blur.
    pub backdrop_tint: Option<Color>,
    /// Animate style changes of this node with the given transition.
    pub transition: Option<Transition>,
}

impl Style {
    pub fn new() -> Style {
        Style::default()
    }

    pub fn background(mut self, c: Color) -> Style {
        self.background = Some(c);
        self
    }
    pub fn foreground(mut self, c: Color) -> Style {
        self.foreground = Some(c);
        self
    }
    pub fn border(mut self, width: f32, color: Color) -> Style {
        self.border = Some(Border { width, color });
        self
    }
    pub fn radius(mut self, r: f32) -> Style {
        self.radius = Some(r);
        self
    }
    pub fn shadow(mut self, s: Shadow) -> Style {
        self.shadow = Some(s);
        self
    }
    pub fn padding(mut self, p: crate::layout::EdgeInsets) -> Style {
        self.padding = Some(p);
        self
    }
    pub fn font_size(mut self, size: f32) -> Style {
        self.font_size = Some(size);
        self
    }
    pub fn font_weight(mut self, w: Weight) -> Style {
        self.font_weight = Some(w);
        self
    }
    pub fn opacity(mut self, o: f32) -> Style {
        self.opacity = Some(o);
        self
    }
    pub fn gradient(mut self, g: Gradient) -> Style {
        self.gradient = Some(g);
        self
    }
    /// Shorthand for a two-stop linear gradient (`angle_deg`, CSS convention).
    pub fn gradient_linear(mut self, angle_deg: f32, from: Color, to: Color) -> Style {
        self.gradient = Some(Gradient::linear(angle_deg, from, to));
        self
    }
    /// Multi-stop linear gradient.
    pub fn gradient_stops(mut self, angle_deg: f32, stops: Vec<GradientStop>) -> Style {
        self.gradient = Some(Gradient::linear_stops(angle_deg, stops));
        self
    }
    /// Multi-stop radial gradient.
    pub fn gradient_radial(mut self, cx: f32, cy: f32, radius: f32, stops: Vec<GradientStop>) -> Style {
        self.gradient = Some(Gradient::radial_stops(cx, cy, radius, stops));
        self
    }
    /// Multi-stop conic gradient.
    pub fn gradient_conic(mut self, start_deg: f32, stops: Vec<GradientStop>) -> Style {
        self.gradient = Some(Gradient::new(GradientKind::Conic { start_deg }, stops));
        self
    }
    pub fn shadows(mut self, shadows: Vec<BoxShadow>) -> Style {
        self.shadows = Some(shadows);
        self
    }
    /// Append one more shadow to the layered shadow list.
    pub fn shadow_layer(mut self, shadow: BoxShadow) -> Style {
        self.shadows.get_or_insert_with(Vec::new).push(shadow);
        self
    }
    pub fn transform(mut self, t: Transform) -> Style {
        self.transform = Some(t);
        self
    }
    pub fn rotate(mut self, deg: f32) -> Style {
        self.transform = Some(Transform::rotate(deg));
        self
    }
    pub fn scale(mut self, factor: f32) -> Style {
        self.transform = Some(Transform::scale(factor, factor));
        self
    }
    pub fn translate(mut self, x: f32, y: f32) -> Style {
        self.transform = Some(Transform::translate(x, y));
        self
    }
    pub fn transform_origin(mut self, x: f32, y: f32) -> Style {
        self.transform_origin = Some((x, y));
        self
    }
    pub fn clip_radius(mut self, r: f32) -> Style {
        self.clip_radius = Some(r);
        self
    }
    pub fn blur(mut self, radius: f32) -> Style {
        self.blur = Some(radius);
        self
    }
    pub fn backdrop_blur(mut self, radius: f32) -> Style {
        self.backdrop_blur = Some(radius);
        self
    }
    pub fn backdrop_tint(mut self, c: Color) -> Style {
        self.backdrop_tint = Some(c);
        self
    }
    /// Frosted glass: backdrop blur plus tint.
    pub fn glass(mut self, blur: f32, tint: Color) -> Style {
        self.backdrop_blur = Some(blur);
        self.backdrop_tint = Some(tint);
        self
    }
    pub fn transition(mut self, t: Transition) -> Style {
        self.transition = Some(t);
        self
    }
    /// Convenience: transition with a duration (ms) and easing.
    pub fn transition_ms(mut self, duration_ms: f32, easing: crate::animation::Easing) -> Style {
        self.transition = Some(Transition::new(duration_ms).easing(easing));
        self
    }

    /// Layer `over` on top of `self`: fields set in `over` win.
    pub fn merge(&self, over: &Style) -> Style {
        Style {
            background: over.background.or(self.background),
            foreground: over.foreground.or(self.foreground),
            border: over.border.or(self.border),
            radius: over.radius.or(self.radius),
            shadow: over.shadow.or(self.shadow),
            padding: over.padding.or(self.padding),
            font_size: over.font_size.or(self.font_size),
            font_weight: over.font_weight.or(self.font_weight),
            opacity: over.opacity.or(self.opacity),
            gradient: over.gradient.clone().or_else(|| self.gradient.clone()),
            shadows: over.shadows.clone().or_else(|| self.shadows.clone()),
            transform: over.transform.or(self.transform),
            transform_origin: over.transform_origin.or(self.transform_origin),
            clip_radius: over.clip_radius.or(self.clip_radius),
            blur: over.blur.or(self.blur),
            backdrop_blur: over.backdrop_blur.or(self.backdrop_blur),
            backdrop_tint: over.backdrop_tint.or(self.backdrop_tint),
            transition: over.transition.or(self.transition),
        }
    }

    /// Do the painted fields of two styles differ (ignoring `transition`)?
    /// Used to decide whether a node needs a style transition and a repaint.
    pub fn visually_differs(&self, other: &Style) -> bool {
        self.background != other.background
            || self.foreground != other.foreground
            || self.border != other.border
            || self.radius != other.radius
            || self.shadow != other.shadow
            || self.opacity != other.opacity
            || self.gradient != other.gradient
            || self.shadows != other.shadows
            || self.transform != other.transform
            || self.transform_origin != other.transform_origin
            || self.clip_radius != other.clip_radius
            || self.blur != other.blur
            || self.backdrop_blur != other.backdrop_blur
            || self.backdrop_tint != other.backdrop_tint
    }

    /// Interpolate the animated fields between two styles at `t` (`0..=1`).
    /// Non-interpolable fields (shadows, gradient shape) switch at the end.
    pub fn interpolate(from: &Style, to: &Style, t: f32) -> Style {
        let t = t.clamp(0.0, 1.0);
        let done = t >= 1.0;
        let mix_opt = |a: Option<Color>, b: Option<Color>| match (a, b) {
            (Some(a), Some(b)) => Some(a.mix(b, t)),
            (None, Some(b)) => Some(b.fade(t)),
            (Some(a), None) => Some(a.fade(1.0 - t)),
            (None, None) => None,
        };
        let mix_f = |a: Option<f32>, b: Option<f32>| match (a, b) {
            (Some(a), Some(b)) => Some(a + (b - a) * t),
            (None, Some(b)) => Some(b * t),
            (Some(a), None) => Some(a * (1.0 - t)),
            (None, None) => None,
        };
        let border = match (from.border, to.border) {
            (Some(a), Some(b)) => Some(Border::new(a.width + (b.width - a.width) * t, a.color.mix(b.color, t))),
            (None, Some(b)) => Some(Border::new(b.width, b.color.fade(t))),
            (Some(a), None) => Some(Border::new(a.width, a.color.fade(1.0 - t))),
            (None, None) => None,
        };
        let transform = match (from.transform, to.transform) {
            (Some(a), Some(b)) => Some(a.lerp(&b, t)),
            (None, Some(b)) => Some(Transform::identity().lerp(&b, t)),
            (Some(a), None) => Some(a.lerp(&Transform::identity(), t)),
            (None, None) => None,
        };
        let gradient = match (&from.gradient, &to.gradient) {
            (Some(a), Some(b)) if done => Some(b.clone()),
            (Some(a), Some(b)) if std::mem::discriminant(&a.kind) == std::mem::discriminant(&b.kind) && a.stops.len() == b.stops.len() => {
                let stops = a
                    .stops
                    .iter()
                    .zip(b.stops.iter())
                    .map(|(x, y)| GradientStop::new(x.offset + (y.offset - x.offset) * t, x.color.mix(y.color, t)))
                    .collect();
                Some(Gradient { kind: b.kind, stops })
            }
            (Some(a), Some(b)) => Some(if t < 0.5 { a.clone() } else { b.clone() }),
            (None, Some(b)) => Some(if done { b.clone() } else { Gradient { kind: b.kind, stops: b.stops.iter().map(|s| GradientStop::new(s.offset, s.color.fade(t))).collect() } }),
            (Some(a), None) => Some(if done { a.clone() } else { Gradient { kind: a.kind, stops: a.stops.iter().map(|s| GradientStop::new(s.offset, s.color.fade(1.0 - t))).collect() } }),
            (None, None) => None,
        };
        Style {
            background: mix_opt(from.background, to.background),
            foreground: mix_opt(from.foreground, to.foreground),
            border,
            radius: mix_f(from.radius, to.radius),
            shadow: to.shadow.or(from.shadow),
            padding: to.padding.or(from.padding),
            font_size: to.font_size.or(from.font_size),
            font_weight: to.font_weight.or(from.font_weight),
            opacity: mix_f(from.opacity, to.opacity),
            gradient,
            shadows: if done { to.shadows.clone() } else if t < 0.5 { from.shadows.clone() } else { to.shadows.clone() },
            transform,
            transform_origin: to.transform_origin.or(from.transform_origin),
            clip_radius: mix_f(from.clip_radius, to.clip_radius),
            blur: mix_f(from.blur, to.blur),
            backdrop_blur: mix_f(from.backdrop_blur, to.backdrop_blur),
            backdrop_tint: mix_opt(from.backdrop_tint, to.backdrop_tint),
            transition: to.transition.or(from.transition),
        }
    }

    // --- Named tokens (the Rust mirror of `style: .card` in Cantle) ---------

    /// `.card`: raised surface with hairline border and soft shadow.
    pub fn card(theme: &Theme) -> Style {
        Style {
            background: Some(theme.surface),
            border: Some(Border::new(1.0, theme.border)),
            radius: Some(theme.radius_lg),
            shadow: Some(theme.card_shadow()),
            ..Style::default()
        }
    }

    /// `.panel`: flat surface, no shadow.
    pub fn panel(theme: &Theme) -> Style {
        Style {
            background: Some(theme.surface),
            border: Some(Border::new(1.0, theme.border)),
            radius: Some(theme.radius_md),
            ..Style::default()
        }
    }

    /// `.muted`: recessed neutral panel.
    pub fn muted(theme: &Theme) -> Style {
        Style {
            background: Some(theme.surface_alt),
            radius: Some(theme.radius_md),
            ..Style::default()
        }
    }

    /// `.accent`: soft accent tinted panel.
    pub fn accent_soft(theme: &Theme) -> Style {
        Style {
            background: Some(theme.accent_soft),
            radius: Some(theme.radius_md),
            ..Style::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_parsing() {
        assert_eq!(Color::hex("#4F46E5"), Some(Color::rgb(0x4F, 0x46, 0xE5)));
        assert_eq!(Color::hex("4F46E5"), Some(Color::rgb(0x4F, 0x46, 0xE5)));
        assert_eq!(Color::hex("#11223344"), Some(Color::rgba(0x11, 0x22, 0x33, 0x44)));
        assert_eq!(Color::hex("#12345"), None);
        assert_eq!(Color::hex("zzzzzz"), None);
    }

    #[test]
    fn mix_and_fade() {
        let a = Color::rgb(0, 0, 0);
        let b = Color::rgb(100, 200, 255);
        assert_eq!(a.mix(b, 0.0), a);
        assert_eq!(a.mix(b, 1.0), b);
        assert_eq!(a.mix(b, 0.5), Color::rgb(50, 100, 128));
        assert_eq!(Color::rgba(10, 20, 30, 200).fade(0.5).a, 100);
        assert_eq!(Color::rgba(10, 20, 30, 200).fade(2.0).a, 200);
    }

    #[test]
    fn css_string() {
        assert_eq!(Color::rgb(0x4F, 0x46, 0xE5).css(), "#4f46e5");
        assert_eq!(Color::rgba(0, 0, 0, 128).css(), "rgba(0,0,0,0.502)");
    }

    #[test]
    fn light_and_dark_themes_have_contrast() {
        let light = Theme::light();
        assert!(light.text.luminance() < 0.15);
        assert!(light.surface.luminance() > 0.9);
        let dark = Theme::dark();
        assert!(dark.text.luminance() > 0.8);
        assert!(dark.surface.luminance() < 0.15);
        // Accent must be readable against on_accent text.
        for theme in [&light, &dark] {
            let (hi, lo) = {
                let (a, b) = (theme.accent.luminance(), theme.on_accent.luminance());
                if a > b { (a, b) } else { (b, a) }
            };
            let contrast = (hi + 0.05) / (lo + 0.05);
            assert!(contrast >= 3.0, "accent contrast {contrast}");
        }
        assert_eq!(Theme::by_mode(ThemeMode::Dark).mode, ThemeMode::Dark);
        assert_eq!(light.flipped().mode, ThemeMode::Dark);
    }

    #[test]
    fn style_merge_prefers_override() {
        let theme = Theme::light();
        let base = Style::card(&theme);
        let over = Style::new().radius(4.0).foreground(theme.accent);
        let merged = base.merge(&over);
        assert_eq!(merged.radius, Some(4.0));
        assert_eq!(merged.foreground, Some(theme.accent));
        assert_eq!(merged.background, base.background);
    }
}
