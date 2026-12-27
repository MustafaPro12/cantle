//! Sign-in screen: a branded accent panel with a decorative canvas next to a
//! validation-aware login form.

use cantle_ui::prelude::*;

use super::caption;

fn feature(theme: &Theme, text_value: &str) -> Element {
    row()
        .gap(10.0)
        .align_items(Align::Center)
        .child(icon("check-circle", 18.0).color(theme.on_accent))
        .child(text(text_value.to_string()).text_style(TextStyle::Body).color(theme.on_accent).font_weight(Weight::Medium))
}

/// Soft decorative shapes drawn behind the accent panel content.
fn decor(theme: &Theme) -> Element {
    let theme = theme.clone();
    canvas(520.0, 800.0, move |g| {
        let w = g.width;
        let h = g.height;
        let light = theme.on_accent;
        // Big soft circles.
        g.circle(w - 40.0, 120.0, 220.0, light.fade(0.06));
        g.circle(w - 40.0, 120.0, 150.0, light.fade(0.05));
        g.circle(30.0, h - 60.0, 190.0, light.fade(0.06));
        g.circle(150.0, h - 10.0, 90.0, light.fade(0.05));
        // Dot grid in the top-left corner.
        for row in 0..5 {
            for col in 0..7 {
                let x = 40.0 + col as f32 * 22.0;
                let y = 190.0 + row as f32 * 22.0;
                g.circle(x, y, 1.6, light.fade(0.16));
            }
        }
        // A subtle sparkline rising across the bottom third.
        let pts: Vec<(f32, f32)> = (0..14)
            .map(|i| {
                let t = i as f32 / 13.0;
                let x = 60.0 + t * (w - 120.0);
                let y = h - 150.0 - (t * t * 0.9 + (i as f32 * 1.7).sin() * 0.05 + 0.05) * 120.0;
                (x, y)
            })
            .collect();
        g.polyline(&pts, light.fade(0.28), 2.0);
        for (i, p) in pts.iter().enumerate() {
            if i % 3 == 2 {
                g.circle(p.0, p.1, 4.0, light.fade(0.45));
            }
        }
    })
}

fn field_label(theme: &Theme, s: &str) -> Element {
    text(s.to_string()).text_style(TextStyle::Label).color(theme.text).font_weight(Weight::Medium)
}

/// The login screen (the form is pre-filled with an invalid password so the
/// error state is visible in the screenshot).
pub fn login(theme: Theme) -> Element {
    let email = signal("alex@cantle.dev".to_string());
    let password = signal("cantle".to_string());
    let remember = signal(true);
    let attempts = signal(0i32);

    let panel_color = match theme.mode {
        ThemeMode::Light => theme.accent,
        ThemeMode::Dark => theme.accent.mix(Color::BLACK, 0.35),
    };
    let panel_theme = Theme { on_accent: Color::WHITE, accent: panel_color, ..theme.clone() };

    let left = stack()
        .width(520.0)
        .fill_height()
        .style(Style::new().background(panel_color))
        .child(decor(&panel_theme))
        .child(
            column()
                .fill_width()
                .fill_height()
                .padding(48.0)
                .gap(18.0)
                .child(
                    row()
                        .gap(10.0)
                        .align_items(Align::Center)
                        .child(
                            stack()
                                .width(36.0)
                                .height(36.0)
                                .align_items(Align::Center)
                                .justify(Justify::Center)
                                .style(Style::new().background(Color::WHITE).radius(11.0))
                                .child(text("C").font_size(19.0).font_weight(Weight::Bold).color(panel_color)),
                        )
                        .child(text("Cantle Cloud").font_size(18.0).font_weight(Weight::Bold).color(Color::WHITE)),
                )
                .child(spacer())
                .child(text("CANTLE UI 0.1").text_style(TextStyle::Overline).color(Color::WHITE.fade(0.8)))
                .child(
                    text("Ship interfaces at the speed of thought.")
                        .font_size(40.0)
                        .font_weight(Weight::Bold)
                        .color(Color::WHITE)
                        .width(420.0)
                        .text_style(TextStyle::Title),
                )
                .child(
                    text("Cantle UI builds reactive interfaces with an arena-backed tree and renders the same design to PNG, SVG and HTML snapshots.")
                        .text_style(TextStyle::Body)
                        .color(Color::WHITE.fade(0.86))
                        .width(400.0),
                )
                .child(
                    column()
                        .gap(10.0)
                        .padding_each(16.0, 0.0, 0.0, 0.0)
                        .child(feature(&panel_theme, "GC-free arena tree with generational ids"))
                        .child(feature(&panel_theme, "Signals with fine-grained dirty tracking"))
                        .child(feature(&panel_theme, "Software, SVG and HTML renderers")),
                )
                .child(spacer())
                .child(
                    row()
                        .gap(8.0)
                        .align_items(Align::Center)
                        .child(text("© 2026 Cantle").text_style(TextStyle::Caption).color(Color::WHITE.fade(0.75)))
                        .child(text("·").color(Color::WHITE.fade(0.6)))
                        .child(text("Rendered by cantle-ui-render").text_style(TextStyle::Caption).color(Color::WHITE.fade(0.75))),
                ),
        );

    let sign_in = {
        let password = password.clone();
        let attempts = attempts.clone();
        move || {
            if password.get().chars().count() < 8 {
                attempts.update(|n| *n += 1);
            } else {
                attempts.set(0);
            }
        }
    };
    let hint = reactive(&attempts, |n| {
        if *n > 0 {
            format!("Still not signed in — the password is too short ({n} attempt{}).", if *n == 1 { "" } else { "s" })
        } else {
            "Protected by Cantle Auth · single sign-on ready".to_string()
        }
    });

    let form = column()
        .width(432.0)
        .gap(16.0)
        .padding(34.0)
        .style(Style::card(&theme))
        .child(
            column()
                .gap(4.0)
                .child(text("Welcome back").text_style(TextStyle::Title).color(theme.text))
                .child(caption(&theme, "Sign in to your Cantle workspace to continue.")),
        )
        .child(
            column()
                .gap(6.0)
                .fill_width()
                .child(field_label(&theme, "Email address"))
                .child(text_input(&email, "you@company.com").icon("mail").fill_width()),
        )
        .child(
            column()
                .gap(6.0)
                .fill_width()
                .child(field_label(&theme, "Password"))
                .child(text_input(&password, "Enter your password").icon("lock").mask(true).error(true).fill_width())
                .child(
                    row()
                        .gap(6.0)
                        .align_items(Align::Center)
                        .child(icon("alert-circle", 14.0).color(theme.danger))
                        .child(text("Password must be at least 8 characters.").text_style(TextStyle::Caption).color(theme.danger).font_weight(Weight::Medium)),
                ),
        )
        .child(
            row()
                .fill_width()
                .align_items(Align::Center)
                .child(checkbox(&remember, "Remember me for 30 days"))
                .child(spacer())
                .child(text("Forgot password?").text_style(TextStyle::Label).color(theme.accent).font_weight(Weight::Medium)),
        )
        .child(button("Sign in").variant(ButtonVariant::Primary).button_size(ButtonSize::Large).fill_width().icon("arrow-right").on_click(sign_in))
        .child(
            row()
                .fill_width()
                .gap(12.0)
                .align_items(Align::Center)
                .child(divider().grow(1.0))
                .child(text("or continue with").text_style(TextStyle::Caption).color(theme.text_faint))
                .child(divider().grow(1.0)),
        )
        .child(
            row()
                .fill_width()
                .gap(10.0)
                .child(button("Google").variant(ButtonVariant::Secondary).icon("globe").grow(1.0))
                .child(button("GitHub").variant(ButtonVariant::Secondary).icon("code").grow(1.0)),
        )
        .child(
            row()
                .fill_width()
                .gap(6.0)
                .align_items(Align::Center)
                .justify(Justify::Center)
                .child(caption(&theme, "New to Cantle?"))
                .child(text("Create an account").text_style(TextStyle::Label).color(theme.accent).font_weight(Weight::Medium)),
        );

    let right = column()
        .grow(1.0)
        .fill_height()
        .align_items(Align::Center)
        .justify(Justify::Center)
        .gap(16.0)
        .padding(32.0)
        .style(Style::new().background(theme.bg))
        .child(form)
        .child(
            row()
                .gap(8.0)
                .align_items(Align::Center)
                .child(icon("shield-check", 14.0).color(theme.text_faint))
                .child(text(hint).text_style(TextStyle::Caption).color(theme.text_faint)),
        );

    row()
        .fill_width()
        .fill_height()
        .style(Style::new().background(theme.bg))
        .child(left)
        .child(right)
}
