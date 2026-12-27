//! The display list: what a paint pass produces and what renderers consume.
//!
//! `Ui::dispatch` / `Ui::frame` return `Vec<RenderCommand>` in absolute window
//! coordinates. The software rasterizer (`cantle-ui-render`), the SVG renderer
//! and the HTML renderer all consume the same list, so every backend draws the
//! same picture.
//!
//! The list is a small vector-graphics format of its own:
//!
//! * shapes — rounded rects, circles, lines, polylines, arcs and arbitrary
//!   vector [`PathData`] with fill and stroke;
//! * paint — solid colors and linear / radial / conic [`Gradient`]s;
//! * effects — layered [`BoxShadow`]s (outer and inset, with spread), group
//!   opacity, rounded clips, affine [`Transform`]s, element blur and backdrop
//!   blur (frosted glass);
//! * content — text and RGBA [`ImageData`] with cover / contain / stretch fit.

use std::sync::Arc;
use crate::layout::Rect;
use crate::theme::{Border, Color, Shadow, Weight};

/// Horizontal text alignment inside the command's box.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

/// A 2D affine transform in the same layout as CSS `matrix(a, b, c, d, e, f)`:
///
/// ```text
/// x' = a·x + c·y + e
/// y' = b·x + d·y + f
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub e: f32,
    pub f: f32,
}

impl Default for Transform {
    fn default() -> Transform {
        Transform::identity()
    }
}

impl Transform {
    /// The identity transform.
    pub const fn identity() -> Transform {
        Transform { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: 0.0, f: 0.0 }
    }

    /// Pure translation.
    pub const fn translate(tx: f32, ty: f32) -> Transform {
        Transform { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: tx, f: ty }
    }

    /// Scale about the origin.
    pub const fn scale(sx: f32, sy: f32) -> Transform {
        Transform { a: sx, b: 0.0, c: 0.0, d: sy, e: 0.0, f: 0.0 }
    }

    /// Rotation in degrees, clockwise on screen (y grows downward).
    pub fn rotate(deg: f32) -> Transform {
        let (s, c) = deg.to_radians().sin_cos();
        Transform { a: c, b: s, c: -s, d: c, e: 0.0, f: 0.0 }
    }

    /// Skew in degrees along each axis.
    pub fn skew(deg_x: f32, deg_y: f32) -> Transform {
        Transform { a: 1.0, b: deg_y.to_radians().tan(), c: deg_x.to_radians().tan(), d: 1.0, e: 0.0, f: 0.0 }
    }

    /// Apply `self` first, then `next` (matrix product `next · self`).
    pub fn then(self, next: Transform) -> Transform {
        Transform {
            a: next.a * self.a + next.c * self.b,
            b: next.b * self.a + next.d * self.b,
            c: next.a * self.c + next.c * self.d,
            d: next.b * self.c + next.d * self.d,
            e: next.a * self.e + next.c * self.f + next.e,
            f: next.b * self.e + next.d * self.f + next.f,
        }
    }

    /// Rotate / scale / skew about `(ox, oy)`.
    pub fn around(self, ox: f32, oy: f32) -> Transform {
        Transform::translate(-ox, -oy).then(self).then(Transform::translate(ox, oy))
    }

    /// Map a point through the transform.
    pub fn apply(self, x: f32, y: f32) -> (f32, f32) {
        (self.a * x + self.c * y + self.e, self.b * x + self.d * y + self.f)
    }

    /// Determinant (signed area scale factor).
    pub fn determinant(self) -> f32 {
        self.a * self.d - self.b * self.c
    }

    /// Inverse transform, or `None` when the matrix is singular.
    pub fn inverse(self) -> Option<Transform> {
        let det = self.determinant();
        if det.abs() < 1e-9 {
            return None;
        }
        let inv = 1.0 / det;
        Some(Transform {
            a: self.d * inv,
            b: -self.b * inv,
            c: -self.c * inv,
            d: self.a * inv,
            e: (self.c * self.f - self.d * self.e) * inv,
            f: (self.b * self.e - self.a * self.f) * inv,
        })
    }

    /// Is this (within rounding) the identity?
    pub fn is_identity(self) -> bool {
        (self.a - 1.0).abs() < 1e-6
            && self.b.abs() < 1e-6
            && self.c.abs() < 1e-6
            && (self.d - 1.0).abs() < 1e-6
            && self.e.abs() < 1e-6
            && self.f.abs() < 1e-6
    }

    /// Axis-aligned bounding box of a transformed rectangle.
    pub fn map_rect(self, rect: Rect) -> Rect {
        let pts = [
            self.apply(rect.x, rect.y),
            self.apply(rect.right(), rect.y),
            self.apply(rect.right(), rect.bottom()),
            self.apply(rect.x, rect.bottom()),
        ];
        let (mut min_x, mut min_y, mut max_x, mut max_y) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for (x, y) in pts {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
        Rect::new(min_x, min_y, max_x - min_x, max_y - min_y)
    }

    /// Approximate uniform scale factor `sqrt(|det|)` — used to scale blur
    /// radii and stroke widths under transforms.
    pub fn scale_factor(self) -> f32 {
        self.determinant().abs().sqrt()
    }
}

/// One color stop of a gradient. `offset` is in `0.0..=1.0`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GradientStop {
    pub offset: f32,
    pub color: Color,
}

impl GradientStop {
    pub fn new(offset: f32, color: Color) -> GradientStop {
        GradientStop { offset, color }
    }
}

/// Geometry of a gradient paint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GradientKind {
    /// Linear gradient at `angle_deg` (0 = left → right, 90 = top → bottom,
    /// matching CSS `linear-gradient` angles).
    Linear { angle_deg: f32 },
    /// Radial gradient. `cx`/`cy` are fractions of the rect (`0.5, 0.5` is the
    /// center), `radius` is a fraction of the rect's larger dimension
    /// (`0.0` means "to the farthest corner").
    Radial { cx: f32, cy: f32, radius: f32 },
    /// Conic (sweep) gradient around the rect center starting at `start_deg`.
    Conic { start_deg: f32 },
}

/// A gradient paint: geometry + stops, sorted by offset on construction.
#[derive(Clone, Debug, PartialEq)]
pub struct Gradient {
    pub kind: GradientKind,
    pub stops: Vec<GradientStop>,
}

impl Gradient {
    pub fn new(kind: GradientKind, stops: Vec<GradientStop>) -> Gradient {
        Gradient { kind, stops }
    }

    /// Linear gradient between two colors (the common case).
    pub fn linear(angle_deg: f32, from: Color, to: Color) -> Gradient {
        Gradient::new(GradientKind::Linear { angle_deg }, vec![GradientStop::new(0.0, from), GradientStop::new(1.0, to)])
    }

    /// Multi-stop linear gradient.
    pub fn linear_stops(angle_deg: f32, stops: Vec<GradientStop>) -> Gradient {
        Gradient::new(GradientKind::Linear { angle_deg }, stops)
    }

    /// Radial gradient between two colors. `radius == 0` reaches the farthest
    /// corner of the painted rect.
    pub fn radial(from: Color, to: Color) -> Gradient {
        Gradient::new(GradientKind::Radial { cx: 0.5, cy: 0.5, radius: 0.0 }, vec![GradientStop::new(0.0, from), GradientStop::new(1.0, to)])
    }

    /// Multi-stop radial gradient centered at `(cx, cy)` (rect fractions).
    pub fn radial_stops(cx: f32, cy: f32, radius: f32, stops: Vec<GradientStop>) -> Gradient {
        Gradient::new(GradientKind::Radial { cx, cy, radius }, stops)
    }

    /// Conic gradient between two colors.
    pub fn conic(start_deg: f32, from: Color, to: Color) -> Gradient {
        Gradient::new(GradientKind::Conic { start_deg }, vec![GradientStop::new(0.0, from), GradientStop::new(1.0, to)])
    }

    /// Evaluate the gradient at parameter `t` (`0.0..=1.0`, clamped).
    pub fn sample(&self, t: f32) -> Color {
        let t = t.clamp(0.0, 1.0);
        if self.stops.is_empty() {
            return Color::TRANSPARENT;
        }
        let first = self.stops[0];
        if t <= first.offset {
            return first.color;
        }
        for pair in self.stops.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if t <= b.offset {
                let span = (b.offset - a.offset).max(1e-6);
                return a.color.mix(b.color, (t - a.offset) / span);
            }
        }
        self.stops[self.stops.len() - 1].color
    }

    /// Sort stops by offset (stable) and clamp offsets into `0..=1`.
    pub fn normalized(mut self) -> Gradient {
        for s in &mut self.stops {
            s.offset = s.offset.clamp(0.0, 1.0);
        }
        self.stops.sort_by(|a, b| a.offset.partial_cmp(&b.offset).unwrap_or(std::cmp::Ordering::Equal));
        self
    }
}

/// A fill paint: solid color or gradient.
#[derive(Clone, Debug, PartialEq)]
pub enum Paint {
    Solid(Color),
    Gradient(Gradient),
}

impl From<Color> for Paint {
    fn from(c: Color) -> Paint {
        Paint::Solid(c)
    }
}

impl From<Gradient> for Paint {
    fn from(g: Gradient) -> Paint {
        Paint::Gradient(g)
    }
}

/// A drop shadow with blur, spread and optional inset mode.
///
/// `spread` grows (positive) or shrinks (negative) the shadow's silhouette
/// before blurring — exactly like CSS `box-shadow`'s fourth length.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxShadow {
    pub x: f32,
    pub y: f32,
    /// Blur radius (falloff distance) in logical pixels.
    pub blur: f32,
    /// Silhouette growth in logical pixels.
    pub spread: f32,
    pub color: Color,
    /// Draw the shadow inside the box instead of behind it.
    pub inset: bool,
}

impl BoxShadow {
    pub fn new(x: f32, y: f32, blur: f32, spread: f32, color: Color) -> BoxShadow {
        BoxShadow { x, y, blur, spread, color, inset: false }
    }

    /// Outer shadow with zero spread.
    pub fn drop(x: f32, y: f32, blur: f32, color: Color) -> BoxShadow {
        BoxShadow::new(x, y, blur, 0.0, color)
    }

    /// Inner shadow.
    pub fn inner(x: f32, y: f32, blur: f32, spread: f32, color: Color) -> BoxShadow {
        BoxShadow { x, y, blur, spread, color, inset: true }
    }

    pub fn spread(mut self, spread: f32) -> BoxShadow {
        self.spread = spread;
        self
    }

    pub fn inset(mut self) -> BoxShadow {
        self.inset = true;
        self
    }

    /// Convert a legacy [`Shadow`] into a [`BoxShadow`].
    pub fn from_shadow(s: Shadow) -> BoxShadow {
        BoxShadow { x: s.x, y: s.y, blur: s.blur, spread: 0.0, color: s.color, inset: false }
    }
}

/// Vector path segment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PathSeg {
    MoveTo(f32, f32),
    LineTo(f32, f32),
    QuadTo(f32, f32, f32, f32),
    CubicTo(f32, f32, f32, f32, f32, f32),
    Close,
}

/// A resolution-independent vector path (SVG path syntax subset).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct PathData {
    pub segs: Vec<PathSeg>,
}

impl PathData {
    pub fn new() -> PathData {
        PathData { segs: Vec::new() }
    }

    pub fn is_empty(&self) -> bool {
        self.segs.is_empty()
    }

    pub fn move_to(mut self, x: f32, y: f32) -> PathData {
        self.segs.push(PathSeg::MoveTo(x, y));
        self
    }
    pub fn line_to(mut self, x: f32, y: f32) -> PathData {
        self.segs.push(PathSeg::LineTo(x, y));
        self
    }
    pub fn quad_to(mut self, cx: f32, cy: f32, x: f32, y: f32) -> PathData {
        self.segs.push(PathSeg::QuadTo(cx, cy, x, y));
        self
    }
    pub fn cubic_to(mut self, c1x: f32, c1y: f32, c2x: f32, c2y: f32, x: f32, y: f32) -> PathData {
        self.segs.push(PathSeg::CubicTo(c1x, c1y, c2x, c2y, x, y));
        self
    }
    pub fn close(mut self) -> PathData {
        self.segs.push(PathSeg::Close);
        self
    }

    /// Closed rectangle path with optional corner radius.
    pub fn rect(rect: Rect, radius: f32) -> PathData {
        let r = radius.clamp(0.0, rect.w.min(rect.h) * 0.5);
        if r <= 0.0 {
            return PathData::new()
                .move_to(rect.x, rect.y)
                .line_to(rect.right(), rect.y)
                .line_to(rect.right(), rect.bottom())
                .line_to(rect.x, rect.bottom())
                .close();
        }
        let k = r * 0.5522848;
        let (x0, y0, x1, y1) = (rect.x, rect.y, rect.right(), rect.bottom());
        PathData::new()
            .move_to(x0 + r, y0)
            .line_to(x1 - r, y0)
            .cubic_to(x1 - r + k, y0, x1, y0 + r - k, x1, y0 + r)
            .line_to(x1, y1 - r)
            .cubic_to(x1, y1 - r + k, x1 - r + k, y1, x1 - r, y1)
            .line_to(x0 + r, y1)
            .cubic_to(x0 + r - k, y1, x0, y1 - r + k, x0, y1 - r)
            .line_to(x0, y0 + r)
            .cubic_to(x0, y0 + r - k, x0 + r - k, y0, x0 + r, y0)
            .close()
    }

    /// Closed ellipse path (circle when `rx == ry`).
    pub fn ellipse(cx: f32, cy: f32, rx: f32, ry: f32) -> PathData {
        let kx = rx * 0.5522848;
        let ky = ry * 0.5522848;
        PathData::new()
            .move_to(cx + rx, cy)
            .cubic_to(cx + rx, cy + ky, cx + kx, cy + ry, cx, cy + ry)
            .cubic_to(cx - kx, cy + ry, cx - rx, cy + ky, cx - rx, cy)
            .cubic_to(cx - rx, cy - ky, cx - kx, cy - ry, cx, cy - ry)
            .cubic_to(cx + kx, cy - ry, cx + rx, cy - ky, cx + rx, cy)
            .close()
    }

    /// Parse an SVG path data string (`M L H V Q C S T Z`, absolute and
    /// relative). Arcs (`A`) are not supported and yield `None`.
    pub fn parse(d: &str) -> Option<PathData> {
        #[derive(Clone, Copy)]
        enum Tok {
            Cmd(char),
            Num(f32),
        }
        let mut tokens: Vec<Tok> = Vec::new();
        let bytes = d.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            let c = bytes[i] as char;
            if c.is_ascii_whitespace() || c == ',' {
                i += 1;
                continue;
            }
            if c.is_ascii_alphabetic() {
                if !matches!(c, 'M' | 'm' | 'L' | 'l' | 'H' | 'h' | 'V' | 'v' | 'Q' | 'q' | 'C' | 'c' | 'S' | 's' | 'T' | 't' | 'Z' | 'z') {
                    return None;
                }
                tokens.push(Tok::Cmd(c));
                i += 1;
                continue;
            }
            let start = i;
            if bytes[i] == b'-' || bytes[i] == b'+' {
                i += 1;
            }
            let mut digits = false;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
                digits = true;
            }
            if i < bytes.len() && bytes[i] == b'.' {
                i += 1;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                    digits = true;
                }
            }
            if !digits {
                return None;
            }
            if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
                let save = i;
                i += 1;
                if i < bytes.len() && (bytes[i] == b'-' || bytes[i] == b'+') {
                    i += 1;
                }
                let mut exp_digits = false;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                    exp_digits = true;
                }
                if !exp_digits {
                    i = save;
                }
            }
            let num: f32 = d[start..i].parse().ok()?;
            tokens.push(Tok::Num(num));
        }

        let mut path = PathData::new();
        let mut idx = 0;
        let mut cur = (0.0f32, 0.0f32);
        let mut start = (0.0f32, 0.0f32);
        let mut last_ctrl: Option<(f32, f32)> = None;
        let mut cmd = ' ';
        let num = |tokens: &[Tok], idx: &mut usize| -> Option<f32> {
            match tokens.get(*idx) {
                Some(Tok::Num(n)) => {
                    *idx += 1;
                    Some(*n)
                }
                _ => None,
            }
        };
        loop {
            if idx >= tokens.len() {
                break;
            }
            if let Tok::Cmd(c) = tokens[idx] {
                cmd = c;
                idx += 1;
            } else if cmd == ' ' {
                return None;
            } else if cmd == 'M' {
                cmd = 'L';
            } else if cmd == 'm' {
                cmd = 'l';
            }
            let rel = cmd.is_ascii_lowercase();
            let up = cmd.to_ascii_uppercase();
            let (ox, oy) = if rel { cur } else { (0.0, 0.0) };
            match up {
                'M' => {
                    let x = num(&tokens, &mut idx)? + ox;
                    let y = num(&tokens, &mut idx)? + oy;
                    path.segs.push(PathSeg::MoveTo(x, y));
                    cur = (x, y);
                    start = cur;
                    last_ctrl = None;
                }
                'L' => {
                    let x = num(&tokens, &mut idx)? + ox;
                    let y = num(&tokens, &mut idx)? + oy;
                    path.segs.push(PathSeg::LineTo(x, y));
                    cur = (x, y);
                    last_ctrl = None;
                }
                'H' => {
                    let x = num(&tokens, &mut idx)? + ox;
                    path.segs.push(PathSeg::LineTo(x, cur.1));
                    cur = (x, cur.1);
                    last_ctrl = None;
                }
                'V' => {
                    let y = num(&tokens, &mut idx)? + oy;
                    path.segs.push(PathSeg::LineTo(cur.0, y));
                    cur = (cur.0, y);
                    last_ctrl = None;
                }
                'Q' => {
                    let cx = num(&tokens, &mut idx)? + ox;
                    let cy = num(&tokens, &mut idx)? + oy;
                    let x = num(&tokens, &mut idx)? + ox;
                    let y = num(&tokens, &mut idx)? + oy;
                    path.segs.push(PathSeg::QuadTo(cx, cy, x, y));
                    last_ctrl = Some((cx, cy));
                    cur = (x, y);
                }
                'T' => {
                    let (cx, cy) = match last_ctrl {
                        Some((px, py)) => (2.0 * cur.0 - px, 2.0 * cur.1 - py),
                        None => cur,
                    };
                    let x = num(&tokens, &mut idx)? + ox;
                    let y = num(&tokens, &mut idx)? + oy;
                    path.segs.push(PathSeg::QuadTo(cx, cy, x, y));
                    last_ctrl = Some((cx, cy));
                    cur = (x, y);
                }
                'C' => {
                    let c1x = num(&tokens, &mut idx)? + ox;
                    let c1y = num(&tokens, &mut idx)? + oy;
                    let c2x = num(&tokens, &mut idx)? + ox;
                    let c2y = num(&tokens, &mut idx)? + oy;
                    let x = num(&tokens, &mut idx)? + ox;
                    let y = num(&tokens, &mut idx)? + oy;
                    path.segs.push(PathSeg::CubicTo(c1x, c1y, c2x, c2y, x, y));
                    last_ctrl = Some((c2x, c2y));
                    cur = (x, y);
                }
                'S' => {
                    let (c1x, c1y) = match last_ctrl {
                        Some((px, py)) => (2.0 * cur.0 - px, 2.0 * cur.1 - py),
                        None => cur,
                    };
                    let c2x = num(&tokens, &mut idx)? + ox;
                    let c2y = num(&tokens, &mut idx)? + oy;
                    let x = num(&tokens, &mut idx)? + ox;
                    let y = num(&tokens, &mut idx)? + oy;
                    path.segs.push(PathSeg::CubicTo(c1x, c1y, c2x, c2y, x, y));
                    last_ctrl = Some((c2x, c2y));
                    cur = (x, y);
                }
                'Z' => {
                    path.segs.push(PathSeg::Close);
                    cur = start;
                    last_ctrl = None;
                }
                _ => return None,
            }
        }
        Some(path)
    }

    /// Conservative bounding box (includes curve control points).
    pub fn bounds(&self) -> Option<Rect> {
        let (mut min_x, mut min_y, mut max_x, mut max_y) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        let mut any = false;
        let mut acc = |x: f32, y: f32| {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        };
        for seg in &self.segs {
            match *seg {
                PathSeg::MoveTo(x, y) | PathSeg::LineTo(x, y) => {
                    acc(x, y);
                    any = true;
                }
                PathSeg::QuadTo(cx, cy, x, y) => {
                    acc(cx, cy);
                    acc(x, y);
                    any = true;
                }
                PathSeg::CubicTo(c1x, c1y, c2x, c2y, x, y) => {
                    acc(c1x, c1y);
                    acc(c2x, c2y);
                    acc(x, y);
                    any = true;
                }
                PathSeg::Close => {}
            }
        }
        if any {
            Some(Rect::new(min_x, min_y, max_x - min_x, max_y - min_y))
        } else {
            None
        }
    }

    /// Shift every point by `(dx, dy)`.
    pub fn translated(mut self, dx: f32, dy: f32) -> PathData {
        for seg in &mut self.segs {
            match seg {
                PathSeg::MoveTo(x, y) | PathSeg::LineTo(x, y) => {
                    *x += dx;
                    *y += dy;
                }
                PathSeg::QuadTo(cx, cy, x, y) => {
                    *cx += dx;
                    *cy += dy;
                    *x += dx;
                    *y += dy;
                }
                PathSeg::CubicTo(c1x, c1y, c2x, c2y, x, y) => {
                    *c1x += dx;
                    *c1y += dy;
                    *c2x += dx;
                    *c2y += dy;
                    *x += dx;
                    *y += dy;
                }
                PathSeg::Close => {}
            }
        }
        self
    }

    /// Apply an affine transform to every point.
    pub fn transformed(mut self, t: Transform) -> PathData {
        for seg in &mut self.segs {
            match seg {
                PathSeg::MoveTo(x, y) | PathSeg::LineTo(x, y) => {
                    let (nx, ny) = t.apply(*x, *y);
                    *x = nx;
                    *y = ny;
                }
                PathSeg::QuadTo(cx, cy, x, y) => {
                    let (ncx, ncy) = t.apply(*cx, *cy);
                    let (nx, ny) = t.apply(*x, *y);
                    *cx = ncx;
                    *cy = ncy;
                    *x = nx;
                    *y = ny;
                }
                PathSeg::CubicTo(c1x, c1y, c2x, c2y, x, y) => {
                    let (n1x, n1y) = t.apply(*c1x, *c1y);
                    let (n2x, n2y) = t.apply(*c2x, *c2y);
                    let (nx, ny) = t.apply(*x, *y);
                    *c1x = n1x;
                    *c1y = n1y;
                    *c2x = n2x;
                    *c2y = n2y;
                    *x = nx;
                    *y = ny;
                }
                PathSeg::Close => {}
            }
        }
        self
    }
}

/// Line ending style for stroked paths.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum LineCap {
    #[default]
    Butt,
    Round,
    Square,
}

/// Corner style where stroked path segments meet.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum LineJoin {
    #[default]
    Miter,
    Round,
    Bevel,
}

/// Stroke paint for a vector path.
#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    pub width: f32,
    pub color: Color,
    pub cap: LineCap,
    pub join: LineJoin,
    /// Dash pattern in logical pixels (`[]` = solid).
    pub dash: Vec<f32>,
    pub dash_offset: f32,
}

impl Stroke {
    pub fn new(width: f32, color: Color) -> Stroke {
        Stroke { width, color, cap: LineCap::Butt, join: LineJoin::Miter, dash: Vec::new(), dash_offset: 0.0 }
    }
    pub fn cap(mut self, cap: LineCap) -> Stroke {
        self.cap = cap;
        self
    }
    pub fn join(mut self, join: LineJoin) -> Stroke {
        self.join = join;
        self
    }
    pub fn dash(mut self, pattern: &[f32], offset: f32) -> Stroke {
        self.dash = pattern.to_vec();
        self.dash_offset = offset;
        self
    }
}

/// RGBA8 image pixels (straight alpha, row-major, top-left origin).
#[derive(Clone, Debug, PartialEq)]
pub struct ImageData {
    pub width: u32,
    pub height: u32,
    pub pixels: Arc<[u8]>,
}

impl ImageData {
    /// Build from an RGBA8 buffer. Returns `None` when the length does not
    /// match `width * height * 4`.
    pub fn from_rgba(width: u32, height: u32, pixels: Vec<u8>) -> Option<ImageData> {
        if pixels.len() != (width as usize) * (height as usize) * 4 {
            return None;
        }
        Some(ImageData { width, height, pixels: pixels.into() })
    }

    /// A solid single-color image (useful for tests and placeholder-free
    /// generated textures).
    pub fn solid(width: u32, height: u32, color: Color) -> ImageData {
        let mut px = Vec::with_capacity((width * height * 4) as usize);
        for _ in 0..width * height {
            px.extend_from_slice(&[color.r, color.g, color.b, color.a]);
        }
        ImageData { width, height, pixels: px.into() }
    }

    /// Bilinear sample at pixel coordinates `(x, y)` in `0..width` × `0..height`.
    pub fn sample(&self, x: f32, y: f32) -> Color {
        if self.width == 0 || self.height == 0 {
            return Color::TRANSPARENT;
        }
        let fx = x.clamp(0.0, (self.width - 1) as f32);
        let fy = y.clamp(0.0, (self.height - 1) as f32);
        let x0 = fx.floor() as u32;
        let y0 = fy.floor() as u32;
        let x1 = (x0 + 1).min(self.width - 1);
        let y1 = (y0 + 1).min(self.height - 1);
        let tx = fx - x0 as f32;
        let ty = fy - y0 as f32;
        let at = |px: u32, py: u32| -> [f32; 4] {
            let i = ((py * self.width + px) * 4) as usize;
            [self.pixels[i] as f32, self.pixels[i + 1] as f32, self.pixels[i + 2] as f32, self.pixels[i + 3] as f32]
        };
        let (p00, p10, p01, p11) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
        let mut out = [0u8; 4];
        for c in 0..4 {
            let top = p00[c] + (p10[c] - p00[c]) * tx;
            let bot = p01[c] + (p11[c] - p01[c]) * tx;
            out[c] = (top + (bot - top) * ty).round().clamp(0.0, 255.0) as u8;
        }
        Color { r: out[0], g: out[1], b: out[2], a: out[3] }
    }
}

/// How an image is fitted into its box.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ImageFit {
    /// Fill the box, cropping overflow (preserves aspect ratio).
    #[default]
    Cover,
    /// Fit entirely inside the box, letterboxing (preserves aspect ratio).
    Contain,
    /// Stretch to the exact box size.
    Stretch,
}

/// One drawing primitive. Backends may batch but must preserve order.
#[derive(Clone, Debug, PartialEq)]
pub enum RenderCommand {
    /// Filled rounded rectangle with optional border and drop shadow.
    Rect { rect: Rect, color: Color, radius: f32, border: Option<Border>, shadow: Option<Shadow> },
    /// Rounded rectangle filled with a gradient, optional border.
    Gradient { rect: Rect, radius: f32, gradient: Gradient, border: Option<Border> },
    /// One or more outer or inset shadows for a rounded rectangle. Emitted
    /// before the fill for outer shadows and after it for inset shadows.
    Shadows { rect: Rect, radius: f32, shadows: Vec<BoxShadow> },
    /// Text block. `x`/`y` is the top-left of the first line box. When
    /// `max_width` is set, lines wrap at that width and are aligned inside it.
    /// The payload is an `Arc<str>` so a frame can share label strings with the
    /// tree instead of copying them.
    Text {
        x: f32,
        y: f32,
        max_width: Option<f32>,
        text: Arc<str>,
        size: f32,
        weight: Weight,
        color: Color,
        align: TextAlign,
        line_height: f32,
    },
    /// Filled circle with optional border.
    Circle { cx: f32, cy: f32, r: f32, color: Color, border: Option<Border> },
    /// Straight line segment.
    Line { x1: f32, y1: f32, x2: f32, y2: f32, color: Color, width: f32 },
    /// Connected line segments.
    Polyline { points: Vec<(f32, f32)>, color: Color, width: f32 },
    /// Circular arc from `start_deg` sweeping `sweep_deg` degrees clockwise
    /// (0° = +x axis, 90° = +y axis / down).
    Arc { cx: f32, cy: f32, r: f32, start_deg: f32, sweep_deg: f32, color: Color, width: f32 },
    /// Vector path with optional fill and stroke.
    Path { path: Arc<PathData>, fill: Option<Paint>, stroke: Option<Stroke> },
    /// Raster image (RGBA8) fitted into a rounded box.
    Image { rect: Rect, data: Arc<ImageData>, fit: ImageFit, radius: f32 },
    /// Frosted glass: blur whatever is already drawn under `rect`, then tint.
    BackdropBlur { rect: Rect, radius: f32, blur: f32, tint: Color },
    /// Intersect subsequent drawing with `rect` until the matching `PopClip`.
    PushClip(Rect),
    /// Intersect subsequent drawing with a rounded rectangle until `PopClip`.
    PushClipRounded { rect: Rect, radius: f32 },
    /// Restore the previous clip region (rectangular or rounded).
    PopClip,
    /// Multiply the opacity of everything drawn until `PopOpacity`.
    /// `bounds` is the logical bounding box of the group (clips the layer).
    PushOpacity { opacity: f32, bounds: Rect },
    /// End a group opacity layer.
    PopOpacity,
    /// Apply an affine transform to everything drawn until `PopTransform`.
    PushTransform(Transform),
    /// End a transform group.
    PopTransform,
    /// Blur everything drawn inside the group until `PopBlur`.
    /// `bounds` is the logical bounding box of the group (clips the layer).
    PushBlur { radius: f32, bounds: Rect },
    /// End a blur group.
    PopBlur,
}

/// A conservative bounding box for damage tracking and culling.
impl RenderCommand {
    /// Bounding box in logical pixels, clipped to the frame when `frame` is
    /// given. Commands that do not draw anything return `Rect::ZERO`.
    pub fn bounds(&self, frame: Rect) -> Rect {
        let clip = |r: Rect| r.intersect(frame);
        match self {
            RenderCommand::Rect { rect, shadow, .. } => {
                let mut r = *rect;
                if let Some(s) = shadow {
                    let m = s.blur + 2.0;
                    r = r.outset(crate::layout::EdgeInsets::new((s.y + m).max(0.0), (s.x + m).max(0.0), (m - s.y).max(0.0), (m - s.x).max(0.0)));
                }
                clip(r)
            }
            RenderCommand::Gradient { rect, .. } => clip(*rect),
            RenderCommand::Shadows { rect, shadows, .. } => {
                let mut r = *rect;
                for s in shadows {
                    if s.inset {
                        r = r.outset(crate::layout::EdgeInsets::all(s.blur + 2.0));
                    } else {
                        let m = s.blur + s.spread.abs() + 2.0;
                        r = r.outset(crate::layout::EdgeInsets::new((s.y + m).max(0.0), (s.x + m).max(0.0), (m - s.y).max(0.0), (m - s.x).max(0.0)));
                    }
                }
                clip(r)
            }
            RenderCommand::Text { x, y, max_width, text, size, line_height, .. } => {
                let lines = text.matches('\n').count() + 1;
                let w = match max_width {
                    Some(w) => *w,
                    None => text.chars().count() as f32 * size.max(1.0) + 8.0,
                };
                clip(Rect::new(*x, *y, w, *line_height * lines as f32))
            }
            RenderCommand::Circle { cx, cy, r, border, .. } => {
                let rr = *r + border.map(|b| b.width * 0.5).unwrap_or(0.0) + 1.0;
                clip(Rect::new(cx - rr, cy - rr, rr * 2.0, rr * 2.0))
            }
            RenderCommand::Line { x1, y1, x2, y2, width, .. } => {
                let m = width * 0.5 + 1.0;
                clip(Rect::new(x1.min(*x2) - m, y1.min(*y2) - m, (x2 - x1).abs() + m * 2.0, (y2 - y1).abs() + m * 2.0))
            }
            RenderCommand::Polyline { points, width, .. } => {
                if points.is_empty() {
                    return Rect::ZERO;
                }
                let (mut min_x, mut min_y, mut max_x, mut max_y) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
                for (x, y) in points {
                    min_x = min_x.min(*x);
                    min_y = min_y.min(*y);
                    max_x = max_x.max(*x);
                    max_y = max_y.max(*y);
                }
                let m = width * 0.5 + 1.0;
                clip(Rect::new(min_x - m, min_y - m, max_x - min_x + m * 2.0, max_y - min_y + m * 2.0))
            }
            RenderCommand::Arc { cx, cy, r, width, .. } => {
                let rr = r + width * 0.5 + 1.0;
                clip(Rect::new(cx - rr, cy - rr, rr * 2.0, rr * 2.0))
            }
            RenderCommand::Path { path, stroke, .. } => match path.bounds() {
                Some(b) => {
                    let m = stroke.as_ref().map(|s| s.width * 0.5 + 1.0).unwrap_or(1.0);
                    clip(b.outset(crate::layout::EdgeInsets::all(m)))
                }
                None => Rect::ZERO,
            },
            RenderCommand::Image { rect, .. } => clip(*rect),
            RenderCommand::BackdropBlur { rect, .. } => clip(*rect),
            RenderCommand::PushClip(r) => clip(*r),
            RenderCommand::PushClipRounded { rect, .. } => clip(*rect),
            RenderCommand::PushOpacity { bounds, .. } => clip(*bounds),
            RenderCommand::PushTransform(_) | RenderCommand::PopTransform => Rect::ZERO,
            RenderCommand::PushBlur { bounds, .. } => clip(*bounds),
            RenderCommand::PopOpacity | RenderCommand::PopBlur => Rect::ZERO,
            RenderCommand::PopClip => Rect::ZERO,
        }
    }

    /// Does this command open or close a state group? Used by damage tracking
    /// to expand damage to whole groups when their content changed.
    pub fn is_state_boundary(&self) -> bool {
        matches!(
            self,
            RenderCommand::PushClip(_)
                | RenderCommand::PushClipRounded { .. }
                | RenderCommand::PopClip
                | RenderCommand::PushOpacity { .. }
                | RenderCommand::PopOpacity
                | RenderCommand::PushTransform(_)
                | RenderCommand::PopTransform
                | RenderCommand::PushBlur { .. }
                | RenderCommand::PopBlur
        )
    }
}

impl RenderCommand {
    /// A filled rounded rect with no border or shadow.
    pub fn fill(rect: Rect, color: Color, radius: f32) -> RenderCommand {
        RenderCommand::Rect { rect, color, radius, border: None, shadow: None }
    }

    /// A rounded rect with border/shadow.
    pub fn boxed(rect: Rect, color: Color, radius: f32, border: Option<Border>, shadow: Option<Shadow>) -> RenderCommand {
        RenderCommand::Rect { rect, color, radius, border, shadow }
    }

    /// A rounded rect filled with a gradient.
    pub fn gradient(rect: Rect, radius: f32, gradient: Gradient) -> RenderCommand {
        RenderCommand::Gradient { rect, radius, gradient, border: None }
    }

    /// Outer / inset shadows for a rounded rect.
    pub fn shadows(rect: Rect, radius: f32, shadows: Vec<BoxShadow>) -> RenderCommand {
        RenderCommand::Shadows { rect, radius, shadows }
    }

    /// A vector path.
    pub fn path(path: impl Into<Arc<PathData>>, fill: Option<Paint>, stroke: Option<Stroke>) -> RenderCommand {
        RenderCommand::Path { path: path.into(), fill, stroke }
    }

    /// A raster image in a rounded box.
    pub fn image(rect: Rect, data: impl Into<Arc<ImageData>>, fit: ImageFit, radius: f32) -> RenderCommand {
        RenderCommand::Image { rect, data: data.into(), fit, radius }
    }

    /// Plain left-aligned text without wrapping.
    pub fn text(x: f32, y: f32, text: impl Into<Arc<str>>, size: f32, weight: Weight, color: Color, line_height: f32) -> RenderCommand {
        RenderCommand::Text {
            x,
            y,
            max_width: None,
            text: text.into().into(),
            size,
            weight,
            color,
            align: TextAlign::Left,
            line_height,
        }
    }
}

/// Immediate-mode drawing context handed to `Canvas` widgets.
///
/// All coordinates are relative to the canvas' top-left corner; the paint
/// pass translates them into window coordinates.
#[derive(Clone, Debug, Default)]
pub struct DrawCtx {
    /// Canvas size in logical pixels.
    pub width: f32,
    pub height: f32,
    /// Commands recorded by the draw closure.
    pub commands: Vec<RenderCommand>,
}

impl DrawCtx {
    pub fn new(width: f32, height: f32) -> DrawCtx {
        DrawCtx { width, height, commands: Vec::new() }
    }

    /// Fill the whole canvas with `color`.
    pub fn clear(&mut self, color: Color) {
        self.commands.push(RenderCommand::fill(Rect::new(0.0, 0.0, self.width, self.height), color, 0.0));
    }

    /// Filled rounded rectangle.
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color, radius: f32) {
        self.commands.push(RenderCommand::fill(Rect::new(x, y, w, h), color, radius));
    }

    /// Stroked rounded rectangle.
    pub fn stroke_rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color, radius: f32, width: f32) {
        self.commands.push(RenderCommand::Rect {
            rect: Rect::new(x, y, w, h),
            color: Color::TRANSPARENT,
            radius,
            border: Some(Border::new(width, color)),
            shadow: None,
        });
    }

    /// Rounded rectangle filled with a gradient.
    pub fn gradient_rect(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, gradient: Gradient) {
        self.commands.push(RenderCommand::gradient(Rect::new(x, y, w, h), radius, gradient));
    }

    pub fn circle(&mut self, cx: f32, cy: f32, r: f32, color: Color) {
        self.commands.push(RenderCommand::Circle { cx, cy, r, color, border: None });
    }

    pub fn ring(&mut self, cx: f32, cy: f32, r: f32, color: Color, width: f32) {
        self.commands.push(RenderCommand::Circle { cx, cy, r, color: Color::TRANSPARENT, border: Some(Border::new(width, color)) });
    }

    pub fn line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, color: Color, width: f32) {
        self.commands.push(RenderCommand::Line { x1, y1, x2, y2, color, width });
    }

    pub fn polyline(&mut self, points: &[(f32, f32)], color: Color, width: f32) {
        self.commands.push(RenderCommand::Polyline { points: points.to_vec(), color, width });
    }

    pub fn arc(&mut self, cx: f32, cy: f32, r: f32, start_deg: f32, sweep_deg: f32, color: Color, width: f32) {
        self.commands.push(RenderCommand::Arc { cx, cy, r, start_deg, sweep_deg, color, width });
    }

    /// Vector path with optional fill and stroke.
    pub fn path(&mut self, path: PathData, fill: Option<Paint>, stroke: Option<Stroke>) {
        self.commands.push(RenderCommand::path(path, fill, stroke));
    }

    /// Raster image fitted into a rounded box.
    pub fn image(&mut self, x: f32, y: f32, w: f32, h: f32, data: impl Into<Arc<ImageData>>, fit: ImageFit, radius: f32) {
        self.commands.push(RenderCommand::image(Rect::new(x, y, w, h), data, fit, radius));
    }

    /// Group opacity for subsequent commands until [`DrawCtx::pop_opacity`].
    pub fn push_opacity(&mut self, opacity: f32) {
        self.commands.push(RenderCommand::PushOpacity { opacity, bounds: Rect::new(0.0, 0.0, self.width, self.height) });
    }
    pub fn pop_opacity(&mut self) {
        self.commands.push(RenderCommand::PopOpacity);
    }

    /// Transform group for subsequent commands until [`DrawCtx::pop_transform`].
    pub fn push_transform(&mut self, t: Transform) {
        self.commands.push(RenderCommand::PushTransform(t));
    }
    pub fn pop_transform(&mut self) {
        self.commands.push(RenderCommand::PopTransform);
    }

    /// Rounded clip for subsequent commands until [`DrawCtx::pop_clip`].
    pub fn push_clip_rounded(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32) {
        self.commands.push(RenderCommand::PushClipRounded { rect: Rect::new(x, y, w, h), radius });
    }
    pub fn push_clip(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.commands.push(RenderCommand::PushClip(Rect::new(x, y, w, h)));
    }
    pub fn pop_clip(&mut self) {
        self.commands.push(RenderCommand::PopClip);
    }

    /// Blur the commands drawn inside this group.
    pub fn push_blur(&mut self, radius: f32) {
        self.commands.push(RenderCommand::PushBlur { radius, bounds: Rect::new(0.0, 0.0, self.width, self.height) });
    }
    pub fn pop_blur(&mut self) {
        self.commands.push(RenderCommand::PopBlur);
    }

    /// Frosted-glass backdrop blur inside a rounded rect.
    pub fn backdrop_blur(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, blur: f32, tint: Color) {
        self.commands.push(RenderCommand::BackdropBlur { rect: Rect::new(x, y, w, h), radius, blur, tint });
    }

    /// Left-aligned text inside the canvas.
    pub fn text(&mut self, x: f32, y: f32, text: impl Into<String>, size: f32, weight: Weight, color: Color) {
        self.commands.push(RenderCommand::Text {
            x,
            y,
            max_width: None,
            text: text.into().into(),
            size,
            weight,
            color,
            align: TextAlign::Left,
            line_height: (size * 1.3).round(),
        });
    }

    /// Text aligned inside a box of width `w`.
    pub fn text_in(&mut self, x: f32, y: f32, w: f32, text: impl Into<String>, size: f32, weight: Weight, color: Color, align: TextAlign) {
        self.commands.push(RenderCommand::Text {
            x,
            y,
            max_width: Some(w),
            text: text.into().into(),
            size,
            weight,
            color,
            align,
            line_height: (size * 1.3).round(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transform_compose_and_inverse() {
        let t = Transform::translate(10.0, 20.0).then(Transform::scale(2.0, 3.0));
        // translate first, then scale: (1+10)*2, (1+20)*3
        assert_eq!(t.apply(1.0, 1.0), (22.0, 63.0));
        let inv = t.inverse().unwrap();
        let (x, y) = inv.apply(22.0, 63.0);
        assert!((x - 1.0).abs() < 1e-4 && (y - 1.0).abs() < 1e-4);
        // rotate 90 degrees clockwise maps +x to +y
        let r = Transform::rotate(90.0);
        let (rx, ry) = r.apply(1.0, 0.0);
        assert!(rx.abs() < 1e-5 && (ry - 1.0).abs() < 1e-5);
        // around keeps the pivot fixed
        let a = Transform::rotate(45.0).around(100.0, 50.0);
        let (px, py) = a.apply(100.0, 50.0);
        assert!((px - 100.0).abs() < 1e-3 && (py - 50.0).abs() < 1e-3);
        assert!(Transform::identity().is_identity());
        assert!(Transform::scale(0.0, 1.0).inverse().is_none());
    }

    #[test]
    fn transform_map_rect_rotated() {
        let t = Transform::rotate(90.0).around(50.0, 50.0);
        let b = t.map_rect(Rect::new(40.0, 40.0, 20.0, 20.0));
        assert!((b.x - 40.0).abs() < 1e-3 && (b.y - 40.0).abs() < 1e-3 && (b.w - 20.0).abs() < 1e-3 && (b.h - 20.0).abs() < 1e-3);
    }

    #[test]
    fn gradient_sampling() {
        let g = Gradient::linear(0.0, Color::rgb(0, 0, 0), Color::rgb(100, 200, 255));
        assert_eq!(g.sample(0.0), Color::rgb(0, 0, 0));
        assert_eq!(g.sample(1.0), Color::rgb(100, 200, 255));
        assert_eq!(g.sample(0.5), Color::rgb(50, 100, 128));
        assert_eq!(g.sample(-1.0), Color::rgb(0, 0, 0));
        let multi = Gradient::linear_stops(90.0, vec![GradientStop::new(0.0, Color::BLACK), GradientStop::new(0.25, Color::WHITE), GradientStop::new(1.0, Color::BLACK)]).normalized();
        assert_eq!(multi.sample(0.25), Color::WHITE);
        assert_eq!(multi.sample(0.625), Color::rgb(128, 128, 128));
    }

    #[test]
    fn path_parse_absolute_and_relative() {
        let p = PathData::parse("M 10 10 L 90 10 L 90 90 Z").unwrap();
        assert_eq!(p.segs.len(), 4);
        assert_eq!(p.segs[0], PathSeg::MoveTo(10.0, 10.0));
        let b = p.bounds().unwrap();
        assert_eq!((b.x, b.y, b.w, b.h), (10.0, 10.0, 80.0, 80.0));

        let rel = PathData::parse("m10,10 l20,0 l0,20 z").unwrap();
        assert_eq!(rel.segs[1], PathSeg::LineTo(30.0, 10.0));
        assert_eq!(rel.segs[2], PathSeg::LineTo(30.0, 30.0));

        let curve = PathData::parse("M0 0 C 10 0 20 10 20 20 Q 20 30 0 30 Z").unwrap();
        assert!(matches!(curve.segs[1], PathSeg::CubicTo(..)));
        assert!(matches!(curve.segs[2], PathSeg::QuadTo(..)));
        assert!(PathData::parse("M0 0 A 5 5 0 0 0 10 10").is_none());
        assert!(PathData::parse("bogus").is_none());
    }

    #[test]
    fn path_translate_and_transform() {
        let p = PathData::rect(Rect::new(0.0, 0.0, 10.0, 10.0), 0.0).translated(5.0, 5.0);
        let b = p.bounds().unwrap();
        assert_eq!((b.x, b.y), (5.0, 5.0));
        let scaled = p.transformed(Transform::scale(2.0, 2.0));
        let b2 = scaled.bounds().unwrap();
        assert_eq!((b2.w, b2.h), (20.0, 20.0));
    }

    #[test]
    fn image_sampling() {
        let img = ImageData::solid(2, 2, Color::rgb(10, 20, 30));
        assert_eq!(img.sample(0.0, 0.0), Color::rgb(10, 20, 30));
        let mut px = vec![0u8; 2 * 1 * 4];
        px[0..4].copy_from_slice(&[255, 0, 0, 255]);
        px[4..8].copy_from_slice(&[0, 0, 255, 255]);
        let img = ImageData::from_rgba(2, 1, px).unwrap();
        let mid = img.sample(0.5, 0.0);
        assert_eq!((mid.r, mid.b), (128, 128));
        assert!(ImageData::from_rgba(2, 2, vec![0; 3]).is_none());
    }

    #[test]
    fn bounds_cover_shadows_and_clip() {
        let frame = Rect::new(0.0, 0.0, 200.0, 100.0);
        let cmd = RenderCommand::Rect {
            rect: Rect::new(10.0, 10.0, 50.0, 40.0),
            color: Color::WHITE,
            radius: 0.0,
            border: None,
            shadow: Some(Shadow::new(10.0, 4.0, 1.0)),
        };
        let b = cmd.bounds(frame);
        assert!(b.x < 10.0 && b.bottom() > 50.0);
        let cmd = RenderCommand::shadows(Rect::new(10.0, 10.0, 50.0, 40.0), 0.0, vec![BoxShadow::new(0.0, 2.0, 8.0, 4.0, Color::BLACK)]);
        let b = cmd.bounds(frame);
        assert!(b.x <= 6.0 && b.y <= 4.0);
        let t = RenderCommand::text(5.0, 5.0, "hello", 14.0, Weight::Regular, Color::BLACK, 20.0);
        let tb = t.bounds(frame);
        assert!(tb.w >= 5.0 * 14.0 && tb.h == 20.0);
        assert_eq!(RenderCommand::PopClip.bounds(frame), Rect::ZERO);
        assert!(RenderCommand::PushOpacity { opacity: 0.5, bounds: frame }.is_state_boundary());
    }
}
