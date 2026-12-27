//! Paint-effect rasterization for the CPU backend: gradients, multi-layer
//! shadows (outer + inset, with blur and spread), backdrop blur / frosted
//! glass, images with cover / contain / stretch fit, and vector paths with
//! fill and stroke (caps, joins, dashes).
//!
//! Everything here is a plain `impl Rasterizer` block so the effect passes
//! share the same transform stack, clip stack, rounded clips, damage
//! rectangle and opacity/blur layer machinery as the basic shapes in
//! `raster.rs`.

use crate::raster::{
    blend_pixel, box_blur_h, box_blur_v, mix_pixel, sd_round_rect, sd_segment, Rasterizer,
};
use cantle_ui_core::{
    Border, BoxShadow, Color, Gradient, GradientKind, ImageData, ImageFit, LineCap, Paint, PathData,
    PathSeg, Rect, Stroke,
};

/// Evaluate a gradient at local point `(lx, ly)` inside `bounds`.
fn gradient_t(g: &Gradient, bounds: Rect, lx: f32, ly: f32) -> f32 {
    match g.kind {
        GradientKind::Linear { angle_deg } => {
            let a = angle_deg.to_radians();
            let (dx, dy) = (a.cos(), a.sin());
            let len = ((bounds.w * dx).abs() + (bounds.h * dy).abs()).max(1e-4);
            let cx = bounds.x + bounds.w * 0.5;
            let cy = bounds.y + bounds.h * 0.5;
            0.5 + ((lx - cx) * dx + (ly - cy) * dy) / len
        }
        GradientKind::Radial { cx, cy, radius } => {
            let ox = bounds.x + cx * bounds.w;
            let oy = bounds.y + cy * bounds.h;
            let r = if radius <= 0.0 {
                let dx = (ox - bounds.x).abs().max((bounds.x + bounds.w - ox).abs());
                let dy = (oy - bounds.y).abs().max((bounds.y + bounds.h - oy).abs());
                (dx * dx + dy * dy).sqrt()
            } else {
                radius * bounds.w.max(bounds.h)
            };
            let dx = lx - ox;
            let dy = ly - oy;
            (dx * dx + dy * dy).sqrt() / r.max(1e-4)
        }
        GradientKind::Conic { start_deg } => {
            let cx = bounds.x + bounds.w * 0.5;
            let cy = bounds.y + bounds.h * 0.5;
            let ang = (ly - cy).atan2(lx - cx).to_degrees();
            let t = ((ang - start_deg) % 360.0 + 360.0) % 360.0;
            t / 360.0
        }
    }
}

/// One stroke segment with its two end-cap styles.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Cap {
    Round,
    Butt,
    Square,
}

/// Signed distance from `p` to a segment with the given end caps.
/// `half` is half the stroke width. Interior joins use `Cap::Round`, which
/// makes every vertex a round join (the documented approximation).
fn seg_sdf(p: (f32, f32), a: (f32, f32), b: (f32, f32), half: f32, start: Cap, end: Cap) -> f32 {
    if start == Cap::Round || end == Cap::Round {
        return sd_segment(p.0, p.1, a.0, a.1, b.0, b.1) - half;
    }
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1e-5 {
        let wx = p.0 - a.0;
        let wy = p.1 - a.1;
        return match (start, end) {
            (Cap::Round, _) | (_, Cap::Round) => (wx * wx + wy * wy).sqrt() - half,
            (Cap::Square, _) | (_, Cap::Square) => wx.abs().max(wy.abs()) - half,
            _ => f32::INFINITY,
        };
    }
    let (ux, uy) = (dx / len, dy / len);
    let vx = p.0 - a.0;
    let vy = p.1 - a.1;
    let u = vx * ux + vy * uy;
    let perp = (vx * uy - vy * ux).abs();
    let ext_s = if start == Cap::Square { half } else { 0.0 };
    let ext_e = if end == Cap::Square { half } else { 0.0 };
    let center = (len + ext_e - ext_s) * 0.5;
    let half_len = (len + ext_s + ext_e) * 0.5;
    let qx = (u - center).abs() - half_len;
    let qy = perp - half;
    (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0)
}

/// Split a polyline into dashed pieces following `pattern` and `offset`
/// (both in local units). Odd-length patterns are doubled, as in SVG/CSS.
fn dash_polyline(pts: &[(f32, f32)], pattern: &[f32], offset: f32) -> Vec<Vec<(f32, f32)>> {
    let mut pat: Vec<f32> = pattern.iter().copied().filter(|v| *v > 0.0).collect();
    if pat.is_empty() {
        return vec![pts.to_vec()];
    }
    if pat.len() % 2 == 1 {
        let d = pat.clone();
        pat.extend(d);
    }
    let total: f32 = pat.iter().sum();
    let mut idx = 0usize;
    let mut rem = pat[0];
    let mut on = true;
    let mut off = offset.rem_euclid(total);
    while off > 0.0 {
        if off >= rem {
            off -= rem;
            idx = (idx + 1) % pat.len();
            rem = pat[idx];
            on = idx % 2 == 0;
        } else {
            rem -= off;
            off = 0.0;
        }
    }
    let mut out: Vec<Vec<(f32, f32)>> = Vec::new();
    let mut cur: Vec<(f32, f32)> = Vec::new();
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let dx = b.0 - a.0;
        let dy = b.1 - a.1;
        let seg_len = (dx * dx + dy * dy).sqrt();
        if seg_len <= 1e-6 {
            continue;
        }
        let (ux, uy) = (dx / seg_len, dy / seg_len);
        let mut pos = 0.0f32;
        while pos < seg_len - 1e-5 {
            let step = rem.min(seg_len - pos);
            if on {
                let p0 = (a.0 + ux * pos, a.1 + uy * pos);
                let p1 = (a.0 + ux * (pos + step), a.1 + uy * (pos + step));
                if cur.is_empty() {
                    cur.push(p0);
                }
                cur.push(p1);
            }
            pos += step;
            rem -= step;
            if rem <= 1e-5 {
                if on && cur.len() >= 2 {
                    out.push(std::mem::take(&mut cur));
                } else {
                    cur.clear();
                }
                idx = (idx + 1) % pat.len();
                rem = pat[idx];
                on = idx % 2 == 0;
            }
        }
    }
    if on && cur.len() >= 2 {
        out.push(cur);
    }
    out
}

/// Flatten a path into local-space polylines, each with a `closed` flag.
fn flatten_local(path: &PathData, sf: f32) -> Vec<(Vec<(f32, f32)>, bool)> {
    let mut out: Vec<(Vec<(f32, f32)>, bool)> = Vec::new();
    let mut cur: Vec<(f32, f32)> = Vec::new();
    let mut start = (0.0f32, 0.0f32);
    let mut pos = (0.0f32, 0.0f32);
    let steps_c = (16.0 * sf).ceil().clamp(8.0, 64.0) as usize;
    let steps_q = (10.0 * sf).ceil().clamp(6.0, 48.0) as usize;
    for seg in &path.segs {
        match *seg {
            PathSeg::MoveTo(x, y) => {
                if cur.len() >= 2 {
                    out.push((std::mem::take(&mut cur), false));
                } else {
                    cur.clear();
                }
                cur.push((x, y));
                start = (x, y);
                pos = (x, y);
            }
            PathSeg::LineTo(x, y) => {
                if cur.is_empty() {
                    cur.push(pos);
                }
                cur.push((x, y));
                pos = (x, y);
            }
            PathSeg::QuadTo(cx, cy, x, y) => {
                if cur.is_empty() {
                    cur.push(pos);
                }
                let (px, py) = pos;
                for i in 1..=steps_q {
                    let t = i as f32 / steps_q as f32;
                    let mt = 1.0 - t;
                    cur.push((
                        mt * mt * px + 2.0 * mt * t * cx + t * t * x,
                        mt * mt * py + 2.0 * mt * t * cy + t * t * y,
                    ));
                }
                pos = (x, y);
            }
            PathSeg::CubicTo(c1x, c1y, c2x, c2y, x, y) => {
                if cur.is_empty() {
                    cur.push(pos);
                }
                let (px, py) = pos;
                for i in 1..=steps_c {
                    let t = i as f32 / steps_c as f32;
                    let mt = 1.0 - t;
                    let a = mt * mt * mt;
                    let b = 3.0 * mt * mt * t;
                    let c = 3.0 * mt * t * t;
                    let d = t * t * t;
                    cur.push((
                        a * px + b * c1x + c * c2x + d * x,
                        a * py + b * c1y + c * c2y + d * y,
                    ));
                }
                pos = (x, y);
            }
            PathSeg::Close => {
                if cur.len() >= 2 {
                    out.push((std::mem::take(&mut cur), true));
                } else {
                    cur.clear();
                }
                cur.push(start);
                pos = start;
            }
        }
    }
    if cur.len() >= 2 {
        out.push((cur, false));
    }
    out
}

/// Per-command paint parameters shared by the general gradient loop and its
/// fast interior path.
#[derive(Clone, Copy)]
struct GradPaint<'a, 'b> {
    gradient: &'a Gradient,
    /// Optional per-command lookup table (`Gradient::sample` evaluated at
    /// `i / (GRADIENT_LUT - 1)`), built once in [`Rasterizer::gradient_rect`].
    lut: Option<&'b [Color]>,
    rect: Rect,
    bc: Color,
    bw_dev: f32,
    rad: f32,
    has_fill: bool,
    has_border: bool,
    sf: f32,
    inv: cantle_ui_core::Transform,
    cx: f32,
    cy: f32,
    hw: f32,
    hh: f32,
}

/// Number of entries in the per-command gradient lookup table. 256 entries
/// span the full 8-bit output range of every colour channel, so the
/// quantisation error stays below half a level while each pixel becomes one
/// multiply, one table load and no stop search.
const GRADIENT_LUT: usize = 256;

/// Sample a gradient lookup table at parameter `t` (`0..=1`, clamped).
#[inline(always)]
fn lut_sample(lut: &[Color], t: f32) -> Color {
    let n = lut.len() - 1;
    let i = (t.clamp(0.0, 1.0) * n as f32 + 0.5) as usize;
    lut[if i > n { n } else { i }]
}

impl Rasterizer {
    /// Fill (and optionally outline) a rounded rectangle with a gradient.
    pub(crate) fn gradient_rect(
        &mut self,
        rect: Rect,
        radius: f32,
        gradient: &Gradient,
        border: Option<Border>,
    ) {
        if rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let has_fill = !gradient.stops.is_empty();
        let bw = border.map(|b| b.width).unwrap_or(0.0);
        let has_border = border.map(|b| b.color.a > 0 && bw > 0.0).unwrap_or(false);
        if !has_fill && !has_border {
            return;
        }
        let Some(inv) = self.transform.inverse() else { return };
        let sf = self.sf();
        let bounds = self.pixel_bounds(rect, 1.5 + bw);
        if bounds[2] <= bounds[0] || bounds[3] <= bounds[1] {
            return;
        }
        let cx = rect.x + rect.w * 0.5;
        let cy = rect.y + rect.h * 0.5;
        let (hw, hh) = (rect.w * 0.5, rect.h * 0.5);
        let rad = radius.min(hw).min(hh).max(0.0);
        let bc = border.map(|b| b.color).unwrap_or(Color::TRANSPARENT);
        let bw_dev = bw * sf;
        // Gradients are sampled through a small table built once per command.
        // Conic gradients keep the direct evaluation (rare, angle-based).
        let mut lut = [Color::TRANSPARENT; GRADIENT_LUT];
        let lut_ref = if has_fill && !matches!(gradient.kind, GradientKind::Conic { .. }) {
            let last = (GRADIENT_LUT - 1) as f32;
            for (i, slot) in lut.iter_mut().enumerate() {
                *slot = gradient.sample(i as f32 / last);
            }
            Some(&lut[..])
        } else {
            None
        };
        let paint = GradPaint { gradient, lut: lut_ref, rect, bc, bw_dev, rad, has_fill, has_border, sf, inv, cx, cy, hw, hh };
        // Fast path: an axis-aligned, unrounded, borderless gradient fill
        // evaluates the gradient for its fully covered interior pixels with
        // the gradient constants hoisted out of the loop, and leaves only the
        // one-pixel edge ramp to the general SDF loop. Pixels are identical to
        // the general path: interior pixels have coverage 1.0.
        if has_fill && !matches!(gradient.kind, GradientKind::Conic { .. }) {
            let pad = if has_border { bw_dev } else { 0.0 };
            if let Some(inner) = self.interior_decompose(rect, &bounds, sf, &inv, rad, pad) {
                for r in &inner.rest[..inner.rest_count] {
                    self.gradient_rect_span(&paint, r[0], r[2], r[1], r[3]);
                }
                for r in &inner.fast[..inner.fast_count] {
                    if let Some(c) = self.clamp_interior(*r) {
                        self.gradient_interior(&paint, c);
                    }
                }
                return;
            }
        }
        self.gradient_rect_span(&paint, bounds[0], bounds[2], bounds[1], bounds[3]);
    }

    /// General per-pixel gradient fill over one device rectangle.
    fn gradient_rect_span(&mut self, p: &GradPaint, x0: i32, x1: i32, y0: i32, y1: i32) {
        for y in y0..y1 {
            for x in x0..x1 {
                let (lx, ly) = p.inv.apply(x as f32 + 0.5, y as f32 + 0.5);
                let d = sd_round_rect(lx - p.cx, ly - p.cy, p.hw, p.hh, p.rad) * p.sf;
                if d > 1.0 {
                    continue;
                }
                if p.has_fill && d < 0.5 {
                    let t = gradient_t(p.gradient, p.rect, lx, ly);
                    let color = match p.lut {
                        Some(lut) => lut_sample(lut, t),
                        None => p.gradient.sample(t),
                    };
                    if color.a > 0 {
                        let cov = (0.5 - d).clamp(0.0, 1.0);
                        self.blend(x, y, color, cov);
                    }
                }
                if p.has_border {
                    let outer = (0.5 - d).clamp(0.0, 1.0);
                    let inner = (0.5 - (d + p.bw_dev)).clamp(0.0, 1.0);
                    let cov = outer - inner;
                    if cov > 0.0 {
                        self.blend(x, y, p.bc, cov);
                    }
                }
            }
        }
    }

    /// Fully covered interior pixels of an axis-aligned, borderless gradient
    /// fill. Same arithmetic as [`gradient_t`] + `Gradient::sample` followed
    /// by a full-coverage blend, with the kind-dependent constants hoisted
    /// out of the pixel loop.
    fn gradient_interior(&mut self, p: &GradPaint, r: [i32; 4]) {
        let g = p.gradient;
        let inv = p.inv;
        let stride = self.canvas.width;
        let (ox, oy) = self.offset;
        let pixels = &mut self.canvas.pixels;
        let lx_of = |x: i32| inv.a * (x as f32 + 0.5) + inv.e;
        let ly_of = |y: i32| inv.d * (y as f32 + 0.5) + inv.f;
        match g.kind {
            GradientKind::Linear { angle_deg } => {
                let a = angle_deg.to_radians();
                let (dx, dy) = (a.cos(), a.sin());
                let len = ((p.rect.w * dx).abs() + (p.rect.h * dy).abs()).max(1e-4);
                for y in r[1]..r[3] {
                    let ly = ly_of(y);
                    for x in r[0]..r[2] {
                        let lx = lx_of(x);
                        let t = 0.5 + ((lx - p.cx) * dx + (ly - p.cy) * dy) / len;
                        let color = match p.lut {
                            Some(lut) => lut_sample(lut, t),
                            None => g.sample(t),
                        };
                        if color.a > 0 {
                            crate::raster::blend_full_pixel(pixels, stride, (x - ox) as usize, (y - oy) as usize, color);
                        }
                    }
                }
            }
            GradientKind::Radial { cx, cy, radius } => {
                let gx = p.rect.x + cx * p.rect.w;
                let gy = p.rect.y + cy * p.rect.h;
                let rr = if radius <= 0.0 {
                    let ddx = (gx - p.rect.x).abs().max((p.rect.x + p.rect.w - gx).abs());
                    let ddy = (gy - p.rect.y).abs().max((p.rect.y + p.rect.h - gy).abs());
                    (ddx * ddx + ddy * ddy).sqrt()
                } else {
                    radius * p.rect.w.max(p.rect.h)
                };
                let rmax = rr.max(1e-4);
                for y in r[1]..r[3] {
                    let ly = ly_of(y);
                    let dy = ly - gy;
                    let dy2 = dy * dy;
                    for x in r[0]..r[2] {
                        let lx = lx_of(x);
                        let dx = lx - gx;
                        let t = (dx * dx + dy2).sqrt() / rmax;
                        let color = match p.lut {
                            Some(lut) => lut_sample(lut, t),
                            None => g.sample(t),
                        };
                        if color.a > 0 {
                            crate::raster::blend_full_pixel(pixels, stride, (x - ox) as usize, (y - oy) as usize, color);
                        }
                    }
                }
            }
            GradientKind::Conic { .. } => {}
        }
    }

    /// Paint a stack of outer and inset box shadows behind/inside a rounded
    /// rectangle. Shadows are rendered analytically from the rounded-rect
    /// signed distance field, so they stay crisp at any scale.
    pub(crate) fn shadows(&mut self, rect: Rect, radius: f32, shadows: &[BoxShadow]) {
        if rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let Some(inv) = self.transform.inverse() else { return };
        let sf = self.sf();
        let cx = rect.x + rect.w * 0.5;
        let cy = rect.y + rect.h * 0.5;
        let (hw, hh) = (rect.w * 0.5, rect.h * 0.5);
        let rad_outer = radius.min(hw).min(hh).max(0.0);
        for sh in shadows {
            if sh.color.a == 0 {
                continue;
            }
            if sh.inset {
                let bounds = self.pixel_bounds(rect, 2.0);
                if bounds[2] <= bounds[0] || bounds[3] <= bounds[1] {
                    continue;
                }
                let ihw = (hw - sh.spread).max(0.0);
                let ihh = (hh - sh.spread).max(0.0);
                let irad = (radius - sh.spread).max(0.0).min(ihw).min(ihh);
                let icx = cx + sh.x;
                let icy = cy + sh.y;
                let blur_dev = sh.blur * sf;
                for y in bounds[1]..bounds[3] {
                    for x in bounds[0]..bounds[2] {
                        let (lx, ly) = inv.apply(x as f32 + 0.5, y as f32 + 0.5);
                        let d_out = sd_round_rect(lx - cx, ly - cy, hw, hh, rad_outer) * sf;
                        if d_out > 0.5 {
                            continue;
                        }
                        let inside = (0.5 - d_out).clamp(0.0, 1.0);
                        let d_in = sd_round_rect(lx - icx, ly - icy, ihw, ihh, irad) * sf;
                        let inner_cov = if blur_dev <= 0.05 {
                            (0.5 + d_in).clamp(0.0, 1.0)
                        } else {
                            let t = (0.5 + d_in / (blur_dev * 1.05)).clamp(0.0, 1.0);
                            t * t * (3.0 - 2.0 * t)
                        };
                        let cov = inside * inner_cov;
                        if cov > 0.001 {
                            self.blend(x, y, sh.color, cov);
                        }
                    }
                }
            } else {
                let srect = Rect::new(
                    rect.x + sh.x - sh.spread,
                    rect.y + sh.y - sh.spread,
                    rect.w + sh.spread * 2.0,
                    rect.h + sh.spread * 2.0,
                );
                if srect.w <= 0.0 || srect.h <= 0.0 {
                    continue;
                }
                let bounds = self.pixel_bounds(srect, sh.blur * 1.2 + 2.0);
                if bounds[2] <= bounds[0] || bounds[3] <= bounds[1] {
                    continue;
                }
                let scx = srect.x + srect.w * 0.5;
                let scy = srect.y + srect.h * 0.5;
                let shw = srect.w * 0.5;
                let shh = srect.h * 0.5;
                let srad = (radius + sh.spread).max(0.0).min(shw).min(shh);
                let blur_dev = sh.blur * sf;
                let reach = blur_dev * 1.1;
                for y in bounds[1]..bounds[3] {
                    for x in bounds[0]..bounds[2] {
                        let (lx, ly) = inv.apply(x as f32 + 0.5, y as f32 + 0.5);
                        let d = sd_round_rect(lx - scx, ly - scy, shw, shh, srad) * sf;
                        let cov = if blur_dev <= 0.05 {
                            (0.5 - d).clamp(0.0, 1.0)
                        } else {
                            if d >= reach {
                                continue;
                            }
                            let t = (0.5 - d / (blur_dev * 1.05)).clamp(0.0, 1.0);
                            t * t * (3.0 - 2.0 * t)
                        };
                        if cov > 0.001 {
                            self.blend(x, y, sh.color, cov);
                        }
                    }
                }
            }
        }
    }

    /// Frosted glass: blur whatever is already on the canvas behind a
    /// rounded rectangle, then lay a translucent tint over it.
    pub(crate) fn backdrop_blur(&mut self, rect: Rect, radius: f32, blur: f32, tint: Color) {
        if rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let Some(inv) = self.transform.inverse() else { return };
        let sf = self.sf();
        let dev = self.transform.map_rect(rect);
        let pad = 2.0;
        let region = self.clamp_bounds([
            (dev.x - pad).floor() as i32,
            (dev.y - pad).floor() as i32,
            (dev.x + dev.w + pad).ceil() as i32,
            (dev.y + dev.h + pad).ceil() as i32,
        ]);
        if region[2] <= region[0] || region[3] <= region[1] {
            return;
        }
        let w = (region[2] - region[0]) as usize;
        let h = (region[3] - region[1]) as usize;
        // Copy the backdrop region into a premultiplied RGBA float buffer.
        let mut buf = vec![0.0f32; w * h * 4];
        for y in 0..h {
            let ay = region[1] + y as i32;
            let ly = ay - self.offset.1;
            if ly < 0 || ly >= self.canvas.height as i32 {
                continue;
            }
            for x in 0..w {
                let ax = region[0] + x as i32;
                let lx = ax - self.offset.0;
                if lx < 0 || lx >= self.canvas.width as i32 {
                    continue;
                }
                let i = (ly as usize * self.canvas.width + lx as usize) * 4;
                let p = &self.canvas.pixels;
                let a = p[i + 3] as f32 / 255.0;
                let o = (y * w + x) * 4;
                buf[o] = p[i] as f32 * a;
                buf[o + 1] = p[i + 1] as f32 * a;
                buf[o + 2] = p[i + 2] as f32 * a;
                buf[o + 3] = p[i + 3] as f32;
            }
        }
        if blur > 0.05 {
            let r = ((blur * sf * 0.5).round() as usize).clamp(1, 128);
            let mut tmp = vec![0.0f32; w * h * 4];
            for _ in 0..3 {
                box_blur_h(&buf, &mut tmp, w, h, r);
                box_blur_v(&tmp, &mut buf, w, h, r);
            }
        }
        let cx = rect.x + rect.w * 0.5;
        let cy = rect.y + rect.h * 0.5;
        let (hw, hh) = (rect.w * 0.5, rect.h * 0.5);
        let rad = radius.min(hw).min(hh).max(0.0);
        let ta = tint.a as f32 / 255.0;
        for y in 0..h {
            let ay = region[1] + y as i32;
            for x in 0..w {
                let ax = region[0] + x as i32;
                let (lx, ly) = inv.apply(ax as f32 + 0.5, ay as f32 + 0.5);
                let d = sd_round_rect(lx - cx, ly - cy, hw, hh, rad) * sf;
                if d > 1.0 {
                    continue;
                }
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov <= 0.0 {
                    continue;
                }
                let o = (y * w + x) * 4;
                let ba = (buf[o + 3] / 255.0).clamp(0.0, 1.0);
                let (br, bg, bb) = if ba > 0.001 {
                    let inv_a = 1.0 / ba;
                    ((buf[o] * inv_a).clamp(0.0, 255.0), (buf[o + 1] * inv_a).clamp(0.0, 255.0), (buf[o + 2] * inv_a).clamp(0.0, 255.0))
                } else {
                    (0.0, 0.0, 0.0)
                };
                // Straight-alpha `tint over blurred backdrop`.
                let oa = ta + ba * (1.0 - ta);
                let color = if oa > 0.001 {
                    let inv_o = 1.0 / oa;
                    Color {
                        r: ((tint.r as f32 * ta + br * ba * (1.0 - ta)) * inv_o).round().clamp(0.0, 255.0) as u8,
                        g: ((tint.g as f32 * ta + bg * ba * (1.0 - ta)) * inv_o).round().clamp(0.0, 255.0) as u8,
                        b: ((tint.b as f32 * ta + bb * ba * (1.0 - ta)) * inv_o).round().clamp(0.0, 255.0) as u8,
                        a: (oa * 255.0).round().clamp(0.0, 255.0) as u8,
                    }
                } else {
                    Color::TRANSPARENT
                };
                if color.a > 0 {
                    self.mix(ax, ay, color, cov);
                }
            }
        }
    }

    /// Draw an RGBA image into a (optionally rounded) box with cover, contain
    /// or stretch fit and bilinear filtering.
    pub(crate) fn image(&mut self, rect: Rect, data: &ImageData, fit: ImageFit, radius: f32) {
        if rect.w <= 0.0 || rect.h <= 0.0 || data.width == 0 || data.height == 0 {
            return;
        }
        let Some(inv) = self.transform.inverse() else { return };
        let sf = self.sf();
        let bounds = self.pixel_bounds(rect, 1.5);
        if bounds[2] <= bounds[0] || bounds[3] <= bounds[1] {
            return;
        }
        let cx = rect.x + rect.w * 0.5;
        let cy = rect.y + rect.h * 0.5;
        let (hw, hh) = (rect.w * 0.5, rect.h * 0.5);
        let rad = radius.min(hw).min(hh).max(0.0);
        let iw = data.width as f32;
        let ih = data.height as f32;
        let (scale, offx, offy) = match fit {
            ImageFit::Stretch => (0.0f32, 0.0f32, 0.0f32),
            ImageFit::Cover => {
                let s = (rect.w / iw).max(rect.h / ih);
                (s, (rect.w - iw * s) * 0.5, (rect.h - ih * s) * 0.5)
            }
            ImageFit::Contain => {
                let s = (rect.w / iw).min(rect.h / ih);
                (s, (rect.w - iw * s) * 0.5, (rect.h - ih * s) * 0.5)
            }
        };
        let contain = matches!(fit, ImageFit::Contain);
        for y in bounds[1]..bounds[3] {
            for x in bounds[0]..bounds[2] {
                let (lx, ly) = inv.apply(x as f32 + 0.5, y as f32 + 0.5);
                let d = sd_round_rect(lx - cx, ly - cy, hw, hh, rad) * sf;
                if d > 1.0 {
                    continue;
                }
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov <= 0.0 {
                    continue;
                }
                let ux = lx - rect.x;
                let uy = ly - rect.y;
                let (tx, ty) = if scale > 0.0 {
                    ((ux - offx) / scale - 0.5, (uy - offy) / scale - 0.5)
                } else {
                    ((ux / rect.w) * iw - 0.5, (uy / rect.h) * ih - 0.5)
                };
                if contain && (tx < -0.5 || ty < -0.5 || tx > iw - 0.5 || ty > ih - 0.5) {
                    continue;
                }
                let c = data.sample(tx, ty);
                if c.a > 0 {
                    self.blend(x, y, c, cov);
                }
            }
        }
    }

    /// Fill and/or stroke a vector path. Fill uses a 4× supersampled
    /// non-zero winding scanline; stroke uses an analytic per-pixel distance
    /// to the flattened, dashed segments.
    pub(crate) fn path(&mut self, path: &PathData, fill: Option<&Paint>, stroke: Option<&Stroke>) {
        if path.segs.is_empty() {
            return;
        }
        let Some(inv) = self.transform.inverse() else { return };
        let sf = self.sf();
        let polys = flatten_local(path, sf);
        if polys.is_empty() {
            return;
        }
        let local_bounds = path.bounds();
        // ---- Fill ----
        if let Some(paint) = fill {
            let mut dev_polys: Vec<Vec<(f32, f32)>> = Vec::with_capacity(polys.len());
            let mut minx = f32::INFINITY;
            let mut miny = f32::INFINITY;
            let mut maxx = f32::NEG_INFINITY;
            let mut maxy = f32::NEG_INFINITY;
            for (pts, _) in &polys {
                let dp: Vec<(f32, f32)> = pts.iter().map(|(x, y)| self.transform.apply(*x, *y)).collect();
                for (x, y) in &dp {
                    minx = minx.min(*x);
                    miny = miny.min(*y);
                    maxx = maxx.max(*x);
                    maxy = maxy.max(*y);
                }
                dev_polys.push(dp);
            }
            let bounds = self.clamp_bounds([
                (minx - 1.0).floor() as i32,
                (miny - 1.0).floor() as i32,
                (maxx + 1.0).ceil() as i32,
                (maxy + 1.0).ceil() as i32,
            ]);
            if bounds[2] > bounds[0] && bounds[3] > bounds[1] {
                let x0 = bounds[0];
                let y0 = bounds[1];
                let w = (bounds[2] - bounds[0]) as usize;
                let h = (bounds[3] - bounds[1]) as usize;
                let mut cov = vec![0.0f32; w * h];
                // Edge list: (xa, ya, xb, yb) with the closing edge included.
                let mut edges: Vec<(f32, f32, f32, f32)> = Vec::new();
                for dp in &dev_polys {
                    for i in 0..dp.len() {
                        let a = dp[i];
                        let b = dp[(i + 1) % dp.len()];
                        if (a.1 - b.1).abs() > 1e-6 {
                            edges.push((a.0, a.1, b.0, b.1));
                        }
                    }
                }
                let mut xs: Vec<(f32, i32)> = Vec::new();
                let gb = local_bounds.unwrap_or(Rect::new(0.0, 0.0, 1.0, 1.0));
                for y in y0..(y0 + h as i32) {
                    let row = (y - y0) as usize * w;
                    let mut any = false;
                    for sub in 0..4 {
                        let sy = y as f32 + (sub as f32 + 0.5) * 0.25;
                        xs.clear();
                        for &(xa, ya, xb, yb) in &edges {
                            if (ya <= sy && yb > sy) || (yb <= sy && ya > sy) {
                                let x = xa + (sy - ya) / (yb - ya) * (xb - xa);
                                xs.push((x, if yb > ya { 1 } else { -1 }));
                            }
                        }
                        if xs.len() < 2 {
                            continue;
                        }
                        xs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
                        let mut winding = 0i32;
                        let mut span_start = 0.0f32;
                        for &(x, dir) in xs.iter() {
                            if winding != 0 && x > span_start {
                                let px0 = span_start.max(x0 as f32);
                                let px1 = x.min((x0 + w as i32) as f32);
                                if px1 > px0 {
                                    let i0 = (px0.floor() as i32 - x0).max(0) as usize;
                                    let i1 = ((px1.ceil() as i32 - x0).min(w as i32)).max(0) as usize;
                                    for i in i0..i1 {
                                        let left = (x0 + i as i32) as f32;
                                        let overlap = (px1.min(left + 1.0) - px0.max(left)).clamp(0.0, 1.0);
                                        if overlap > 0.0 {
                                            cov[row + i] += overlap * 0.25;
                                            any = true;
                                        }
                                    }
                                }
                            }
                            winding += dir;
                            span_start = x;
                        }
                    }
                    if !any {
                        continue;
                    }
                    for i in 0..w {
                        let c = cov[row + i];
                        if c <= 0.001 {
                            continue;
                        }
                        let x = x0 + i as i32;
                        let color = match paint {
                            Paint::Solid(col) => *col,
                            Paint::Gradient(g) => {
                                let (lx, ly) = inv.apply(x as f32 + 0.5, y as f32 + 0.5);
                                g.sample(gradient_t(g, gb, lx, ly))
                            }
                        };
                        if color.a > 0 {
                            self.blend(x, y, color, c.clamp(0.0, 1.0));
                        }
                    }
                }
            }
        }
        // ---- Stroke ----
        if let Some(st) = stroke {
            if st.color.a == 0 || st.width <= 0.0 {
                return;
            }
            let half = st.width * 0.5;
            let cap = match st.cap {
                LineCap::Round => Cap::Round,
                LineCap::Butt => Cap::Butt,
                LineCap::Square => Cap::Square,
            };
            // Build dashed polylines (in local space) and their segment lists.
            let mut segs: Vec<((f32, f32), (f32, f32), Cap, Cap)> = Vec::new();
            for (pts, closed) in &polys {
                let mut pts = pts.clone();
                if *closed {
                    if let Some(first) = pts.first().copied() {
                        if pts.last().copied() != Some(first) {
                            pts.push(first);
                        }
                    }
                }
                let pieces: Vec<Vec<(f32, f32)>> = if st.dash.is_empty() {
                    vec![pts]
                } else {
                    dash_polyline(&pts, &st.dash, st.dash_offset)
                };
                for piece in pieces {
                    if piece.len() < 2 {
                        continue;
                    }
                    let n = piece.len() - 1;
                    for i in 0..n {
                        let start_cap = if i == 0 { cap } else { Cap::Round };
                        let end_cap = if i == n - 1 { cap } else { Cap::Round };
                        segs.push((piece[i], piece[i + 1], start_cap, end_cap));
                    }
                }
            }
            if segs.is_empty() {
                return;
            }
            // Local bounds of the stroke, expanded by half width.
            let mut minx = f32::INFINITY;
            let mut miny = f32::INFINITY;
            let mut maxx = f32::NEG_INFINITY;
            let mut maxy = f32::NEG_INFINITY;
            for &(a, b, _, _) in &segs {
                for p in [a, b] {
                    minx = minx.min(p.0);
                    miny = miny.min(p.1);
                    maxx = maxx.max(p.0);
                    maxy = maxy.max(p.1);
                }
            }
            let local_rect = Rect::new(minx - half, miny - half, (maxx - minx) + st.width, (maxy - miny) + st.width);
            let bounds = self.pixel_bounds(local_rect, 2.0);
            if bounds[2] <= bounds[0] || bounds[3] <= bounds[1] {
                return;
            }
            let x0 = bounds[0];
            let y0 = bounds[1];
            let w = (bounds[2] - bounds[0]) as usize;
            let h = (bounds[3] - bounds[1]) as usize;
            let mut dist = vec![f32::INFINITY; w * h];
            let half_dev = half * sf;
            for &(a, b, sc, ec) in &segs {
                let da = self.transform.apply(a.0, a.1);
                let db = self.transform.apply(b.0, b.1);
                let pad = half_dev + 2.0;
                let sx0 = ((da.0.min(db.0) - pad).floor() as i32).max(x0);
                let sy0 = ((da.1.min(db.1) - pad).floor() as i32).max(y0);
                let sx1 = ((da.0.max(db.0) + pad).ceil() as i32).min(x0 + w as i32);
                let sy1 = ((da.1.max(db.1) + pad).ceil() as i32).min(y0 + h as i32);
                if sx1 <= sx0 || sy1 <= sy0 {
                    continue;
                }
                for y in sy0..sy1 {
                    let row = (y - y0) as usize * w;
                    for x in sx0..sx1 {
                        let (lx, ly) = inv.apply(x as f32 + 0.5, y as f32 + 0.5);
                        let d = seg_sdf((lx, ly), a, b, half, sc, ec) * sf;
                        let idx = row + (x - x0) as usize;
                        if d < dist[idx] {
                            dist[idx] = d;
                        }
                    }
                }
            }
            for y in y0..(y0 + h as i32) {
                let row = (y - y0) as usize * w;
                for x in x0..(x0 + w as i32) {
                    let d = dist[row + (x - x0) as usize];
                    if d > 0.75 {
                        continue;
                    }
                    let cov = (0.5 - d).clamp(0.0, 1.0);
                    if cov > 0.0 {
                        self.blend(x, y, st.color, cov);
                    }
                }
            }
        }
    }
}

// Keep the raw helpers referenced so unused-import warnings never appear if
// the implementation above changes shape.
#[allow(dead_code)]
fn _helpers_used(pixels: &mut [u8], stride: usize, x: usize, y: usize, color: Color) {
    blend_pixel(pixels, stride, x, y, color, 0.5);
    mix_pixel(pixels, stride, x, y, color, 0.5);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raster::render;
    use cantle_ui_core::RenderCommand;

    fn px(canvas: &crate::raster::Canvas, x: usize, y: usize) -> [u8; 4] {
        canvas.pixel(x, y)
    }

    #[test]
    fn linear_gradient_interpolates_across_rect() {
        let g = Gradient::linear(0.0, Color::rgb(255, 0, 0), Color::rgb(0, 0, 255));
        let cmd = RenderCommand::gradient(Rect::new(0.0, 0.0, 100.0, 20.0), 0.0, g);
        let c = render(&[cmd], 100.0, 20.0, 1.0);
        let left = px(&c, 2, 10);
        let mid = px(&c, 50, 10);
        let right = px(&c, 97, 10);
        assert!(left[0] > 230 && left[2] < 30, "left should be red: {:?}", left);
        assert!(mid[0] > 100 && mid[0] < 160 && mid[2] > 100 && mid[2] < 160, "mid should be purple: {:?}", mid);
        assert!(right[2] > 230 && right[0] < 30, "right should be blue: {:?}", right);
    }

    #[test]
    fn radial_and_conic_gradients_render() {
        let g = Gradient::radial(Color::rgb(255, 255, 255), Color::rgb(0, 0, 0));
        let cmd = RenderCommand::gradient(Rect::new(0.0, 0.0, 80.0, 80.0), 0.0, g);
        let c = render(&[cmd], 80.0, 80.0, 1.0);
        assert!(px(&c, 40, 40)[0] > 240);
        assert!(px(&c, 1, 1)[0] < 60);
        let g = Gradient::conic(0.0, Color::rgb(255, 0, 0), Color::rgb(255, 0, 0));
        let cmd = RenderCommand::gradient(Rect::new(0.0, 0.0, 40.0, 40.0), 0.0, g);
        let c = render(&[cmd], 40.0, 40.0, 1.0);
        assert_eq!(px(&c, 20, 20)[0], 255);
    }

    #[test]
    fn shadow_darkens_outside_and_spread_grows_it() {
        let sh = BoxShadow::drop(0.0, 6.0, 12.0, Color::rgba(0, 0, 0, 200));
        let cmd = RenderCommand::shadows(Rect::new(20.0, 20.0, 40.0, 40.0), 8.0, vec![sh]);
        let c = render(&[cmd], 80.0, 90.0, 1.0);
        // Just below the box, inside the shadow falloff.
        let below = px(&c, 40, 63);
        assert!(below[3] > 20 && below[3] < 230, "shadow alpha at (40,63): {:?}", below);
        // Far away stays transparent.
        assert_eq!(px(&c, 79, 89)[3], 0);
        // A spread shadow reaches further.
        let wide = BoxShadow::drop(0.0, 0.0, 0.0, Color::rgba(0, 0, 0, 255)).spread(10.0);
        let cmd = RenderCommand::shadows(Rect::new(20.0, 20.0, 40.0, 40.0), 0.0, vec![wide]);
        let c = render(&[cmd], 80.0, 80.0, 1.0);
        assert_eq!(px(&c, 15, 40)[3], 255);
        assert_eq!(px(&c, 5, 40)[3], 0);
    }

    #[test]
    fn inset_shadow_draws_inside_only() {
        let sh = BoxShadow::inner(0.0, 4.0, 0.0, 0.0, Color::rgba(0, 0, 0, 255));
        let cmd = RenderCommand::shadows(Rect::new(10.0, 10.0, 60.0, 60.0), 0.0, vec![sh]);
        let c = render(&[cmd], 80.0, 80.0, 1.0);
        // Top inner band is shadowed by the downward offset.
        assert!(px(&c, 40, 12)[3] > 200);
        // Bottom inner band is clear.
        assert_eq!(px(&c, 40, 68)[3], 0);
        // Outside is never painted.
        assert_eq!(px(&c, 5, 40)[3], 0);
    }

    #[test]
    fn backdrop_blur_blurs_and_tints() {
        // Black/white stripes behind the glass.
        let mut cmds = Vec::new();
        for i in 0..20 {
            let col = if i % 2 == 0 { Color::rgb(0, 0, 0) } else { Color::rgb(255, 255, 255) };
            cmds.push(RenderCommand::fill(Rect::new(i as f32 * 5.0, 0.0, 5.0, 60.0), col, 0.0));
        }
        cmds.push(RenderCommand::BackdropBlur { rect: Rect::new(20.0, 10.0, 60.0, 40.0), radius: 0.0, blur: 12.0, tint: Color::rgba(255, 255, 255, 40) });
        let c = render(&cmds, 100.0, 60.0, 1.0);
        let inside = px(&c, 50, 30);
        // Blurring high-contrast stripes yields mid grey, brightened by the tint.
        assert!(inside[0] > 110 && inside[0] < 250, "blurred stripe: {:?}", inside);
        // The blur must preserve the backdrop's opacity: the box-blur window
        // has to hold all `2r + 1` samples, otherwise the glass turns
        // translucent and everything behind it darkens.
        assert_eq!(inside[3], 255, "frosted glass over an opaque backdrop stays opaque: {:?}", inside);
        // Outside the glass the stripes stay pure black or white.
        let outside = px(&c, 2, 30);
        assert!(outside[0] == 0 || outside[0] == 255);
        // Blurring a flat colour is a no-op: the pixel must be unchanged.
        let flat = render(
            &[
                RenderCommand::fill(Rect::new(0.0, 0.0, 80.0, 40.0), Color::rgb(200, 100, 50), 0.0),
                RenderCommand::BackdropBlur { rect: Rect::new(10.0, 5.0, 60.0, 30.0), radius: 0.0, blur: 10.0, tint: Color::TRANSPARENT },
            ],
            80.0,
            40.0,
            1.0,
        );
        let flat_px = px(&flat, 40, 20);
        assert!((flat_px[0] as i32 - 200).abs() <= 1 && (flat_px[1] as i32 - 100).abs() <= 1 && (flat_px[2] as i32 - 50).abs() <= 1, "flat blur: {:?}", flat_px);
        assert_eq!(flat_px[3], 255);
        // The same holds for the group blur used by `PushBlur`.
        let mut canvas = crate::raster::Canvas::new(64, 32);
        for y in 0..32 {
            for x in 0..64 {
                let i = (y * 64 + x) * 4;
                canvas.pixels[i] = 180;
                canvas.pixels[i + 1] = 90;
                canvas.pixels[i + 2] = 40;
                canvas.pixels[i + 3] = 255;
            }
        }
        crate::raster::blur_canvas(&mut canvas, 8.0);
        let mid = (16 * 64 + 32) * 4;
        assert_eq!(&canvas.pixels[mid..mid + 4], &[180, 90, 40, 255], "blur_canvas keeps a flat opaque layer intact");
    }

    #[test]
    fn image_fit_modes_place_pixels() {
        // 2×1 image: left red, right blue.
        let data = ImageData::from_rgba(2, 1, vec![255, 0, 0, 255, 0, 0, 255, 255]).unwrap();
        // Stretch into a 40×20 box.
        let cmd = RenderCommand::image(Rect::new(0.0, 0.0, 40.0, 20.0), data.clone(), ImageFit::Stretch, 0.0);
        let c = render(&[cmd.clone()], 40.0, 20.0, 1.0);
        assert!(px(&c, 5, 10)[0] > 200 && px(&c, 5, 10)[2] < 60);
        assert!(px(&c, 35, 10)[2] > 200 && px(&c, 35, 10)[0] < 60);
        // Contain in a 40×40 box: image is 40×20 centered vertically, letterboxed.
        let cmd = RenderCommand::image(Rect::new(0.0, 0.0, 40.0, 40.0), data.clone(), ImageFit::Contain, 0.0);
        let c = render(&[cmd], 40.0, 40.0, 1.0);
        assert_eq!(px(&c, 20, 2)[3], 0, "letterbox should be transparent");
        assert!(px(&c, 5, 20)[0] > 200);
        // Cover in a 20×40 box: scales up to 80×40, cropping the middle.
        let cmd = RenderCommand::image(Rect::new(0.0, 0.0, 20.0, 40.0), data, ImageFit::Cover, 0.0);
        let c = render(&[cmd], 20.0, 40.0, 1.0);
        assert_eq!(px(&c, 10, 20)[3], 255);
        let left = px(&c, 0, 20);
        let right = px(&c, 19, 20);
        assert!(left[0] > 100 && right[2] > 100, "cover crops: {:?} {:?}", left, right);
    }

    #[test]
    fn rounded_image_corners_are_transparent() {
        let data = ImageData::solid(8, 8, Color::rgb(0, 200, 0));
        let cmd = RenderCommand::image(Rect::new(0.0, 0.0, 40.0, 40.0), data, ImageFit::Stretch, 12.0);
        let c = render(&[cmd], 40.0, 40.0, 1.0);
        assert_eq!(px(&c, 1, 1)[3], 0);
        assert_eq!(px(&c, 20, 20)[3], 255);
    }

    #[test]
    fn path_fill_and_stroke_render() {
        let tri = PathData::new().move_to(10.0, 10.0).line_to(50.0, 10.0).line_to(30.0, 50.0).close();
        let cmd = RenderCommand::path(tri.clone(), Some(Paint::Solid(Color::rgb(0, 128, 255))), None);
        let c = render(&[cmd], 60.0, 60.0, 1.0);
        assert_eq!(px(&c, 30, 20)[2], 255);
        assert_eq!(px(&c, 2, 2)[3], 0);
        let st = Stroke::new(4.0, Color::rgb(255, 0, 0));
        let cmd = RenderCommand::path(tri, None, Some(st));
        let c = render(&[cmd], 60.0, 60.0, 1.0);
        // On the top edge and clear of the interior.
        let edge = px(&c, 30, 10);
        assert!(edge[0] > 200 && edge[1] < 40, "stroke pixel: {:?}", edge);
        assert_eq!(px(&c, 30, 30)[3], 0);
    }

    #[test]
    fn path_curves_caps_joins_and_dashes() {
        // A cubic wave.
        let wave = PathData::new().move_to(0.0, 20.0).cubic_to(10.0, 0.0, 30.0, 40.0, 40.0, 20.0);
        let st = Stroke::new(3.0, Color::rgb(0, 0, 0)).cap(LineCap::Round);
        let cmd = RenderCommand::path(wave.clone(), None, Some(st));
        let c = render(&[cmd], 40.0, 40.0, 1.0);
        let painted: usize = c.pixels.chunks_exact(4).filter(|p| p[3] > 128).count();
        assert!(painted > 80, "curve should paint a visible line: {painted}");
        // Dashed line leaves gaps.
        let line = PathData::new().move_to(0.0, 10.0).line_to(100.0, 10.0);
        let dashed = Stroke::new(4.0, Color::rgb(0, 0, 0)).cap(LineCap::Butt).dash(&[10.0, 10.0], 0.0);
        let cmd = RenderCommand::path(line, None, Some(dashed));
        let c = render(&[cmd], 100.0, 20.0, 1.0);
        let on = px(&c, 5, 10)[3];
        let off = px(&c, 15, 10)[3];
        assert!(on > 200, "dash on: {:?}", on);
        assert_eq!(off, 0, "dash gap should be empty");
        // Butt caps stop at the endpoint; square caps extend by half width.
        let dot = PathData::new().move_to(10.0, 10.0).line_to(10.0, 10.0);
        let square = Stroke::new(6.0, Color::rgb(0, 0, 0)).cap(LineCap::Square);
        let cmd = RenderCommand::path(dot.clone(), None, Some(square));
        let c = render(&[cmd], 20.0, 20.0, 1.0);
        assert!(px(&c, 10, 7)[3] > 100, "square cap extends: {:?}", px(&c, 10, 7));
        let butt = Stroke::new(6.0, Color::rgb(0, 0, 0)).cap(LineCap::Butt);
        let cmd = RenderCommand::path(dot, None, Some(butt));
        let c = render(&[cmd], 20.0, 20.0, 1.0);
        assert_eq!(px(&c, 10, 7)[3], 0);
    }

    #[test]
    fn gradient_filled_path_uses_path_bounds() {
        let rect = PathData::rect(Rect::new(0.0, 0.0, 60.0, 30.0), 0.0);
        let g = Gradient::linear(0.0, Color::rgb(255, 0, 0), Color::rgb(0, 0, 255));
        let cmd = RenderCommand::path(rect, Some(Paint::Gradient(g)), None);
        let c = render(&[cmd], 60.0, 30.0, 1.0);
        let l = px(&c, 3, 15);
        let r = px(&c, 57, 15);
        assert!(l[0] > 220 && l[2] < 40, "left: {:?}", l);
        assert!(r[2] > 220 && r[0] < 40, "right: {:?}", r);
    }
}
