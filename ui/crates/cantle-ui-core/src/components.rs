//! The extended component set: interactive, themed and accessible widgets
//! added on top of the core 25.
//!
//! Every component is a plain [`Widget`] variant with a small props struct.
//! Painting lives in `paint.rs`, layout in `layout_engine.rs` and interaction
//! in `app.rs`, exactly like the original widgets, so the extended set shares
//! the same reconciliation, damage tracking and paint caching.

use std::rc::Rc;

use crate::signal::Signal;
use crate::theme::Color;
use crate::widget::{BoundF32, Callback, Element, Tone, Widget};

// ---------------------------------------------------------------------------
// 1. Segmented control
// ---------------------------------------------------------------------------

/// A horizontal set of mutually exclusive segments (a compact tab strip).
#[derive(Clone)]
pub struct SegmentedProps {
    pub options: Vec<String>,
    pub selected: Signal<usize>,
    pub disabled: bool,
    pub on_change: Option<Callback>,
}

/// Segmented control bound to the selected index.
pub fn segmented(options: Vec<String>, selected: &Signal<usize>) -> Element {
    Element::new(Widget::Segmented(SegmentedProps {
        options,
        selected: selected.clone(),
        disabled: false,
        on_change: None,
    }))
}

// ---------------------------------------------------------------------------
// 2. Rating
// ---------------------------------------------------------------------------

/// A star rating input.
#[derive(Clone)]
pub struct RatingProps {
    pub value: Signal<u8>,
    pub max: u8,
    pub size: f32,
    pub disabled: bool,
    pub on_change: Option<Callback>,
}

/// Star rating bound to a `Signal<u8>` in `0..=max`.
pub fn rating(value: &Signal<u8>, max: u8) -> Element {
    Element::new(Widget::Rating(RatingProps {
        value: value.clone(),
        max: max.max(1),
        size: 22.0,
        disabled: false,
        on_change: None,
    }))
}

// ---------------------------------------------------------------------------
// 3. Number input
// ---------------------------------------------------------------------------

/// A numeric stepper with minus / plus buttons.
#[derive(Clone)]
pub struct NumberInputProps {
    pub value: Signal<f32>,
    pub min: f32,
    pub max: f32,
    pub step: f32,
    pub decimals: usize,
    pub disabled: bool,
    pub on_change: Option<Callback>,
}

/// Numeric input bound to a `Signal<f32>`.
pub fn number_input(value: &Signal<f32>, min: f32, max: f32, step: f32) -> Element {
    Element::new(Widget::NumberInput(NumberInputProps {
        value: value.clone(),
        min,
        max,
        step: step.max(0.0001),
        decimals: 0,
        disabled: false,
        on_change: None,
    }))
}

// ---------------------------------------------------------------------------
// 4. Collapsible
// ---------------------------------------------------------------------------

/// A disclosure panel: a clickable header that shows or hides its children.
#[derive(Clone)]
pub struct CollapsibleProps {
    pub title: String,
    pub subtitle: Option<String>,
    pub open: Signal<bool>,
    pub on_change: Option<Callback>,
}

/// Collapsible section. Its element children are laid out as a column below
/// the header while `open` is true.
pub fn collapsible(title: impl Into<String>, open: &Signal<bool>) -> Element {
    Element::new(Widget::Collapsible(CollapsibleProps {
        title: title.into(),
        subtitle: None,
        open: open.clone(),
        on_change: None,
    }))
}

/// Height of a collapsible header.
pub const COLLAPSIBLE_HEADER: f32 = 44.0;

// ---------------------------------------------------------------------------
// 5. Alert
// ---------------------------------------------------------------------------

/// An inline status banner with an optional dismiss button.
#[derive(Clone)]
pub struct AlertProps {
    pub tone: Tone,
    pub title: String,
    pub message: Option<String>,
    pub dismissible: bool,
    /// Set to `true` when the user dismisses the banner: the widget then
    /// collapses out of the layout and stops painting, with no host work.
    pub dismissed: Signal<bool>,
    pub on_dismiss: Option<Callback>,
}

/// Status banner. Add a message with [`Element::description`].
pub fn alert(title: impl Into<String>) -> Element {
    Element::new(Widget::Alert(AlertProps {
        tone: Tone::Accent,
        title: title.into(),
        message: None,
        dismissible: false,
        dismissed: Signal::new(false),
        on_dismiss: None,
    }))
}

// ---------------------------------------------------------------------------
// 6. Chip
// ---------------------------------------------------------------------------

/// A compact tag that can be toggled and/or removed.
#[derive(Clone)]
pub struct ChipProps {
    pub label: String,
    pub tone: Tone,
    pub selected: Option<Signal<bool>>,
    pub removable: bool,
    pub disabled: bool,
    pub on_change: Option<Callback>,
    pub on_remove: Option<Callback>,
}

/// Filter chip. With a selection signal it toggles on click; with `removable`
/// it shows a close affordance on the right.
pub fn chip(label: impl Into<String>) -> Element {
    Element::new(Widget::Chip(ChipProps {
        label: label.into(),
        tone: Tone::Neutral,
        selected: None,
        removable: false,
        disabled: false,
        on_change: None,
        on_remove: None,
    }))
}

/// Width of the remove affordance at the end of a chip.
pub const CHIP_REMOVE_W: f32 = 26.0;

// ---------------------------------------------------------------------------
// 7. Pagination
// ---------------------------------------------------------------------------

/// Page selector with previous / next arrows and numbered pages.
#[derive(Clone)]
pub struct PaginationProps {
    pub page: Signal<usize>,
    pub pages: usize,
    pub on_change: Option<Callback>,
}

/// Pagination bound to a zero-based page signal.
pub fn pagination(page: &Signal<usize>, pages: usize) -> Element {
    Element::new(Widget::Pagination(PaginationProps {
        page: page.clone(),
        pages: pages.max(1),
        on_change: None,
    }))
}

/// First page shown in the numbered window and how many numbers fit.
pub fn pagination_window(pages: usize, page: usize) -> (usize, usize) {
    let count = pages.min(5);
    let max_start = pages.saturating_sub(count);
    let start = page.saturating_sub(2).min(max_start);
    (start, count)
}

/// Width of one pagination button.
pub const PAGINATION_BTN: f32 = 32.0;
/// Width of the previous / next arrows.
pub const PAGINATION_ARROW: f32 = 30.0;

// ---------------------------------------------------------------------------
// 8. Breadcrumb
// ---------------------------------------------------------------------------

/// A path of clickable ancestor links ending in the current page.
#[derive(Clone)]
pub struct BreadcrumbProps {
    pub items: Vec<String>,
    pub on_select: Option<Rc<dyn Fn(usize)>>,
}

/// Breadcrumb trail. The last item is the current page (not clickable).
pub fn breadcrumb(items: Vec<String>) -> Element {
    Element::new(Widget::Breadcrumb(BreadcrumbProps { items, on_select: None }))
}

/// Horizontal gap between breadcrumb items (separator space).
pub const BREADCRUMB_GAP: f32 = 20.0;

// ---------------------------------------------------------------------------
// 9. Color picker
// ---------------------------------------------------------------------------

/// Saturation/value square plus a hue strip.
#[derive(Clone)]
pub struct ColorPickerProps {
    pub value: Signal<Color>,
    pub width: f32,
    pub height: f32,
    pub on_change: Option<Callback>,
}

/// Color picker bound to a `Signal<Color>` (alpha is preserved).
pub fn color_picker(value: &Signal<Color>) -> Element {
    Element::new(Widget::ColorPicker(ColorPickerProps {
        value: value.clone(),
        width: 220.0,
        height: 170.0,
        on_change: None,
    }))
}

/// Height of the hue strip at the bottom of a color picker.
pub const HUE_STRIP_H: f32 = 16.0;

/// Convert HSV (hue in degrees, `0..360`; s, v in `0..1`) to RGB.
pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (f32, f32, f32) {
    let h = ((h % 360.0) + 360.0) % 360.0;
    let c = v * s;
    let hp = h / 60.0;
    let x = c * (1.0 - ((hp % 2.0) - 1.0).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    (r + m, g + m, b + m)
}

/// Convert RGB (`0..1`) to HSV `(hue_deg, s, v)`.
pub fn rgb_to_hsv(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d <= 1e-6 {
        0.0
    } else if (max - r).abs() < 1e-6 {
        60.0 * (((g - b) / d) % 6.0)
    } else if (max - g).abs() < 1e-6 {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    let h = if h < 0.0 { h + 360.0 } else { h };
    let s = if max <= 1e-6 { 0.0 } else { d / max };
    (h, s, max)
}

// ---------------------------------------------------------------------------
// 10. Stepper
// ---------------------------------------------------------------------------

/// A horizontal progress stepper with clickable steps.
#[derive(Clone)]
pub struct StepperProps {
    pub steps: Vec<String>,
    pub active: Signal<usize>,
    pub on_change: Option<Callback>,
}

/// Stepper bound to the active step index.
pub fn stepper(steps: Vec<String>, active: &Signal<usize>) -> Element {
    Element::new(Widget::Stepper(StepperProps {
        steps,
        active: active.clone(),
        on_change: None,
    }))
}

// ---------------------------------------------------------------------------
// 11. Virtual list
// ---------------------------------------------------------------------------

/// A list that only paints the visible rows, so it scales to hundreds of
/// thousands of rows with constant paint cost.
#[derive(Clone)]
pub struct VirtualListProps {
    pub count: usize,
    pub row_height: f32,
    pub selected: Signal<Option<usize>>,
    /// Row title text.
    pub label: Rc<dyn Fn(usize) -> String>,
    /// Optional secondary line per row.
    pub subtitle: Option<Rc<dyn Fn(usize) -> String>>,
    /// Called when a row is activated (click or Enter).
    pub on_activate: Option<Rc<dyn Fn(usize)>>,
    /// Called when the selection changes.
    pub on_select: Option<Rc<dyn Fn(usize)>>,
    pub show_scrollbar: bool,
}

/// Virtualized list over `count` rows of `row_height` pixels each.
pub fn virtual_list(count: usize, row_height: f32, label: impl Fn(usize) -> String + 'static) -> Element {
    Element::new(Widget::VirtualList(VirtualListProps {
        count,
        row_height: row_height.max(8.0),
        selected: Signal::new(None),
        label: Rc::new(label),
        subtitle: None,
        on_activate: None,
        on_select: None,
        show_scrollbar: true,
    }))
}

/// Visible row range `(first, last_exclusive)` for a virtual list with the
/// given scroll offset, viewport height, row height and overscan.
pub fn virtual_range(count: usize, row_height: f32, scroll_y: f32, viewport_h: f32, overscan: usize) -> (usize, usize) {
    if count == 0 || row_height <= 0.0 || viewport_h <= 0.0 {
        return (0, 0);
    }
    let first = ((scroll_y.max(0.0) / row_height).floor() as usize).saturating_sub(overscan);
    let visible = (viewport_h / row_height).ceil() as usize + 1;
    let last = (first + visible + overscan * 2).min(count);
    (first.min(count), last)
}

// ---------------------------------------------------------------------------
// 12. Circular progress
// ---------------------------------------------------------------------------

/// A radial progress ring.
#[derive(Clone)]
pub struct CircularProgressProps {
    pub value: BoundF32,
    pub size: f32,
    pub thickness: f32,
    pub tone: Tone,
    pub show_label: bool,
}

/// Determinate circular progress bound to a `0..=1` value (or a percentage
/// when `show_label` is set).
pub fn circular_progress(value: impl Into<BoundF32>) -> Element {
    Element::new(Widget::CircularProgress(CircularProgressProps {
        value: value.into(),
        size: 56.0,
        thickness: 6.0,
        tone: Tone::Accent,
        show_label: true,
    }))
}

// ---------------------------------------------------------------------------
// 13. Sparkline
// ---------------------------------------------------------------------------

/// A tiny line chart with optional gradient fill.
#[derive(Clone)]
pub struct SparklineProps {
    pub values: Vec<f32>,
    pub width: f32,
    pub height: f32,
    pub tone: Tone,
    pub filled: bool,
}

/// Sparkline chart of `values` (auto-scaled between min and max).
pub fn sparkline(values: Vec<f32>) -> Element {
    Element::new(Widget::Sparkline(SparklineProps {
        values,
        width: 160.0,
        height: 44.0,
        tone: Tone::Accent,
        filled: true,
    }))
}
