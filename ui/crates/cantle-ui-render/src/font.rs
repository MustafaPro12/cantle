//! Embedded Roboto fonts (Apache-2.0) and font-accurate text measurement.
//!
//! Three weights are embedded with `include_bytes!`: Regular (400), Medium
//! (500) and Bold (700). `FontdueMeasure` implements the core
//! [`TextMeasure`] trait with the real glyph advances, so the layout engine
//! and the rasterizer agree to the pixel. Glyph bitmaps are rasterized once
//! and cached per `(char, size, weight)`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use cantle_ui_core::{TextMeasure, Weight};
use fontdue::{Font, FontSettings};

/// Roboto Regular (400). Apache-2.0, see `fonts/LICENSE-Apache-2.0.txt`.
pub const ROBOTO_REGULAR: &[u8] = include_bytes!("../fonts/Roboto-Regular.ttf");
/// Roboto Medium (500).
pub const ROBOTO_MEDIUM: &[u8] = include_bytes!("../fonts/Roboto-Medium.ttf");
/// Roboto Bold (700).
pub const ROBOTO_BOLD: &[u8] = include_bytes!("../fonts/Roboto-Bold.ttf");

/// A rasterized glyph: coverage bitmap plus placement relative to the pen
/// position on the baseline.
#[derive(Clone, Debug)]
pub struct Glyph {
    /// Whole-pixel left offset from the pen position.
    pub xmin: i32,
    /// Whole-pixel offset of the bitmap's bottom edge above the baseline.
    pub ymin: i32,
    pub width: usize,
    pub height: usize,
    /// Advance width in pixels (already scaled).
    pub advance: f32,
    /// 8-bit coverage, row-major, `width * height` bytes.
    pub bitmap: Vec<u8>,
    /// True when the font has no glyph for the character (bitmap is empty).
    pub missing: bool,
}

/// The embedded font family plus a glyph cache. Not `Sync`; lives in a
/// thread-local.
pub struct Fonts {
    regular: Font,
    medium: Font,
    bold: Font,
    cache: RefCell<HashMap<(char, u32, u8), Rc<Glyph>>>,
}

impl Fonts {
    /// Parse the three embedded fonts. Cheap enough to do once per thread
    /// (about a millisecond); use [`with_fonts`] to share one instance.
    pub fn embedded() -> Fonts {
        let parse = |bytes: &'static [u8]| {
            Font::from_bytes(bytes, FontSettings::default()).expect("embedded Roboto font must parse")
        };
        Fonts {
            regular: parse(ROBOTO_REGULAR),
            medium: parse(ROBOTO_MEDIUM),
            bold: parse(ROBOTO_BOLD),
            cache: RefCell::new(HashMap::new()),
        }
    }

    fn font(&self, weight: Weight) -> &Font {
        match weight {
            Weight::Regular => &self.regular,
            Weight::Medium => &self.medium,
            Weight::Bold => &self.bold,
        }
    }

    /// `(ascent, descent)` of the font at `px`; descent is negative.
    pub fn vertical_metrics(&self, px: f32, weight: Weight) -> (f32, f32) {
        match self.font(weight).horizontal_line_metrics(px) {
            Some(m) => (m.ascent, m.descent),
            None => (px * 0.927, -px * 0.244),
        }
    }

    /// Kerning adjustment between two characters in pixels (0 when none).
    pub fn kern(&self, left: char, right: char, px: f32, weight: Weight) -> f32 {
        self.font(weight).horizontal_kern(left, right, px).unwrap_or(0.0)
    }

    /// Width of a single line of text in pixels (no wrapping, kerning-aware).
    pub fn text_width(&self, text: &str, px: f32, weight: Weight) -> f32 {
        let font = self.font(weight);
        let mut w = 0.0f32;
        let mut prev: Option<char> = None;
        for ch in text.chars() {
            if let Some(p) = prev {
                w += font.horizontal_kern(p, ch, px).unwrap_or(0.0);
            }
            w += font.metrics(ch, px).advance_width;
            prev = Some(ch);
        }
        w
    }

    /// Greedy word wrap at `max_width` (logical px). Explicit `\n` breaks.
    pub fn wrap(&self, text: &str, size: f32, weight: Weight, max_width: Option<f32>) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for paragraph in text.split('\n') {
            let Some(limit) = max_width else {
                out.push(paragraph.to_string());
                continue;
            };
            if paragraph.is_empty() {
                out.push(String::new());
                continue;
            }
            let mut line = String::new();
            let mut line_w = 0.0f32;
            let space_w = self.text_width(" ", size, weight);
            for word in paragraph.split(' ') {
                let word_w = self.text_width(word, size, weight);
                let candidate_w = if line.is_empty() { word_w } else { line_w + space_w + word_w };
                if candidate_w <= limit {
                    if !line.is_empty() {
                        line.push(' ');
                        line_w += space_w;
                    }
                    line.push_str(word);
                    line_w += word_w;
                } else if word_w > limit {
                    // A single word wider than the box: break it by character.
                    if !line.is_empty() {
                        out.push(std::mem::take(&mut line));
                    }
                    for ch in word.chars() {
                        let mut probe = line.clone();
                        probe.push(ch);
                        if self.text_width(&probe, size, weight) > limit && !line.is_empty() {
                            out.push(std::mem::take(&mut line));
                        }
                        line.push(ch);
                    }
                    line_w = self.text_width(&line, size, weight);
                } else {
                    out.push(std::mem::take(&mut line));
                    line.push_str(word);
                    line_w = word_w;
                }
            }
            out.push(line);
        }
        if out.is_empty() {
            out.push(String::new());
        }
        out
    }

    /// Rasterize (or fetch from cache) one glyph at `px` (already scaled).
    pub fn glyph(&self, ch: char, px: f32, weight: Weight) -> Rc<Glyph> {
        let key = (ch, px.to_bits(), weight.numeric() as u8);
        if let Some(g) = self.cache.borrow().get(&key) {
            return Rc::clone(g);
        }
        let font = self.font(weight);
        let glyph = if ch == ' ' || ch == '\t' || ch == '\u{00A0}' {
            Rc::new(Glyph {
                xmin: 0,
                ymin: 0,
                width: 0,
                height: 0,
                advance: font.metrics(ch, px).advance_width,
                bitmap: Vec::new(),
                missing: false,
            })
        } else if font.lookup_glyph_index(ch) == 0 {
            // No glyph in Roboto (CJK, emoji, ...): leave a half-em gap.
            Rc::new(Glyph {
                xmin: 0,
                ymin: 0,
                width: 0,
                height: 0,
                advance: px * 0.5,
                bitmap: Vec::new(),
                missing: true,
            })
        } else {
            let (m, bitmap) = font.rasterize(ch, px);
            Rc::new(Glyph {
                xmin: m.xmin,
                ymin: m.ymin,
                width: m.width,
                height: m.height,
                advance: m.advance_width,
                bitmap,
                missing: false,
            })
        };
        self.cache.borrow_mut().insert(key, Rc::clone(&glyph));
        glyph
    }

    /// `(width, height)` of `text`, wrapping at `max_width` when given.
    pub fn measure(&self, text: &str, size: f32, weight: Weight, max_width: Option<f32>) -> (f32, f32) {
        let lh = line_height(size, weight);
        match max_width {
            None => {
                let mut w = 0.0f32;
                let mut lines = 0usize;
                for line in text.split('\n') {
                    w = w.max(self.text_width(line, size, weight));
                    lines += 1;
                }
                (w, lines.max(1) as f32 * lh)
            }
            Some(limit) => {
                let wrapped = self.wrap(text, size, weight, Some(limit));
                let mut w = 0.0f32;
                for l in &wrapped {
                    w = w.max(self.text_width(l, size, weight));
                }
                (w.min(limit), wrapped.len().max(1) as f32 * lh)
            }
        }
    }
}

/// Line box height for a font size; matches the core heuristic so layout and
/// rendering share one rhythm.
#[inline]
pub fn line_height(size: f32, _weight: Weight) -> f32 {
    (size * 1.45).round()
}

thread_local! {
    static EMBEDDED: Fonts = Fonts::embedded();
}

/// Run `f` with the thread-local embedded [`Fonts`].
pub fn with_fonts<R>(f: impl FnOnce(&Fonts) -> R) -> R {
    EMBEDDED.with(f)
}

/// The font-accurate [`TextMeasure`] backed by the embedded Roboto fonts.
#[derive(Clone, Copy, Debug, Default)]
pub struct FontdueMeasure;

impl FontdueMeasure {
    pub const fn new() -> Self {
        FontdueMeasure
    }
}

impl TextMeasure for FontdueMeasure {
    fn measure(&self, text: &str, size: f32, weight: Weight, max_width: Option<f32>) -> (f32, f32) {
        with_fonts(|f| f.measure(text, size, weight, max_width))
    }

    fn line_height(&self, size: f32, weight: Weight) -> f32 {
        line_height(size, weight)
    }

    fn wrap_lines(&self, text: &str, size: f32, weight: Weight, max_width: Option<f32>) -> Vec<String> {
        with_fonts(|f| f.wrap(text, size, weight, max_width))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_fonts_measure_text() {
        let (w, h) = FontdueMeasure.measure("Hello Cantle UI", 16.0, Weight::Regular, None);
        assert!(w > 90.0 && w < 140.0, "width {w}");
        assert_eq!(h, 23.0); // round(16 * 1.45)
    }

    #[test]
    fn bold_is_wider_than_regular() {
        let m = FontdueMeasure;
        let (wr, _) = m.measure("Performance", 18.0, Weight::Regular, None);
        let (wb, _) = m.measure("Performance", 18.0, Weight::Bold, None);
        assert!(wb > wr, "bold {wb} vs regular {wr}");
    }

    #[test]
    fn wrapping_respects_width() {
        let m = FontdueMeasure;
        let text = "The quick brown fox jumps over the lazy dog";
        let lines = m.wrap_lines(text, 14.0, Weight::Regular, Some(120.0));
        assert!(lines.len() >= 3, "lines: {lines:?}");
        for l in &lines {
            assert!(m.measure(l, 14.0, Weight::Regular, None).0 <= 120.0 + 0.01, "line too wide: {l}");
        }
        assert_eq!(lines.join(" "), text);
    }

    #[test]
    fn explicit_newlines_and_long_words() {
        let m = FontdueMeasure;
        assert_eq!(m.wrap_lines("a\nb\nc", 14.0, Weight::Regular, Some(200.0)), vec!["a", "b", "c"]);
        let lines = m.wrap_lines("Supercalifragilisticexpialidocious", 16.0, Weight::Regular, Some(60.0));
        assert!(lines.len() >= 4);
        for l in &lines {
            assert!(m.measure(l, 16.0, Weight::Regular, None).0 <= 60.5);
        }
    }

    #[test]
    fn glyph_cache_and_missing_glyphs() {
        with_fonts(|f| {
            let a = f.glyph('A', 20.0, Weight::Regular);
            let b = f.glyph('A', 20.0, Weight::Regular);
            assert!(Rc::ptr_eq(&a, &b), "glyph must come from the cache");
            assert!(!a.missing && a.width > 0 && a.height > 0);
            let missing = f.glyph('\u{4E2D}', 20.0, Weight::Regular);
            assert!(missing.missing);
            assert!(missing.advance > 0.0);
        });
    }
}
