//! Layout data types: the flexbox-like subset Cantle UI implements from
//! scratch. This module only defines the *inputs* and *results*; the algorithm
//! lives in `layout_engine.rs`.
//!
//! Supported: row / column flow, `gap`, `padding`, `margin`, fixed / flex /
//! percent sizes, `grow` / `shrink` / `basis`, min/max width/height, alignment
//! (`start`, `center`, `end`, `stretch`, `space-between`) and absolute
//! positioning for overlays.

/// Per-side spacing in logical pixels.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct EdgeInsets {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl EdgeInsets {
    pub const ZERO: EdgeInsets = EdgeInsets { top: 0.0, right: 0.0, bottom: 0.0, left: 0.0 };

    pub const fn new(top: f32, right: f32, bottom: f32, left: f32) -> EdgeInsets {
        EdgeInsets { top, right, bottom, left }
    }
    pub const fn all(v: f32) -> EdgeInsets {
        EdgeInsets { top: v, right: v, bottom: v, left: v }
    }
    pub const fn symmetric(horizontal: f32, vertical: f32) -> EdgeInsets {
        EdgeInsets { top: vertical, right: horizontal, bottom: vertical, left: horizontal }
    }
    pub const fn xy(x: f32, y: f32) -> EdgeInsets {
        EdgeInsets::symmetric(x, y)
    }
    /// `(left, right)` sum.
    pub fn horizontal(self) -> f32 {
        self.left + self.right
    }
    /// `(top, bottom)` sum.
    pub fn vertical(self) -> f32 {
        self.top + self.bottom
    }
    pub fn is_zero(self) -> bool {
        self.top == 0.0 && self.right == 0.0 && self.bottom == 0.0 && self.left == 0.0
    }
}

/// How a dimension is resolved.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Size {
    /// Fit the content (or the widget's intrinsic size).
    #[default]
    Auto,
    /// Fixed logical pixels.
    Px(f32),
    /// Percentage of the parent's content box (0.0..=100.0).
    Percent(f32),
    /// Fill the available space along this axis (like `flex: 1` shorthand).
    Fill,
}

/// Cross-axis alignment of children inside a flex container.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
    Stretch,
}

/// Main-axis distribution of children inside a flex container.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Justify {
    #[default]
    Start,
    Center,
    End,
    SpaceBetween,
}

/// Flow direction for flex containers.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Direction {
    #[default]
    Row,
    Column,
}

/// Positioning mode. `Absolute` children are placed against the parent's
/// padding box with their `inset` values (used for overlays, badges, dots).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Position {
    #[default]
    Relative,
    Absolute,
}

/// The layout inputs of a node (the flexbox subset).
#[derive(Clone, Debug, PartialEq)]
pub struct LayoutStyle {
    pub width: Size,
    pub height: Size,
    pub min_width: Option<f32>,
    pub max_width: Option<f32>,
    pub min_height: Option<f32>,
    pub max_height: Option<f32>,
    /// Flex grow factor (0 = do not grow).
    pub grow: f32,
    /// Flex shrink factor (1 = shrink proportionally when overflowing).
    pub shrink: f32,
    /// Flex basis in pixels (main-axis starting size).
    pub basis: Option<f32>,
    /// Overrides the parent's `align_items` for this child.
    pub align_self: Option<Align>,
    pub position: Position,
    /// Insets for absolutely positioned nodes (`None` = auto).
    pub inset_top: Option<f32>,
    pub inset_right: Option<f32>,
    pub inset_bottom: Option<f32>,
    pub inset_left: Option<f32>,
    pub margin: EdgeInsets,
    pub padding: EdgeInsets,
    pub gap: f32,
    pub align_items: Align,
    pub justify_content: Justify,
}

impl Default for LayoutStyle {
    fn default() -> Self {
        LayoutStyle {
            width: Size::Auto,
            height: Size::Auto,
            min_width: None,
            max_width: None,
            min_height: None,
            max_height: None,
            grow: 0.0,
            shrink: 1.0,
            basis: None,
            align_self: None,
            position: Position::Relative,
            inset_top: None,
            inset_right: None,
            inset_bottom: None,
            inset_left: None,
            margin: EdgeInsets::ZERO,
            padding: EdgeInsets::ZERO,
            gap: 0.0,
            align_items: Align::Start,
            justify_content: Justify::Start,
        }
    }
}

impl LayoutStyle {
    pub fn new() -> LayoutStyle {
        LayoutStyle::default()
    }
    pub fn width(mut self, w: Size) -> Self {
        self.width = w;
        self
    }
    pub fn height(mut self, h: Size) -> Self {
        self.height = h;
        self
    }
    pub fn grow(mut self, g: f32) -> Self {
        self.grow = g;
        self
    }
    pub fn shrink(mut self, s: f32) -> Self {
        self.shrink = s;
        self
    }
    pub fn basis(mut self, b: f32) -> Self {
        self.basis = Some(b);
        self
    }
    pub fn min_width(mut self, w: f32) -> Self {
        self.min_width = Some(w);
        self
    }
    pub fn max_width(mut self, w: f32) -> Self {
        self.max_width = Some(w);
        self
    }
    pub fn min_height(mut self, h: f32) -> Self {
        self.min_height = Some(h);
        self
    }
    pub fn max_height(mut self, h: f32) -> Self {
        self.max_height = Some(h);
        self
    }
    pub fn margin(mut self, m: EdgeInsets) -> Self {
        self.margin = m;
        self
    }
    pub fn padding(mut self, p: EdgeInsets) -> Self {
        self.padding = p;
        self
    }
    pub fn gap(mut self, g: f32) -> Self {
        self.gap = g;
        self
    }
    pub fn align_items(mut self, a: Align) -> Self {
        self.align_items = a;
        self
    }
    pub fn align_self(mut self, a: Align) -> Self {
        self.align_self = Some(a);
        self
    }
    pub fn justify_content(mut self, j: Justify) -> Self {
        self.justify_content = j;
        self
    }
    pub fn position(mut self, p: Position) -> Self {
        self.position = p;
        self
    }
    pub fn inset(mut self, top: Option<f32>, right: Option<f32>, bottom: Option<f32>, left: Option<f32>) -> Self {
        self.inset_top = top;
        self.inset_right = right;
        self.inset_bottom = bottom;
        self.inset_left = left;
        self
    }
}

/// A rectangle in logical pixels. `x`/`y` are absolute window coordinates for
/// laid-out nodes and local coordinates for paint commands.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const ZERO: Rect = Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 };

    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }
    pub fn right(self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(self) -> f32 {
        self.y + self.h
    }
    pub fn center_x(self) -> f32 {
        self.x + self.w * 0.5
    }
    pub fn center_y(self) -> f32 {
        self.y + self.h * 0.5
    }
    pub fn center(self) -> (f32, f32) {
        (self.center_x(), self.center_y())
    }
    pub fn is_empty(self) -> bool {
        self.w <= 0.0 || self.h <= 0.0
    }
    /// Does the point lie inside (half-open on the right/bottom edges)?
    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
    /// Shrink by `e` on every side.
    pub fn inset(self, e: EdgeInsets) -> Rect {
        Rect {
            x: self.x + e.left,
            y: self.y + e.top,
            w: (self.w - e.horizontal()).max(0.0),
            h: (self.h - e.vertical()).max(0.0),
        }
    }
    /// Grow by `e` on every side.
    pub fn outset(self, e: EdgeInsets) -> Rect {
        Rect {
            x: self.x - e.left,
            y: self.y - e.top,
            w: self.w + e.horizontal(),
            h: self.h + e.vertical(),
        }
    }
    /// Intersection of two rectangles (zero-sized when disjoint).
    pub fn intersect(self, other: Rect) -> Rect {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let r = self.right().min(other.right());
        let b = self.bottom().min(other.bottom());
        Rect { x, y, w: (r - x).max(0.0), h: (b - y).max(0.0) }
    }
    /// Translate by `(dx, dy)`.
    pub fn translate(self, dx: f32, dy: f32) -> Rect {
        Rect { x: self.x + dx, y: self.y + dy, ..self }
    }
}

/// Resolve a [`Size`] against an available length. `percent_base` is the
/// parent content box size along that axis; `None` when the parent is
/// unconstrained along that axis.
pub fn resolve_size(size: Size, avail: Option<f32>, percent_base: Option<f32>) -> Option<f32> {
    match size {
        Size::Auto => None,
        Size::Px(v) => Some(v.max(0.0)),
        Size::Percent(p) => percent_base.map(|b| (b * p / 100.0).max(0.0)),
        Size::Fill => avail.map(|a| a.max(0.0)),
    }
}

/// Clamp a size by optional min/max bounds.
pub fn clamp_size(value: f32, min: Option<f32>, max: Option<f32>) -> f32 {
    let mut v = value.max(0.0);
    if let Some(m) = min {
        v = v.max(m);
    }
    if let Some(m) = max {
        v = v.min(m);
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edge_insets() {
        let e = EdgeInsets::all(8.0);
        assert_eq!(e.horizontal(), 16.0);
        assert_eq!(e.vertical(), 16.0);
        assert_eq!(EdgeInsets::new(1.0, 2.0, 3.0, 4.0).horizontal(), 6.0);
        assert_eq!(EdgeInsets::symmetric(10.0, 4.0), EdgeInsets::new(4.0, 10.0, 4.0, 10.0));
        assert!(EdgeInsets::ZERO.is_zero());
        assert!(!e.is_zero());
    }

    #[test]
    fn rect_math() {
        let r = Rect::new(10.0, 20.0, 100.0, 50.0);
        assert_eq!(r.right(), 110.0);
        assert_eq!(r.bottom(), 70.0);
        assert_eq!(r.center(), (60.0, 45.0));
        assert!(r.contains(10.0, 20.0));
        assert!(r.contains(109.9, 69.9));
        assert!(!r.contains(110.0, 70.0), "right/bottom edges are exclusive");
        assert!(!r.contains(9.9, 20.0));
    }

    #[test]
    fn rect_inset_outset_intersect() {
        let r = Rect::new(0.0, 0.0, 100.0, 100.0);
        let i = r.inset(EdgeInsets::all(10.0));
        assert_eq!(i, Rect::new(10.0, 10.0, 80.0, 80.0));
        assert_eq!(i.outset(EdgeInsets::all(10.0)), r);
        let a = Rect::new(0.0, 0.0, 50.0, 50.0);
        let b = Rect::new(25.0, 25.0, 50.0, 50.0);
        assert_eq!(a.intersect(b), Rect::new(25.0, 25.0, 25.0, 25.0));
        let c = Rect::new(200.0, 200.0, 10.0, 10.0);
        assert!(a.intersect(c).is_empty());
        // Inset larger than the rect never produces negative sizes.
        let tiny = Rect::new(0.0, 0.0, 4.0, 4.0).inset(EdgeInsets::all(10.0));
        assert_eq!(tiny.w, 0.0);
        assert_eq!(tiny.h, 0.0);
    }

    #[test]
    fn size_resolution() {
        assert_eq!(resolve_size(Size::Auto, Some(100.0), Some(100.0)), None);
        assert_eq!(resolve_size(Size::Px(42.0), Some(100.0), Some(100.0)), Some(42.0));
        assert_eq!(resolve_size(Size::Percent(50.0), Some(100.0), Some(200.0)), Some(100.0));
        assert_eq!(resolve_size(Size::Percent(50.0), Some(100.0), None), None);
        assert_eq!(resolve_size(Size::Fill, Some(80.0), None), Some(80.0));
        assert_eq!(clamp_size(5.0, Some(10.0), Some(20.0)), 10.0);
        assert_eq!(clamp_size(50.0, Some(10.0), Some(20.0)), 20.0);
        assert_eq!(clamp_size(-3.0, None, None), 0.0);
    }
}
