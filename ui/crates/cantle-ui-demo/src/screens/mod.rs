//! The demo screens: each is a pure function `Theme -> Element` that builds
//! a complete UI tree. The same functions feed the screenshot renderer, the
//! web demo and the tests.

pub mod analytics;
pub mod aurora;
pub mod counter;
pub mod dashboard;
pub mod effects;
pub mod gallery;
pub mod kitchen_sink;
pub mod login;
pub mod overlays;
pub mod tasks;
pub mod virtual_list;

use cantle_ui::prelude::*;

/// One screenshot / web-demo entry.
pub struct ScreenSpec {
    /// Output file stem, e.g. `dashboard-light`.
    pub file: &'static str,
    /// Human-readable title for captions and web tabs.
    pub title: &'static str,
    /// Logical width.
    pub width: f32,
    /// Logical height.
    pub height: f32,
    /// Device pixel ratio (2.0 = HiDPI).
    pub scale: f32,
    pub theme: ThemeMode,
    pub build: fn(Theme) -> Element,
}

type Build = fn(Theme) -> Element;

const GALLERY_H: f32 = 2420.0;

fn light_screens() -> Vec<ScreenSpec> {
    let theme = ThemeMode::Light;
    vec![
        ScreenSpec { file: "counter-light", title: "Counter · light", width: 1200.0, height: 800.0, scale: 1.0, theme, build: counter::counter as Build },
        ScreenSpec { file: "tasks-light", title: "Task board · light", width: 1200.0, height: 800.0, scale: 1.0, theme, build: tasks::tasks },
        ScreenSpec { file: "dashboard-light", title: "Dashboard · light", width: 1200.0, height: 800.0, scale: 1.0, theme, build: dashboard::dashboard },
        ScreenSpec { file: "login-light", title: "Sign in · light", width: 1200.0, height: 800.0, scale: 1.0, theme, build: login::login },
        ScreenSpec { file: "gallery-light", title: "Widget gallery · light", width: 1200.0, height: GALLERY_H, scale: 1.0, theme, build: gallery::gallery },
        ScreenSpec { file: "overlays-light", title: "Overlays · light", width: 1200.0, height: 800.0, scale: 1.0, theme, build: overlays::overlays },
        ScreenSpec { file: "effects-light", title: "Paint effects · light", width: 1200.0, height: 800.0, scale: 1.0, theme, build: effects::effects },
        ScreenSpec { file: "analytics-light", title: "Analytics · light", width: 1200.0, height: 800.0, scale: 1.0, theme, build: analytics::analytics },
        ScreenSpec { file: "kitchen-sink-light", title: "Kitchen sink · light", width: 1200.0, height: 800.0, scale: 1.0, theme, build: kitchen_sink::kitchen_sink },
        ScreenSpec { file: "virtual-light", title: "Virtual list · light", width: 1200.0, height: 800.0, scale: 1.0, theme, build: virtual_list::virtual_screen },
        ScreenSpec { file: "dashboard@2x", title: "Dashboard · 2x HiDPI", width: 1200.0, height: 800.0, scale: 2.0, theme, build: dashboard::dashboard },
    ]
}

fn dark_screens() -> Vec<ScreenSpec> {
    let theme = ThemeMode::Dark;
    vec![
        ScreenSpec { file: "counter-dark", title: "Counter · dark", width: 1200.0, height: 800.0, scale: 1.0, theme, build: counter::counter },
        ScreenSpec { file: "tasks-dark", title: "Task board · dark", width: 1200.0, height: 800.0, scale: 1.0, theme, build: tasks::tasks },
        ScreenSpec { file: "dashboard-dark", title: "Dashboard · dark", width: 1200.0, height: 800.0, scale: 1.0, theme, build: dashboard::dashboard },
        ScreenSpec { file: "login-dark", title: "Sign in · dark", width: 1200.0, height: 800.0, scale: 1.0, theme, build: login::login },
        ScreenSpec { file: "gallery-dark", title: "Widget gallery · dark", width: 1200.0, height: GALLERY_H, scale: 1.0, theme, build: gallery::gallery },
        ScreenSpec { file: "overlays-dark", title: "Overlays · dark", width: 1200.0, height: 800.0, scale: 1.0, theme, build: overlays::overlays },
        ScreenSpec { file: "effects-dark", title: "Paint effects · dark", width: 1200.0, height: 800.0, scale: 1.0, theme, build: effects::effects },
        ScreenSpec { file: "analytics-dark", title: "Analytics · dark", width: 1200.0, height: 800.0, scale: 1.0, theme, build: analytics::analytics },
        ScreenSpec { file: "kitchen-sink-dark", title: "Kitchen sink · dark", width: 1200.0, height: 800.0, scale: 1.0, theme, build: kitchen_sink::kitchen_sink },
        ScreenSpec { file: "virtual-dark", title: "Virtual list · dark", width: 1200.0, height: 800.0, scale: 1.0, theme, build: virtual_list::virtual_screen },
    ]
}

/// Every screen in every theme (light first, then dark, then the 2x variant).
pub fn all_screens() -> Vec<ScreenSpec> {
    let mut v = light_screens();
    v.extend(dark_screens());
    v
}

/// Build a `Ui` with the font-accurate measurer and the given tree mounted.
pub fn build_ui(theme: Theme, width: f32, height: f32, tree: Element) -> Ui {
    let mut ui = Ui::new(theme, width, height);
    ui.set_measure(std::rc::Rc::new(FontdueMeasure::new()));
    ui.mount(tree);
    ui
}

// ---------------------------------------------------------------------------
// Shared building blocks
// ---------------------------------------------------------------------------

/// Small uppercase section label.
pub fn overline(theme: &Theme, s: impl Into<String>) -> Element {
    text(s.into()).text_style(TextStyle::Overline).color(theme.accent)
}

/// Muted caption.
pub fn caption(theme: &Theme, s: impl Into<String>) -> Element {
    text(s.into()).text_style(TextStyle::Caption).color(theme.text_muted)
}

/// A raised card surface with custom padding and gap.
pub fn panel(theme: &Theme, padding: f32, gap: f32) -> Element {
    column().gap(gap).padding(padding).style(Style::card(theme))
}

/// Round accent chip with a bold letter, used as the brand mark.
pub fn brand_mark(theme: &Theme, size: f32) -> Element {
    stack()
        .width(size)
        .height(size)
        .align_items(Align::Center)
        .justify(Justify::Center)
        .style(Style::new().background(theme.accent).radius(size * 0.3).shadow(Shadow::new(10.0, 4.0, 0.28).with_color(theme.accent)))
        .child(text("C").font_size(size * 0.5).font_weight(Weight::Bold).color(theme.on_accent))
}

/// A badge with an explicit tone.
pub fn chip(label: impl Into<String>, tone: Tone) -> Element {
    badge(label.into()).tone(tone)
}
