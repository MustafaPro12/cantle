//! # cantle-ui-render
//!
//! Backends that turn a [`cantle_ui_core::RenderCommand`] display list into
//! pixels or markup:
//!
//! * [`raster`] — a deterministic CPU software rasterizer (anti-aliased SDF
//!   shapes, smooth shadows, fontdue glyphs) that writes RGBA PNGs via the
//!   pure-Rust `png` crate. No GPU, no system libraries, no window server.
//! * [`svg`] — a standalone SVG snapshot of the same display list.
//! * [`html`] — a self-contained HTML page: inline SVG, embedded Roboto
//!   `@font-face` rules and a screen-reader copy of the semantic tree.
//! * [`font`] — embedded Roboto Regular/Medium/Bold and [`FontdueMeasure`],
//!   the font-accurate [`cantle_ui_core::TextMeasure`] used by layout.

pub mod font;
pub mod html;
pub mod raster;
pub mod raster_fx;
pub mod svg;

pub use font::{with_fonts, FontdueMeasure, Fonts, Glyph, GlyphRun, TextLayout};
pub use html::{a11y_html, base64_encode, render_html, HtmlOptions};
pub use raster::{encode_png, render, save_png, Canvas, RasterStats, Surface, TILE};
pub use svg::{render_svg, xml_escape};

/// Rasterize `commands` at `scale` and write an RGBA PNG to `path`.
pub fn save_frame(
    commands: &[cantle_ui_core::RenderCommand],
    width: f32,
    height: f32,
    scale: f32,
    path: impl AsRef<std::path::Path>,
) -> std::io::Result<()> {
    let canvas = render(commands, width, height, scale);
    save_png(&canvas, path)
}
