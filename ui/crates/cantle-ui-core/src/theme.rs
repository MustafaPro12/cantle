//! Colors, style tokens and the light/dark themes.
//!
//! The default look is deliberately quiet: soft neutral surfaces, hairline
//! borders, one indigo accent, generous spacing and medium-radius corners.
//! Every widget resolves its default style from a [`Theme`]; apps can override
//! any part with a [`Style`] (typed fields, no CSS strings — plan §12.3).

use std::fmt;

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
