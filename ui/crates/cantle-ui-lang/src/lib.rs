//! # cantle-ui-lang
//!
//! The bridge between the Cantle language (`std.ui`) and Cantle UI.
//!
//! A Cantle program describes its interface with `std.ui` calls; the
//! interpreter keeps that description in a small scene graph. This crate
//! turns a scene snapshot into real `cantle-ui` elements and renders them:
//!
//! * [`install`] registers the PNG / SVG / HTML renderers behind
//!   `ui.screenshot`, `ui.export_svg` and `ui.export_html` inside Cantle code.
//! * [`UiRuntime`] owns a live [`Ui`] for one Cantle app: it rebuilds the tree
//!   whenever a signal or callback marks the app dirty and dispatches input
//!   events, which makes headless interaction tests possible.
//! * [`run_window`] opens a native window (`winit` + `softbuffer`) that shows
//!   the Cantle interface and feeds input back into the interpreter.
//!
//! ```no_run
//! use std::cell::RefCell;
//! use std::rc::Rc;
//! use cantle_interp::Interpreter;
//! use cantle_ui_lang::{install, run_window};
//! # fn demo(interp: Rc<RefCell<Interpreter>>, app: i64) {
//! install();
//! run_window(interp, app).expect("window closed");
//! # }
//! ```

mod build;
pub mod color;
mod window;

use std::cell::RefCell;
use std::rc::Rc;

use cantle_interp::ui::{self as scene, Handle, SceneSnapshot};
use cantle_interp::Interpreter;
use cantle_ui::prelude::*;

pub use build::{build, report_error, Adapter, Adapters};
pub use color::{resolve_color, resolve_theme, theme_token};
pub use window::run_window;

/// Registers the PNG / SVG / HTML renderers used by `ui.screenshot`,
/// `ui.export_svg` and `ui.export_html`. Safe to call more than once.
pub fn install() {
    let _ = scene::install_backend(scene::Backend {
        render_png: backend_png,
        render_svg: backend_svg,
        render_html: backend_html,
    });
}

/// Renders a snapshot headlessly and returns the render commands.
fn render_static(snap: &SceneSnapshot) -> (Vec<RenderCommand>, Theme) {
    let theme = resolve_theme(&snap.theme);
    let mut ui = Ui::new(theme.clone(), snap.width.max(1.0), snap.height.max(1.0));
    ui.set_measure(Rc::new(FontdueMeasure::new()));
    let mut adapters = Adapters::default();
    ui.mount(build(snap, &theme, &mut adapters, None));
    (ui.frame(), theme)
}

fn backend_png(snap: &SceneSnapshot, path: &str, scale: f32) -> Result<(), String> {
    let (cmds, _) = render_static(snap);
    save_frame(&cmds, snap.width, snap.height, scale, path)
        .map_err(|e| format!("cannot write `{path}`: {e}"))
}

fn backend_svg(snap: &SceneSnapshot, path: &str) -> Result<(), String> {
    let (cmds, _) = render_static(snap);
    let svg = render_svg(&cmds, snap.width, snap.height);
    std::fs::write(path, svg).map_err(|e| format!("cannot write `{path}`: {e}"))
}

fn backend_html(snap: &SceneSnapshot, path: &str) -> Result<(), String> {
    let (cmds, theme) = render_static(snap);
    let title = if snap.title.trim().is_empty() { "Cantle UI" } else { snap.title.as_str() };
    let opts = HtmlOptions::new(title, &theme);
    let html = render_html(&cmds, snap.width, snap.height, &opts);
    std::fs::write(path, html).map_err(|e| format!("cannot write `{path}`: {e}"))
}

/// Renders a Cantle app to a PNG file at `scale` (1.0 = one pixel per logical pixel).
pub fn screenshot_png(app: Handle, path: &str, scale: f32) -> Result<(), String> {
    let snap = scene::snapshot(app)?;
    backend_png(&snap, path, scale)
}

/// Renders a Cantle app to an SVG file.
pub fn export_svg(app: Handle, path: &str) -> Result<(), String> {
    let snap = scene::snapshot(app)?;
    backend_svg(&snap, path)
}

/// Renders a Cantle app to a standalone HTML file.
pub fn export_html(app: Handle, path: &str) -> Result<(), String> {
    let snap = scene::snapshot(app)?;
    backend_html(&snap, path)
}

/// A live, headless UI engine bound to one Cantle app.
///
/// The runtime rebuilds the element tree whenever the Cantle scene is marked
/// dirty (a signal changed, a callback ran, `ui.mount` was called) and
/// reconciles it into the [`Ui`], so widget state survives rebuilds.
pub struct UiRuntime {
    /// The underlying Cantle UI engine.
    pub ui: Ui,
    /// The Cantle app handle this runtime renders.
    pub app: Handle,
    /// Resolved theme of the app.
    pub theme: Theme,
    /// Interpreter used to run Cantle callbacks (`None` for static renders).
    interp: Option<Rc<RefCell<Interpreter>>>,
    adapters: Adapters,
    width: f32,
    height: f32,
    /// Theme spec the current `theme` was resolved from (detects `ui.theme`
    /// calls made after the runtime was created).
    theme_spec: String,
    /// Set once the window has been resized by the user; from then on the
    /// runtime keeps the window size instead of the app's own `ui.size`.
    user_resized: bool,
}

impl UiRuntime {
    /// Creates a runtime for `app`, mounting its current tree.
    pub fn new(app: Handle, interp: Option<Rc<RefCell<Interpreter>>>) -> Result<UiRuntime, String> {
        let snap = scene::snapshot(app)?;
        let theme = resolve_theme(&snap.theme);
        let mut ui = Ui::new(theme.clone(), snap.width.max(1.0), snap.height.max(1.0));
        ui.set_measure(Rc::new(FontdueMeasure::new()));
        let mut adapters = Adapters::default();
        let tree = build(&snap, &theme, &mut adapters, interp.clone());
        ui.mount(tree);
        scene::take_dirty(app);
        Ok(UiRuntime {
            ui,
            app,
            theme,
            interp,
            adapters,
            width: snap.width,
            height: snap.height,
            theme_spec: snap.theme.clone(),
            user_resized: false,
        })
    }

    /// Rebuilds the element tree when the scene is dirty. Returns `true` when
    /// a rebuild happened.
    pub fn sync(&mut self) -> bool {
        if !scene::take_dirty(self.app) {
            return false;
        }
        let Ok(snap) = scene::snapshot(self.app) else {
            return false;
        };
        if !self.user_resized
            && ((snap.width - self.width).abs() > 0.01 || (snap.height - self.height).abs() > 0.01)
        {
            self.width = snap.width;
            self.height = snap.height;
            self.ui.resize(self.width.max(1.0), self.height.max(1.0));
        }
        if snap.theme != self.theme_spec {
            self.theme_spec = snap.theme.clone();
            self.theme = resolve_theme(&snap.theme);
            self.ui.set_theme(self.theme.clone());
        }
        let tree = build(&snap, &self.theme, &mut self.adapters, self.interp.clone());
        self.ui.update(tree);
        true
    }

    /// Logical size of the rendered surface.
    pub fn size(&self) -> (f32, f32) {
        (self.width, self.height)
    }

    /// Resizes the surface (for example when the window is resized). After
    /// this the runtime keeps this size even if the app asked for another.
    pub fn set_size(&mut self, width: f32, height: f32) {
        self.width = width.max(1.0);
        self.height = height.max(1.0);
        self.user_resized = true;
    }

    /// Number of live adapter signals.
    pub fn adapter_count(&self) -> usize {
        self.adapters.len()
    }

    /// Sends one input event to the engine and rebuilds if a callback marked
    /// the scene dirty.
    pub fn dispatch(&mut self, event: Event) {
        let _ = self.ui.dispatch(event);
        self.sync();
    }

    /// Clicks the center of the element with the given `.id(...)`.
    /// Returns `false` when no such element is laid out.
    pub fn click_id(&mut self, id: &str) -> bool {
        let Some(handle) = scene::node_by_id(self.app, id) else {
            return false;
        };
        let Some(node) = self.ui.find_by_key(&handle.to_string()) else {
            return false;
        };
        let Some(rect) = self.ui.rect_of(node) else {
            return false;
        };
        let (x, y) = (rect.x + rect.w * 0.5, rect.y + rect.h * 0.5);
        for ev in Event::click_events(x, y) {
            self.dispatch(ev);
        }
        true
    }

    /// Returns the laid-out rectangle of the element with the given `.id(...)`.
    pub fn rect_id(&mut self, id: &str) -> Option<Rect> {
        self.sync();
        let handle = scene::node_by_id(self.app, id)?;
        let node = self.ui.find_by_key(&handle.to_string())?;
        self.ui.rect_of(node)
    }

    /// Produces the render commands of the current frame.
    pub fn frame(&mut self) -> Vec<RenderCommand> {
        self.sync();
        self.ui.frame()
    }

    /// Writes the current frame to a PNG file.
    pub fn save_png(&mut self, path: &str, scale: f32) -> Result<(), String> {
        let cmds = self.frame();
        save_frame(&cmds, self.width, self.height, scale, path)
            .map_err(|e| format!("cannot write `{path}`: {e}"))
    }

    /// Renders the current frame as SVG markup.
    pub fn svg(&mut self) -> String {
        let cmds = self.frame();
        render_svg(&cmds, self.width, self.height)
    }

    /// Renders the current frame as a standalone HTML document.
    pub fn html(&mut self) -> String {
        let title = scene::app_title(self.app).unwrap_or_default();
        let title = if title.trim().is_empty() { "Cantle UI".to_string() } else { title };
        let cmds = self.frame();
        let opts = HtmlOptions::new(&title, &self.theme);
        render_html(&cmds, self.width, self.height, &opts)
    }

    /// Renders the current frame as an SVG or HTML file depending on the
    /// extension of `path` (`.svg` or `.html`).
    pub fn save_vector(&mut self, path: &str) -> Result<(), String> {
        let lower = path.to_ascii_lowercase();
        if lower.ends_with(".svg") {
            let svg = self.svg();
            std::fs::write(path, svg).map_err(|e| format!("cannot write `{path}`: {e}"))
        } else if lower.ends_with(".html") || lower.ends_with(".htm") {
            let html = self.html();
            std::fs::write(path, html).map_err(|e| format!("cannot write `{path}`: {e}"))
        } else {
            Err(format!("cannot tell the format of `{path}`; use a .svg or .html extension"))
        }
    }

    /// All text currently visible in the engine (useful for assertions).
    pub fn all_text(&self) -> String {
        self.ui.all_text()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_specs_resolve_to_real_themes() {
        assert_eq!(resolve_theme("light").bg, Theme::light().bg);
        assert_eq!(resolve_theme("dark").bg, Theme::dark().bg);
        assert_eq!(resolve_theme("from_seed:#4f46e5").mode, ThemeMode::Light);
    }
}
