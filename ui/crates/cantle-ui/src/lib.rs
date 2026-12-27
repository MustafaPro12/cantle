//! # cantle-ui
//!
//! The facade crate: one dependency gives you the whole toolkit.
//!
//! ```
//! use cantle_ui::prelude::*;
//!
//! let count = signal(0i32);
//! let label = reactive(&count, |n| format!("Count: {n}"));
//! let inc = count.clone();
//! let tree = column()
//!     .gap(8.0)
//!     .padding(16.0)
//!     .child(text(label).text_style(TextStyle::Heading))
//!     .child(button("+1").variant(ButtonVariant::Primary).on_click(move || inc.update(|n| *n += 1)));
//!
//! let mut ui = Ui::new(Theme::light(), 400.0, 300.0);
//! ui.set_measure(std::rc::Rc::new(FontdueMeasure::new()));
//! ui.mount(tree);
//! let commands = ui.frame();
//! let out = std::env::temp_dir().join("cantle-ui-doctest-counter.png");
//! save_frame(&commands, 400.0, 300.0, 1.0, &out).expect("PNG written");
//! let _ = std::fs::remove_file(&out);
//! ```
//!
//! * [`cantle_ui_core`] — arena tree, signals, layout, events, theme, paint.
//! * [`cantle_ui_render`] — software rasterizer (PNG), SVG and HTML backends
//!   with embedded Roboto fonts.

pub use cantle_ui_core::*;
pub use cantle_ui_render::*;

/// Everything a Cantle UI app usually needs, in one `use`.
pub mod prelude {
    pub use crate::{
        a11y_html, base64_encode, batch, computed, effect, encode_png, render, render_html,
        render_svg, save_frame, save_png, signal, with_fonts, Canvas, FontdueMeasure, Fonts,
        GlyphRun, HtmlOptions, RasterStats, Surface, TextLayout, TILE,
    };
    pub use cantle_ui_core::*;
}
