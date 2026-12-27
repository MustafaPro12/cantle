//! A small, dependency-free CPU rasterizer for [`RenderCommand`] display
//! lists.
//!
//! Shapes are anti-aliased with signed-distance functions (one-pixel coverage
//! ramp), shadows use a smooth falloff of the same distance field, and glyphs
//! come from fontdue coverage bitmaps. Everything is plain `f32` math on an
//! RGBA8 buffer, so output is deterministic across machines.

use std::io;

use cantle_ui_core::{Border, Color, RenderCommand, Rect, Shadow, TextAlign, Weight};

use crate::font::with_fonts;

/// An RGBA8 image (straight alpha, row-major, top-left origin).
#[derive(Clone)]
pub struct Canvas {
    pub width: usize,
    pub height: usize,
    /// `width * height * 4` bytes.
    pub pixels: Vec<u8>,
}

impl Canvas {
    pub fn new(width: usize, height: usize) -> Canvas {
        Canvas { width, height, pixels: vec![0; width * height * 4] }
    }

    /// Fill the whole canvas with an opaque color.
    pub fn clear(&mut self, color: Color) {
        for px in self.pixels.chunks_exact_mut(4) {
            px[0] = color.r;
            px[1] = color.g;
            px[2] = color.b;
            px[3] = 255;
        }
    }

    /// RGBA of one pixel (`[0,0,0,0]` when out of bounds).
    pub fn pixel(&self, x: usize, y: usize) -> [u8; 4] {
        if x >= self.width || y >= self.height {
            return [0, 0, 0, 0];
        }
        let i = (y * self.width + x) * 4;
        [self.pixels[i], self.pixels[i + 1], self.pixels[i + 2], self.pixels[i + 3]]
    }

    /// Fraction of pixels that differ from the top-left pixel — a cheap
    /// "is this image blank?" check used by tests.
    pub fn non_uniform_fraction(&self) -> f32 {
        if self.pixels.is_empty() {
            return 0.0;
        }
        let first = [self.pixels[0], self.pixels[1], self.pixels[2]];
        let mut diff = 0usize;
        let total = self.width * self.height;
        for px in self.pixels.chunks_exact(4) {
            if px[0] != first[0] || px[1] != first[1] || px[2] != first[2] {
                diff += 1;
            }
        }
        diff as f32 / total as f32
    }
}

/// Rasterize a display list into a canvas.
///
/// `width`/`height` are logical pixels; `scale` multiplies them for the
/// output bitmap (`2.0` gives a 2x, HiDPI screenshot).
pub fn render(commands: &[RenderCommand], width: f32, height: f32, scale: f32) -> Canvas {
    let scale = if scale > 0.0 { scale } else { 1.0 };
    let pw = (width * scale).round().max(1.0) as usize;
    let ph = (height * scale).round().max(1.0) as usize;
    let mut r = Rasterizer {
        canvas: Canvas::new(pw, ph),
        scale,
        clip: vec![[0, 0, pw as i32, ph as i32]],
    };
    for cmd in commands {
        r.command(cmd);
    }
    r.canvas
}

struct Rasterizer {
    canvas: Canvas,
    scale: f32,
    /// Clip stack in device pixels: `[x0, y0, x1, y1)`.
    clip: Vec<[i32; 4]>,
}

impl Rasterizer {
    #[inline]
    fn cur_clip(&self) -> [i32; 4] {
        *self.clip.last().unwrap()
    }

    fn command(&mut self, cmd: &RenderCommand) {
        match cmd {
            RenderCommand::Rect { rect, color, radius, border, shadow } => {
                self.round_rect(*rect, *color, *radius, *border, *shadow);
            }
            RenderCommand::Text { x, y, max_width, text, size, weight, color, align, line_height } => {
                self.text(*x, *y, *max_width, text, *size, *weight, *color, *align, *line_height);
            }
            RenderCommand::Circle { cx, cy, r, color, border } => self.circle(*cx, *cy, *r, *color, *border),
            RenderCommand::Line { x1, y1, x2, y2, color, width } => {
                let s = self.scale;
                self.segment(x1 * s, y1 * s, x2 * s, y2 * s, width * s, *color);
            }
            RenderCommand::Polyline { points, color, width } => {
                let s = self.scale;
                let w = width * s;
                for pair in points.windows(2) {
                    self.segment(pair[0].0 * s, pair[0].1 * s, pair[1].0 * s, pair[1].1 * s, w, *color);
                }
            }
            RenderCommand::Arc { cx, cy, r, start_deg, sweep_deg, color, width } => {
                let s = self.scale;
                let (cxp, cyp, rp) = (cx * s, cy * s, r * s);
                let steps = ((sweep_deg.abs() / 3.0).ceil() as usize).clamp(4, 180);
                let mut prev: Option<(f32, f32)> = None;
                for i in 0..=steps {
                    let t = i as f32 / steps as f32;
                    let a = (start_deg + sweep_deg * t).to_radians();
                    let p = (cxp + rp * a.cos(), cyp + rp * a.sin());
                    if let Some(q) = prev {
                        self.segment(q.0, q.1, p.0, p.1, width * s, *color);
                    }
                    prev = Some(p);
                }
            }
            RenderCommand::PushClip(rect) => {
                let s = self.scale;
                let cur = self.cur_clip();
                let n = [
                    ((rect.x * s).floor() as i32).max(cur[0]),
                    ((rect.y * s).floor() as i32).max(cur[1]),
                    ((rect.x + rect.w) * s).ceil() as i32,
                    ((rect.y + rect.h) * s).ceil() as i32,
                ];
                let n = [n[0], n[1], n[2].min(cur[2]).max(n[0]), n[3].min(cur[3]).max(n[1])];
                self.clip.push(n);
            }
            RenderCommand::PopClip => {
                if self.clip.len() > 1 {
                    self.clip.pop();
                }
            }
        }
    }

    #[inline]
    fn blend(&mut self, x: i32, y: i32, color: Color, coverage: f32) {
        let clip = self.cur_clip();
        if x < clip[0] || y < clip[1] || x >= clip[2] || y >= clip[3] {
            return;
        }
        let w = self.canvas.width as i32;
        let h = self.canvas.height as i32;
        if x < 0 || y < 0 || x >= w || y >= h {
            return;
        }
        let a = (coverage * color.a as f32 / 255.0).clamp(0.0, 1.0);
        if a <= 0.0 {
            return;
        }
        let i = ((y as usize) * self.canvas.width + x as usize) * 4;
        let px = &mut self.canvas.pixels;
        if a >= 0.999 {
            px[i] = color.r;
            px[i + 1] = color.g;
            px[i + 2] = color.b;
            px[i + 3] = 255;
            return;
        }
        let da = px[i + 3] as f32 / 255.0;
        let oa = a + da * (1.0 - a);
        let inv = 1.0 / oa;
        px[i] = ((color.r as f32 * a + px[i] as f32 * da * (1.0 - a)) * inv).round().clamp(0.0, 255.0) as u8;
        px[i + 1] = ((color.g as f32 * a + px[i + 1] as f32 * da * (1.0 - a)) * inv).round().clamp(0.0, 255.0) as u8;
        px[i + 2] = ((color.b as f32 * a + px[i + 2] as f32 * da * (1.0 - a)) * inv).round().clamp(0.0, 255.0) as u8;
        px[i + 3] = (oa * 255.0).round().clamp(0.0, 255.0) as u8;
    }

    /// Blend a single-channel coverage bitmap at `(ox, oy)`.
    fn blit_mask(&mut self, ox: i32, oy: i32, w: usize, h: usize, mask: &[u8], color: Color) {
        let clip = self.cur_clip();
        let cw = self.canvas.width as i32;
        let ch = self.canvas.height as i32;
        let x0 = ox.max(clip[0]).max(0);
        let y0 = oy.max(clip[1]).max(0);
        let x1 = (ox + w as i32).min(clip[2]).min(cw);
        let y1 = (oy + h as i32).min(clip[3]).min(ch);
        for y in y0..y1 {
            for x in x0..x1 {
                let cov = mask[(y - oy) as usize * w + (x - ox) as usize] as f32 / 255.0;
                if cov > 0.0 {
                    self.blend(x, y, color, cov);
                }
            }
        }
    }

    fn round_rect(&mut self, rect: Rect, color: Color, radius: f32, border: Option<Border>, shadow: Option<Shadow>) {
        let s = self.scale;
        let r = Rect::new(rect.x * s, rect.y * s, rect.w * s, rect.h * s);
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let rad = (radius * s).min(r.w * 0.5).min(r.h * 0.5).max(0.0);
        if let Some(sh) = shadow {
            self.shadow(r, rad, sh);
        }
        let has_fill = color.a > 0;
        let bw = border.map(|b| (b.width * s).max(0.0)).unwrap_or(0.0);
        let has_border = border.map(|b| b.color.a > 0 && bw > 0.0).unwrap_or(false);
        if !has_fill && !has_border {
            return;
        }
        let clip = self.cur_clip();
        let cx = r.x + r.w * 0.5;
        let cy = r.y + r.h * 0.5;
        let (hw, hh) = (r.w * 0.5, r.h * 0.5);
        let pad = if has_border { 1.0 } else { 0.75 };
        let x0 = ((r.x - pad).floor() as i32).max(clip[0]).max(0);
        let y0 = ((r.y - pad).floor() as i32).max(clip[1]).max(0);
        let x1 = ((r.x + r.w + pad).ceil() as i32).min(clip[2]).min(self.canvas.width as i32);
        let y1 = ((r.y + r.h + pad).ceil() as i32).min(clip[3]).min(self.canvas.height as i32);
        let bc = border.map(|b| b.color).unwrap_or(Color::TRANSPARENT);
        for y in y0..y1 {
            let py = y as f32 + 0.5 - cy;
            for x in x0..x1 {
                let px = x as f32 + 0.5 - cx;
                let d = sd_round_rect(px, py, hw, hh, rad);
                if d > 1.0 {
                    continue;
                }
                if has_fill {
                    let cov = (0.5 - d).clamp(0.0, 1.0);
                    if cov > 0.0 {
                        self.blend(x, y, color, cov);
                    }
                }
                if has_border {
                    let outer = (0.5 - d).clamp(0.0, 1.0);
                    let inner = (0.5 - (d + bw)).clamp(0.0, 1.0);
                    let cov = outer - inner;
                    if cov > 0.0 {
                        self.blend(x, y, bc, cov);
                    }
                }
            }
        }
    }

    fn shadow(&mut self, r: Rect, rad: f32, sh: Shadow) {
        if sh.color.a == 0 || sh.blur <= 0.0 {
            return;
        }
        let s = self.scale;
        let blur = (sh.blur * s).max(0.5);
        let reach = blur * 0.8;
        let cx = r.x + sh.x * s + r.w * 0.5;
        let cy = r.y + sh.y * s + r.h * 0.5;
        let (hw, hh) = (r.w * 0.5, r.h * 0.5);
        let clip = self.cur_clip();
        let x0 = ((cx - hw - reach).floor() as i32).max(clip[0]).max(0);
        let y0 = ((cy - hh - reach).floor() as i32).max(clip[1]).max(0);
        let x1 = ((cx + hw + reach).ceil() as i32).min(clip[2]).min(self.canvas.width as i32);
        let y1 = ((cy + hh + reach).ceil() as i32).min(clip[3]).min(self.canvas.height as i32);
        let inv = 1.0 / (blur * 1.05);
        for y in y0..y1 {
            let py = y as f32 + 0.5 - cy;
            for x in x0..x1 {
                let px = x as f32 + 0.5 - cx;
                let d = sd_round_rect(px, py, hw, hh, rad);
                if d >= reach {
                    continue;
                }
                let t = (0.5 - d * inv).clamp(0.0, 1.0);
                let cov = t * t * (3.0 - 2.0 * t);
                if cov > 0.001 {
                    self.blend(x, y, sh.color, cov);
                }
            }
        }
    }

    fn circle(&mut self, cx: f32, cy: f32, r: f32, color: Color, border: Option<Border>) {
        let s = self.scale;
        let (cx, cy, r) = (cx * s, cy * s, r * s);
        if r <= 0.0 {
            return;
        }
        let has_fill = color.a > 0;
        let bw = border.map(|b| (b.width * s).max(0.0)).unwrap_or(0.0);
        let has_border = border.map(|b| b.color.a > 0 && bw > 0.0).unwrap_or(false);
        if !has_fill && !has_border {
            return;
        }
        let clip = self.cur_clip();
        let x0 = ((cx - r - 1.0).floor() as i32).max(clip[0]).max(0);
        let y0 = ((cy - r - 1.0).floor() as i32).max(clip[1]).max(0);
        let x1 = ((cx + r + 1.0).ceil() as i32).min(clip[2]).min(self.canvas.width as i32);
        let y1 = ((cy + r + 1.0).ceil() as i32).min(clip[3]).min(self.canvas.height as i32);
        let bc = border.map(|b| b.color).unwrap_or(Color::TRANSPARENT);
        for y in y0..y1 {
            let py = y as f32 + 0.5 - cy;
            for x in x0..x1 {
                let px = x as f32 + 0.5 - cx;
                let d = (px * px + py * py).sqrt() - r;
                if d > 1.0 {
                    continue;
                }
                if has_fill {
                    let cov = (0.5 - d).clamp(0.0, 1.0);
                    if cov > 0.0 {
                        self.blend(x, y, color, cov);
                    }
                }
                if has_border {
                    let outer = (0.5 - d).clamp(0.0, 1.0);
                    let inner = (0.5 - (d + bw)).clamp(0.0, 1.0);
                    let cov = outer - inner;
                    if cov > 0.0 {
                        self.blend(x, y, bc, cov);
                    }
                }
            }
        }
    }

    fn segment(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, width: f32, color: Color) {
        if color.a == 0 || width <= 0.0 {
            return;
        }
        let half = width * 0.5;
        let reach = half + 1.0;
        let clip = self.cur_clip();
        let x0 = ((x1.min(x2) - reach).floor() as i32).max(clip[0]).max(0);
        let y0 = ((y1.min(y2) - reach).floor() as i32).max(clip[1]).max(0);
        let x1i = ((x1.max(x2) + reach).ceil() as i32).min(clip[2]).min(self.canvas.width as i32);
        let y1i = ((y1.max(y2) + reach).ceil() as i32).min(clip[3]).min(self.canvas.height as i32);
        for y in y0..y1i {
            let py = y as f32 + 0.5;
            for x in x0..x1i {
                let px = x as f32 + 0.5;
                let d = sd_segment(px, py, x1, y1, x2, y2) - half;
                if d > 0.75 {
                    continue;
                }
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend(x, y, color, cov);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn text(
        &mut self,
        x: f32,
        y: f32,
        max_width: Option<f32>,
        text: &str,
        size: f32,
        weight: Weight,
        color: Color,
        align: TextAlign,
        line_height: f32,
    ) {
        if color.a == 0 || text.is_empty() || size <= 0.0 {
            return;
        }
        let s = self.scale;
        let px_size = size * s;
        let lh = (line_height * s).max(1.0);
        let box_w = max_width.map(|w| w * s);
        let lines = with_fonts(|f| f.wrap(text, size, weight, max_width));
        let (ascent, descent) = with_fonts(|f| f.vertical_metrics(px_size, weight));
        let baseline_off = (lh - (ascent - descent)) * 0.5 + ascent;
        for (i, line) in lines.iter().enumerate() {
            if line.is_empty() {
                continue;
            }
            let line_w = with_fonts(|f| f.text_width(line, px_size, weight));
            let lx = match align {
                TextAlign::Left => x * s,
                TextAlign::Center => x * s + (box_w.unwrap_or(0.0) - line_w) * 0.5,
                TextAlign::Right => x * s + box_w.unwrap_or(0.0) - line_w,
            };
            let baseline = (y * s + i as f32 * lh + baseline_off).round();
            // Lay out glyphs first (holding the font borrow), then blit.
            let placed: Vec<(std::rc::Rc<crate::font::Glyph>, f32)> = with_fonts(|f| {
                let mut pen = lx;
                let mut prev: Option<char> = None;
                let mut out = Vec::with_capacity(line.chars().count());
                for ch in line.chars() {
                    if let Some(p) = prev {
                        pen += f.kern(p, ch, px_size, weight);
                    }
                    let g = f.glyph(ch, px_size, weight);
                    out.push((g.clone(), pen));
                    pen += g.advance;
                    prev = Some(ch);
                }
                out
            });
            for (g, pen) in placed {
                if g.width == 0 || g.height == 0 {
                    continue;
                }
                let gx = (pen + g.xmin as f32).round() as i32;
                let gy = (baseline as i32) - (g.height as i32 + g.ymin);
                self.blit_mask(gx, gy, g.width, g.height, &g.bitmap, color);
            }
        }
    }
}

/// Signed distance to a rounded rectangle centred on the origin.
#[inline]
fn sd_round_rect(px: f32, py: f32, hw: f32, hh: f32, r: f32) -> f32 {
    let qx = px.abs() - (hw - r);
    let qy = py.abs() - (hh - r);
    let ax = qx.max(0.0);
    let ay = qy.max(0.0);
    (ax * ax + ay * ay).sqrt() + qx.max(qy).min(0.0) - r
}

/// Distance from a point to a line segment.
#[inline]
fn sd_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let pax = px - ax;
    let pay = py - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let denom = bax * bax + bay * bay;
    let h = if denom > 0.0 { ((pax * bax + pay * bay) / denom).clamp(0.0, 1.0) } else { 0.0 };
    let dx = pax - bax * h;
    let dy = pay - bay * h;
    (dx * dx + dy * dy).sqrt()
}

/// Write the canvas as an RGBA PNG.
pub fn save_png(canvas: &Canvas, path: impl AsRef<std::path::Path>) -> io::Result<()> {
    let file = std::fs::File::create(path)?;
    let w = std::io::BufWriter::new(file);
    let mut encoder = png::Encoder::new(w, canvas.width as u32, canvas.height as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| io::Error::new(io::ErrorKind::Other, e.to_string()))?;
    writer.write_image_data(&canvas.pixels).map_err(|e| io::Error::new(io::ErrorKind::Other, e.to_string()))?;
    writer.finish().map_err(|e| io::Error::new(io::ErrorKind::Other, e.to_string()))?;
    Ok(())
}

/// Encode the canvas as RGBA PNG bytes in memory.
pub fn encode_png(canvas: &Canvas) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, canvas.width as u32, canvas.height as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|e| io::Error::new(io::ErrorKind::Other, e.to_string()))?;
        writer.write_image_data(&canvas.pixels).map_err(|e| io::Error::new(io::ErrorKind::Other, e.to_string()))?;
        writer.finish().map_err(|e| io::Error::new(io::ErrorKind::Other, e.to_string()))?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmds() -> Vec<RenderCommand> {
        vec![
            RenderCommand::fill(Rect::new(0.0, 0.0, 200.0, 120.0), Color::rgb(0xF3, 0xF4, 0xF7), 0.0),
            RenderCommand::boxed(
                Rect::new(20.0, 20.0, 160.0, 80.0),
                Color::WHITE,
                12.0,
                Some(Border::new(1.0, Color::rgb(0xDD, 0xDD, 0xE5))),
                Some(Shadow { x: 0.0, y: 4.0, blur: 12.0, color: Color::rgba(0, 0, 0, 40) }),
            ),
            RenderCommand::Circle { cx: 60.0, cy: 60.0, r: 18.0, color: Color::rgb(0x4F, 0x46, 0xE5), border: None },
            RenderCommand::text(90.0, 48.0, "Hello", 18.0, Weight::Bold, Color::rgb(0x11, 0x11, 0x22), 26.0),
        ]
    }

    #[test]
    fn renders_shapes_text_and_scale() {
        let c = render(&cmds(), 200.0, 120.0, 1.0);
        assert_eq!((c.width, c.height), (200, 120));
        assert_eq!(c.pixel(0, 0), [0xF3, 0xF4, 0xF7, 255]);
        // Card interior is white.
        assert_eq!(c.pixel(150, 30), [255, 255, 255, 255]);
        // Circle centre is accent.
        let p = c.pixel(60, 60);
        assert!(p[0] < 100 && p[2] > 200, "circle pixel {p:?}");
        // Text drew dark pixels somewhere right of the circle.
        let dark = (90..160).any(|x| (48..70).any(|y| c.pixel(x, y)[0] < 120));
        assert!(dark, "text should be visible");
        // A 2x render is four times as many pixels.
        let c2 = render(&cmds(), 200.0, 120.0, 2.0);
        assert_eq!((c2.width, c2.height), (400, 240));
        assert!(c.non_uniform_fraction() > 0.05);
    }

    #[test]
    fn clip_limits_drawing() {
        let list = vec![
            RenderCommand::fill(Rect::new(0.0, 0.0, 50.0, 50.0), Color::WHITE, 0.0),
            RenderCommand::PushClip(Rect::new(0.0, 0.0, 10.0, 10.0)),
            RenderCommand::fill(Rect::new(0.0, 0.0, 50.0, 50.0), Color::rgb(255, 0, 0), 0.0),
            RenderCommand::PopClip,
            RenderCommand::fill(Rect::new(20.0, 20.0, 5.0, 5.0), Color::rgb(0, 255, 0), 0.0),
        ];
        let c = render(&list, 50.0, 50.0, 1.0);
        assert_eq!(c.pixel(5, 5), [255, 0, 0, 255]);
        assert_eq!(c.pixel(15, 15), [255, 255, 255, 255]);
        assert_eq!(c.pixel(22, 22), [0, 255, 0, 255]);
    }

    #[test]
    fn png_roundtrip_has_ihdr_dimensions() {
        let c = render(&cmds(), 200.0, 120.0, 1.0);
        let bytes = encode_png(&c).unwrap();
        assert_eq!(&bytes[..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
        let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        assert_eq!((w, h), (200, 120));
    }

    #[test]
    fn zero_and_degenerate_inputs_do_not_panic() {
        let list = vec![
            RenderCommand::fill(Rect::new(10.0, 10.0, 0.0, 20.0), Color::WHITE, 5.0),
            RenderCommand::fill(Rect::new(-500.0, -500.0, 100.0, 100.0), Color::WHITE, 5.0),
            RenderCommand::Line { x1: 0.0, y1: 0.0, x2: 0.0, y2: 0.0, color: Color::BLACK, width: 2.0 },
            RenderCommand::Polyline { points: vec![], color: Color::BLACK, width: 2.0 },
            RenderCommand::Arc { cx: 50.0, cy: 50.0, r: 20.0, start_deg: 0.0, sweep_deg: 0.0, color: Color::BLACK, width: 2.0 },
            RenderCommand::text(10.0, 10.0, "", 14.0, Weight::Regular, Color::BLACK, 20.0),
            RenderCommand::PopClip,
        ];
        let c = render(&list, 64.0, 64.0, 1.0);
        assert_eq!(c.pixels.len(), 64 * 64 * 4);
    }
}
