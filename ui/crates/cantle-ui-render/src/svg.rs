//! SVG snapshot renderer: turns a [`RenderCommand`] list into a standalone
//! `<svg>` document. Used by the HTML renderer and the web demo.
//!
//! The renderer covers the full display list: shapes, gradients (linear,
//! radial and conic, the latter approximated with 72 wedges), multi-layer
//! shadows (outer shadows as a filter chain, inset shadows as a blurred inner
//! stroke), rounded clips, group opacity, transforms, group blur, backdrop
//! blur (through the CSS `backdrop-filter` property, which works in every
//! modern browser when the SVG is inlined), images (embedded as base64 PNG
//! data URIs) and vector paths with caps, joins and dashes.

use std::collections::HashMap;
use std::fmt::Write as _;

use cantle_ui_core::{
    Border, BoxShadow, Color, Gradient, GradientKind, ImageData, ImageFit, LineCap, LineJoin, Paint,
    PathData, PathSeg, RenderCommand, Rect, Shadow, Stroke, TextAlign, Transform, Weight,
};

use crate::font::with_fonts;
use crate::html::base64_encode;
use crate::raster::{encode_png, Canvas};

/// Escape text for XML character data and attribute values.
pub fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c if (c as u32) < 0x20 && c != '\n' && c != '\t' => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

fn paint_attr(color: Color) -> String {
    if color.a == 255 {
        color.css()
    } else {
        format!("rgba({},{},{},{:.3})", color.r, color.g, color.b, color.a as f32 / 255.0)
    }
}

fn font_weight_css(w: Weight) -> u16 {
    w.numeric()
}

/// Which kind of group a `<g>` element opened, so the matching `Pop*`
/// command closes the right one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Open {
    Clip,
    Opacity,
    Transform,
    Blur,
}

struct Svg {
    defs: String,
    body: String,
    next_id: usize,
    cache: HashMap<String, usize>,
    open: Vec<Open>,
}

impl Svg {
    fn new() -> Svg {
        Svg { defs: String::new(), body: String::new(), next_id: 0, cache: HashMap::new(), open: Vec::new() }
    }

    fn id(&mut self) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn close_one(&mut self) {
        if self.open.pop().is_some() {
            self.body.push_str("    </g>\n");
        }
    }

    fn close_until(&mut self, kind: Open) {
        while let Some(top) = self.open.pop() {
            self.body.push_str("    </g>\n");
            if top == kind {
                break;
            }
        }
    }

    fn stops(&mut self, g: &Gradient) {
        for s in &g.stops {
            let _ = write!(
                self.defs,
                "<stop offset=\"{:.4}\" stop-color=\"#{:02x}{:02x}{:02x}\" stop-opacity=\"{:.3}\"/>",
                s.offset.clamp(0.0, 1.0),
                s.color.r,
                s.color.g,
                s.color.b,
                s.color.a as f32 / 255.0
            );
        }
    }

    /// Emit a `<linearGradient>` / `<radialGradient>` in user space for the
    /// given bounding rect and return its id. Conic gradients are emitted as
    /// wedges by [`Svg::conic_rect`], so this falls back to the first stop.
    fn gradient_def(&mut self, g: &Gradient, bounds: Rect) -> usize {
        let id = self.id();
        match g.kind {
            GradientKind::Linear { angle_deg } => {
                let a = angle_deg.to_radians();
                let (dx, dy) = (a.cos(), a.sin());
                let len = (bounds.w * dx).abs() + (bounds.h * dy).abs();
                let cx = bounds.x + bounds.w * 0.5;
                let cy = bounds.y + bounds.h * 0.5;
                let _ = write!(
                    self.defs,
                    "<linearGradient id=\"g{id}\" gradientUnits=\"userSpaceOnUse\" x1=\"{:.2}\" y1=\"{:.2}\" x2=\"{:.2}\" y2=\"{:.2}\">",
                    cx - dx * len * 0.5,
                    cy - dy * len * 0.5,
                    cx + dx * len * 0.5,
                    cy + dy * len * 0.5
                );
                self.stops(g);
                self.defs.push_str("</linearGradient>");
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
                let _ = write!(
                    self.defs,
                    "<radialGradient id=\"g{id}\" gradientUnits=\"userSpaceOnUse\" cx=\"{ox:.2}\" cy=\"{oy:.2}\" r=\"{r:.2}\">"
                );
                self.stops(g);
                self.defs.push_str("</radialGradient>");
            }
            GradientKind::Conic { .. } => {
                // Solid fallback for paths; rects use `conic_rect`.
                let c = g.sample(0.0);
                let _ = write!(
                    self.defs,
                    "<linearGradient id=\"g{id}\"><stop offset=\"0\" stop-color=\"#{:02x}{:02x}{:02x}\" stop-opacity=\"{:.3}\"/><stop offset=\"1\" stop-color=\"#{:02x}{:02x}{:02x}\" stop-opacity=\"{:.3}\"/></linearGradient>",
                    c.r, c.g, c.b, c.a as f32 / 255.0, c.r, c.g, c.b, c.a as f32 / 255.0
                );
            }
        }
        id
    }

    fn paint_attr(&mut self, paint: &Paint, bounds: Rect) -> String {
        match paint {
            Paint::Solid(c) => {
                if c.a == 0 {
                    "none".to_string()
                } else {
                    paint_attr(*c)
                }
            }
            Paint::Gradient(g) => {
                let id = self.gradient_def(g, bounds);
                format!("url(#g{id})")
            }
        }
    }

    fn blur_filter(&mut self, radius: f32) -> usize {
        let key = format!("blur|{:.2}", radius);
        if let Some(id) = self.cache.get(&key) {
            return *id;
        }
        let id = self.id();
        self.cache.insert(key, id);
        let _ = write!(
            self.defs,
            "<filter id=\"bl{id}\" x=\"-60%\" y=\"-60%\" width=\"220%\" height=\"220%\"><feGaussianBlur stdDeviation=\"{:.2}\"/></filter>",
            (radius * 0.5).max(0.01)
        );
        id
    }

    fn legacy_shadow_filter(&mut self, sh: Shadow) -> usize {
        let key = format!("legacy|{}|{}|{}", sh.blur.to_bits(), sh.y.to_bits(), sh.x.to_bits());
        if let Some(id) = self.cache.get(&key) {
            return *id;
        }
        let id = self.id();
        self.cache.insert(key, id);
        let _ = write!(
            self.defs,
            r##"<filter id="sh{id}" x="-40%" y="-40%" width="180%" height="180%"><feDropShadow dx="{dx}" dy="{dy}" stdDeviation="{sd}" flood-color="#{r:02x}{g:02x}{b:02x}" flood-opacity="{o:.3}"/></filter>"##,
            dx = sh.x,
            dy = sh.y,
            sd = sh.blur * 0.5,
            r = sh.color.r,
            g = sh.color.g,
            b = sh.color.b,
            o = sh.color.a as f32 / 255.0
        );
        id
    }

    /// Build (or reuse) a filter that casts every outer shadow in `shadows`
    /// from the alpha of the element it is applied to. The element itself is
    /// not merged into the output, so a fully transparent source works.
    fn shadow_filter(&mut self, shadows: &[BoxShadow]) -> usize {
        let mut key = String::from("shadows");
        for s in shadows {
            let _ = write!(
                key,
                "|{:.2},{:.2},{:.2},{:.2},{:02x}{:02x}{:02x}{:02x}",
                s.x, s.y, s.blur, s.spread, s.color.r, s.color.g, s.color.b, s.color.a
            );
        }
        if let Some(id) = self.cache.get(&key) {
            return *id;
        }
        let id = self.id();
        self.cache.insert(key, id);
        let mut f = format!(
            "<filter id=\"sh{id}\" x=\"-80%\" y=\"-80%\" width=\"260%\" height=\"260%\" color-interpolation-filters=\"sRGB\">"
        );
        let mut names: Vec<String> = Vec::new();
        for (i, s) in shadows.iter().enumerate() {
            if s.color.a == 0 {
                continue;
            }
            let base = if s.spread.abs() > 0.01 {
                let op = if s.spread > 0.0 { "dilate" } else { "erode" };
                let _ = write!(
                    f,
                    "<feMorphology in=\"SourceAlpha\" operator=\"{op}\" radius=\"{:.2}\" result=\"m{i}\"/>",
                    s.spread.abs()
                );
                format!("m{i}")
            } else {
                "SourceAlpha".to_string()
            };
            let _ = write!(f, "<feGaussianBlur in=\"{base}\" stdDeviation=\"{:.2}\" result=\"b{i}\"/>", (s.blur * 0.5).max(0.01));
            let _ = write!(f, "<feOffset in=\"b{i}\" dx=\"{:.2}\" dy=\"{:.2}\" result=\"o{i}\"/>", s.x, s.y);
            let _ = write!(
                f,
                "<feFlood flood-color=\"#{:02x}{:02x}{:02x}\" flood-opacity=\"{:.3}\" result=\"f{i}\"/>",
                s.color.r,
                s.color.g,
                s.color.b,
                s.color.a as f32 / 255.0
            );
            let _ = write!(f, "<feComposite in=\"f{i}\" in2=\"o{i}\" operator=\"in\" result=\"s{i}\"/>");
            names.push(format!("s{i}"));
        }
        if names.is_empty() {
            f.push_str("<feFlood flood-opacity=\"0\"/>");
        } else {
            f.push_str("<feMerge>");
            for n in &names {
                let _ = write!(f, "<feMergeNode in=\"{n}\"/>");
            }
            f.push_str("</feMerge>");
        }
        f.push_str("</filter>");
        self.defs.push_str(&f);
        id
    }

    /// Inset shadows are approximated with a blurred inner stroke clipped to
    /// the rounded box.
    fn inset_shadows(&mut self, rect: Rect, radius: f32, shadows: &[BoxShadow]) {
        let clip_id = self.id();
        let r = radius.min(rect.w * 0.5).min(rect.h * 0.5);
        let _ = write!(
            self.defs,
            "<clipPath id=\"ci{clip_id}\"><rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" rx=\"{:.2}\"/></clipPath>",
            rect.x, rect.y, rect.w, rect.h, r
        );
        let _ = writeln!(self.body, "    <g clip-path=\"url(#ci{clip_id})\">");
        for s in shadows {
            if s.color.a == 0 {
                continue;
            }
            let ix = rect.x + s.spread;
            let iy = rect.y + s.spread;
            let iw = rect.w - s.spread * 2.0;
            let ih = rect.h - s.spread * 2.0;
            if iw <= 0.0 || ih <= 0.0 {
                continue;
            }
            let ir = (radius - s.spread).max(0.0);
            let sw = s.blur.max(1.0) * 1.6;
            let blur_id = self.blur_filter(s.blur.max(0.5) * 0.6);
            let _ = writeln!(
                self.body,
                "      <rect x=\"{ix:.2}\" y=\"{iy:.2}\" width=\"{iw:.2}\" height=\"{ih:.2}\" rx=\"{ir:.2}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{sw:.2}\" filter=\"url(#bl{blur_id})\" transform=\"translate({:.2} {:.2})\"/>",
                paint_attr(s.color),
                s.x,
                s.y
            );
        }
        self.body.push_str("    </g>\n");
    }

    /// Conic gradients have no native SVG paint, so the rect is filled with
    /// 72 thin wedges (clipped to the rounded box), each with the sampled
    /// color at its mid-angle.
    fn conic_rect(&mut self, rect: Rect, radius: f32, g: &Gradient, border: Option<Border>) {
        let start = match g.kind {
            GradientKind::Conic { start_deg } => start_deg,
            _ => 0.0,
        };
        let clip_id = self.id();
        let r = radius.min(rect.w * 0.5).min(rect.h * 0.5);
        let _ = write!(
            self.defs,
            "<clipPath id=\"cc{clip_id}\"><rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" rx=\"{:.2}\"/></clipPath>",
            rect.x, rect.y, rect.w, rect.h, r
        );
        let cx = rect.x + rect.w * 0.5;
        let cy = rect.y + rect.h * 0.5;
        let big = (rect.w * rect.w + rect.h * rect.h).sqrt() * 0.5 + 2.0;
        let n = 72usize;
        let _ = writeln!(self.body, "    <g clip-path=\"url(#cc{clip_id})\">");
        for i in 0..n {
            let a0 = (start + 360.0 * i as f32 / n as f32).to_radians();
            let a1 = (start + 360.0 * (i + 1) as f32 / n as f32).to_radians();
            let t = (i as f32 + 0.5) / n as f32;
            let col = g.sample(t);
            if col.a == 0 {
                continue;
            }
            let x0 = cx + big * a0.cos();
            let y0 = cy + big * a0.sin();
            let x1 = cx + big * a1.cos();
            let y1 = cy + big * a1.sin();
            let _ = writeln!(
                self.body,
                "      <path d=\"M {cx:.2} {cy:.2} L {x0:.2} {y0:.2} A {big:.2} {big:.2} 0 0 1 {x1:.2} {y1:.2} Z\" fill=\"{}\"/>",
                paint_attr(col)
            );
        }
        self.body.push_str("    </g>\n");
        if let Some(b) = border {
            if b.color.a > 0 && b.width > 0.0 {
                let _ = writeln!(
                    self.body,
                    "    <rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" rx=\"{:.2}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{:.2}\"/>",
                    rect.x,
                    rect.y,
                    rect.w,
                    rect.h,
                    r,
                    paint_attr(b.color),
                    b.width
                );
            }
        }
    }
}

fn path_d(path: &PathData) -> String {
    let mut d = String::new();
    for seg in &path.segs {
        match *seg {
            PathSeg::MoveTo(x, y) => {
                let _ = write!(d, "M {x:.2} {y:.2} ");
            }
            PathSeg::LineTo(x, y) => {
                let _ = write!(d, "L {x:.2} {y:.2} ");
            }
            PathSeg::QuadTo(cx, cy, x, y) => {
                let _ = write!(d, "Q {cx:.2} {cy:.2} {x:.2} {y:.2} ");
            }
            PathSeg::CubicTo(c1x, c1y, c2x, c2y, x, y) => {
                let _ = write!(d, "C {c1x:.2} {c1y:.2} {c2x:.2} {c2y:.2} {x:.2} {y:.2} ");
            }
            PathSeg::Close => d.push_str("Z "),
        }
    }
    d.trim_end().to_string()
}

fn stroke_attrs(st: &Stroke) -> String {
    let cap = match st.cap {
        LineCap::Round => "round",
        LineCap::Butt => "butt",
        LineCap::Square => "square",
    };
    let join = match st.join {
        LineJoin::Miter => "miter",
        LineJoin::Round => "round",
        LineJoin::Bevel => "bevel",
    };
    let mut s = format!(
        " stroke=\"{}\" stroke-width=\"{:.2}\" stroke-linecap=\"{cap}\" stroke-linejoin=\"{join}\"",
        paint_attr(st.color),
        st.width
    );
    if !st.dash.is_empty() {
        let dashes: Vec<String> = st.dash.iter().map(|v| format!("{v:.2}")).collect();
        let _ = write!(s, " stroke-dasharray=\"{}\" stroke-dashoffset=\"{:.2}\"", dashes.join(" "), st.dash_offset);
    }
    s
}

fn image_data_uri(data: &ImageData) -> String {
    let canvas = Canvas { width: data.width as usize, height: data.height as usize, pixels: data.pixels.to_vec() };
    match encode_png(&canvas) {
        Ok(bytes) => format!("data:image/png;base64,{}", base64_encode(&bytes)),
        Err(_) => String::new(),
    }
}

/// Render a display list as a standalone `<svg>` element string.
///
/// The SVG uses the embedded Roboto family through the `font-family` stack
/// `Roboto, system-ui, sans-serif`; the HTML renderer declares `@font-face`
/// rules for it.
pub fn render_svg(commands: &[RenderCommand], width: f32, height: f32) -> String {
    let mut svg = Svg::new();

    for cmd in commands {
        match cmd {
            RenderCommand::Rect { rect, color, radius, border, shadow } => {
                let filter = shadow.map(|sh| {
                    let id = svg.legacy_shadow_filter(sh);
                    format!(" filter=\"url(#sh{id})\"")
                });
                let fill = if color.a == 0 { "none".to_string() } else { paint_attr(*color) };
                let stroke = match border {
                    Some(b) if b.color.a > 0 && b.width > 0.0 => format!(
                        " stroke=\"{}\" stroke-width=\"{}\"",
                        paint_attr(b.color),
                        b.width
                    ),
                    _ => String::new(),
                };
                let _ = writeln!(
                    svg.body,
                    "    <rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" rx=\"{:.2}\" fill=\"{}\"{}{}/>",
                    rect.x,
                    rect.y,
                    rect.w,
                    rect.h,
                    radius.min(rect.w * 0.5).min(rect.h * 0.5),
                    fill,
                    stroke,
                    filter.unwrap_or_default()
                );
            }
            RenderCommand::Gradient { rect, radius, gradient, border } => {
                if matches!(gradient.kind, GradientKind::Conic { .. }) {
                    svg.conic_rect(*rect, *radius, gradient, *border);
                } else {
                    let fill = if gradient.stops.is_empty() {
                        "none".to_string()
                    } else {
                        let id = svg.gradient_def(gradient, *rect);
                        format!("url(#g{id})")
                    };
                    let stroke = match border {
                        Some(b) if b.color.a > 0 && b.width > 0.0 => format!(
                            " stroke=\"{}\" stroke-width=\"{:.2}\"",
                            paint_attr(b.color),
                            b.width
                        ),
                        _ => String::new(),
                    };
                    let _ = writeln!(
                        svg.body,
                        "    <rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" rx=\"{:.2}\" fill=\"{fill}\"{stroke}/>",
                        rect.x,
                        rect.y,
                        rect.w,
                        rect.h,
                        radius.min(rect.w * 0.5).min(rect.h * 0.5)
                    );
                }
            }
            RenderCommand::Shadows { rect, radius, shadows } => {
                let outer: Vec<BoxShadow> = shadows.iter().copied().filter(|s| !s.inset).collect();
                let inset: Vec<BoxShadow> = shadows.iter().copied().filter(|s| s.inset).collect();
                if !outer.is_empty() {
                    let id = svg.shadow_filter(&outer);
                    let r = radius.min(rect.w * 0.5).min(rect.h * 0.5);
                    let _ = writeln!(
                        svg.body,
                        "    <rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" rx=\"{:.2}\" fill=\"#000\" filter=\"url(#sh{id})\"/>",
                        rect.x, rect.y, rect.w, rect.h, r
                    );
                }
                if !inset.is_empty() {
                    svg.inset_shadows(*rect, *radius, &inset);
                }
            }
            RenderCommand::Path { path, fill, stroke } => {
                let bounds = path.bounds().unwrap_or(Rect::new(0.0, 0.0, 1.0, 1.0));
                let fill_attr = match fill {
                    Some(p) => svg.paint_attr(p, bounds),
                    None => "none".to_string(),
                };
                let stroke_str = match stroke {
                    Some(st) if st.color.a > 0 && st.width > 0.0 => stroke_attrs(st),
                    _ => String::new(),
                };
                let _ = writeln!(
                    svg.body,
                    "    <path d=\"{}\" fill=\"{fill_attr}\"{stroke_str}/>",
                    path_d(path)
                );
            }
            RenderCommand::Image { rect, data, fit, radius } => {
                let uri = image_data_uri(data);
                let par = match fit {
                    ImageFit::Cover => "xMidYMid slice",
                    ImageFit::Contain => "xMidYMid meet",
                    ImageFit::Stretch => "none",
                };
                let r = radius.min(rect.w * 0.5).min(rect.h * 0.5);
                let clip = if r > 0.01 {
                    let id = svg.id();
                    let _ = write!(
                        svg.defs,
                        "<clipPath id=\"im{id}\"><rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" rx=\"{r:.2}\"/></clipPath>",
                        rect.x, rect.y, rect.w, rect.h
                    );
                    format!(" clip-path=\"url(#im{id})\"")
                } else {
                    String::new()
                };
                let _ = writeln!(
                    svg.body,
                    "    <image x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" preserveAspectRatio=\"{par}\" href=\"{uri}\"{clip}/>",
                    rect.x, rect.y, rect.w, rect.h
                );
            }
            RenderCommand::BackdropBlur { rect, radius, blur, tint } => {
                let r = radius.min(rect.w * 0.5).min(rect.h * 0.5);
                let fill = if tint.a == 0 { "none".to_string() } else { paint_attr(*tint) };
                let _ = writeln!(
                    svg.body,
                    "    <rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" rx=\"{r:.2}\" fill=\"{fill}\" style=\"backdrop-filter: blur({blur:.2}px); -webkit-backdrop-filter: blur({blur:.2}px)\"/>",
                    rect.x, rect.y, rect.w, rect.h
                );
            }
            RenderCommand::Circle { cx, cy, r, color, border } => {
                let fill = if color.a == 0 { "none".to_string() } else { paint_attr(*color) };
                let stroke = match border {
                    Some(b) if b.color.a > 0 && b.width > 0.0 => format!(
                        " stroke=\"{}\" stroke-width=\"{}\"",
                        paint_attr(b.color),
                        b.width
                    ),
                    _ => String::new(),
                };
                let _ = writeln!(
                    svg.body,
                    "    <circle cx=\"{cx:.2}\" cy=\"{cy:.2}\" r=\"{r:.2}\" fill=\"{fill}\"{stroke}/>"
                );
            }
            RenderCommand::Line { x1, y1, x2, y2, color, width } => {
                let _ = writeln!(
                    svg.body,
                    "    <line x1=\"{x1:.2}\" y1=\"{y1:.2}\" x2=\"{x2:.2}\" y2=\"{y2:.2}\" stroke=\"{}\" stroke-width=\"{width:.2}\" stroke-linecap=\"round\"/>",
                    paint_attr(*color)
                );
            }
            RenderCommand::Polyline { points, color, width } => {
                if points.len() < 2 {
                    continue;
                }
                let mut pts = String::new();
                for (x, y) in points {
                    let _ = write!(pts, "{x:.2},{y:.2} ");
                }
                let _ = writeln!(
                    svg.body,
                    "    <polyline points=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{width:.2}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>",
                    pts.trim_end(),
                    paint_attr(*color)
                );
            }
            RenderCommand::Arc { cx, cy, r, start_deg, sweep_deg, color, width } => {
                let steps = ((sweep_deg.abs() / 3.0).ceil() as usize).clamp(4, 180);
                let mut pts = String::new();
                for i in 0..=steps {
                    let t = i as f32 / steps as f32;
                    let a = (start_deg + sweep_deg * t).to_radians();
                    let _ = write!(pts, "{:.2},{:.2} ", cx + r * a.cos(), cy + r * a.sin());
                }
                let _ = writeln!(
                    svg.body,
                    "    <polyline points=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{width:.2}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>",
                    pts.trim_end(),
                    paint_attr(*color)
                );
            }
            RenderCommand::Text { x, y, max_width, text, size, weight, color, align, line_height } => {
                let lines = with_fonts(|f| f.wrap(text, *size, *weight, *max_width));
                let (ascent, descent) = with_fonts(|f| f.vertical_metrics(*size, *weight));
                let baseline_off = (*line_height - (ascent - descent)) * 0.5 + ascent;
                let anchor = match align {
                    TextAlign::Left => "start",
                    TextAlign::Center => "middle",
                    TextAlign::Right => "end",
                };
                let tx = match align {
                    TextAlign::Left => *x,
                    TextAlign::Center => *x + max_width.unwrap_or(0.0) * 0.5,
                    TextAlign::Right => *x + max_width.unwrap_or(0.0),
                };
                let fill = paint_attr(*color);
                let first = *y + baseline_off;
                let _ = write!(
                    svg.body,
                    "    <text x=\"{tx:.2}\" y=\"{first:.2}\" font-family=\"Roboto, 'Segoe UI', system-ui, sans-serif\" font-size=\"{size:.2}\" font-weight=\"{}\" fill=\"{fill}\" text-anchor=\"{anchor}\">",
                    font_weight_css(*weight)
                );
                for (i, line) in lines.iter().enumerate() {
                    let dy = if i == 0 { 0.0 } else { *line_height };
                    let _ = write!(
                        svg.body,
                        "<tspan x=\"{tx:.2}\" dy=\"{dy:.2}\">{}</tspan>",
                        xml_escape(line)
                    );
                }
                svg.body.push_str("</text>\n");
            }
            RenderCommand::PushClip(rect) => {
                let id = svg.id();
                let _ = write!(
                    svg.defs,
                    "<clipPath id=\"cp{id}\"><rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\"/></clipPath>",
                    rect.x.max(0.0),
                    rect.y.max(0.0),
                    rect.w,
                    rect.h
                );
                let _ = writeln!(svg.body, "    <g clip-path=\"url(#cp{id})\">");
                svg.open.push(Open::Clip);
            }
            RenderCommand::PushClipRounded { rect, radius } => {
                let id = svg.id();
                let r = radius.min(rect.w * 0.5).min(rect.h * 0.5).max(0.0);
                let _ = write!(
                    svg.defs,
                    "<clipPath id=\"cp{id}\"><rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" rx=\"{r:.2}\"/></clipPath>",
                    rect.x, rect.y, rect.w, rect.h
                );
                let _ = writeln!(svg.body, "    <g clip-path=\"url(#cp{id})\">");
                svg.open.push(Open::Clip);
            }
            RenderCommand::PopClip => svg.close_until(Open::Clip),
            RenderCommand::PushOpacity { opacity, .. } => {
                let _ = writeln!(svg.body, "    <g opacity=\"{:.3}\">", opacity.clamp(0.0, 1.0));
                svg.open.push(Open::Opacity);
            }
            RenderCommand::PopOpacity => svg.close_until(Open::Opacity),
            RenderCommand::PushTransform(t) => {
                let Transform { a, b, c, d, e, f } = *t;
                let _ = writeln!(
                    svg.body,
                    "    <g transform=\"matrix({a:.5} {b:.5} {c:.5} {d:.5} {e:.3} {f:.3})\">"
                );
                svg.open.push(Open::Transform);
            }
            RenderCommand::PopTransform => svg.close_until(Open::Transform),
            RenderCommand::PushBlur { radius, .. } => {
                let id = svg.blur_filter(*radius);
                let _ = writeln!(svg.body, "    <g filter=\"url(#bl{id})\">");
                svg.open.push(Open::Blur);
            }
            RenderCommand::PopBlur => svg.close_until(Open::Blur),
        }
    }
    while !svg.open.is_empty() {
        svg.close_one();
    }
    let mut out = String::with_capacity(svg.body.len() + svg.defs.len() + 256);
    let _ = write!(
        out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\" role=\"img\">\n"
    );
    if !svg.defs.is_empty() {
        let _ = write!(out, "  <defs>{}</defs>\n", svg.defs);
    }
    out.push_str(&svg.body);
    out.push_str("</svg>\n");
    out
}

/// Convenience: one rounded rectangle as SVG (used in docs and tests).
pub fn rect_svg(rect: Rect, color: Color, radius: f32, border: Option<Border>, shadow: Option<Shadow>) -> String {
    render_svg(&[RenderCommand::boxed(rect, color, radius, border, shadow)], 200.0, 120.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cantle_ui_core::GradientStop;

    #[test]
    fn svg_contains_shapes_and_escaped_text() {
        let cmds = vec![
            RenderCommand::fill(Rect::new(0.0, 0.0, 100.0, 60.0), Color::WHITE, 8.0),
            RenderCommand::Circle { cx: 20.0, cy: 20.0, r: 8.0, color: Color::BLACK, border: Some(Border::new(2.0, Color::WHITE)) },
            RenderCommand::Line { x1: 0.0, y1: 0.0, x2: 10.0, y2: 10.0, color: Color::BLACK, width: 1.0 },
            RenderCommand::Polyline { points: vec![(0.0, 0.0), (5.0, 5.0), (10.0, 0.0)], color: Color::BLACK, width: 1.5 },
            RenderCommand::Arc { cx: 50.0, cy: 30.0, r: 10.0, start_deg: 0.0, sweep_deg: 180.0, color: Color::BLACK, width: 2.0 },
            RenderCommand::PushClip(Rect::new(0.0, 0.0, 50.0, 50.0)),
            RenderCommand::text(4.0, 4.0, "a < b & \"c\"", 12.0, Weight::Regular, Color::BLACK, 17.0),
            RenderCommand::PopClip,
        ];
        let svg = render_svg(&cmds, 100.0, 60.0);
        assert!(svg.starts_with("<svg xmlns"));
        assert!(svg.contains("<rect x=\"0.00\" y=\"0.00\" width=\"100.00\" height=\"60.00\" rx=\"8.00\""));
        assert!(svg.contains("<circle cx=\"20.00\" cy=\"20.00\" r=\"8.00\""));
        assert!(svg.contains("<line "));
        assert!(svg.contains("<polyline "));
        assert!(svg.contains("clipPath"));
        assert!(svg.contains("a &lt; b &amp; &quot;c&quot;"));
        assert!(svg.contains("</g>"));
        assert!(svg.trim_end().ends_with("</svg>"));
    }

    #[test]
    fn shadow_gets_a_filter() {
        let svg = render_svg(
            &[RenderCommand::boxed(
                Rect::new(10.0, 10.0, 80.0, 40.0),
                Color::WHITE,
                6.0,
                None,
                Some(Shadow { x: 0.0, y: 2.0, blur: 8.0, color: Color::rgba(0, 0, 0, 50) }),
            )],
            100.0,
            60.0,
        );
        assert!(svg.contains("feDropShadow"));
        assert!(svg.contains("filter=\"url(#sh0)\""));
    }

    #[test]
    fn gradients_emit_defs() {
        let g = Gradient::linear_stops(45.0, vec![GradientStop::new(0.0, Color::rgb(255, 0, 0)), GradientStop::new(1.0, Color::rgb(0, 0, 255))]);
        let cmds = vec![RenderCommand::gradient(Rect::new(10.0, 10.0, 80.0, 40.0), 8.0, g)];
        let svg = render_svg(&cmds, 100.0, 60.0);
        assert!(svg.contains("<linearGradient id=\"g0\" gradientUnits=\"userSpaceOnUse\""));
        assert!(svg.contains("stop-color=\"#ff0000\""));
        assert!(svg.contains("stop-color=\"#0000ff\""));
        assert!(svg.contains("fill=\"url(#g0)\""));

        let radial = Gradient::radial(Color::WHITE, Color::BLACK);
        let svg = render_svg(&[RenderCommand::gradient(Rect::new(0.0, 0.0, 50.0, 50.0), 0.0, radial)], 50.0, 50.0);
        assert!(svg.contains("<radialGradient id=\"g0\""));
        assert!(svg.contains("fill=\"url(#g0)\""));

        let conic = Gradient::conic(0.0, Color::rgb(255, 0, 0), Color::rgb(0, 255, 0));
        let svg = render_svg(&[RenderCommand::gradient(Rect::new(0.0, 0.0, 50.0, 50.0), 4.0, conic)], 50.0, 50.0);
        assert!(svg.contains("clipPath id=\"cc0\""));
        assert_eq!(svg.matches("<path d=\"M 25.00 25.00").count(), 72);
    }

    #[test]
    fn shadows_filters_and_inset_strokes() {
        let sh = vec![
            BoxShadow::new(0.0, 4.0, 8.0, 2.0, Color::rgba(0, 0, 0, 80)),
            BoxShadow::new(0.0, 1.0, 2.0, 0.0, Color::rgba(0, 0, 0, 40)),
        ];
        let svg = render_svg(&[RenderCommand::shadows(Rect::new(10.0, 10.0, 80.0, 40.0), 6.0, sh)], 100.0, 60.0);
        assert!(svg.contains("feMorphology"));
        assert!(svg.contains("feGaussianBlur"));
        assert!(svg.contains("<feMerge>"));
        assert!(svg.contains("filter=\"url(#sh0)\""));
        let inset = vec![BoxShadow::inner(0.0, 2.0, 4.0, 0.0, Color::rgba(0, 0, 0, 90))];
        let svg = render_svg(&[RenderCommand::shadows(Rect::new(10.0, 10.0, 80.0, 40.0), 6.0, inset)], 100.0, 60.0);
        assert!(svg.contains("clipPath id=\"ci0\""));
        assert!(svg.contains("stroke-width="));
    }

    #[test]
    fn transforms_opacity_blur_and_rounded_clip() {
        let cmds = vec![
            RenderCommand::PushTransform(Transform::translate(5.0, 7.0)),
            RenderCommand::PushOpacity { opacity: 0.5, bounds: Rect::new(0.0, 0.0, 10.0, 10.0) },
            RenderCommand::PushBlur { radius: 4.0, bounds: Rect::new(0.0, 0.0, 10.0, 10.0) },
            RenderCommand::PushClipRounded { rect: Rect::new(0.0, 0.0, 10.0, 10.0), radius: 4.0 },
            RenderCommand::fill(Rect::new(0.0, 0.0, 10.0, 10.0), Color::BLACK, 0.0),
            RenderCommand::PopClip,
            RenderCommand::PopBlur,
            RenderCommand::PopOpacity,
            RenderCommand::PopTransform,
        ];
        let svg = render_svg(&cmds, 40.0, 40.0);
        assert!(svg.contains("transform=\"matrix(1.00000 0.00000 0.00000 1.00000 5.000 7.000)\""));
        assert!(svg.contains("opacity=\"0.500\""));
        assert!(svg.contains("filter=\"url(#bl0)\""));
        assert!(svg.contains("<clipPath id=\"cp1\"><rect x=\"0.00\" y=\"0.00\" width=\"10.00\" height=\"10.00\" rx=\"4.00\"/></clipPath>"));
        assert_eq!(svg.matches("</g>").count(), 4);
    }

    #[test]
    fn paths_images_and_backdrop_blur() {
        let path = PathData::new().move_to(0.0, 0.0).line_to(10.0, 0.0).quad_to(15.0, 5.0, 10.0, 10.0).cubic_to(5.0, 15.0, 2.0, 12.0, 0.0, 10.0).close();
        let st = Stroke::new(2.0, Color::rgb(255, 0, 0)).cap(LineCap::Round).join(LineJoin::Bevel).dash(&[4.0, 2.0], 0.0);
        let svg = render_svg(
            &[
                RenderCommand::path(path.clone(), Some(Paint::Solid(Color::rgb(0, 128, 255))), Some(st)),
                RenderCommand::image(Rect::new(0.0, 0.0, 20.0, 20.0), ImageData::solid(2, 2, Color::WHITE), ImageFit::Cover, 4.0),
                RenderCommand::BackdropBlur { rect: Rect::new(0.0, 0.0, 30.0, 30.0), radius: 6.0, blur: 10.0, tint: Color::rgba(255, 255, 255, 60) },
            ],
            60.0,
            60.0,
        );
        assert!(svg.contains("d=\"M 0.00 0.00 L 10.00 0.00 Q 15.00 5.00 10.00 10.00 C 5.00 15.00 2.00 12.00 0.00 10.00 Z\""));
        assert!(svg.contains("stroke-linecap=\"round\""));
        assert!(svg.contains("stroke-linejoin=\"bevel\""));
        assert!(svg.contains("stroke-dasharray=\"4.00 2.00\""));
        assert!(svg.contains("data:image/png;base64,"));
        assert!(svg.contains("preserveAspectRatio=\"xMidYMid slice\""));
        assert!(svg.contains("backdrop-filter: blur(10.00px)"));
    }
}
