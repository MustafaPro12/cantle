//! The display list: what a paint pass produces and what renderers consume.
//!
//! `Ui::dispatch` / `Ui::frame` return `Vec<RenderCommand>` in absolute window
//! coordinates. The software rasterizer (`cantle-ui-render`) and the
//! SVG/HTML renderer both consume the same list, so every renderer draws the
//! same picture.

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

/// One drawing primitive. Backends may batch but must preserve order.
#[derive(Clone, Debug, PartialEq)]
pub enum RenderCommand {
    /// Filled rounded rectangle with optional border and drop shadow.
    Rect { rect: Rect, color: Color, radius: f32, border: Option<Border>, shadow: Option<Shadow> },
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
    /// Intersect subsequent drawing with `rect` until the matching `PopClip`.
    PushClip(Rect),
    /// Restore the previous clip rectangle.
    PopClip,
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
