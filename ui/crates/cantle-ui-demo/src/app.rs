//! Native window mode (`--app`): open one of the live screens in a real
//! `winit` + `softbuffer` window.
//!
//! This module is compiled only for native targets; the wasm build of the
//! demo library (used by `cantle-ui-web`) does not pull in `winit`.

use cantle_ui::{Theme, Ui};
use cantle_ui_window::{Screen, WindowApp};

use crate::live::{find, LiveInstance};

impl Screen for LiveInstance {
    fn ui(&self) -> &Ui {
        LiveInstance::ui(self)
    }
    fn ui_mut(&mut self) -> &mut Ui {
        LiveInstance::ui_mut(self)
    }
    fn tick(&mut self, dt_ms: f32) -> bool {
        LiveInstance::tick(self, dt_ms)
    }
    fn resize(&mut self, width: f32, height: f32) {
        LiveInstance::resize(self, width, height)
    }
}

pub use crate::live::list_live;

/// Open `screen_id` in a native window and block until it is closed.
///
/// `dark` picks the theme; an unknown id prints the available ids and
/// returns `Err`.
pub fn run(screen_id: &str, dark: bool) -> Result<(), String> {
    let Some(screen) = find(screen_id) else {
        return Err(format!("unknown screen `{screen_id}`\n\navailable screens:\n{}", list_live()));
    };
    let theme = if dark { Theme::dark() } else { Theme::light() };
    let title = format!("Cantle UI — {}", screen.title);
    WindowApp::with_screen(title, screen.width as u32, screen.height as u32, theme, move |theme, w, h| {
        Box::new(LiveInstance::new(screen, theme, w, h))
    })
    .run()
    .map_err(|e| e.to_string())
}
