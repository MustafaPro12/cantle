//! Native window backend: shows a Cantle `std.ui` app in a real window.
//!
//! The window loop lives in `cantle-ui-window`; this module only adapts a
//! Cantle app to its [`Screen`] trait. Each frame the screen asks the
//! [`UiRuntime`] to rebuild the element tree when the Cantle scene is dirty
//! (a signal changed, a callback ran, `ui.mount` was called) and advances the
//! engine's animations.

use std::cell::RefCell;
use std::rc::Rc;

use cantle_interp::ui::{self as scene, Handle};
use cantle_interp::Interpreter;
use cantle_ui::prelude::*;
use cantle_ui_window::{Screen, WindowApp};

use crate::UiRuntime;

/// A [`Screen`] that renders one Cantle app.
struct WindowScreen {
    rt: UiRuntime,
}

impl Screen for WindowScreen {
    fn ui(&self) -> &Ui {
        &self.rt.ui
    }

    fn ui_mut(&mut self) -> &mut Ui {
        &mut self.rt.ui
    }

    fn tick(&mut self, dt_ms: f32) -> bool {
        let rebuilt = self.rt.sync();
        let animating = self.rt.ui.tick(dt_ms);
        rebuilt || animating
    }

    fn resize(&mut self, width: f32, height: f32) {
        let (w, h) = (width.max(1.0), height.max(1.0));
        self.rt.ui.resize(w, h);
        self.rt.set_size(w, h);
    }
}

/// Opens a native window for the Cantle app `app` and runs it until the user
/// closes the window.
///
/// The title, size and theme come from the app (`ui.window_title`,
/// `ui.size`, `ui.theme`); when the Cantle program calls `ui.run(app)` the
/// window shows the latest mounted tree and keeps reacting to input by
/// rebuilding it after every callback.
///
/// Returns an error when no window can be opened (for example on a machine
/// without a display server); the caller can then fall back to
/// `--screenshot`.
pub fn run_window(interp: Rc<RefCell<Interpreter>>, app: Handle) -> Result<(), String> {
    let theme_spec = scene::app_theme(app).unwrap_or_else(|| "light".to_string());
    let theme = crate::color::resolve_theme(&theme_spec);
    let (width, height) = scene::app_size(app).unwrap_or((800.0, 600.0));
    let title = scene::app_title(app).filter(|t| !t.trim().is_empty()).unwrap_or_else(|| "Cantle UI".to_string());
    let w = width.max(1.0).round() as u32;
    let h = height.max(1.0).round() as u32;
    WindowApp::with_screen(title, w, h, theme, move |_theme, sw, sh| {
        let rt = UiRuntime::new(app, Some(interp.clone())).unwrap_or_else(|e| {
            eprintln!("error: {e}");
            std::process::exit(1);
        });
        let mut screen = WindowScreen { rt };
        if (sw - w as f32).abs() > 0.5 || (sh - h as f32).abs() > 0.5 {
            screen.resize(sw, sh);
        }
        Box::new(screen) as Box<dyn Screen>
    })
    .run()
    .map_err(|e| e.to_string())
}
