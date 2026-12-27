//! The declarative widget model.
//!
//! This is the Rust mirror of Cantle UI's declarative syntax (plan §12.3):
//!
//! ```text
//! Column(gap: 12, padding: 16, style: .card) {
//!     Text("Count: {self.count.value}", style: .heading)
//!     Row(gap: 8) {
//!         Button("−", on_click: || self.count.update(|n| n - 1))
//!         Button("+", on_click: || self.count.update(|n| n + 1))
//!     }
//! }
//! ```
//!
//! becomes
//!
//! ```
//! use cantle_ui_core::*;
//! let count = signal(0i32);
//! let view = column()
//!     .gap(12.0)
//!     .padding(16.0)
//!     .style(Style::card(&Theme::light()))
//!     .children(children![
//!         text(reactive(&count, |n| format!("Count: {n}"))).text_style(TextStyle::Title),
//!         row().gap(8.0).children(children![
//!             button("−").on_click({ let c = count.clone(); move || c.update(|n| *n -= 1) }),
//!             button("+").variant(ButtonVariant::Primary).on_click({ let c = count.clone(); move || c.update(|n| *n += 1) }),
//!         ]),
//!     ]);
//! # let _ = view;
//! ```
//!
//! There are 34 widget kinds: the 25 named in the 0.1 plan target plus nine
//! layout/structure helpers (Column, Row, Stack, Grid, Card, Spacer, Divider,
//! Badge, Avatar).

use std::rc::Rc;
use std::sync::Arc;

use crate::a11y::{A11y, Role};
use crate::components::*;
use crate::layout::{Align, Justify, LayoutStyle, Size};
use crate::render_cmd::{DrawCtx, TextAlign};
use crate::signal::{computed, Computed, Signal, Track};
use crate::theme::{Color, Style, TextStyle, Weight};

/// Zero-argument event callback (`on_click`, `on_change`, ...).
pub type Callback = Rc<dyn Fn()>;
/// Callback receiving an index (menu / list selection).
pub type IndexCallback = Rc<dyn Fn(usize)>;

/// Wrap a closure as a [`Callback`].
pub fn callback(f: impl Fn() + 'static) -> Callback {
    Rc::new(f)
}

/// Wrap a closure as an [`IndexCallback`].
pub fn index_callback(f: impl Fn(usize) + 'static) -> IndexCallback {
    Rc::new(f)
}

// ---------------------------------------------------------------------------
// Text values
// ---------------------------------------------------------------------------

/// Static text or a computed value derived from signals.
///
/// Static text is stored behind an `Arc<str>` so painting a frame can share it
/// with the display list by bumping a reference count instead of copying the
/// string (a steady frame of the 10k-node benchmark performs no heap
/// allocations at all).
#[derive(Clone)]
pub enum TextValue {
    Static(Arc<str>),
    Bound(Computed<String>),
}

impl TextValue {
    /// Current string.
    pub fn get(&self) -> String {
        match self {
            TextValue::Static(s) => s.to_string(),
            TextValue::Bound(c) => c.get(),
        }
    }

    /// Shared handle to the current string: cheap for static text, a fresh
    /// allocation only for bound (computed) text.
    pub fn shared(&self) -> Arc<str> {
        match self {
            TextValue::Static(s) => Arc::clone(s),
            TextValue::Bound(c) => Arc::from(c.get()),
        }
    }
    /// The reactive source, when this value is bound.
    pub fn track(&self) -> Option<&dyn Track> {
        match self {
            TextValue::Static(_) => None,
            TextValue::Bound(c) => Some(c),
        }
    }

    /// Is this a static string?
    pub fn is_static(&self) -> bool {
        matches!(self, TextValue::Static(_))
    }
}

impl From<&str> for TextValue {
    fn from(s: &str) -> Self {
        TextValue::Static(Arc::from(s))
    }
}
impl From<String> for TextValue {
    fn from(s: String) -> Self {
        TextValue::Static(Arc::from(s))
    }
}
impl From<Arc<str>> for TextValue {
    fn from(s: Arc<str>) -> Self {
        TextValue::Static(s)
    }
}
impl From<Computed<String>> for TextValue {
    fn from(c: Computed<String>) -> Self {
        TextValue::Bound(c)
    }
}
impl std::fmt::Debug for TextValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TextValue::Static(s) => write!(f, "Static({s:?})"),
            TextValue::Bound(c) => write!(f, "Bound({:?})", c.get()),
        }
    }
}

/// Bind a signal to text: `reactive(&count, |n| format!("Count: {n}"))`.
/// Reading the value re-evaluates the closure; the bound text subscribes to
/// the signal through a [`Computed<String>`].
pub fn reactive<T: Clone + 'static>(sig: &Signal<T>, f: impl Fn(&T) -> String + 'static) -> TextValue {
    let dep = sig.clone();
    let val = sig.clone();
    TextValue::Bound(computed(&[&dep as &dyn Track], move || f(&val.get())))
}

/// A float prop that is either static or bound to a signal.
#[derive(Clone)]
pub enum BoundF32 {
    Static(f32),
    Signal(Signal<f32>),
}

impl BoundF32 {
    pub fn get(&self) -> f32 {
        match self {
            BoundF32::Static(v) => *v,
            BoundF32::Signal(s) => s.get(),
        }
    }
    pub fn track(&self) -> Option<&dyn Track> {
        match self {
            BoundF32::Static(_) => None,
            BoundF32::Signal(s) => Some(s),
        }
    }
}

// ---------------------------------------------------------------------------
// Tones & variants
// ---------------------------------------------------------------------------

/// Semantic color tone used by badges, progress bars, toasts, avatars.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Tone {
    #[default]
    Neutral,
    Accent,
    Success,
    Warning,
    Danger,
}

/// Button look.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum ButtonVariant {
    /// Filled accent button.
    Primary,
    /// Surface with border (default).
    #[default]
    Secondary,
    /// Soft accent tint.
    Soft,
    /// Text-only, hover background.
    Ghost,
    /// Filled danger button.
    Danger,
}

/// Button size.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum ButtonSize {
    Small,
    #[default]
    Medium,
    Large,
}

impl ButtonSize {
    pub fn height(self) -> f32 {
        match self {
            ButtonSize::Small => 30.0,
            ButtonSize::Medium => 36.0,
            ButtonSize::Large => 44.0,
        }
    }
    pub fn font_size(self) -> f32 {
        match self {
            ButtonSize::Small => 12.5,
            ButtonSize::Medium => 13.5,
            ButtonSize::Large => 15.0,
        }
    }
    pub fn pad_x(self) -> f32 {
        match self {
            ButtonSize::Small => 10.0,
            ButtonSize::Medium => 14.0,
            ButtonSize::Large => 18.0,
        }
    }
}

/// Tab bar look.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum TabsVariant {
    #[default]
    Underline,
    Pills,
}

/// Sheet edge.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum SheetSide {
    #[default]
    Right,
    Left,
    Bottom,
}

/// Scroll axis.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum ScrollDirection {
    #[default]
    Vertical,
    Horizontal,
    Both,
}

// ---------------------------------------------------------------------------
// Props
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct GridProps {
    pub columns: usize,
    pub column_gap: f32,
    pub row_gap: f32,
}

#[derive(Clone, Debug)]
pub struct TextProps {
    pub value: TextValue,
    pub style: TextStyle,
    pub color: Option<Color>,
    pub align: TextAlign,
}

#[derive(Clone, Debug)]
pub struct Span {
    pub text: String,
    pub weight: Option<Weight>,
    pub color: Option<Color>,
    pub size: Option<f32>,
}

#[derive(Clone, Debug)]
pub struct RichTextProps {
    pub spans: Vec<Span>,
    pub style: TextStyle,
}

#[derive(Clone)]
pub struct ButtonProps {
    pub label: TextValue,
    pub variant: ButtonVariant,
    pub size: ButtonSize,
    pub disabled: bool,
    pub icon: Option<&'static str>,
}

#[derive(Clone)]
pub struct IconButtonProps {
    pub icon: &'static str,
    /// Accessible name and tooltip text.
    pub label: String,
    pub variant: ButtonVariant,
    pub disabled: bool,
    pub size: f32,
}

#[derive(Clone)]
pub struct TextInputProps {
    pub value: Signal<String>,
    pub placeholder: String,
    pub icon: Option<&'static str>,
    pub error: bool,
    pub disabled: bool,
    pub mask: bool,
    pub on_submit: Option<Callback>,
    pub on_change: Option<Callback>,
}

#[derive(Clone)]
pub struct TextAreaProps {
    pub value: Signal<String>,
    pub placeholder: String,
    pub rows: usize,
    pub disabled: bool,
    pub on_change: Option<Callback>,
}

#[derive(Clone)]
pub struct CheckboxProps {
    pub checked: Signal<bool>,
    pub label: String,
    pub disabled: bool,
    pub on_change: Option<Callback>,
}

#[derive(Clone)]
pub struct RadioProps {
    pub selected: Signal<usize>,
    pub index: usize,
    pub label: String,
    pub disabled: bool,
    pub on_change: Option<Callback>,
}

#[derive(Clone)]
pub struct SwitchProps {
    pub checked: Signal<bool>,
    pub label: String,
    pub disabled: bool,
    pub on_change: Option<Callback>,
}

#[derive(Clone)]
pub struct SliderProps {
    pub value: Signal<f32>,
    pub min: f32,
    pub max: f32,
    pub step: f32,
    pub disabled: bool,
    pub on_change: Option<Callback>,
}

#[derive(Clone)]
pub struct DropdownProps {
    pub options: Vec<String>,
    pub selected: Signal<usize>,
    pub open: Signal<bool>,
    pub placeholder: String,
    pub on_change: Option<Callback>,
}

#[derive(Clone, Debug)]
pub struct ListItem {
    pub title: String,
    pub subtitle: Option<String>,
    pub trailing: Option<String>,
    pub icon: Option<&'static str>,
    pub tone: Option<Tone>,
}

#[derive(Clone)]
pub struct ListProps {
    pub items: Vec<ListItem>,
    pub selected: Signal<usize>,
    pub item_height: f32,
    pub on_select: Option<IndexCallback>,
    pub show_separator: bool,
}

#[derive(Clone, Debug)]
pub struct TableColumn {
    pub title: String,
    pub width: Option<f32>,
    pub align: TextAlign,
}

#[derive(Clone, Debug)]
pub struct TableProps {
    pub columns: Vec<TableColumn>,
    pub rows: Vec<Vec<String>>,
    pub row_height: f32,
    pub striped: bool,
}

#[derive(Clone)]
pub struct TabsProps {
    pub tabs: Vec<String>,
    pub active: Signal<usize>,
    pub variant: TabsVariant,
    pub on_change: Option<Callback>,
}

#[derive(Clone)]
pub struct DialogProps {
    pub title: String,
    pub description: Option<String>,
    pub open: Signal<bool>,
    pub on_dismiss: Option<Callback>,
    pub max_width: f32,
}

#[derive(Clone)]
pub struct SheetProps {
    pub title: String,
    pub open: Signal<bool>,
    pub side: SheetSide,
    pub width: f32,
    pub on_dismiss: Option<Callback>,
}

#[derive(Clone, Debug)]
pub struct MenuItem {
    pub label: String,
    pub icon: Option<&'static str>,
    pub shortcut: Option<String>,
    pub disabled: bool,
    pub danger: bool,
}

#[derive(Clone)]
pub struct MenuProps {
    pub items: Vec<MenuItem>,
    pub on_select: Option<IndexCallback>,
    pub width: f32,
}

#[derive(Clone, Debug)]
pub struct TooltipProps {
    pub text: String,
    pub icon: &'static str,
}

#[derive(Clone)]
pub struct ToastProps {
    pub message: TextValue,
    pub tone: Tone,
    pub visible: Signal<bool>,
    pub on_dismiss: Option<Callback>,
}

#[derive(Clone)]
pub struct ProgressProps {
    pub value: BoundF32,
    pub tone: Tone,
    pub height: f32,
    pub show_label: bool,
}

#[derive(Clone, Debug)]
pub struct SpinnerProps {
    pub size: f32,
    pub color: Option<Color>,
}

#[derive(Clone, Debug)]
pub struct ImageProps {
    pub width: f32,
    pub height: f32,
    pub label: String,
    pub icon: &'static str,
    pub radius: Option<f32>,
    pub tone: Tone,
}

#[derive(Clone, Debug)]
pub struct IconProps {
    pub name: &'static str,
    pub size: f32,
    pub color: Option<Color>,
}

#[derive(Clone, Debug)]
pub struct ScrollProps {
    pub direction: ScrollDirection,
    pub show_scrollbar: bool,
}

#[derive(Clone)]
pub struct CanvasProps {
    pub width: f32,
    pub height: f32,
    pub on_draw: Rc<dyn Fn(&mut DrawCtx)>,
}

impl std::fmt::Debug for CanvasProps {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "CanvasProps({}x{})", self.width, self.height)
    }
}

#[derive(Clone, Debug)]
pub struct BadgeProps {
    pub label: TextValue,
    pub tone: Tone,
    pub dot: bool,
}

#[derive(Clone, Debug)]
pub struct AvatarProps {
    pub initials: Arc<str>,
    pub size: f32,
    pub tone: Tone,
    pub online: bool,
}

#[derive(Clone, Debug)]
pub struct DividerProps {
    pub vertical: bool,
    pub thickness: f32,
}

// ---------------------------------------------------------------------------
// Widget enum
// ---------------------------------------------------------------------------

/// A widget payload. See the module docs for the full list.
#[derive(Clone)]
pub enum Widget {
    // Structure
    Column,
    Row,
    Stack,
    Grid(GridProps),
    Card,
    Spacer,
    Divider(DividerProps),
    Badge(BadgeProps),
    Avatar(AvatarProps),
    // The 25 widgets of the 0.1 target
    Text(TextProps),
    RichText(RichTextProps),
    Button(ButtonProps),
    IconButton(IconButtonProps),
    TextInput(TextInputProps),
    TextArea(TextAreaProps),
    Checkbox(CheckboxProps),
    Radio(RadioProps),
    Switch(SwitchProps),
    Slider(SliderProps),
    Dropdown(DropdownProps),
    List(ListProps),
    Table(TableProps),
    Tabs(TabsProps),
    Dialog(DialogProps),
    Sheet(SheetProps),
    Menu(MenuProps),
    Tooltip(TooltipProps),
    Toast(ToastProps),
    ProgressBar(ProgressProps),
    Spinner(SpinnerProps),
    Image(ImageProps),
    Icon(IconProps),
    Scroll(ScrollProps),
    Canvas(CanvasProps),
    // Extended component set (see `components.rs`)
    Segmented(SegmentedProps),
    Rating(RatingProps),
    NumberInput(NumberInputProps),
    Collapsible(CollapsibleProps),
    Alert(AlertProps),
    Chip(ChipProps),
    Pagination(PaginationProps),
    Breadcrumb(BreadcrumbProps),
    ColorPicker(ColorPickerProps),
    Stepper(StepperProps),
    VirtualList(VirtualListProps),
    CircularProgress(CircularProgressProps),
    Sparkline(SparklineProps),
}

impl std::fmt::Debug for Widget {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Widget::{}", self.name())
    }
}

impl std::fmt::Debug for Element {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Element")
            .field("widget", &self.widget.name())
            .field("key", &self.key)
            .field("layout", &self.layout)
            .field("children", &self.children.len())
            .finish()
    }
}

impl Widget {
    /// Stable kind name (`"button"`, `"column"`, ...).
    pub fn name(&self) -> &'static str {
        match self {
            Widget::Column => "column",
            Widget::Row => "row",
            Widget::Stack => "stack",
            Widget::Grid(_) => "grid",
            Widget::Card => "card",
            Widget::Spacer => "spacer",
            Widget::Divider(_) => "divider",
            Widget::Badge(_) => "badge",
            Widget::Avatar(_) => "avatar",
            Widget::Text(_) => "text",
            Widget::RichText(_) => "rich_text",
            Widget::Button(_) => "button",
            Widget::IconButton(_) => "icon_button",
            Widget::TextInput(_) => "text_input",
            Widget::TextArea(_) => "text_area",
            Widget::Checkbox(_) => "checkbox",
            Widget::Radio(_) => "radio",
            Widget::Switch(_) => "switch",
            Widget::Slider(_) => "slider",
            Widget::Dropdown(_) => "dropdown",
            Widget::List(_) => "list",
            Widget::Table(_) => "table",
            Widget::Tabs(_) => "tabs",
            Widget::Dialog(_) => "dialog",
            Widget::Sheet(_) => "sheet",
            Widget::Menu(_) => "menu",
            Widget::Tooltip(_) => "tooltip",
            Widget::Toast(_) => "toast",
            Widget::ProgressBar(_) => "progress_bar",
            Widget::Spinner(_) => "spinner",
            Widget::Image(_) => "image",
            Widget::Icon(_) => "icon",
            Widget::Scroll(_) => "scroll",
            Widget::Canvas(_) => "canvas",
            Widget::Segmented(_) => "segmented",
            Widget::Rating(_) => "rating",
            Widget::NumberInput(_) => "number_input",
            Widget::Collapsible(_) => "collapsible",
            Widget::Alert(_) => "alert",
            Widget::Chip(_) => "chip",
            Widget::Pagination(_) => "pagination",
            Widget::Breadcrumb(_) => "breadcrumb",
            Widget::ColorPicker(_) => "color_picker",
            Widget::Stepper(_) => "stepper",
            Widget::VirtualList(_) => "virtual_list",
            Widget::CircularProgress(_) => "circular_progress",
            Widget::Sparkline(_) => "sparkline",
        }
    }

    /// Overlay widgets are painted (and hit-tested) above the normal tree.
    pub fn is_overlay(&self) -> bool {
        matches!(self, Widget::Dialog(_) | Widget::Sheet(_) | Widget::Toast(_))
    }

    /// Can this widget take keyboard focus?
    pub fn is_focusable(&self) -> bool {
        matches!(
            self,
            Widget::Button(_)
                | Widget::IconButton(_)
                | Widget::TextInput(_)
                | Widget::TextArea(_)
                | Widget::Checkbox(_)
                | Widget::Radio(_)
                | Widget::Switch(_)
                | Widget::Slider(_)
                | Widget::Dropdown(_)
                | Widget::Tabs(_)
                | Widget::Segmented(_)
                | Widget::Rating(_)
                | Widget::NumberInput(_)
                | Widget::Collapsible(_)
                | Widget::Chip(_)
                | Widget::Pagination(_)
                | Widget::Breadcrumb(_)
                | Widget::ColorPicker(_)
                | Widget::Stepper(_)
                | Widget::VirtualList(_)
        )
            // A dismissible alert exposes its close action to the keyboard.
            || matches!(self, Widget::Alert(p) if p.dismissible && !p.dismissed.get())
    }

    /// Is the widget disabled?
    pub fn is_disabled(&self) -> bool {
        match self {
            Widget::Button(p) => p.disabled,
            Widget::IconButton(p) => p.disabled,
            Widget::TextInput(p) => p.disabled,
            Widget::TextArea(p) => p.disabled,
            Widget::Checkbox(p) => p.disabled,
            Widget::Radio(p) => p.disabled,
            Widget::Switch(p) => p.disabled,
            Widget::Slider(p) => p.disabled,
            Widget::Segmented(p) => p.disabled,
            Widget::Rating(p) => p.disabled,
            Widget::NumberInput(p) => p.disabled,
            Widget::Chip(p) => p.disabled,
            _ => false,
        }
    }

    /// Visit every reactive source read by this widget.
    pub fn tracks<'a>(&'a self, f: &mut dyn FnMut(&'a dyn Track)) {
        let opt = |t: Option<&'a dyn Track>, f: &mut dyn FnMut(&'a dyn Track)| {
            if let Some(t) = t {
                f(t);
            }
        };
        match self {
            Widget::Text(p) => opt(p.value.track(), f),
            Widget::Button(p) => opt(p.label.track(), f),
            Widget::Badge(p) => opt(p.label.track(), f),
            Widget::Toast(p) => {
                opt(p.message.track(), f);
                f(&p.visible);
            }
            Widget::ProgressBar(p) => opt(p.value.track(), f),
            Widget::TextInput(p) => {
                f(&p.value);
            }
            Widget::TextArea(p) => f(&p.value),
            Widget::Checkbox(p) => f(&p.checked),
            Widget::Radio(p) => f(&p.selected),
            Widget::Switch(p) => f(&p.checked),
            Widget::Slider(p) => f(&p.value),
            Widget::Dropdown(p) => {
                f(&p.selected);
                f(&p.open);
            }
            Widget::List(p) => f(&p.selected),
            Widget::Tabs(p) => f(&p.active),
            Widget::Dialog(p) => f(&p.open),
            Widget::Sheet(p) => f(&p.open),
            Widget::Segmented(p) => f(&p.selected),
            Widget::Rating(p) => f(&p.value),
            Widget::NumberInput(p) => f(&p.value),
            Widget::Collapsible(p) => f(&p.open),
            Widget::Chip(p) => opt(p.selected.as_ref().map(|s| s as &dyn Track), f),
            Widget::Pagination(p) => f(&p.page),
            Widget::ColorPicker(p) => f(&p.value),
            Widget::Stepper(p) => f(&p.active),
            Widget::VirtualList(p) => f(&p.selected),
            Widget::CircularProgress(p) => opt(p.value.track(), f),
            Widget::Alert(p) => f(&p.dismissed),
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------
// Element
// ---------------------------------------------------------------------------

/// A node in the declarative tree before it is mounted into the arena.
#[derive(Clone)]
pub struct Element {
    pub widget: Widget,
    pub layout: LayoutStyle,
    pub style: Style,
    pub key: Option<String>,
    pub a11y: Option<A11y>,
    pub on_click: Option<Callback>,
    pub children: Vec<Element>,
}

impl Element {
    /// Create an element for `widget` with its default layout.
    pub fn new(widget: Widget) -> Element {
        let mut layout = LayoutStyle::default();
        match &widget {
            Widget::Spacer => layout.grow = 1.0,
            Widget::Card => layout.padding = crate::layout::EdgeInsets::all(20.0),
            Widget::Scroll(_) => layout.grow = 1.0,
            Widget::Divider(d) if d.vertical => layout.grow = 1.0,
            Widget::List(_) => {}
            _ => {}
        }
        Element { widget, layout, style: Style::default(), key: None, a11y: None, on_click: None, children: Vec::new() }
    }

    // --- Generic builders ---------------------------------------------------

    pub fn key(mut self, key: impl Into<String>) -> Element {
        self.key = Some(key.into());
        self
    }
    pub fn style(mut self, style: Style) -> Element {
        self.style = style;
        self
    }
    pub fn layout(mut self, layout: LayoutStyle) -> Element {
        self.layout = layout;
        self
    }
    pub fn gap(mut self, gap: f32) -> Element {
        self.layout.gap = gap;
        self
    }
    pub fn padding(mut self, padding: f32) -> Element {
        self.layout.padding = crate::layout::EdgeInsets::all(padding);
        self
    }
    pub fn padding_each(mut self, top: f32, right: f32, bottom: f32, left: f32) -> Element {
        self.layout.padding = crate::layout::EdgeInsets::new(top, right, bottom, left);
        self
    }
    pub fn padding_xy(mut self, x: f32, y: f32) -> Element {
        self.layout.padding = crate::layout::EdgeInsets::symmetric(x, y);
        self
    }
    pub fn margin(mut self, margin: f32) -> Element {
        self.layout.margin = crate::layout::EdgeInsets::all(margin);
        self
    }
    pub fn margin_each(mut self, top: f32, right: f32, bottom: f32, left: f32) -> Element {
        self.layout.margin = crate::layout::EdgeInsets::new(top, right, bottom, left);
        self
    }
    pub fn width(mut self, w: f32) -> Element {
        self.layout.width = Size::Px(w);
        self
    }
    pub fn height(mut self, h: f32) -> Element {
        self.layout.height = Size::Px(h);
        self
    }
    pub fn width_percent(mut self, p: f32) -> Element {
        self.layout.width = Size::Percent(p);
        self
    }
    pub fn height_percent(mut self, p: f32) -> Element {
        self.layout.height = Size::Percent(p);
        self
    }
    pub fn fill_width(mut self) -> Element {
        self.layout.width = Size::Fill;
        self
    }
    pub fn fill_height(mut self) -> Element {
        self.layout.height = Size::Fill;
        self
    }
    pub fn grow(mut self, g: f32) -> Element {
        self.layout.grow = g;
        self
    }
    pub fn shrink(mut self, s: f32) -> Element {
        self.layout.shrink = s;
        self
    }
    pub fn basis(mut self, b: f32) -> Element {
        self.layout.basis = Some(b);
        self
    }
    pub fn min_width(mut self, w: f32) -> Element {
        self.layout.min_width = Some(w);
        self
    }
    pub fn max_width(mut self, w: f32) -> Element {
        self.layout.max_width = Some(w);
        self
    }
    pub fn min_height(mut self, h: f32) -> Element {
        self.layout.min_height = Some(h);
        self
    }
    pub fn max_height(mut self, h: f32) -> Element {
        self.layout.max_height = Some(h);
        self
    }
    pub fn align_items(mut self, a: Align) -> Element {
        self.layout.align_items = a;
        self
    }
    pub fn align_self(mut self, a: Align) -> Element {
        self.layout.align_self = Some(a);
        self
    }
    pub fn justify(mut self, j: Justify) -> Element {
        self.layout.justify_content = j;
        self
    }
    pub fn absolute(mut self, top: Option<f32>, right: Option<f32>, bottom: Option<f32>, left: Option<f32>) -> Element {
        self.layout.position = crate::layout::Position::Absolute;
        self.layout.inset_top = top;
        self.layout.inset_right = right;
        self.layout.inset_bottom = bottom;
        self.layout.inset_left = left;
        self
    }
    /// Set the accessible label explicitly (otherwise derived from content).
    pub fn label(mut self, label: impl Into<String>) -> Element {
        let mut a = self.a11y.unwrap_or_else(|| A11y::new(Role::Generic, ""));
        a.label = label.into();
        self.a11y = Some(a);
        self
    }
    /// Override the semantic role.
    pub fn role(mut self, role: Role) -> Element {
        let mut a = self.a11y.unwrap_or_default();
        a.role = role;
        self.a11y = Some(a);
        self
    }
    pub fn description(mut self, d: impl Into<String>) -> Element {
        let d = d.into();
        if let Widget::Dialog(p) = &mut self.widget {
            p.description = Some(d.clone());
        }
        let mut a = self.a11y.unwrap_or_default();
        a.description = Some(d);
        self.a11y = Some(a);
        self
    }
    /// Generic click handler (used by buttons, cards, rows, ...).
    pub fn on_click(mut self, f: impl Fn() + 'static) -> Element {
        self.on_click = Some(Rc::new(f));
        self
    }
    /// Set children from any iterator of elements.
    pub fn children<I: IntoIterator<Item = Element>>(mut self, children: I) -> Element {
        self.children = children.into_iter().collect();
        self
    }
    pub fn child(mut self, child: Element) -> Element {
        self.children.push(child);
        self
    }

    // --- Widget-specific builders ------------------------------------------

    pub fn text_style(mut self, ts: TextStyle) -> Element {
        match &mut self.widget {
            Widget::Text(p) => p.style = ts,
            Widget::RichText(p) => p.style = ts,
            _ => {}
        }
        self
    }
    pub fn color(mut self, c: Color) -> Element {
        match &mut self.widget {
            Widget::Text(p) => p.color = Some(c),
            Widget::Icon(p) => p.color = Some(c),
            Widget::Spinner(p) => p.color = Some(c),
            _ => {}
        }
        self.style = self.style.foreground(c);
        self
    }
    pub fn text_align(mut self, a: TextAlign) -> Element {
        if let Widget::Text(p) = &mut self.widget {
            p.align = a;
        }
        self
    }
    /// Override the font size (px) used to measure and paint text, badges and
    /// inputs. Text nodes fall back to their [`TextStyle`] role when unset.
    pub fn font_size(mut self, s: f32) -> Element {
        self.style.font_size = Some(s);
        self
    }
    /// Override the font weight used to measure and paint text.
    pub fn font_weight(mut self, w: Weight) -> Element {
        self.style.font_weight = Some(w);
        self
    }
    /// Online indicator on an avatar (a small success dot).
    pub fn online(mut self, on: bool) -> Element {
        if let Widget::Avatar(a) = &mut self.widget {
            a.online = on;
        }
        self
    }
    /// Tab bar look (underline or pills).
    pub fn tabs_variant(mut self, v: TabsVariant) -> Element {
        if let Widget::Tabs(p) = &mut self.widget {
            p.variant = v;
        }
        self
    }
    pub fn variant(mut self, v: ButtonVariant) -> Element {
        match &mut self.widget {
            Widget::Button(p) => p.variant = v,
            Widget::IconButton(p) => p.variant = v,
            _ => {}
        }
        self
    }
    pub fn button_size(mut self, s: ButtonSize) -> Element {
        if let Widget::Button(p) = &mut self.widget {
            p.size = s;
        }
        self
    }
    pub fn disabled(mut self, d: bool) -> Element {
        match &mut self.widget {
            Widget::Button(p) => p.disabled = d,
            Widget::IconButton(p) => p.disabled = d,
            Widget::TextInput(p) => p.disabled = d,
            Widget::TextArea(p) => p.disabled = d,
            Widget::Checkbox(p) => p.disabled = d,
            Widget::Radio(p) => p.disabled = d,
            Widget::Switch(p) => p.disabled = d,
            Widget::Slider(p) => p.disabled = d,
            _ => {}
        }
        self
    }
    /// Mark a text input as invalid (error border).
    pub fn error(mut self, e: bool) -> Element {
        if let Widget::TextInput(p) = &mut self.widget {
            p.error = e;
        }
        self
    }
    /// Mask the characters of a text input (password field).
    pub fn mask(mut self, m: bool) -> Element {
        if let Widget::TextInput(p) = &mut self.widget {
            p.mask = m;
        }
        self
    }
    /// Toggle the badge dot / avatar online indicator.
    pub fn dot(mut self, d: bool) -> Element {
        match &mut self.widget {
            Widget::Badge(x) => x.dot = d,
            Widget::Avatar(x) => x.online = d,
            _ => {}
        }
        self
    }
    /// Set the placeholder of a text input / text area / dropdown.
    pub fn placeholder(mut self, p: impl Into<String>) -> Element {
        match &mut self.widget {
            Widget::TextInput(x) => x.placeholder = p.into(),
            Widget::TextArea(x) => x.placeholder = p.into(),
            Widget::Dropdown(x) => x.placeholder = p.into(),
            _ => {}
        }
        self
    }
    /// Icon name for a button/input/image/tooltip.
    pub fn icon(mut self, name: &'static str) -> Element {
        match &mut self.widget {
            Widget::Button(x) => x.icon = Some(name),
            Widget::TextInput(x) => x.icon = Some(name),
            Widget::Image(x) => x.icon = name,
            Widget::Tooltip(x) => x.icon = name,
            _ => {}
        }
        self
    }
    /// Tone for badges, progress bars, toasts, avatars, images.
    pub fn tone(mut self, t: Tone) -> Element {
        match &mut self.widget {
            Widget::Badge(x) => x.tone = t,
            Widget::Toast(x) => x.tone = t,
            Widget::ProgressBar(x) => x.tone = t,
            Widget::Avatar(x) => x.tone = t,
            Widget::Image(x) => x.tone = t,
            Widget::Alert(x) => x.tone = t,
            Widget::Chip(x) => x.tone = t,
            Widget::CircularProgress(x) => x.tone = t,
            Widget::Sparkline(x) => x.tone = t,
            _ => {}
        }
        self
    }
    /// Change handler for inputs, checkboxes, switches, radios, sliders, tabs, dropdowns.
    pub fn on_change(mut self, f: impl Fn() + 'static) -> Element {
        let cb = Rc::new(f);
        match &mut self.widget {
            Widget::TextInput(x) => x.on_change = Some(cb),
            Widget::TextArea(x) => x.on_change = Some(cb),
            Widget::Checkbox(x) => x.on_change = Some(cb),
            Widget::Radio(x) => x.on_change = Some(cb),
            Widget::Switch(x) => x.on_change = Some(cb),
            Widget::Slider(x) => x.on_change = Some(cb),
            Widget::Dropdown(x) => x.on_change = Some(cb),
            Widget::Tabs(x) => x.on_change = Some(cb),
            Widget::Segmented(x) => x.on_change = Some(cb),
            Widget::Rating(x) => x.on_change = Some(cb),
            Widget::NumberInput(x) => x.on_change = Some(cb),
            Widget::Collapsible(x) => x.on_change = Some(cb),
            Widget::Chip(x) => x.on_change = Some(cb),
            Widget::Pagination(x) => x.on_change = Some(cb),
            Widget::ColorPicker(x) => x.on_change = Some(cb),
            Widget::Stepper(x) => x.on_change = Some(cb),
            _ => {}
        }
        self
    }
    /// Submit handler for a text input (Enter).
    pub fn on_submit(mut self, f: impl Fn() + 'static) -> Element {
        if let Widget::TextInput(x) = &mut self.widget {
            x.on_submit = Some(Rc::new(f));
        }
        self
    }
    /// Selection handler for menus and lists.
    pub fn on_select(mut self, f: impl Fn(usize) + 'static) -> Element {
        match &mut self.widget {
            Widget::Menu(x) => x.on_select = Some(Rc::new(f)),
            Widget::List(x) => x.on_select = Some(Rc::new(f)),
            Widget::Breadcrumb(x) => x.on_select = Some(Rc::new(f)),
            Widget::VirtualList(x) => x.on_select = Some(Rc::new(f)),
            _ => {}
        }
        self
    }
    /// Dismiss handler for dialogs, sheets and toasts.
    pub fn on_dismiss(mut self, f: impl Fn() + 'static) -> Element {
        match &mut self.widget {
            Widget::Dialog(x) => x.on_dismiss = Some(Rc::new(f)),
            Widget::Sheet(x) => x.on_dismiss = Some(Rc::new(f)),
            Widget::Toast(x) => x.on_dismiss = Some(Rc::new(f)),
            Widget::Alert(x) => x.on_dismiss = Some(Rc::new(f)),
            Widget::Chip(x) => x.on_remove = Some(Rc::new(f)),
            _ => {}
        }
        self
    }

    /// Secondary line for an alert or a collapsible subtitle.
    pub fn hint(mut self, d: impl Into<String>) -> Element {
        let d = d.into();
        match &mut self.widget {
            Widget::Alert(x) => x.message = Some(d),
            Widget::Collapsible(x) => x.subtitle = Some(d),
            _ => {}
        }
        self
    }

    /// Make an alert dismissible or a chip removable.
    pub fn dismissible(mut self, on: bool) -> Element {
        match &mut self.widget {
            Widget::Alert(x) => x.dismissible = on,
            Widget::Chip(x) => x.removable = on,
            _ => {}
        }
        self
    }

    /// Selection signal for a toggleable chip.
    pub fn selected_signal(mut self, s: &Signal<bool>) -> Element {
        if let Widget::Chip(x) = &mut self.widget {
            x.selected = Some(s.clone());
        }
        self
    }

    /// Row height for tables and virtual lists, star size for ratings, size
    /// for progress rings and sparklines, or width for a color picker.
    pub fn size(mut self, v: f32) -> Element {
        match &mut self.widget {
            Widget::Rating(x) => x.size = v,
            Widget::CircularProgress(x) => x.size = v,
            Widget::Sparkline(x) => {
                x.width = v;
            }
            Widget::ColorPicker(x) => x.width = v,
            Widget::VirtualList(x) => x.row_height = v.max(8.0),
            _ => {}
        }
        self
    }

    /// Thickness of a circular progress ring.
    pub fn thickness(mut self, v: f32) -> Element {
        if let Widget::CircularProgress(x) = &mut self.widget {
            x.thickness = v;
        }
        self
    }

    /// Decimal places for a number input.
    pub fn decimals(mut self, n: usize) -> Element {
        if let Widget::NumberInput(x) = &mut self.widget {
            x.decimals = n;
        }
        self
    }

    /// Activation callback for a virtual list row.
    pub fn on_activate(mut self, f: impl Fn(usize) + 'static) -> Element {
        if let Widget::VirtualList(x) = &mut self.widget {
            x.on_activate = Some(Rc::new(f));
        }
        self
    }

    /// Subtitle closure for a virtual list.
    pub fn row_subtitle(mut self, f: impl Fn(usize) -> String + 'static) -> Element {
        if let Widget::VirtualList(x) = &mut self.widget {
            x.subtitle = Some(Rc::new(f));
        }
        self
    }

    /// Hide the scrollbar of a virtual list.
    pub fn hide_scrollbar(mut self) -> Element {
        if let Widget::VirtualList(x) = &mut self.widget {
            x.show_scrollbar = false;
        }
        self
    }
}

/// Build a `Vec<Element>` with a compact syntax: `children![a, b, c]`.
#[macro_export]
macro_rules! children {
    () => { Vec::<$crate::Element>::new() };
    ($($e:expr),+ $(,)?) => { vec![$($e),+] };
}

// ---------------------------------------------------------------------------
// Constructors — one function per widget, lowercase versions of the Cantle
// syntax names (`Column(...)` ↔ `column()`).
// ---------------------------------------------------------------------------

/// Vertical flex container (`Column { ... }`).
pub fn column() -> Element {
    Element::new(Widget::Column)
}
/// Horizontal flex container (`Row { ... }`).
pub fn row() -> Element {
    Element::new(Widget::Row)
}
/// Overlapping container; children are aligned inside the same box.
pub fn stack() -> Element {
    Element::new(Widget::Stack)
}
/// Grid container with fixed column count.
pub fn grid(columns: usize, gap: f32) -> Element {
    Element::new(Widget::Grid(GridProps { columns, column_gap: gap, row_gap: gap }))
}
/// Card surface (surface color, border, radius, soft shadow, 20 px padding).
pub fn card() -> Element {
    Element::new(Widget::Card)
}
/// Flexible empty space (grows to fill).
pub fn spacer() -> Element {
    Element::new(Widget::Spacer)
}
/// Horizontal (or vertical) hairline divider.
pub fn divider() -> Element {
    Element::new(Widget::Divider(DividerProps { vertical: false, thickness: 1.0 }))
}
/// Vertical divider.
pub fn divider_vertical() -> Element {
    Element::new(Widget::Divider(DividerProps { vertical: true, thickness: 1.0 }))
}
/// Small status label (`Badge`).
pub fn badge(label: impl Into<TextValue>) -> Element {
    Element::new(Widget::Badge(BadgeProps { label: label.into(), tone: Tone::Neutral, dot: false }))
}
/// Circular initials avatar.
pub fn avatar(initials: impl Into<String>, size: f32) -> Element {
    Element::new(Widget::Avatar(AvatarProps { initials: Arc::from(initials.into()), size, tone: Tone::Accent, online: false }))
}
/// Text (`Text("...", style: .heading)`).
pub fn text(value: impl Into<TextValue>) -> Element {
    Element::new(Widget::Text(TextProps { value: value.into(), style: TextStyle::Body, color: None, align: TextAlign::Left }))
}
/// Text with several styled spans (`RichText`).
pub fn rich_text(spans: Vec<Span>) -> Element {
    Element::new(Widget::RichText(RichTextProps { spans, style: TextStyle::Body }))
}
/// Build a [`Span`] for [`rich_text`].
pub fn span(text: impl Into<String>) -> Span {
    Span { text: text.into(), weight: None, color: None, size: None }
}

impl Span {
    /// Font weight for this span.
    pub fn weight(mut self, w: Weight) -> Span {
        self.weight = Some(w);
        self
    }
    /// Color for this span.
    pub fn color(mut self, c: Color) -> Span {
        self.color = Some(c);
        self
    }
    /// Font size (px) for this span.
    pub fn size(mut self, s: f32) -> Span {
        self.size = Some(s);
        self
    }
}
/// Text button (`Button("+", on_click: ...)`).
pub fn button(label: impl Into<TextValue>) -> Element {
    Element::new(Widget::Button(ButtonProps {
        label: label.into(),
        variant: ButtonVariant::Secondary,
        size: ButtonSize::Medium,
        disabled: false,
        icon: None,
    }))
}
/// Square icon-only button; `label` is its accessible name and tooltip.
pub fn icon_button(icon: &'static str, label: impl Into<String>) -> Element {
    Element::new(Widget::IconButton(IconButtonProps {
        icon,
        label: label.into(),
        variant: ButtonVariant::Ghost,
        disabled: false,
        size: 36.0,
    }))
}
/// Single-line text input bound to a `Signal<String>`.
pub fn text_input(value: &Signal<String>, placeholder: impl Into<String>) -> Element {
    Element::new(Widget::TextInput(TextInputProps {
        value: value.clone(),
        placeholder: placeholder.into(),
        icon: None,
        error: false,
        disabled: false,
        mask: false,
        on_submit: None,
        on_change: None,
    }))
}
/// Multi-line text area bound to a `Signal<String>`.
pub fn text_area(value: &Signal<String>, placeholder: impl Into<String>, rows: usize) -> Element {
    Element::new(Widget::TextArea(TextAreaProps {
        value: value.clone(),
        placeholder: placeholder.into(),
        rows,
        disabled: false,
        on_change: None,
    }))
}
/// Checkbox bound to a `Signal<bool>`.
pub fn checkbox(checked: &Signal<bool>, label: impl Into<String>) -> Element {
    Element::new(Widget::Checkbox(CheckboxProps {
        checked: checked.clone(),
        label: label.into(),
        disabled: false,
        on_change: None,
    }))
}
/// Radio button; several radios share one `Signal<usize>` of the selected index.
pub fn radio(selected: &Signal<usize>, index: usize, label: impl Into<String>) -> Element {
    Element::new(Widget::Radio(RadioProps {
        selected: selected.clone(),
        index,
        label: label.into(),
        disabled: false,
        on_change: None,
    }))
}
/// On/off switch bound to a `Signal<bool>`.
pub fn switch(checked: &Signal<bool>, label: impl Into<String>) -> Element {
    Element::new(Widget::Switch(SwitchProps {
        checked: checked.clone(),
        label: label.into(),
        disabled: false,
        on_change: None,
    }))
}
/// Slider bound to a `Signal<f32>`.
pub fn slider(value: &Signal<f32>, min: f32, max: f32, step: f32) -> Element {
    Element::new(Widget::Slider(SliderProps {
        value: value.clone(),
        min,
        max,
        step,
        disabled: false,
        on_change: None,
    }))
}
/// Dropdown / select. `open` controls the popup list.
pub fn dropdown(options: Vec<String>, selected: &Signal<usize>, open: &Signal<bool>) -> Element {
    Element::new(Widget::Dropdown(DropdownProps {
        options,
        selected: selected.clone(),
        open: open.clone(),
        placeholder: "Select…".into(),
        on_change: None,
    }))
}
/// Virtual-scrolling list.
pub fn list(items: Vec<ListItem>, selected: &Signal<usize>, item_height: f32) -> Element {
    Element::new(Widget::List(ListProps {
        items,
        selected: selected.clone(),
        item_height,
        on_select: None,
        show_separator: true,
    }))
}
/// Data table.
pub fn table(columns: Vec<TableColumn>, rows: Vec<Vec<String>>) -> Element {
    Element::new(Widget::Table(TableProps { columns, rows, row_height: 36.0, striped: true }))
}
/// Tab bar bound to the active index.
pub fn tabs(tabs: Vec<String>, active: &Signal<usize>) -> Element {
    Element::new(Widget::Tabs(TabsProps {
        tabs,
        active: active.clone(),
        variant: TabsVariant::Underline,
        on_change: None,
    }))
}
/// Modal dialog (overlay). Content goes in `.children(...)`.
pub fn dialog(title: impl Into<String>, open: &Signal<bool>) -> Element {
    Element::new(Widget::Dialog(DialogProps {
        title: title.into(),
        description: None,
        open: open.clone(),
        on_dismiss: None,
        max_width: 440.0,
    }))
}
/// Side sheet (overlay). Content goes in `.children(...)`.
pub fn sheet(title: impl Into<String>, open: &Signal<bool>, side: SheetSide) -> Element {
    Element::new(Widget::Sheet(SheetProps { title: title.into(), open: open.clone(), side, width: 360.0, on_dismiss: None }))
}
/// Context menu panel.
pub fn menu(items: Vec<MenuItem>) -> Element {
    Element::new(Widget::Menu(MenuProps { items, on_select: None, width: 240.0 }))
}
/// Small info icon that shows a tooltip bubble while hovered.
pub fn tooltip(text: impl Into<String>) -> Element {
    Element::new(Widget::Tooltip(TooltipProps { text: text.into(), icon: "info" }))
}
/// Toast notification (overlay, bottom-center).
pub fn toast(message: impl Into<TextValue>, tone: Tone, visible: &Signal<bool>) -> Element {
    Element::new(Widget::Toast(ToastProps {
        message: message.into(),
        tone,
        visible: visible.clone(),
        on_dismiss: None,
    }))
}
/// Progress bar; `value` is 0.0..=1.0.
pub fn progress(value: impl Into<BoundF32>) -> Element {
    Element::new(Widget::ProgressBar(ProgressProps {
        value: value.into(),
        tone: Tone::Accent,
        height: 8.0,
        show_label: false,
    }))
}
/// Spinner (determinate arc look; static in a screenshot).
pub fn spinner(size: f32) -> Element {
    Element::new(Widget::Spinner(SpinnerProps { size, color: None }))
}
/// Image placeholder block (no bitmap decoding yet).
pub fn image(width: f32, height: f32, label: impl Into<String>) -> Element {
    Element::new(Widget::Image(ImageProps {
        width,
        height,
        label: label.into(),
        icon: "image",
        radius: None,
        tone: Tone::Accent,
    }))
}
/// Vector icon from the built-in icon set.
pub fn icon(name: &'static str, size: f32) -> Element {
    Element::new(Widget::Icon(IconProps { name, size, color: None }))
}
/// Scrollable container (vertical by default).
pub fn scroll() -> Element {
    Element::new(Widget::Scroll(ScrollProps { direction: ScrollDirection::Vertical, show_scrollbar: true }))
}
/// Immediate-mode canvas of fixed size.
pub fn canvas(width: f32, height: f32, on_draw: impl Fn(&mut DrawCtx) + 'static) -> Element {
    Element::new(Widget::Canvas(CanvasProps { width, height, on_draw: Rc::new(on_draw) }))
}

impl From<f32> for BoundF32 {
    fn from(v: f32) -> Self {
        BoundF32::Static(v)
    }
}
impl From<Signal<f32>> for BoundF32 {
    fn from(s: Signal<f32>) -> Self {
        BoundF32::Signal(s)
    }
}


impl TextValue {
    /// Structural equality used by reconciliation: static strings compare by
    /// value, bound values by identity of the computed cell.
    pub fn same_as(&self, other: &TextValue) -> bool {
        match (self, other) {
            (TextValue::Static(a), TextValue::Static(b)) => a == b,
            (TextValue::Bound(a), TextValue::Bound(b)) => a.ptr_eq(b),
            _ => false,
        }
    }
}

impl BoundF32 {
    pub fn same_as(&self, other: &BoundF32) -> bool {
        match (self, other) {
            (BoundF32::Static(a), BoundF32::Static(b)) => a == b,
            (BoundF32::Signal(a), BoundF32::Signal(b)) => a.ptr_eq(b),
            _ => false,
        }
    }
}

fn cb_same(a: &Option<Callback>, b: &Option<Callback>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(x), Some(y)) => Rc::ptr_eq(x, y),
        _ => false,
    }
}

fn icb_same(a: &Option<IndexCallback>, b: &Option<IndexCallback>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(x), Some(y)) => Rc::ptr_eq(x, y),
        _ => false,
    }
}

impl Widget {
    /// Structural equality for reconciliation. Two widgets are "the same" when
    /// they have the same kind and identical props; callbacks and signals
    /// compare by identity, text by value.
    pub fn same_as(&self, other: &Widget) -> bool {
        use Widget::*;
        match (self, other) {
            (Column, Column) | (Row, Row) | (Stack, Stack) | (Card, Card) | (Spacer, Spacer) => true,
            (Grid(a), Grid(b)) => a.columns == b.columns && a.column_gap == b.column_gap && a.row_gap == b.row_gap,
            (Divider(a), Divider(b)) => a.vertical == b.vertical && a.thickness == b.thickness,
            (Badge(a), Badge(b)) => a.label.same_as(&b.label) && a.tone == b.tone && a.dot == b.dot,
            (Avatar(a), Avatar(b)) => a.initials == b.initials && a.size == b.size && a.tone == b.tone && a.online == b.online,
            (Text(a), Text(b)) => a.value.same_as(&b.value) && a.style == b.style && a.color == b.color && a.align == b.align,
            (RichText(a), RichText(b)) => {
                a.style == b.style
                    && a.spans.len() == b.spans.len()
                    && a.spans.iter().zip(&b.spans).all(|(x, y)| {
                        x.text == y.text && x.weight == y.weight && x.color == y.color && x.size == y.size
                    })
            }
            (Button(a), Button(b)) => {
                a.label.same_as(&b.label) && a.variant == b.variant && a.size == b.size && a.disabled == b.disabled && a.icon == b.icon
            }
            (IconButton(a), IconButton(b)) => {
                a.icon == b.icon && a.label == b.label && a.variant == b.variant && a.disabled == b.disabled && a.size == b.size
            }
            (TextInput(a), TextInput(b)) => {
                a.value.ptr_eq(&b.value) && a.placeholder == b.placeholder && a.icon == b.icon && a.error == b.error && a.disabled == b.disabled && a.mask == b.mask && cb_same(&a.on_submit, &b.on_submit) && cb_same(&a.on_change, &b.on_change)
            }
            (TextArea(a), TextArea(b)) => {
                a.value.ptr_eq(&b.value) && a.placeholder == b.placeholder && a.rows == b.rows && a.disabled == b.disabled && cb_same(&a.on_change, &b.on_change)
            }
            (Checkbox(a), Checkbox(b)) => a.checked.ptr_eq(&b.checked) && a.label == b.label && a.disabled == b.disabled && cb_same(&a.on_change, &b.on_change),
            (Radio(a), Radio(b)) => a.selected.ptr_eq(&b.selected) && a.index == b.index && a.label == b.label && a.disabled == b.disabled && cb_same(&a.on_change, &b.on_change),
            (Switch(a), Switch(b)) => a.checked.ptr_eq(&b.checked) && a.label == b.label && a.disabled == b.disabled && cb_same(&a.on_change, &b.on_change),
            (Slider(a), Slider(b)) => {
                a.value.ptr_eq(&b.value) && a.min == b.min && a.max == b.max && a.step == b.step && a.disabled == b.disabled && cb_same(&a.on_change, &b.on_change)
            }
            (Dropdown(a), Dropdown(b)) => {
                a.options == b.options && a.selected.ptr_eq(&b.selected) && a.open.ptr_eq(&b.open) && a.placeholder == b.placeholder && cb_same(&a.on_change, &b.on_change)
            }
            (List(a), List(b)) => {
                a.selected.ptr_eq(&b.selected) && a.item_height == b.item_height && a.show_separator == b.show_separator && icb_same(&a.on_select, &b.on_select)
                    && a.items.len() == b.items.len()
                    && a.items.iter().zip(&b.items).all(|(x, y)| {
                        x.title == y.title && x.subtitle == y.subtitle && x.trailing == y.trailing && x.icon == y.icon && x.tone == y.tone
                    })
            }
            (Table(a), Table(b)) => {
                a.row_height == b.row_height && a.striped == b.striped && a.rows == b.rows
                    && a.columns.len() == b.columns.len()
                    && a.columns.iter().zip(&b.columns).all(|(x, y)| x.title == y.title && x.width == y.width && x.align == y.align)
            }
            (Tabs(a), Tabs(b)) => a.tabs == b.tabs && a.active.ptr_eq(&b.active) && a.variant == b.variant && cb_same(&a.on_change, &b.on_change),
            (Dialog(a), Dialog(b)) => {
                a.title == b.title && a.description == b.description && a.open.ptr_eq(&b.open) && a.max_width == b.max_width && cb_same(&a.on_dismiss, &b.on_dismiss)
            }
            (Sheet(a), Sheet(b)) => {
                a.title == b.title && a.open.ptr_eq(&b.open) && a.side == b.side && a.width == b.width && cb_same(&a.on_dismiss, &b.on_dismiss)
            }
            (Menu(a), Menu(b)) => {
                a.width == b.width && icb_same(&a.on_select, &b.on_select)
                    && a.items.len() == b.items.len()
                    && a.items.iter().zip(&b.items).all(|(x, y)| {
                        x.label == y.label && x.icon == y.icon && x.shortcut == y.shortcut && x.disabled == y.disabled && x.danger == y.danger
                    })
            }
            (Tooltip(a), Tooltip(b)) => a.text == b.text && a.icon == b.icon,
            (Toast(a), Toast(b)) => a.message.same_as(&b.message) && a.tone == b.tone && a.visible.ptr_eq(&b.visible) && cb_same(&a.on_dismiss, &b.on_dismiss),
            (ProgressBar(a), ProgressBar(b)) => a.value.same_as(&b.value) && a.tone == b.tone && a.height == b.height && a.show_label == b.show_label,
            (Spinner(a), Spinner(b)) => a.size == b.size && a.color == b.color,
            (Image(a), Image(b)) => a.width == b.width && a.height == b.height && a.label == b.label && a.icon == b.icon && a.radius == b.radius && a.tone == b.tone,
            (Icon(a), Icon(b)) => a.name == b.name && a.size == b.size && a.color == b.color,
            (Scroll(a), Scroll(b)) => a.direction == b.direction && a.show_scrollbar == b.show_scrollbar,
            (Canvas(a), Canvas(b)) => a.width == b.width && a.height == b.height && Rc::ptr_eq(&a.on_draw, &b.on_draw),
            (Segmented(a), Segmented(b)) => {
                a.options == b.options && a.disabled == b.disabled && a.selected.ptr_eq(&b.selected)
            }
            (Rating(a), Rating(b)) => a.max == b.max && a.size == b.size && a.disabled == b.disabled && a.value.ptr_eq(&b.value),
            (NumberInput(a), NumberInput(b)) => {
                a.min == b.min && a.max == b.max && a.step == b.step && a.decimals == b.decimals && a.disabled == b.disabled && a.value.ptr_eq(&b.value)
            }
            (Collapsible(a), Collapsible(b)) => {
                a.title == b.title && a.subtitle == b.subtitle && a.open.ptr_eq(&b.open)
            }
            (Alert(a), Alert(b)) => {
                a.tone == b.tone && a.title == b.title && a.message == b.message && a.dismissible == b.dismissible
            }
            (Chip(a), Chip(b)) => {
                a.label == b.label
                    && a.tone == b.tone
                    && a.removable == b.removable
                    && a.disabled == b.disabled
                    && match (&a.selected, &b.selected) { (None, None) => true, (Some(x), Some(y)) => x.ptr_eq(y), _ => false }
            }
            (Pagination(a), Pagination(b)) => a.pages == b.pages && a.page.ptr_eq(&b.page),
            (Breadcrumb(a), Breadcrumb(b)) => {
                a.items == b.items
                    && match (&a.on_select, &b.on_select) {
                        (None, None) => true,
                        (Some(x), Some(y)) => Rc::ptr_eq(x, y),
                        _ => false,
                    }
            }
            (ColorPicker(a), ColorPicker(b)) => {
                a.width == b.width && a.height == b.height && a.value.ptr_eq(&b.value)
            }
            (Stepper(a), Stepper(b)) => a.steps == b.steps && a.active.ptr_eq(&b.active),
            (VirtualList(a), VirtualList(b)) => {
                a.count == b.count
                    && a.row_height == b.row_height
                    && a.show_scrollbar == b.show_scrollbar
                    && a.selected.ptr_eq(&b.selected)
                    && Rc::ptr_eq(&a.label, &b.label)
                    && match (&a.subtitle, &b.subtitle) {
                        (None, None) => true,
                        (Some(x), Some(y)) => Rc::ptr_eq(x, y),
                        _ => false,
                    }
            }
            (CircularProgress(a), CircularProgress(b)) => {
                a.value.same_as(&b.value) && a.size == b.size && a.thickness == b.thickness && a.tone == b.tone && a.show_label == b.show_label
            }
            (Sparkline(a), Sparkline(b)) => {
                a.values == b.values && a.width == b.width && a.height == b.height && a.tone == b.tone && a.filled == b.filled
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signal::signal;

    #[test]
    fn builders_mirror_cantle_syntax() {
        let count = signal(0i32);
        let el = column()
            .gap(12.0)
            .padding(16.0)
            .style(Style::card(&crate::theme::Theme::light()))
            .children(children![
                text(reactive(&count, |n| format!("Count: {n}"))).text_style(TextStyle::Title),
                row().gap(8.0).children(children![
                    button("−").on_click({ let c = count.clone(); move || c.update(|n| *n -= 1) }),
                    button("+").variant(ButtonVariant::Primary).on_click({ let c = count.clone(); move || c.update(|n| *n += 1) }),
                ]),
            ]);
        assert_eq!(el.widget.name(), "column");
        assert_eq!(el.layout.gap, 12.0);
        assert_eq!(el.layout.padding, crate::layout::EdgeInsets::all(16.0));
        assert_eq!(el.children.len(), 2);
        assert_eq!(el.children[1].children.len(), 2);
        assert!(el.children[1].children[1].on_click.is_some());
        // Bound text reacts to the signal.
        let label = &el.children[0];
        if let Widget::Text(p) = &label.widget {
            assert_eq!(p.value.get(), "Count: 0");
            count.set(5);
            assert_eq!(p.value.get(), "Count: 5");
        } else {
            panic!("expected text");
        }
    }

    #[test]
    fn all_25_plan_widgets_exist() {
        let s = signal(String::new());
        let b = signal(false);
        let f = signal(0.5f32);
        let i = signal(0usize);
        let widgets = vec![
            text("a"),
            rich_text(vec![span("a")]),
            button("b"),
            icon_button("plus", "Add"),
            text_input(&s, "hint"),
            text_area(&s, "hint", 3),
            checkbox(&b, "c"),
            radio(&i, 0, "r"),
            switch(&b, "s"),
            slider(&f, 0.0, 1.0, 0.1),
            dropdown(vec!["a".into()], &i, &b),
            list(vec![ListItem { title: "t".into(), subtitle: None, trailing: None, icon: None, tone: None }], &i, 32.0),
            table(vec![TableColumn { title: "A".into(), width: None, align: TextAlign::Left }], vec![vec!["1".into()]]),
            tabs(vec!["a".into()], &i),
            dialog("d", &b),
            sheet("s", &b, SheetSide::Right),
            menu(vec![MenuItem { label: "m".into(), icon: None, shortcut: None, disabled: false, danger: false }]),
            tooltip("tip"),
            toast("msg", Tone::Success, &b),
            progress(0.5f32),
            spinner(20.0),
            image(100.0, 60.0, "img"),
            icon("star", 16.0),
            scroll(),
            canvas(10.0, 10.0, |_| {}),
        ];
        assert_eq!(widgets.len(), 25);
        let names: std::collections::HashSet<&str> = widgets.iter().map(|e| e.widget.name()).collect();
        assert_eq!(names.len(), 25, "every plan widget maps to a distinct kind");
        // Plus the structure helpers.
        let helpers = [column(), row(), stack(), grid(2, 8.0), card(), spacer(), divider(), badge("x"), avatar("AB", 32.0)];
        assert_eq!(helpers.len(), 9);
        assert_eq!(Element::new(Widget::Spacer).layout.grow, 1.0);
    }

    #[test]
    fn widget_tracks_visit_signals() {
        let b = signal(true);
        let el = checkbox(&b, "Done");
        let mut n = 0;
        el.widget.tracks(&mut |_| n += 1);
        assert_eq!(n, 1);
        let txt = text(reactive(&b, |v| format!("{v}")));
        let mut n = 0;
        txt.widget.tracks(&mut |_| n += 1);
        assert_eq!(n, 1);
        let plain = text("static");
        let mut n = 0;
        plain.widget.tracks(&mut |_| n += 1);
        assert_eq!(n, 0);
    }

    #[test]
    fn focusability_and_overlays() {
        assert!(button("x").widget.is_focusable());
        assert!(!text("x").widget.is_focusable());
        assert!(dialog("x", &signal(false)).widget.is_overlay());
        assert!(!card().widget.is_overlay());
        assert!(button("x").disabled(true).widget.is_disabled());
    }
}
