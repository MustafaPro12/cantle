//! Text measurement.
//!
//! Layout never touches fonts directly: it asks a [`TextMeasure`]
//! implementation how wide/tall a string is. `cantle-ui-core` ships
//! [`HeuristicMeasure`] (fast, font-free, used by layout unit tests and as a
//! fallback); `cantle-ui-render` ships `FontdueMeasure`, which measures with
//! the real embedded Roboto metrics so layout and rasterized glyphs agree.

use crate::theme::Weight;

/// Measures and wraps text. Implementations must be deterministic.
pub trait TextMeasure {
    /// Return `(width, height)` of `text` at `size` px / `weight`.
    /// When `max_width` is `Some`, the text wraps and the returned width is
    /// the widest line (<= max_width unless a single word is wider).
    fn measure(&self, text: &str, size: f32, weight: Weight, max_width: Option<f32>) -> (f32, f32);

    /// Height of a single line box.
    fn line_height(&self, size: f32, weight: Weight) -> f32;

    /// Greedy word wrap. Explicit `\n` always breaks. Words longer than
    /// `max_width` are broken by character. Returns at least one line.
    fn wrap_lines(&self, text: &str, size: f32, weight: Weight, max_width: Option<f32>) -> Vec<String> {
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
            let space_w = self.measure(" ", size, weight, None).0;
            for word in paragraph.split(' ') {
                let word_w = self.measure(word, size, weight, None).0;
                let candidate_w = if line.is_empty() { word_w } else { line_w + space_w + word_w };
                if candidate_w <= limit || line.is_empty() && word_w <= limit {
                    if !line.is_empty() {
                        line.push(' ');
                        line_w += space_w;
                    }
                    line.push_str(word);
                    line_w += word_w;
                } else if word_w > limit {
                    // Break the long word by character.
                    if !line.is_empty() {
                        out.push(std::mem::take(&mut line));
                    }
                    for ch in word.chars() {
                        let mut probe = line.clone();
                        probe.push(ch);
                        if self.measure(&probe, size, weight, None).0 > limit && !line.is_empty() {
                            out.push(std::mem::take(&mut line));
                        }
                        line.push(ch);
                    }
                    line_w = self.measure(&line, size, weight, None).0;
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
}

/// Font-free approximation of Roboto-like metrics. Fast and deterministic.
///
/// Character classes: space, narrow punctuation/letters, wide letters, digits,
/// uppercase, default lowercase. Bold/medium text is slightly wider.
#[derive(Clone, Copy, Debug, Default)]
pub struct HeuristicMeasure;

impl HeuristicMeasure {
    pub const fn new() -> Self {
        HeuristicMeasure
    }

    fn char_width(ch: char, size: f32) -> f32 {
        let em = match ch {
            ' ' => 0.26,
            'i' | 'l' | 'j' | 'I' | '!' | '|' | '.' | ',' | ':' | ';' | '\'' | '`' => 0.27,
            'f' | 't' | 'r' | '(' | ')' | '[' | ']' | '-' | '/' | '\\' => 0.36,
            'm' | 'w' | 'M' | 'W' | '@' | '%' => 0.86,
            '0'..='9' => 0.56,
            'A'..='Z' => 0.67,
            c if c.is_ascii_uppercase() => 0.67,
            c if c.is_ascii() => 0.52,
            // Non-ASCII (accented letters, symbols, CJK) are approximated as
            // wider; the real renderer measures them exactly.
            c if (c as u32) > 0x2E80 => 1.0,
            _ => 0.56,
        };
        em * size
    }
}

impl TextMeasure for HeuristicMeasure {
    fn measure(&self, text: &str, size: f32, weight: Weight, max_width: Option<f32>) -> (f32, f32) {
        let weight_factor = match weight {
            Weight::Regular => 1.0,
            Weight::Medium => 1.02,
            Weight::Bold => 1.06,
        };
        let lh = self.line_height(size, weight);
        let lines: Vec<&str> = match max_width {
            None => text.split('\n').collect(),
            Some(_) => {
                // Use the trait's wrapper, then measure each line flat.
                let wrapped = self.wrap_lines(text, size, weight, max_width);
                let mut w = 0.0f32;
                for l in &wrapped {
                    w = w.max(self.flat_width(l, size) * weight_factor);
                }
                let h = wrapped.len() as f32 * lh;
                return (w.min(max_width.unwrap_or(f32::MAX)), h);
            }
        };
        let mut w = 0.0f32;
        for line in &lines {
            w = w.max(self.flat_width(line, size) * weight_factor);
        }
        (w, lines.len() as f32 * lh)
    }

    fn line_height(&self, size: f32, _weight: Weight) -> f32 {
        (size * 1.45).round()
    }
}

impl HeuristicMeasure {
    fn flat_width(&self, line: &str, size: f32) -> f32 {
        line.chars().map(|c| Self::char_width(c, size)).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn width_grows_with_length_and_size() {
        let m = HeuristicMeasure;
        let (w1, h1) = m.measure("Hello", 14.0, Weight::Regular, None);
        let (w2, h2) = m.measure("Hello world", 14.0, Weight::Regular, None);
        let (w3, h3) = m.measure("Hello", 28.0, Weight::Regular, None);
        assert!(w2 > w1);
        assert!(w3 > w1 * 1.8);
        assert!(h1 > 0.0);
        assert!(h3 > h1);
        assert_eq!(h2, h1);
    }

    #[test]
    fn explicit_newlines_add_lines() {
        let m = HeuristicMeasure;
        let (_, h1) = m.measure("a", 16.0, Weight::Regular, None);
        let (_, h3) = m.measure("a\nb\nc", 16.0, Weight::Regular, None);
        assert!((h3 - h1 * 3.0).abs() < 0.01);
    }

    #[test]
    fn wrapping_respects_max_width() {
        let m = HeuristicMeasure;
        let text = "the quick brown fox jumps over the lazy dog";
        let (w, h) = m.measure(text, 16.0, Weight::Regular, Some(120.0));
        assert!(w <= 120.0);
        let (_, single) = m.measure(text, 16.0, Weight::Regular, None);
        assert!(h > single);
        let lines = m.wrap_lines(text, 16.0, Weight::Regular, Some(120.0));
        assert!(lines.len() > 1);
        for l in &lines {
            assert!(m.measure(l, 16.0, Weight::Regular, None).0 <= 120.0);
        }
        // No word lost.
        assert_eq!(lines.join(" "), text);
    }

    #[test]
    fn long_word_breaks_by_character() {
        let m = HeuristicMeasure;
        let word = "a".repeat(60);
        let lines = m.wrap_lines(&word, 16.0, Weight::Regular, Some(100.0));
        assert!(lines.len() > 1);
        assert_eq!(lines.concat(), word);
    }

    #[test]
    fn bold_is_wider_than_regular() {
        let m = HeuristicMeasure;
        let r = m.measure("Cantle UI", 16.0, Weight::Regular, None).0;
        let b = m.measure("Cantle UI", 16.0, Weight::Bold, None).0;
        assert!(b > r);
    }

    #[test]
    fn empty_text_is_one_line() {
        let m = HeuristicMeasure;
        let (w, h) = m.measure("", 14.0, Weight::Regular, None);
        assert_eq!(w, 0.0);
        assert_eq!(h, m.line_height(14.0, Weight::Regular));
    }
}
