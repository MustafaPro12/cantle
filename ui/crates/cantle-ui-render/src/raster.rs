//! A dependency-free CPU rasterizer for [`RenderCommand`] display lists.
//!
//! Shapes are anti-aliased with signed-distance functions (one-pixel coverage
//! ramp), glyphs come from fontdue coverage bitmaps and all effects
//! (gradients, layered shadows, rounded clips, affine transforms, group
//! opacity, element blur, backdrop blur, images, vector paths) are rendered
//! in software on a plain RGBA8 buffer. Output is deterministic across
//! machines.
//!
//! [`Surface`] is the persistent framebuffer used by native and WASM
//! backends: it owns the pixels between frames and can repaint only damaged
//! rectangles (quantized to 64 px tiles), which is what keeps heavy interfaces
//! smooth when only a small part of the screen changes.

use std::io;

use cantle_ui_core::{Border, Color, RenderCommand, Rect, Shadow, TextAlign, Transform, Weight};

use crate::font::with_fonts;

/// Tile size (device pixels) used to quantize damage rectangles.
pub const TILE: usize = 64;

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

    /// Make every pixel fully transparent.
    pub fn clear_transparent(&mut self) {
        self.pixels.iter_mut().for_each(|b| *b = 0);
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

    /// Copy `src` into this canvas with its top-left corner at `(x, y)`.
    pub fn blit(&mut self, src: &Canvas, x: usize, y: usize) {
        for row in 0..src.height {
            let dy = y + row;
            if dy >= self.height {
                break;
            }
            let sx0 = 0;
            let dx0 = x;
            if dx0 >= self.width {
                break;
            }
            let copy_w = src.width.min(self.width - dx0);
            let src_off = (row * src.width + sx0) * 4;
            let dst_off = (dy * self.width + dx0) * 4;
            self.pixels[dst_off..dst_off + copy_w * 4].copy_from_slice(&src.pixels[src_off..src_off + copy_w * 4]);
        }
    }
}

/// Counters describing rasterizer work — used by benchmarks and tests.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RasterStats {
    pub frames: u64,
    pub full_frames: u64,
    pub damaged_frames: u64,
    /// 64 px tiles repainted by damaged frames.
    pub tiles_redrawn: u64,
    /// 64 px tiles that exist in the surface.
    pub tiles_total: u64,
    /// Commands presented to the rasterizer.
    pub commands_total: u64,
    /// Commands that actually touched pixels.
    pub commands_drawn: u64,
    /// Commands skipped because their bounds missed the damage region.
    pub commands_skipped: u64,
    /// Device pixels inside damaged regions.
    pub pixels_redrawn: u64,
}

/// A persistent software framebuffer.
///
/// Native (`winit` + `softbuffer`) and WASM (`CanvasRenderingContext2D`
/// `putImageData`) backends keep one `Surface` alive between frames:
///
/// ```no_run
/// use cantle_ui_core::*;
/// use cantle_ui_render::*;
/// let mut ui = Ui::new(Theme::light(), 800.0, 600.0);
/// let mut surface = Surface::new(800.0, 600.0, 1.0);
/// let cmds = ui.frame();
/// surface.render_full(&cmds);
/// // next frame: repaint only the rectangles that changed
/// let damage = [Rect::new(10.0, 10.0, 120.0, 40.0)];
/// surface.render_damaged(&cmds, &damage);
/// let mut window_buffer = Canvas::new(800, 600);
/// surface.blit(&mut window_buffer, 0, 0);
/// ```
pub struct Surface {
    pub canvas: Canvas,
    /// Logical width in pixels.
    pub width: f32,
    /// Logical height in pixels.
    pub height: f32,
    /// Device pixels per logical pixel.
    pub scale: f32,
    pub stats: RasterStats,
    /// Device-space damage rectangles used by the last damaged frame.
    damage: Vec<[i32; 4]>,
    /// Logical damage rectangles passed to the last damaged frame.
    last_damage: Vec<Rect>,
}

impl Surface {
    pub fn new(width: f32, height: f32, scale: f32) -> Surface {
        let scale = if scale > 0.0 { scale } else { 1.0 };
        let pw = (width * scale).round().max(1.0) as usize;
        let ph = (height * scale).round().max(1.0) as usize;
        let tiles_total = ((pw + TILE - 1) / TILE * ((ph + TILE - 1) / TILE)) as u64;
        Surface {
            canvas: Canvas::new(pw, ph),
            width,
            height,
            scale,
            stats: RasterStats { tiles_total, ..RasterStats::default() },
            damage: Vec::new(),
            last_damage: Vec::new(),
        }
    }

    /// Change the logical size / scale, reallocating the framebuffer.
    pub fn resize(&mut self, width: f32, height: f32, scale: f32) {
        *self = Surface::new(width, height, scale);
    }

    /// Repaint the whole surface from scratch.
    pub fn render_full(&mut self, commands: &[RenderCommand]) -> &Canvas {
        self.canvas.clear_transparent();
        self.damage.clear();
        self.last_damage.clear();
        let mut r = Rasterizer::new(std::mem::replace(&mut self.canvas, Canvas::new(1, 1)), self.scale, Vec::new());
        r.run(commands);
        self.canvas = std::mem::replace(&mut r.canvas, Canvas::new(1, 1));
        self.stats.frames += 1;
        self.stats.full_frames += 1;
        self.stats.commands_total += r.commands_total;
        self.stats.commands_drawn += r.commands_drawn;
        self.stats.commands_skipped += r.commands_skipped;
        self.stats.pixels_redrawn += (self.canvas.width * self.canvas.height) as u64;
        &self.canvas
    }

    /// Repaint only `damage` rectangles (logical coordinates), keeping the
    /// rest of the framebuffer untouched.
    pub fn render_damaged(&mut self, commands: &[RenderCommand], damage: &[Rect]) -> &Canvas {
        let mut rects: Vec<[i32; 4]> = Vec::new();
        for d in damage {
            let d = d.intersect(Rect::new(0.0, 0.0, self.width, self.height));
            if d.w <= 0.0 || d.h <= 0.0 {
                continue;
            }
            let s = self.scale;
            let x0 = ((d.x * s).floor() as i32).max(0);
            let y0 = ((d.y * s).floor() as i32).max(0);
            let x1 = (((d.x + d.w) * s).ceil() as i32).min(self.canvas.width as i32);
            let y1 = (((d.y + d.h) * s).ceil() as i32).min(self.canvas.height as i32);
            if x1 <= x0 || y1 <= y0 {
                continue;
            }
            // Quantize to tile boundaries so tile counts are meaningful.
            let tx0 = (x0 as usize / TILE) * TILE;
            let ty0 = (y0 as usize / TILE) * TILE;
            let tx1 = (((x1 as usize + TILE - 1) / TILE) * TILE).min(self.canvas.width);
            let ty1 = (((y1 as usize + TILE - 1) / TILE) * TILE).min(self.canvas.height);
            rects.push([tx0 as i32, ty0 as i32, tx1 as i32, ty1 as i32]);
        }
        // Merge overlapping rectangles (bounded loop; damage lists are small).
        let mut merged = true;
        while merged {
            merged = false;
            'outer: for i in 0..rects.len() {
                for j in (i + 1)..rects.len() {
                    let a = rects[i];
                    let b = rects[j];
                    if a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3] {
                        rects[i] = [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])];
                        rects.remove(j);
                        merged = true;
                        break 'outer;
                    }
                }
            }
        }
        self.last_damage = damage.to_vec();
        self.damage = rects;
        self.stats.frames += 1;
        if self.damage.is_empty() {
            self.stats.damaged_frames += 1;
            return &self.canvas;
        }
        let mut pixels = 0u64;
        for r in &self.damage {
            let w = (r[2] - r[0]) as u64;
            let h = (r[3] - r[1]) as u64;
            pixels += w * h;
            self.stats.tiles_redrawn += ((w as usize + TILE - 1) / TILE * ((h as usize + TILE - 1) / TILE)) as u64;
        }
        let mut raster = Rasterizer::new(std::mem::replace(&mut self.canvas, Canvas::new(1, 1)), self.scale, self.damage.clone());
        raster.run(commands);
        self.canvas = std::mem::replace(&mut raster.canvas, Canvas::new(1, 1));
        self.stats.damaged_frames += 1;
        self.stats.commands_total += raster.commands_total;
        self.stats.commands_drawn += raster.commands_drawn;
        self.stats.commands_skipped += raster.commands_skipped;
        self.stats.pixels_redrawn += pixels;
        &self.canvas
    }

    /// Copy the framebuffer into `dst` with its top-left corner at `(x, y)`.
    pub fn blit(&self, dst: &mut Canvas, x: usize, y: usize) {
        dst.blit(&self.canvas, x, y);
    }

    /// Logical damage rectangles passed to the last damaged frame.
    pub fn last_damage(&self) -> &[Rect] {
        &self.last_damage
    }

    /// Device-pixel rectangles repainted by the last
    /// [`Surface::render_damaged`] call, quantized to [`TILE`] boundaries and
    /// clipped to the framebuffer.
    ///
    /// Each entry is `[x0, y0, x1, y1]` in device pixels. The list is empty
    /// after [`Surface::render_full`] (the whole canvas changed) or when the
    /// damage did not intersect the framebuffer. A host blits exactly these
    /// rectangles from [`Surface::canvas`] to its window or canvas backing
    /// store, so a small interaction copies a few tiles instead of the whole
    /// frame.
    pub fn damage_rects(&self) -> &[[i32; 4]] {
        &self.damage
    }

    /// Consume the surface and return the framebuffer.
    pub fn into_canvas(self) -> Canvas {
        self.canvas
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
    let mut r = Rasterizer::new(Canvas::new(pw, ph), scale, Vec::new());
    r.run(commands);
    r.canvas
}

#[derive(Clone, Copy)]
pub(crate) struct ClipSave {
    pub(crate) clip: [i32; 4],
    pub(crate) round_len: usize,
}

/// A rounded clip in absolute device pixels.
#[derive(Clone, Copy)]
pub(crate) struct RoundClip {
    pub(crate) rect: Rect,
    pub(crate) radius: f32,
}
/// Fully covered device rectangles and remaining generic spans produced by
/// [`Rasterizer::interior_decompose`].
pub(crate) struct Interior {
    pub(crate) fast: [[i32; 4]; 3],
    pub(crate) fast_count: usize,
    pub(crate) rest: [[i32; 4]; 8],
    pub(crate) rest_count: usize,
}
/// First index in `[lo, hi)` where the monotone predicate holds, starting the
/// scan at `est` (the analytic estimate is within a pixel of the boundary).
fn first_true(lo: i32, hi: i32, est: i32, pred: &dyn Fn(i32) -> bool) -> Option<i32> {
    if hi <= lo {
        return None;
    }
    let mut i = est.clamp(lo, hi - 1);
    while i > lo && pred(i - 1) {
        i -= 1;
    }
    while i < hi && !pred(i) {
        i += 1;
    }
    if i < hi {
        Some(i)
    } else {
        None
    }
}
/// Last index in `[lo, hi)` where the monotone predicate holds.
fn last_true(lo: i32, hi: i32, est: i32, pred: &dyn Fn(i32) -> bool) -> Option<i32> {
    if hi <= lo {
        return None;
    }
    let mut i = est.clamp(lo, hi - 1);
    while i < hi - 1 && pred(i + 1) {
        i += 1;
    }
    while i >= lo && !pred(i) {
        i -= 1;
    }
    if i >= lo {
        Some(i)
    } else {
        None
    }
}
/// Per-command paint parameters shared by the general rounded-rectangle loop
/// and its fast path.
#[derive(Clone, Copy)]
struct RectPaint {
    color: Color,
    bc: Color,
    bw_dev: f32,
    rad: f32,
    has_fill: bool,
    has_border: bool,
    sf: f32,
    inv: Transform,
    cx: f32,
    cy: f32,
    hw: f32,
    hh: f32,
}

pub(crate) struct LayerFrame {
    parent_canvas: Canvas,
    parent_offset: (i32, i32),
    region: [i32; 4],
    opacity: f32,
    blur: f32,
}

/// The rasterizer state machine: a framebuffer plus transform / clip / layer
/// stacks and an optional damage region.
pub(crate) struct Rasterizer {
    pub(crate) canvas: Canvas,
    /// Absolute device coordinates of the canvas' top-left pixel (non-zero
    /// inside a layer).
    pub(crate) offset: (i32, i32),
    pub(crate) scale: f32,
    /// Current clip in absolute device pixels `[x0, y0, x1, y1)`.
    pub(crate) clip: [i32; 4],
    pub(crate) clip_stack: Vec<ClipSave>,
    pub(crate) round_clips: Vec<RoundClip>,
    /// Logical → device transform.
    pub(crate) transform: Transform,
    pub(crate) transform_stack: Vec<Transform>,
    pub(crate) layers: Vec<LayerFrame>,
    /// Absolute device damage rectangles (empty = whole canvas).
    pub(crate) damage: Vec<[i32; 4]>,
    pub(crate) damage_bbox: Option<[i32; 4]>,
    pub(crate) commands_total: u64,
    pub(crate) commands_drawn: u64,
    pub(crate) commands_skipped: u64,
}

impl Rasterizer {
    pub(crate) fn new(canvas: Canvas, scale: f32, damage: Vec<[i32; 4]>) -> Rasterizer {
        let (w, h) = (canvas.width as i32, canvas.height as i32);
        let damage_bbox = if damage.is_empty() {
            None
        } else {
            let mut b = [i32::MAX, i32::MAX, i32::MIN, i32::MIN];
            for r in &damage {
                b[0] = b[0].min(r[0]);
                b[1] = b[1].min(r[1]);
                b[2] = b[2].max(r[2]);
                b[3] = b[3].max(r[3]);
            }
            Some(b)
        };
        Rasterizer {
            canvas,
            offset: (0, 0),
            scale,
            clip: [0, 0, w, h],
            clip_stack: Vec::new(),
            round_clips: Vec::new(),
            transform: Transform::scale(scale, scale),
            transform_stack: Vec::new(),
            layers: Vec::new(),
            damage,
            damage_bbox,
            commands_total: 0,
            commands_drawn: 0,
            commands_skipped: 0,
        }
    }

    pub(crate) fn run(&mut self, commands: &[RenderCommand]) {
        for cmd in commands {
            self.commands_total += 1;
            self.command(cmd);
        }
    }

    #[inline]
    fn cur_clip(&self) -> [i32; 4] {
        self.clip
    }

    #[inline]
    pub(crate) fn sf(&self) -> f32 {
        self.transform.scale_factor()
    }

    /// Absolute device bounds of the current layer canvas.
    #[inline]
    pub(crate) fn canvas_bounds(&self) -> [i32; 4] {
        [self.offset.0, self.offset.1, self.offset.0 + self.canvas.width as i32, self.offset.1 + self.canvas.height as i32]
    }

    /// Intersect a device rectangle with clip, layer bounds and damage bbox.
    pub(crate) fn clamp_bounds(&self, b: [i32; 4]) -> [i32; 4] {
        let c = self.clip;
        let cb = self.canvas_bounds();
        let mut out = [b[0].max(c[0]).max(cb[0]), b[1].max(c[1]).max(cb[1]), b[2].min(c[2]).min(cb[2]), b[3].min(c[3]).min(cb[3])];
        if let Some(d) = self.damage_bbox {
            out = [out[0].max(d[0]), out[1].max(d[1]), out[2].min(d[2]), out[3].min(d[3])];
        }
        if out[2] <= out[0] || out[3] <= out[1] {
            [0, 0, 0, 0]
        } else {
            out
        }
    }

    /// Device pixel bounds of a logical rectangle transformed by the current
    /// transform, expanded by `pad` logical pixels and clamped to clip/layer.
    pub(crate) fn pixel_bounds(&self, rect: Rect, pad: f32) -> [i32; 4] {
        let dev = self.transform.map_rect(rect);
        let p = pad * self.sf() + 1.0;
        self.clamp_bounds([
            (dev.x - p).floor() as i32,
            (dev.y - p).floor() as i32,
            (dev.x + dev.w + p).ceil() as i32,
            (dev.y + dev.h + p).ceil() as i32,
        ])
    }

    /// Does a logical rectangle intersect the current damage region?
    pub(crate) fn intersects_damage(&self, rect: Rect) -> bool {
        let Some(d) = self.damage_bbox else { return true };
        let dev = self.transform.map_rect(rect);
        let p = 2.0 * self.sf() + 1.0;
        let b = [
            (dev.x - p).floor() as i32,
            (dev.y - p).floor() as i32,
            (dev.x + dev.w + p).ceil() as i32,
            (dev.y + dev.h + p).ceil() as i32,
        ];
        b[0] < d[2] && b[2] > d[0] && b[1] < d[3] && b[3] > d[1]
    }

    #[inline]
    pub(crate) fn in_damage(&self, x: i32, y: i32) -> bool {
        if self.damage.is_empty() {
            return true;
        }
        if self.damage.len() == 1 {
            let d = self.damage[0];
            return x >= d[0] && y >= d[1] && x < d[2] && y < d[3];
        }
        self.damage.iter().any(|d| x >= d[0] && y >= d[1] && x < d[2] && y < d[3])
    }

    fn command(&mut self, cmd: &RenderCommand) {
        // Skip drawing commands that cannot touch the damage region.
        if self.damage_bbox.is_some() && !cmd.is_state_boundary() {
            let frame = Rect::new(0.0, 0.0, self.canvas.width as f32 / self.scale, self.canvas.height as f32 / self.scale);
            let b = cmd.bounds(frame);
            if b.w <= 0.0 || b.h <= 0.0 {
                return;
            }
            // Bounds are logical window coordinates at the root scale.
            let s = self.scale;
            let d = self.damage_bbox.unwrap();
            let db = [(b.x * s).floor() as i32, (b.y * s).floor() as i32, ((b.x + b.w) * s).ceil() as i32, ((b.y + b.h) * s).ceil() as i32];
            if db[0] >= d[2] || db[2] <= d[0] || db[1] >= d[3] || db[3] <= d[1] {
                self.commands_skipped += 1;
                return;
            }
        }
        if !cmd.is_state_boundary() {
            self.commands_drawn += 1;
        }
        match cmd {
            RenderCommand::Rect { rect, color, radius, border, shadow } => {
                self.round_rect(*rect, *color, *radius, *border, *shadow);
            }
            RenderCommand::Gradient { rect, radius, gradient, border } => {
                self.gradient_rect(*rect, *radius, gradient, *border);
            }
            RenderCommand::Shadows { rect, radius, shadows } => {
                self.shadows(*rect, *radius, shadows);
            }
            RenderCommand::Text { x, y, max_width, text, size, weight, color, align, line_height } => {
                self.text(*x, *y, *max_width, text, *size, *weight, *color, *align, *line_height);
            }
            RenderCommand::Circle { cx, cy, r, color, border } => self.circle(*cx, *cy, *r, *color, *border),
            RenderCommand::Line { x1, y1, x2, y2, color, width } => {
                let sf = self.sf();
                let (ax, ay) = self.transform.apply(*x1, *y1);
                let (bx, by) = self.transform.apply(*x2, *y2);
                self.segment(ax, ay, bx, by, width * sf, *color);
            }
            RenderCommand::Polyline { points, color, width } => {
                let sf = self.sf();
                let w = width * sf;
                let pts: Vec<(f32, f32)> = points.iter().map(|(x, y)| self.transform.apply(*x, *y)).collect();
                for pair in pts.windows(2) {
                    self.segment(pair[0].0, pair[0].1, pair[1].0, pair[1].1, w, *color);
                }
            }
            RenderCommand::Arc { cx, cy, r, start_deg, sweep_deg, color, width } => {
                let sf = self.sf();
                let steps = ((sweep_deg.abs() / 3.0).ceil() as usize).clamp(4, 180);
                let mut prev: Option<(f32, f32)> = None;
                for i in 0..=steps {
                    let t = i as f32 / steps as f32;
                    let a = (start_deg + sweep_deg * t).to_radians();
                    let p = self.transform.apply(cx + r * a.cos(), cy + r * a.sin());
                    if let Some(q) = prev {
                        self.segment(q.0, q.1, p.0, p.1, width * sf, *color);
                    }
                    prev = Some(p);
                }
            }
            RenderCommand::Path { path, fill, stroke } => self.path(path, fill.as_ref(), stroke.as_ref()),
            RenderCommand::Image { rect, data, fit, radius } => self.image(*rect, data, *fit, *radius),
            RenderCommand::BackdropBlur { rect, radius, blur, tint } => self.backdrop_blur(*rect, *radius, *blur, *tint),
            RenderCommand::PushClip(rect) => {
                self.clip_stack.push(ClipSave { clip: self.clip, round_len: self.round_clips.len() });
                let dev = self.transform.map_rect(*rect);
                let cur = self.clip;
                let n = [
                    (dev.x.floor() as i32).max(cur[0]),
                    (dev.y.floor() as i32).max(cur[1]),
                    ((dev.x + dev.w).ceil() as i32).min(cur[2]).max(0),
                    ((dev.y + dev.h).ceil() as i32).min(cur[3]).max(0),
                ];
                self.clip = [n[0], n[1], n[2].max(n[0]), n[3].max(n[1])];
            }
            RenderCommand::PushClipRounded { rect, radius } => {
                self.clip_stack.push(ClipSave { clip: self.clip, round_len: self.round_clips.len() });
                let dev = self.transform.map_rect(*rect);
                let rad = (radius * self.sf()).min(dev.w * 0.5).min(dev.h * 0.5).max(0.0);
                self.round_clips.push(RoundClip { rect: dev, radius: rad });
                let cur = self.clip;
                let n = [
                    (dev.x.floor() as i32).max(cur[0]),
                    (dev.y.floor() as i32).max(cur[1]),
                    ((dev.x + dev.w).ceil() as i32).min(cur[2]).max(0),
                    ((dev.y + dev.h).ceil() as i32).min(cur[3]).max(0),
                ];
                self.clip = [n[0], n[1], n[2].max(n[0]), n[3].max(n[1])];
            }
            RenderCommand::PopClip => {
                if let Some(save) = self.clip_stack.pop() {
                    self.clip = save.clip;
                    self.round_clips.truncate(save.round_len);
                }
            }
            RenderCommand::PushOpacity { opacity, bounds } => {
                self.push_layer((*opacity).clamp(0.0, 1.0), 0.0, *bounds);
            }
            RenderCommand::PopOpacity => self.pop_layer(false),
            RenderCommand::PushTransform(t) => {
                self.transform_stack.push(self.transform);
                self.transform = self.transform.then(*t);
            }
            RenderCommand::PopTransform => {
                if let Some(t) = self.transform_stack.pop() {
                    self.transform = t;
                }
            }
            RenderCommand::PushBlur { radius, bounds } => {
                let dev_blur = radius * self.transform.scale_factor();
                self.push_layer(1.0, dev_blur, *bounds);
            }
            RenderCommand::PopBlur => self.pop_layer(true),
        }
    }

    fn push_layer(&mut self, opacity: f32, blur: f32, bounds: Rect) {
        let dev = self.transform.map_rect(bounds);
        let pad = blur * 2.0 + 2.0;
        let region = self.clamp_bounds([
            (dev.x - pad).floor() as i32,
            (dev.y - pad).floor() as i32,
            (dev.x + dev.w + pad).ceil() as i32,
            (dev.y + dev.h + pad).ceil() as i32,
        ]);
        let (region, w, h) = if region[2] > region[0] && region[3] > region[1] {
            (region, (region[2] - region[0]) as usize, (region[3] - region[1]) as usize)
        } else {
            ([0, 0, 1, 1], 1, 1)
        };
        let parent = std::mem::replace(&mut self.canvas, Canvas::new(w, h));
        let parent_offset = self.offset;
        self.offset = (region[0], region[1]);
        self.layers.push(LayerFrame { parent_canvas: parent, parent_offset, region, opacity, blur });
    }

    fn pop_layer(&mut self, apply_blur: bool) {
        let Some(frame) = self.layers.pop() else { return };
        let mut layer = std::mem::replace(&mut self.canvas, frame.parent_canvas);
        self.offset = frame.parent_offset;
        if apply_blur && frame.blur > 0.05 {
            blur_canvas(&mut layer, frame.blur);
        }
        let [rx0, ry0, rx1, ry1] = frame.region;
        let clip = self.cur_clip();
        let cb = self.canvas_bounds();
        let x0 = rx0.max(clip[0]).max(cb[0]);
        let y0 = ry0.max(clip[1]).max(cb[1]);
        let x1 = rx1.min(clip[2]).min(cb[2]);
        let y1 = ry1.min(clip[3]).min(cb[3]);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        for y in y0..y1 {
            let ly = (y - ry0) as usize;
            for x in x0..x1 {
                if !self.in_damage(x, y) {
                    continue;
                }
                let lx = (x - rx0) as usize;
                let i = (ly * layer.width + lx) * 4;
                let a = layer.pixels[i + 3];
                if a == 0 {
                    continue;
                }
                let color = Color { r: layer.pixels[i], g: layer.pixels[i + 1], b: layer.pixels[i + 2], a };
                let cov = frame.opacity.clamp(0.0, 1.0);
                if cov <= 0.0 {
                    continue;
                }
                self.blend_raw(x, y, color, cov);
            }
        }
    }

    /// Blend into the current canvas without re-applying rounded clips
    /// (used when compositing a finished layer).
    #[inline]
    pub(crate) fn blend_raw(&mut self, x: i32, y: i32, color: Color, coverage: f32) {
        let clip = self.clip;
        if x < clip[0] || y < clip[1] || x >= clip[2] || y >= clip[3] {
            return;
        }
        let lx = x - self.offset.0;
        let ly = y - self.offset.1;
        if lx < 0 || ly < 0 || lx >= self.canvas.width as i32 || ly >= self.canvas.height as i32 {
            return;
        }
        blend_pixel(&mut self.canvas.pixels, self.canvas.width, lx as usize, ly as usize, color, coverage);
    }

    #[inline]
    pub(crate) fn blend(&mut self, x: i32, y: i32, color: Color, coverage: f32) {
        let clip = self.clip;
        if x < clip[0] || y < clip[1] || x >= clip[2] || y >= clip[3] {
            return;
        }
        let mut cov = coverage;
        if !self.round_clips.is_empty() {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            for rc in &self.round_clips {
                let d = sd_round_rect(px - rc.rect.center_x(), py - rc.rect.center_y(), rc.rect.w * 0.5, rc.rect.h * 0.5, rc.radius);
                if d > 0.5 {
                    return;
                }
                cov *= (0.5 - d).clamp(0.0, 1.0);
                if cov <= 0.0 {
                    return;
                }
            }
        }
        if !self.in_damage(x, y) {
            return;
        }
        let lx = x - self.offset.0;
        let ly = y - self.offset.1;
        if lx < 0 || ly < 0 || lx >= self.canvas.width as i32 || ly >= self.canvas.height as i32 {
            return;
        }
        blend_pixel(&mut self.canvas.pixels, self.canvas.width, lx as usize, ly as usize, color, cov);
    }

    /// Replace (not blend) a pixel with `color` weighted by `coverage`.
    #[inline]
    pub(crate) fn mix(&mut self, x: i32, y: i32, color: Color, coverage: f32) {
        let clip = self.clip;
        if x < clip[0] || y < clip[1] || x >= clip[2] || y >= clip[3] || !self.in_damage(x, y) {
            return;
        }
        let lx = x - self.offset.0;
        let ly = y - self.offset.1;
        if lx < 0 || ly < 0 || lx >= self.canvas.width as i32 || ly >= self.canvas.height as i32 {
            return;
        }
        mix_pixel(&mut self.canvas.pixels, self.canvas.width, lx as usize, ly as usize, color, coverage);
    }

    /// Blend a single-channel coverage bitmap at absolute `(ox, oy)`.
    pub(crate) fn blit_mask(&mut self, ox: i32, oy: i32, w: usize, h: usize, mask: &[u8], color: Color) {
        let clip = self.clip;
        let cb = self.canvas_bounds();
        let x0 = ox.max(clip[0]).max(cb[0]);
        let y0 = oy.max(clip[1]).max(cb[1]);
        let x1 = (ox + w as i32).min(clip[2]).min(cb[2]);
        let y1 = (oy + h as i32).min(clip[3]).min(cb[3]);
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
        if rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        if let Some(sh) = shadow {
            self.legacy_shadow(rect, radius, sh);
        }
        let has_fill = color.a > 0;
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
        let paint = RectPaint { color, bc, bw_dev, rad, has_fill, has_border, sf, inv, cx, cy, hw, hh };
        // Fast path: an axis-aligned, shadowless rectangle fills its fully
        // covered interior with tight blend loops and leaves only the edge
        // ramp, the border ring and the rounded corners to the general SDF
        // loop. The pixels are identical to the general path: interior pixels
        // have fill coverage 1.0 and border coverage 0.0.
        if has_fill && shadow.is_none() {
            let pad = if has_border { bw_dev } else { 0.0 };
            if let Some(inner) = self.interior_decompose(rect, &bounds, sf, &inv, rad, pad) {
                for r in &inner.rest[..inner.rest_count] {
                    self.round_rect_span(&paint, r[0], r[2], r[1], r[3]);
                }
                for r in &inner.fast[..inner.fast_count] {
                    if let Some(c) = self.clamp_interior(*r) {
                        self.blend_interior(c, color);
                    }
                }
                return;
            }
        }
        self.round_rect_span(&paint, bounds[0], bounds[2], bounds[1], bounds[3]);
    }

    /// General per-pixel rounded-rectangle fill over one device rectangle.
    #[allow(clippy::too_many_arguments)]
    fn round_rect_span(&mut self, p: &RectPaint, x0: i32, x1: i32, y0: i32, y1: i32) {
        for y in y0..y1 {
            for x in x0..x1 {
                let (lx, ly) = p.inv.apply(x as f32 + 0.5, y as f32 + 0.5);
                let d = sd_round_rect(lx - p.cx, ly - p.cy, p.hw, p.hh, p.rad) * p.sf;
                if d > 1.0 {
                    continue;
                }
                if p.has_fill {
                    let cov = (0.5 - d).clamp(0.0, 1.0);
                    if cov > 0.0 {
                        self.blend(x, y, p.color, cov);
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

    /// Decompose an axis-aligned rounded rectangle into rectangles whose
    /// pixels are fully covered (`d <= -0.5`, coverage 1.0) and the remaining
    /// spans that still need the general SDF loop.
    ///
    /// A pixel whose centre lies in the straight section of the rectangle on
    /// either axis (`|ly - cy| <= hh - rad` or `|lx - cx| <= hw - rad`) has
    /// the plain box SDF: the rounded corners only bend the field inside the
    /// four `rad × rad` corner squares. The covered area is therefore the
    /// inset rectangle minus those four squares, which splits into at most
    /// three disjoint rectangles (`fast`); everything else in `bounds` is
    /// returned in `rest`. `pad` is an extra inset in device pixels for the
    /// border ring (a stroke of `bw_dev` device pixels paints nothing beyond
    /// `d <= -0.5 - bw_dev`, so the interior of a bordered rectangle is fully
    /// covered by the fill alone). Returns `None` when the command is not
    /// eligible (rotated or skewed transform, rounded clips, several damage
    /// rectangles).
    pub(crate) fn interior_decompose(&self, rect: Rect, bounds: &[i32; 4], sf: f32, inv: &Transform, rad: f32, pad: f32) -> Option<Interior> {
        let t = self.transform;
        if t.b != 0.0 || t.c != 0.0 || t.a <= 0.0 || t.d <= 0.0 {
            return None;
        }
        if !self.round_clips.is_empty() || self.damage.len() > 1 {
            return None;
        }
        let (ia, id, ie, if_) = (inv.a, inv.d, inv.e, inv.f);
        let (cx, cy) = (rect.x + rect.w * 0.5, rect.y + rect.h * 0.5);
        let (hw, hh) = (rect.w * 0.5, rect.h * 0.5);
        // The half-pixel coverage ramp must fit inside the rectangle.
        if hw * sf < 0.5 || hh * sf < 0.5 {
            return None;
        }
        let (bx0, by0, bx1, by1) = (bounds[0], bounds[1], bounds[2], bounds[3]);
        let lx_of = |x: i32| ia * (x as f32 + 0.5) + ie;
        let ly_of = |y: i32| id * (y as f32 + 0.5) + if_;
        // Logical span whose pixel centres are at least half a device pixel
        // inside the box edge: `((|l - c| - half) * sf) <= -0.5`.
        let mx = hw - (0.5 + pad) / sf;
        let my = hh - (0.5 + pad) / sf;
        let inset_x = |x: i32| (lx_of(x) - cx).abs() <= mx;
        let inset_y = |y: i32| (ly_of(y) - cy).abs() <= my;
        // Logical span in the straight section of the rounded shape.
        let (sx_span, sy_span) = (hw - rad, hh - rad);
        let straight_x = |x: i32| (lx_of(x) - cx).abs() <= sx_span;
        let straight_y = |y: i32| (ly_of(y) - cy).abs() <= sy_span;
        let span = |center: f32, half: f32, inv_scale: f32, offset: f32| -> (i32, i32) {
            // Analytic estimate of the covered index range, then the exact
            // predicate fixes any rounding at the boundaries.
            let lo = (((center - half) - offset) / inv_scale - 0.5).floor() as i32;
            let hi = (((center + half) - offset) / inv_scale - 0.5).ceil() as i32;
            (lo, hi)
        };
        let (ix_lo_e, ix_hi_e) = span(cx, mx, ia, ie);
        let (iy_lo_e, iy_hi_e) = span(cy, my, id, if_);
        let (ix0, ix1) = (first_true(bx0, bx1, ix_lo_e, &inset_x)?, last_true(bx0, bx1, ix_hi_e, &inset_x)?);
        let (iy0, iy1) = (first_true(by0, by1, iy_lo_e, &inset_y)?, last_true(by0, by1, iy_hi_e, &inset_y)?);
        if ix1 < ix0 || iy1 < iy0 {
            return None;
        }
        // Straight section clamped to the inset rectangle. An empty straight
        // section on an axis means every covered pixel is handled by the
        // other axis (e.g. a pill shape).
        let (sx_lo_e, sx_hi_e) = span(cx, sx_span, ia, ie);
        let (sy_lo_e, sy_hi_e) = span(cy, sy_span, id, if_);
        let xs = match (first_true(ix0, ix1 + 1, sx_lo_e, &straight_x), last_true(ix0, ix1 + 1, sx_hi_e, &straight_x)) {
            (Some(a), Some(b)) if b >= a => (a, b),
            _ => (ix0, ix0 - 1),
        };
        let ys = match (first_true(iy0, iy1 + 1, sy_lo_e, &straight_y), last_true(iy0, iy1 + 1, sy_hi_e, &straight_y)) {
            (Some(a), Some(b)) if b >= a => (a, b),
            _ => (iy0, iy0 - 1),
        };
        let xs_empty = xs.1 < xs.0;
        let ys_empty = ys.1 < ys.0;
        // No straight columns at all (a pill shape): the inset rows outside
        // the straight band would have no fast rectangle to live in, so let
        // the general loop handle the whole shape.
        if xs_empty {
            return None;
        }
        // Fast rectangles (disjoint):
        //   A: full inset width, straight rows (y in [ys.0, ys.1]);
        //   B: straight columns, inset rows above the straight band;
        //   C: straight columns, inset rows below the straight band.
        let mut fast = [[0; 4]; 3];
        let mut fc = 0;
        let mut push_fast = |r: [i32; 4]| {
            if r[2] > r[0] && r[3] > r[1] {
                fast[fc] = r;
                fc += 1;
            }
        };
        let (ya, yb) = if ys_empty { (iy1 + 1, iy1) } else { (ys.0, ys.1) };
        push_fast([ix0, ya, ix1 + 1, yb + 1]);
        push_fast([xs.0, iy0, xs.1 + 1, ya]);
        push_fast([xs.0, yb + 1, xs.1 + 1, iy1 + 1]);
        // Everything else in `bounds` goes through the general loop.
        let (xc0, xc1) = xs;
        let mut rest = [[0; 4]; 8];
        let mut rc = 0;
        let mut push_rest = |r: [i32; 4]| {
            if r[2] > r[0] && r[3] > r[1] {
                rest[rc] = r;
                rc += 1;
            }
        };
        push_rest([bx0, by0, bx1, iy0]);
        push_rest([bx0, iy1 + 1, bx1, by1]);
        push_rest([bx0, iy0, ix0, iy1 + 1]);
        push_rest([ix1 + 1, iy0, bx1, iy1 + 1]);
        // Corner squares of the inset rectangle (outside the fast bands).
        push_rest([ix0, iy0, xc0, ya]);
        push_rest([xc1 + 1, iy0, ix1 + 1, ya]);
        push_rest([ix0, yb + 1, xc0, iy1 + 1]);
        push_rest([xc1 + 1, yb + 1, ix1 + 1, iy1 + 1]);
        Some(Interior { fast, fast_count: fc, rest, rest_count: rc })
    }

    /// Clamp a fully covered device rectangle to the clip, the layer canvas
    /// and the (single or empty) damage region. `None` when nothing is left.
    pub(crate) fn clamp_interior(&self, r: [i32; 4]) -> Option<[i32; 4]> {
        let cb = self.canvas_bounds();
        let clip = self.clip;
        let mut c = [
            r[0].max(clip[0]).max(cb[0]),
            r[1].max(clip[1]).max(cb[1]),
            r[2].min(clip[2]).min(cb[2]),
            r[3].min(clip[3]).min(cb[3]),
        ];
        if let Some(d) = self.damage.first() {
            c[0] = c[0].max(d[0]);
            c[1] = c[1].max(d[1]);
            c[2] = c[2].min(d[2]);
            c[3] = c[3].min(d[3]);
        }
        if c[2] > c[0] && c[3] > c[1] {
            Some(c)
        } else {
            None
        }
    }

    /// Fill `r` (already clamped to clip, canvas and damage) with a solid
    /// colour at coverage 1.0. Same arithmetic as [`blend_pixel`] with
    /// `coverage = 1.0`, without the per-pixel clip and damage checks.
    pub(crate) fn blend_interior(&mut self, r: [i32; 4], color: Color) {
        let a = (1.0f32 * color.a as f32 / 255.0).clamp(0.0, 1.0);
        if a <= 0.0 {
            return;
        }
        let stride = self.canvas.width;
        let (ox, oy) = self.offset;
        let (cr, cg, cb) = (color.r, color.g, color.b);
        let span = (r[2] - r[0]) as usize;
        let pixels = &mut self.canvas.pixels;
        if a >= 0.999 {
            for y in r[1]..r[3] {
                let base = ((y - oy) as usize * stride + (r[0] - ox) as usize) * 4;
                for px in pixels[base..base + span * 4].chunks_exact_mut(4) {
                    px[0] = cr;
                    px[1] = cg;
                    px[2] = cb;
                    px[3] = 255;
                }
            }
            return;
        }
        let ia = 1.0 - a;
        for y in r[1]..r[3] {
            let base = ((y - oy) as usize * stride + (r[0] - ox) as usize) * 4;
            for px in pixels[base..base + span * 4].chunks_exact_mut(4) {
                let da = px[3] as f32 / 255.0;
                let oa = a + da * ia;
                let inv = 1.0 / oa;
                px[0] = ((cr as f32 * a + px[0] as f32 * da * ia) * inv).round().clamp(0.0, 255.0) as u8;
                px[1] = ((cg as f32 * a + px[1] as f32 * da * ia) * inv).round().clamp(0.0, 255.0) as u8;
                px[2] = ((cb as f32 * a + px[2] as f32 * da * ia) * inv).round().clamp(0.0, 255.0) as u8;
                px[3] = (oa * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    /// Single-layer drop shadow for the legacy `Rect { shadow }` command.
    fn legacy_shadow(&mut self, rect: Rect, radius: f32, sh: Shadow) {
        if sh.color.a == 0 || sh.blur <= 0.0 {
            return;
        }
        let Some(inv) = self.transform.inverse() else { return };
        let srect = Rect::new(rect.x + sh.x, rect.y + sh.y, rect.w, rect.h);
        let bounds = self.pixel_bounds(srect, sh.blur * 1.2 + 2.0);
        if bounds[2] <= bounds[0] || bounds[3] <= bounds[1] {
            return;
        }
        let cx = srect.x + srect.w * 0.5;
        let cy = srect.y + srect.h * 0.5;
        let (hw, hh) = (srect.w * 0.5, srect.h * 0.5);
        let rad = radius.min(hw).min(hh).max(0.0);
        let blur = sh.blur.max(0.5);
        let reach = blur * 1.1;
        for y in bounds[1]..bounds[3] {
            for x in bounds[0]..bounds[2] {
                let (lx, ly) = inv.apply(x as f32 + 0.5, y as f32 + 0.5);
                let d = sd_round_rect(lx - cx, ly - cy, hw, hh, rad);
                if d >= reach {
                    continue;
                }
                let t = (0.5 - d / (blur * 1.05)).clamp(0.0, 1.0);
                let cov = t * t * (3.0 - 2.0 * t);
                if cov > 0.001 {
                    self.blend(x, y, sh.color, cov);
                }
            }
        }
    }

    fn circle(&mut self, cx: f32, cy: f32, r: f32, color: Color, border: Option<Border>) {
        if r <= 0.0 {
            return;
        }
        let has_fill = color.a > 0;
        let bw = border.map(|b| b.width).unwrap_or(0.0);
        let has_border = border.map(|b| b.color.a > 0 && bw > 0.0).unwrap_or(false);
        if !has_fill && !has_border {
            return;
        }
        let Some(inv) = self.transform.inverse() else { return };
        let sf = self.sf();
        let bounds = self.pixel_bounds(Rect::new(cx - r, cy - r, r * 2.0, r * 2.0), 1.5 + bw);
        if bounds[2] <= bounds[0] || bounds[3] <= bounds[1] {
            return;
        }
        let bc = border.map(|b| b.color).unwrap_or(Color::TRANSPARENT);
        let bw_dev = bw * sf;
        for y in bounds[1]..bounds[3] {
            for x in bounds[0]..bounds[2] {
                let (lx, ly) = inv.apply(x as f32 + 0.5, y as f32 + 0.5);
                let dx = lx - cx;
                let dy = ly - cy;
                let d = ((dx * dx + dy * dy).sqrt() - r) * sf;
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
                    let inner = (0.5 - (d + bw_dev)).clamp(0.0, 1.0);
                    let cov = outer - inner;
                    if cov > 0.0 {
                        self.blend(x, y, bc, cov);
                    }
                }
            }
        }
    }

    /// Line segment in device coordinates with round caps.
    fn segment(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, width: f32, color: Color) {
        if color.a == 0 || width <= 0.0 {
            return;
        }
        let half = width * 0.5;
        let reach = half + 1.0;
        let bounds = self.clamp_bounds([
            (x1.min(x2) - reach).floor() as i32,
            (y1.min(y2) - reach).floor() as i32,
            (x1.max(x2) + reach).ceil() as i32,
            (y1.max(y2) + reach).ceil() as i32,
        ]);
        for y in bounds[1]..bounds[3] {
            let py = y as f32 + 0.5;
            for x in bounds[0]..bounds[2] {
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
        let lines_est = text.matches('\n').count() + 1;
        let est_w = max_width.unwrap_or(text.chars().count() as f32 * size + 8.0);
        let est = Rect::new(x, y, est_w, line_height * lines_est as f32 + size * 0.5);
        if !self.intersects_damage(est) {
            self.commands_skipped += 1;
            return;
        }
        let s = self.transform.scale_factor();
        let px_size = size * s;
        let lh = (line_height * s).max(1.0);
        let box_w = max_width.map(|w| w * s);
        let (ox, oy) = self.transform.apply(x, y);
        let layout = with_fonts(|f| f.layout(text, size, weight, max_width));
        let (ascent, descent) = with_fonts(|f| f.vertical_metrics(px_size, weight));
        let baseline_off = (lh - (ascent - descent)) * 0.5 + ascent;
        for (i, line) in layout.lines.iter().enumerate() {
            if line.is_empty() {
                continue;
            }
            let line_w = layout.widths.get(i).copied().unwrap_or(0.0) * s;
            let lx = match align {
                TextAlign::Left => ox,
                TextAlign::Center => ox + (box_w.unwrap_or(0.0) - line_w) * 0.5,
                TextAlign::Right => ox + box_w.unwrap_or(0.0) - line_w,
            };
            let baseline = (oy + i as f32 * lh + baseline_off).round();
            let run = with_fonts(|f| f.glyph_run(line, px_size, weight));
            for (g, pen) in &run.glyphs {
                if g.width == 0 || g.height == 0 {
                    continue;
                }
                let gx = (lx + pen + g.xmin as f32).round() as i32;
                let gy = (baseline as i32) - (g.height as i32 + g.ymin);
                self.blit_mask(gx, gy, g.width, g.height, &g.bitmap, color);
            }
        }
    }
}

/// Signed distance to a rounded rectangle centred on the origin.
#[inline]
pub(crate) fn sd_round_rect(px: f32, py: f32, hw: f32, hh: f32, r: f32) -> f32 {
    let qx = px.abs() - (hw - r);
    let qy = py.abs() - (hh - r);
    let ax = qx.max(0.0);
    let ay = qy.max(0.0);
    (ax * ax + ay * ay).sqrt() + qx.max(qy).min(0.0) - r
}

/// Distance from a point to a line segment.
#[inline]
pub(crate) fn sd_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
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

/// Straight-alpha source-over blend of one pixel.
#[inline]
pub(crate) fn blend_pixel(pixels: &mut [u8], stride: usize, x: usize, y: usize, color: Color, coverage: f32) {
    let a = (coverage * color.a as f32 / 255.0).clamp(0.0, 1.0);
    if a <= 0.0 {
        return;
    }
    let i = (y * stride + x) * 4;
    if a >= 0.999 {
        pixels[i] = color.r;
        pixels[i + 1] = color.g;
        pixels[i + 2] = color.b;
        pixels[i + 3] = 255;
        return;
    }
    let da = pixels[i + 3] as f32 / 255.0;
    let oa = a + da * (1.0 - a);
    let inv = 1.0 / oa;
    pixels[i] = ((color.r as f32 * a + pixels[i] as f32 * da * (1.0 - a)) * inv).round().clamp(0.0, 255.0) as u8;
    pixels[i + 1] = ((color.g as f32 * a + pixels[i + 1] as f32 * da * (1.0 - a)) * inv).round().clamp(0.0, 255.0) as u8;
    pixels[i + 2] = ((color.b as f32 * a + pixels[i + 2] as f32 * da * (1.0 - a)) * inv).round().clamp(0.0, 255.0) as u8;
    pixels[i + 3] = (oa * 255.0).round().clamp(0.0, 255.0) as u8;
}

/// Straight-alpha source-over blend of one pixel at full coverage. Same
/// arithmetic as [`blend_pixel`] with `coverage = 1.0`; used by the fast
/// interior loops, which already know the pixel is inside clip and damage.
#[inline]
pub(crate) fn blend_full_pixel(pixels: &mut [u8], stride: usize, x: usize, y: usize, color: Color) {
    let a = (1.0f32 * color.a as f32 / 255.0).clamp(0.0, 1.0);
    if a <= 0.0 {
        return;
    }
    let i = (y * stride + x) * 4;
    if a >= 0.999 {
        pixels[i] = color.r;
        pixels[i + 1] = color.g;
        pixels[i + 2] = color.b;
        pixels[i + 3] = 255;
        return;
    }
    let da = pixels[i + 3] as f32 / 255.0;
    let oa = a + da * (1.0 - a);
    let inv = 1.0 / oa;
    pixels[i] = ((color.r as f32 * a + pixels[i] as f32 * da * (1.0 - a)) * inv).round().clamp(0.0, 255.0) as u8;
    pixels[i + 1] = ((color.g as f32 * a + pixels[i + 1] as f32 * da * (1.0 - a)) * inv).round().clamp(0.0, 255.0) as u8;
    pixels[i + 2] = ((color.b as f32 * a + pixels[i + 2] as f32 * da * (1.0 - a)) * inv).round().clamp(0.0, 255.0) as u8;
    pixels[i + 3] = (oa * 255.0).round().clamp(0.0, 255.0) as u8;
}
/// Replace a pixel with `color` by `coverage` (straight-alpha lerp).
#[inline]
pub(crate) fn mix_pixel(pixels: &mut [u8], stride: usize, x: usize, y: usize, color: Color, coverage: f32) {
    let t = coverage.clamp(0.0, 1.0);
    if t <= 0.0 {
        return;
    }
    let i = (y * stride + x) * 4;
    let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round().clamp(0.0, 255.0) as u8;
    pixels[i] = m(pixels[i], color.r);
    pixels[i + 1] = m(pixels[i + 1], color.g);
    pixels[i + 2] = m(pixels[i + 2], color.b);
    pixels[i + 3] = m(pixels[i + 3], color.a);
}

/// Blur a canvas in place with three box-blur passes on premultiplied RGBA.
/// `radius` is in device pixels.
pub(crate) fn blur_canvas(canvas: &mut Canvas, radius: f32) {
    let r = (radius * 0.5).round().max(1.0) as usize;
    if canvas.width == 0 || canvas.height == 0 {
        return;
    }
    let n = canvas.width * canvas.height;
    let mut buf: Vec<f32> = Vec::with_capacity(n * 4);
    for px in canvas.pixels.chunks_exact(4) {
        let a = px[3] as f32 / 255.0;
        buf.push(px[0] as f32 * a);
        buf.push(px[1] as f32 * a);
        buf.push(px[2] as f32 * a);
        buf.push(px[3] as f32);
    }
    let mut tmp = vec![0.0f32; n * 4];
    for _ in 0..3 {
        box_blur_h(&buf, &mut tmp, canvas.width, canvas.height, r);
        box_blur_v(&tmp, &mut buf, canvas.width, canvas.height, r);
    }
    for (i, px) in canvas.pixels.chunks_exact_mut(4).enumerate() {
        let a = buf[i * 4 + 3];
        if a <= 0.5 {
            px[0] = 0;
            px[1] = 0;
            px[2] = 0;
            px[3] = 0;
            continue;
        }
        let inv = 255.0 / a;
        px[0] = (buf[i * 4] * inv).round().clamp(0.0, 255.0) as u8;
        px[1] = (buf[i * 4 + 1] * inv).round().clamp(0.0, 255.0) as u8;
        px[2] = (buf[i * 4 + 2] * inv).round().clamp(0.0, 255.0) as u8;
        px[3] = a.round().clamp(0.0, 255.0) as u8;
    }
}

/// Horizontal sliding-window box blur on premultiplied RGBA `f32` buffers.
pub(crate) fn box_blur_h(src: &[f32], dst: &mut [f32], w: usize, h: usize, r: usize) {
    let r = r.min(w.saturating_sub(1));
    let win = (2 * r + 1) as f32;
    let last = w.saturating_sub(1) as isize;
    for y in 0..h {
        let row = y * w * 4;
        // Seed the window with the full edge-clamped span [-r, r] so the
        // running sum always holds exactly `2r + 1` samples.
        let mut acc = [0.0f32; 4];
        for i in -(r as isize)..=(r as isize) {
            let xi = i.clamp(0, last) as usize;
            for c in 0..4 {
                acc[c] += src[row + xi * 4 + c];
            }
        }
        for x in 0..w {
            for c in 0..4 {
                dst[row + x * 4 + c] = acc[c] / win;
            }
            // slide window: add x + r + 1, remove x - r
            let add = (x + r + 1).min(w - 1);
            let rem = x.saturating_sub(r);
            for c in 0..4 {
                acc[c] += src[row + add * 4 + c] - src[row + rem * 4 + c];
            }
        }
    }
}

/// Vertical sliding-window box blur on premultiplied RGBA `f32` buffers.
pub(crate) fn box_blur_v(src: &[f32], dst: &mut [f32], w: usize, h: usize, r: usize) {
    let r = r.min(h.saturating_sub(1));
    let win = (2 * r + 1) as f32;
    let last = h.saturating_sub(1) as isize;
    for x in 0..w {
        // Full edge-clamped span [-r, r], mirroring `box_blur_h`.
        let mut acc = [0.0f32; 4];
        for i in -(r as isize)..=(r as isize) {
            let yi = i.clamp(0, last) as usize;
            let idx = (yi * w + x) * 4;
            for c in 0..4 {
                acc[c] += src[idx + c];
            }
        }
        for y in 0..h {
            let idx = (y * w + x) * 4;
            for c in 0..4 {
                dst[idx + c] = acc[c] / win;
            }
            let add = (y + r + 1).min(h - 1);
            let rem = y.saturating_sub(r);
            let ia = (add * w + x) * 4;
            let ir = (rem * w + x) * 4;
            for c in 0..4 {
                acc[c] += src[ia + c] - src[ir + c];
            }
        }
    }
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

    #[test]
    fn surface_full_and_damaged_match() {
        let mut full = Surface::new(320.0, 240.0, 1.0);
        full.render_full(&cmds());
        let mut partial = Surface::new(320.0, 240.0, 1.0);
        partial.render_full(&cmds());
        // Repaint a small damaged rect far away from the shapes in `cmds()`.
        let mut changed = cmds();
        changed.push(RenderCommand::fill(Rect::new(220.0, 180.0, 20.0, 12.0), Color::rgb(255, 0, 0), 0.0));
        let damage = [Rect::new(216.0, 176.0, 28.0, 20.0)];
        partial.render_damaged(&changed, &damage);
        full.render_full(&changed);
        assert_eq!(partial.canvas.pixel(225, 185), [255, 0, 0, 255]);
        // Pixels outside damage are untouched and identical to the full render.
        for y in 0..240 {
            for x in 0..320 {
                let inside = x >= 192 && x < 256 && y >= 128 && y < 256;
                if !inside {
                    assert_eq!(partial.canvas.pixel(x, y), full.canvas.pixel(x, y), "pixel {x},{y}");
                }
            }
        }
        assert_eq!(partial.stats.damaged_frames, 1);
        assert!(partial.stats.tiles_redrawn >= 1);
        assert!(partial.stats.commands_skipped > 0, "commands outside the damage should be skipped");
        assert!(partial.stats.commands_drawn < partial.stats.commands_total);
        // Blit copies pixels into another canvas.
        let mut dst = Canvas::new(400, 300);
        partial.blit(&mut dst, 10, 5);
        assert_eq!(dst.pixel(10 + 225, 5 + 185), [255, 0, 0, 255]);
    }
}
