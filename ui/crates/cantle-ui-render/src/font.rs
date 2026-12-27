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

/// A cached text layout: wrapped lines, their widths and the block size.
/// Returned as an `Rc` so repeated layout and paint passes share one result.
#[derive(Clone, Debug)]
pub struct TextLayout {
    pub lines: Vec<String>,
    /// Width of each wrapped line at the requested size (logical px).
    pub widths: Vec<f32>,
    /// Widest line, clamped to `max_width` when one was given.
    pub width: f32,
    /// Total height: line count × line height.
    pub height: f32,
    /// Line box height for the requested size.
    pub line_height: f32,
}

/// A cached run of positioned glyphs for one line of text.
#[derive(Clone, Debug)]
pub struct GlyphRun {
    /// `(glyph, pen x offset from the line origin)` pairs.
    pub glyphs: Vec<(Rc<Glyph>, f32)>,
    /// Total advance width of the run.
    pub width: f32,
}

/// The embedded font family plus glyph, layout and glyph-run caches. Not
/// `Sync`; lives in a thread-local.
pub struct Fonts {
    regular: Font,
    medium: Font,
    bold: Font,
    cache: RefCell<HashMap<(char, u32, u8), Rc<Glyph>>>,
    layouts: RefCell<HashMap<(String, u32, u8, Option<u32>), Rc<TextLayout>>>,
    runs: RefCell<HashMap<(String, u32, u8), Rc<GlyphRun>>>,
}

/// Upper bound for the text layout / glyph-run caches before they are reset.
const LAYOUT_CACHE_LIMIT: usize = 8192;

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
            layouts: RefCell::new(HashMap::new()),
            runs: RefCell::new(HashMap::new()),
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
        self.layout(text, size, weight, max_width).lines.clone()
    }

    /// Cached text layout: wraps once per `(text, size, weight, max_width)`
    /// and remembers line widths and the block height. Both the layout
    /// engine (through [`Fonts::measure`]) and the paint passes use this.
    pub fn layout(&self, text: &str, size: f32, weight: Weight, max_width: Option<f32>) -> Rc<TextLayout> {
        let key = (text.to_string(), size.to_bits(), weight.numeric() as u8, max_width.map(|w| w.to_bits()));
        if let Some(l) = self.layouts.borrow().get(&key) {
            return Rc::clone(l);
        }
        let lines = self.wrap_raw(text, size, weight, max_width);
        let widths: Vec<f32> = lines.iter().map(|l| self.text_width(l, size, weight)).collect();
        let mut width = widths.iter().copied().fold(0.0f32, f32::max);
        if let Some(limit) = max_width {
            width = width.min(limit);
        }
        let lh = line_height(size, weight);
        let layout = Rc::new(TextLayout {
            height: lines.len().max(1) as f32 * lh,
            width,
            widths,
            line_height: lh,
            lines,
        });
        let mut cache = self.layouts.borrow_mut();
        if cache.len() >= LAYOUT_CACHE_LIMIT {
            cache.clear();
        }
        cache.insert(key, Rc::clone(&layout));
        layout
    }

    /// Cached glyph placement for a single line at `px` (already scaled by
    /// the surface scale). Kerning and advances are resolved once per line.
    pub fn glyph_run(&self, line: &str, px: f32, weight: Weight) -> Rc<GlyphRun> {
        let key = (line.to_string(), px.to_bits(), weight.numeric() as u8);
        if let Some(r) = self.runs.borrow().get(&key) {
            return Rc::clone(r);
        }
        let mut glyphs = Vec::with_capacity(line.chars().count());
        let mut pen = 0.0f32;
        let mut prev: Option<char> = None;
        for ch in line.chars() {
            if let Some(p) = prev {
                pen += self.kern(p, ch, px, weight);
            }
            let g = self.glyph(ch, px, weight);
            pen += g.advance;
            glyphs.push((g, pen));
            prev = Some(ch);
        }
        // Convert cumulative advances to per-glyph pen offsets.
        let mut prev_x = 0.0f32;
        let mut out = Vec::with_capacity(glyphs.len());
        for (g, end) in glyphs {
            out.push((g, prev_x));
            prev_x = end;
        }
        let run = Rc::new(GlyphRun { glyphs: out, width: prev_x });
        let mut cache = self.runs.borrow_mut();
        if cache.len() >= LAYOUT_CACHE_LIMIT {
            cache.clear();
        }
        cache.insert(key, Rc::clone(&run));
        run
    }

    fn wrap_raw(&self, text: &str, size: f32, weight: Weight, max_width: Option<f32>) -> Vec<String> {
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
                let layout = self.layout(text, size, weight, Some(limit));
                (layout.width, layout.height)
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
    fn layout_and_glyph_runs_are_cached() {
        with_fonts(|f| {
            let a = f.layout("Cache me if you can, across frames", 14.0, Weight::Regular, Some(120.0));
            let b = f.layout("Cache me if you can, across frames", 14.0, Weight::Regular, Some(120.0));
            assert!(Rc::ptr_eq(&a, &b), "layout must come from the cache");
            assert!(a.lines.len() >= 2);
            assert_eq!(a.lines.len(), a.widths.len());
            assert!(a.height >= a.line_height);
            assert!(a.width <= 120.0 + 0.01);
            let r1 = f.glyph_run("Hello", 16.0, Weight::Bold);
            let r2 = f.glyph_run("Hello", 16.0, Weight::Bold);
            assert!(Rc::ptr_eq(&r1, &r2), "glyph run must come from the cache");
            assert_eq!(r1.glyphs.len(), 5);
            assert!((r1.width - f.text_width("Hello", 16.0, Weight::Bold)).abs() < 0.01);
            // Different widths must not collide in the layout cache.
            let c = f.layout("Cache me if you can, across frames", 14.0, Weight::Regular, Some(400.0));
            assert!(c.lines.len() < a.lines.len());
        });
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
