//! Live screens: the demo screens wrapped in a host-agnostic runtime that
//! both native window backends (`cantle-ui-window`) and the web runtime
//! (`cantle-ui-web`) drive.
//!
//! A [`LiveInstance`] owns the mounted [`Ui`], its font measure and, for
//! animated screens, the phase signal that the canvas reads. Hosts only need
//! to translate platform input into [`cantle_ui_core::Event`]s, call
//! [`LiveInstance::tick`] with the elapsed milliseconds, and blit the damage
//! reported by [`LiveInstance::frame_into`].

use std::rc::Rc;

use cantle_ui::prelude::*;

use crate::screens::{analytics, aurora, counter, dashboard, effects, kitchen_sink, login, overlays, tasks, virtual_list};

/// Registry entry for a screen that can run live in a window or a browser.
#[derive(Clone, Copy)]
pub struct LiveScreen {
    /// Stable identifier used by `--app <id>`, the web tab strip and the URL hash.
    pub id: &'static str,
    /// Human-readable title.
    pub title: &'static str,
    /// One-line description shown next to the canvas.
    pub blurb: &'static str,
    /// Logical width in CSS pixels.
    pub width: f32,
    /// Logical height in CSS pixels.
    pub height: f32,
    /// True when the screen needs a ticking driver (the aurora canvas).
    pub animated: bool,
    /// Tree builder for the screen's theme.
    pub build: fn(Theme) -> Element,
}

/// Every screen that runs live. The order is the order of the web tab strip
/// and of `--app --list`.
pub const LIVE_SCREENS: &[LiveScreen] = &[
    LiveScreen {
        id: "counter",
        title: "Counter",
        blurb: "Signals, buttons and a reactive readout — click the buttons.",
        width: 1200.0,
        height: 800.0,
        animated: false,
        build: counter::counter,
    },
    LiveScreen {
        id: "tasks",
        title: "Tasks",
        blurb: "Checkboxes, filters and progress — toggle a few tasks.",
        width: 1200.0,
        height: 800.0,
        animated: false,
        build: tasks::tasks,
    },
    LiveScreen {
        id: "dashboard",
        title: "Dashboard",
        blurb: "Cards, charts and sparklines built from the same primitives.",
        width: 1200.0,
        height: 800.0,
        animated: false,
        build: dashboard::dashboard,
    },
    LiveScreen {
        id: "aurora",
        title: "Aurora",
        blurb: "An animated light field ticked at display rate, repainting only its own tiles.",
        width: 1200.0,
        height: 800.0,
        animated: true,
        build: aurora::aurora,
    },
    LiveScreen {
        id: "effects",
        title: "Effects",
        blurb: "Gradients, shadows, blur, glass and clip effects.",
        width: 1200.0,
        height: 800.0,
        animated: false,
        build: effects::effects,
    },
    LiveScreen {
        id: "kitchen-sink",
        title: "Kitchen sink",
        blurb: "Inputs, selects, overlays and every widget in one place.",
        width: 1200.0,
        height: 800.0,
        animated: false,
        build: kitchen_sink::kitchen_sink,
    },
    LiveScreen {
        id: "virtual",
        title: "Virtual list",
        blurb: "100,000 rows, only the visible ones are laid out and painted — scroll it.",
        width: 1200.0,
        height: 800.0,
        animated: false,
        build: virtual_list::virtual_screen,
    },
    LiveScreen {
        id: "analytics",
        title: "Analytics",
        blurb: "Dense tables, tabs and charts.",
        width: 1200.0,
        height: 800.0,
        animated: false,
        build: analytics::analytics,
    },
    LiveScreen {
        id: "login",
        title: "Sign in",
        blurb: "A focused form: text fields, validation states and a primary action.",
        width: 1200.0,
        height: 800.0,
        animated: false,
        build: login::login,
    },
    LiveScreen {
        id: "overlays",
        title: "Overlays",
        blurb: "Popovers, dropdowns and dialogs.",
        width: 1200.0,
        height: 800.0,
        animated: false,
        build: overlays::overlays,
    },
];

/// Look a live screen up by id.
pub fn find(id: &str) -> Option<&'static LiveScreen> {
    LIVE_SCREENS.iter().find(|s| s.id == id)
}

/// The default screen (`counter`), used when no id is given.
pub fn default_screen() -> &'static LiveScreen {
    &LIVE_SCREENS[0]
}

/// Duration of the aurora driver, in milliseconds (16 minutes — long enough
/// that the linear progress never saturates, and the phase wraps at 3600 s).
const AURORA_DRIVER_MS: f32 = 1.0e9;

/// A mounted screen ready to receive events and produce frames.
pub struct LiveInstance {
    screen: &'static LiveScreen,
    ui: Ui,
    phase: Option<Signal<f32>>,
    theme: Theme,
    width: f32,
    height: f32,
}

impl LiveInstance {
    /// Mount `screen` for `theme` at the logical size `width × height`.
    pub fn new(screen: &'static LiveScreen, theme: Theme, width: f32, height: f32) -> LiveInstance {
        let mut ui = Ui::new(theme.clone(), width, height);
        ui.set_measure(Rc::new(FontdueMeasure::new()));
        let phase = if screen.animated {
            let (tree, phase) = aurora::aurora_with_phase(theme.clone());
            ui.mount(tree);
            let p = phase.clone();
            // One long linear driver: `t` is normalised progress, so the phase
            // is elapsed seconds within the hour. The closure always returns
            // `true`, which keeps `ui.is_animating()` true for as long as the
            // host keeps ticking.
            ui.animate(AURORA_DRIVER_MS, 0.0, Easing::Linear, move |t| {
                p.set((t * (AURORA_DRIVER_MS / 1000.0)) % 3600.0);
                true
            });
            Some(phase)
        } else {
            ui.mount((screen.build)(theme.clone()));
            None
        };
        LiveInstance { screen, ui, phase, theme, width, height }
    }

    /// The registry entry this instance was built from.
    pub fn screen(&self) -> &'static LiveScreen {
        self.screen
    }

    /// Shared access to the engine (for stats, focus, a11y dumps…).
    pub fn ui(&self) -> &Ui {
        &self.ui
    }

    /// Mutable access to the engine (input, events, scrolling…).
    pub fn ui_mut(&mut self) -> &mut Ui {
        &mut self.ui
    }

    /// The theme currently mounted.
    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    /// True when the mounted theme is the dark one.
    pub fn is_dark(&self) -> bool {
        self.theme.mode == ThemeMode::Dark
    }

    /// Logical size of the mounted UI.
    pub fn size(&self) -> (f32, f32) {
        (self.width, self.height)
    }

    /// True while the engine reports active animations (the host should keep
    /// ticking at display rate).
    pub fn is_animating(&self) -> bool {
        self.ui.is_animating()
    }

    /// Advance animations by `dt_ms` milliseconds.
    ///
    /// Returns true when a frame should be produced: either the engine
    /// reported changes (timers, transitions, reactive updates) or an
    /// animated canvas needs its node repainted for the new phase.
    pub fn tick(&mut self, dt_ms: f32) -> bool {
        let mut changed = self.ui.tick(dt_ms);
        if self.phase.is_some() {
            if let Some(id) = self.ui.find_by_key(aurora::CANVAS_KEY) {
                self.ui.invalidate_node(id);
                changed = true;
            }
        }
        changed
    }

    /// Resize the logical viewport. The fixed-width screens keep their layout;
    /// fill-width containers stretch to the new width.
    pub fn resize(&mut self, width: f32, height: f32) {
        self.width = width.max(1.0);
        self.height = height.max(1.0);
        self.ui.resize(self.width, self.height);
    }

    /// Rebuild the screen for another theme. Widget state starts fresh, which
    /// is the documented way to switch themes (styles are baked at mount).
    pub fn set_theme(&mut self, theme: Theme) {
        *self = LiveInstance::new(self.screen, theme, self.width, self.height);
    }

    /// Produce a frame of render commands when anything changed.
    ///
    /// Returns false when the UI is idle and nothing changed; the caller can
    /// skip rasterising and go back to sleep.
    pub fn frame_into(&mut self, out: &mut Vec<RenderCommand>) -> bool {
        self.ui.frame_into(out)
    }
}

impl From<&'static LiveScreen> for LiveInstance {
    fn from(screen: &'static LiveScreen) -> LiveInstance {
        LiveInstance::new(screen, Theme::dark(), screen.width, screen.height)
    }
}

/// Live screen ids, one per line (`--list-live`, the web demo's tab strip).
pub fn list_live() -> String {
    let mut out = String::new();
    for s in LIVE_SCREENS.iter() {
        out.push_str(&format!(
            "{:<14} {:<28} {}x{} {}\n",
            s.id,
            s.title,
            s.width,
            s.height,
            if s.animated { "animated" } else { "" }
        ));
    }
    out
}
