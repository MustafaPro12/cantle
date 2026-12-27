//! The retained node stored in the arena.

use crate::a11y::A11y;
use crate::arena::Id;
use crate::layout::{LayoutStyle, Rect};
use crate::signal::Subscription;
use crate::theme::Style;
use crate::widget::{Callback, Widget};

/// Cached result of measuring a node, valid for one layout generation.
#[derive(Clone, Copy, Debug)]
pub struct MeasureCache {
    pub avail_w: Option<f32>,
    pub avail_h: Option<f32>,
    pub w: f32,
    pub h: f32,
    pub gen: u32,
}

/// Interaction state of a node (values live in signals; these are transient
/// visual states owned by the UI).
#[derive(Clone, Copy, Debug, Default)]
pub struct NodeState {
    pub hovered: bool,
    pub pressed: bool,
    pub focused: bool,
}

/// A mounted widget.
pub struct Node {
    /// The node's own handle (valid as long as the node lives).
    pub id: Id<Node>,
    pub widget: Widget,
    pub layout_style: LayoutStyle,
    pub style: Style,
    pub children: Vec<Id<Node>>,
    pub parent: Option<Id<Node>>,
    pub key: Option<String>,
    pub a11y: A11y,
    pub on_click: Option<Callback>,

    /// Laid-out border box in absolute window coordinates.
    pub rect: Rect,
    /// Scrollable content size of scroll containers / lists.
    pub content_size: (f32, f32),
    pub state: NodeState,
    /// Scroll offset (x, y) for `Scroll` and `List`.
    pub scroll: (f32, f32),
    /// Absolute rects of open dropdown option rows (filled by the layout pass).
    pub popup: Vec<Rect>,

    /// Reactive subscriptions that mark this node dirty. Dropped (and thus
    /// unsubscribed) when the node is freed.
    pub subs: Vec<Subscription>,
    /// Needs layout + repaint on the next frame.
    pub dirty: bool,
    /// Needs repaint only (hover/press/focus changes).
    pub paint_dirty: bool,
    /// Hidden nodes are skipped by layout flow? No: `visible = false` skips
    /// painting and hit testing but keeps the layout box.
    pub visible: bool,

    /// Memoized measurement for the current layout generation.
    pub cache: Option<MeasureCache>,
}

impl Node {
    pub fn new(id: Id<Node>, widget: Widget, layout_style: LayoutStyle, style: Style) -> Node {
        let a11y = default_a11y(&widget);
        Node {
            id,
            widget,
            layout_style,
            style,
            children: Vec::new(),
            parent: None,
            key: None,
            a11y,
            on_click: None,
            rect: Rect::ZERO,
            content_size: (0.0, 0.0),
            state: NodeState::default(),
            scroll: (0.0, 0.0),
            popup: Vec::new(),
            subs: Vec::new(),
            dirty: true,
            paint_dirty: true,
            visible: true,
            cache: None,
        }
    }

    /// Widget kind name.
    pub fn kind(&self) -> &'static str {
        self.widget.name()
    }
}

/// Default accessibility metadata derived from a widget.
pub fn default_a11y(widget: &Widget) -> A11y {
    use crate::a11y::Role;
    match widget {
        Widget::Column | Widget::Row | Widget::Card | Widget::Scroll(_) => A11y::new(Role::Group, ""),
        Widget::Stack | Widget::Grid(_) => A11y::new(Role::Group, ""),
        Widget::Spacer => A11y::new(Role::Generic, "").hidden(true),
        Widget::Divider(_) => A11y::new(Role::Separator, ""),
        Widget::Badge(p) => A11y::new(Role::Text, p.label.get()),
        Widget::Avatar(p) => A11y::new(Role::Image, p.initials.to_string()),
        Widget::Text(p) => A11y::new(Role::Text, p.value.get()),
        Widget::RichText(p) => A11y::new(Role::Text, p.spans.iter().map(|s| s.text.as_str()).collect::<String>()),
        Widget::Button(p) => A11y::new(Role::Button, p.label.get()).focusable(true),
        Widget::IconButton(p) => A11y::new(Role::Button, p.label.clone()).focusable(true),
        Widget::TextInput(p) => A11y::new(Role::TextInput, p.placeholder.clone()).value(p.value.get()).focusable(true),
        Widget::TextArea(p) => A11y::new(Role::TextInput, p.placeholder.clone()).value(p.value.get()).focusable(true),
        Widget::Checkbox(p) => A11y::new(Role::Checkbox, p.label.clone()).checked(p.checked.get()).focusable(true),
        Widget::Radio(p) => A11y::new(Role::Radio, p.label.clone()).checked(p.selected.get() == p.index).focusable(true),
        Widget::Switch(p) => A11y::new(Role::Switch, p.label.clone()).checked(p.checked.get()).focusable(true),
        Widget::Slider(p) => A11y::new(Role::Slider, "").value(format!("{:.2}", p.value.get())).focusable(true),
        Widget::Dropdown(p) => A11y::new(Role::Button, p.placeholder.clone()).focusable(true),
        Widget::List(_) => A11y::new(Role::List, ""),
        Widget::Table(_) => A11y::new(Role::Table, ""),
        Widget::Tabs(_) => A11y::new(Role::TabList, ""),
        Widget::Dialog(p) => A11y::new(Role::Dialog, p.title.clone()),
        Widget::Sheet(p) => A11y::new(Role::Sheet, p.title.clone()),
        Widget::Menu(_) => A11y::new(Role::Menu, ""),
        Widget::Tooltip(p) => A11y::new(Role::Tooltip, p.text.clone()),
        Widget::Toast(p) => A11y::new(Role::Toast, p.message.get()),
        Widget::ProgressBar(p) => A11y::new(Role::ProgressBar, "").value(format!("{:.0}%", p.value.get() * 100.0)),
        Widget::Spinner(_) => A11y::new(Role::ProgressBar, "Loading"),
        Widget::Image(p) => A11y::new(Role::Image, p.label.clone()),
        Widget::Icon(p) => A11y::new(Role::Icon, p.name).hidden(true),
        Widget::Canvas(_) => A11y::new(Role::Canvas, ""),
    }
}
