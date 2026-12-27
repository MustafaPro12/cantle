//! Color and theme resolution for the Cantle UI bridge.
//!
//! Cantle code names colors as hex strings (`"#4f46e5"`), named colors
//! (`"red"`) or theme tokens (`"accent"`, `"surface"`). This module turns
//! those names into concrete [`Color`] values for the active theme.

use cantle_interp::ui::{named_color, parse_theme_spec, ThemeChoice};
use cantle_ui::{Color, Theme, ThemeMode};

/// Looks up a theme token such as `accent` or `surface_alt`.
pub fn theme_token(name: &str, theme: &Theme) -> Option<Color> {
    Some(match name {
        "bg" => theme.bg,
        "surface" => theme.surface,
        "surface_alt" => theme.surface_alt,
        "surface_raised" => theme.surface_raised,
        "border" => theme.border,
        "border_strong" => theme.border_strong,
        "text" => theme.text,
        "text_muted" => theme.text_muted,
        "text_faint" => theme.text_faint,
        "accent" => theme.accent,
        "accent_hover" => theme.accent_hover,
        "accent_pressed" => theme.accent_pressed,
        "accent_soft" => theme.accent_soft,
        "on_accent" => theme.on_accent,
        "success" => theme.success,
        "success_soft" => theme.success_soft,
        "warning" => theme.warning,
        "warning_soft" => theme.warning_soft,
        "danger" => theme.danger,
        "danger_soft" => theme.danger_soft,
        "focus_ring" => theme.focus_ring,
        "shadow" => theme.shadow,
        "scrim" => theme.scrim,
        _ => return None,
    })
}

/// Resolves a color specification: hex, named color or theme token.
///
/// Unknown specifications fall back to the theme's text color; the
/// interpreter rejects them before they reach the bridge.
pub fn resolve_color(spec: &str, theme: &Theme) -> Color {
    if let Some(c) = theme_token(spec, theme) {
        return c;
    }
    if spec == "transparent" {
        return Color::TRANSPARENT;
    }
    if let Some((r, g, b)) = named_color(spec) {
        return Color::rgb(r, g, b);
    }
    Color::hex(spec).unwrap_or(theme.text)
}

/// Builds a [`Theme`] from a specification string.
///
/// Accepted forms: `light`, `dark`, `from_seed:#rrggbb`,
/// `from_seed_light:#rrggbb` and `from_seed_dark:#rrggbb`.
pub fn resolve_theme(spec: &str) -> Theme {
    match parse_theme_spec(spec) {
        Ok(ThemeChoice::Dark) => Theme::dark(),
        Ok(ThemeChoice::FromSeed { color, dark }) => {
            let seed = Color::hex(&color).unwrap_or(Color::rgb(0x4f, 0x46, 0xe5));
            let mode = if dark { ThemeMode::Dark } else { ThemeMode::Light };
            Theme::from_seed_mode(seed, mode)
        }
        Ok(ThemeChoice::Light) | Err(_) => Theme::light(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_hex_named_and_tokens() {
        let theme = Theme::light();
        assert_eq!(resolve_color("#ff0000", &theme), Color::rgb(255, 0, 0));
        assert_eq!(resolve_color("#ff000080", &theme), Color::rgba(255, 0, 0, 128));
        assert_eq!(resolve_color("red", &theme), Color::rgb(0xef, 0x44, 0x44));
        assert_eq!(resolve_color("accent", &theme), theme.accent);
        assert_eq!(resolve_color("surface_raised", &theme), theme.surface_raised);
        assert_eq!(resolve_color("transparent", &theme), Color::TRANSPARENT);
        assert_eq!(resolve_color("no-such-color", &theme), theme.text);
    }

    #[test]
    fn resolves_theme_specs() {
        assert_eq!(resolve_theme("light").bg, Theme::light().bg);
        assert_eq!(resolve_theme("dark").bg, Theme::dark().bg);
        let seeded = resolve_theme("from_seed:#10b981");
        assert_eq!(seeded.mode, ThemeMode::Light);
        let dark_seeded = resolve_theme("from_seed_dark:#10b981");
        assert_eq!(dark_seeded.mode, ThemeMode::Dark);
        // Unparseable specs fall back to the light theme instead of panicking.
        assert_eq!(resolve_theme("bogus").bg, Theme::light().bg);
    }
}
