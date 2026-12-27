//! `std.ui` — declarative user interfaces written directly in Cantle.
//!
//! The module keeps a small, host-independent scene graph in a thread-local
//! registry. Cantle code creates an app (`ui.app`), signals (`ui.signal`),
//! widgets (`ui.column`, `ui.button`, …), styles them with chainable methods
//! (`ui.button("Save").background("accent").radius(10.0)`) and mounts a tree
//! with `ui.mount(app, root)`.
//!
//! Rendering is delegated to a host backend (see [`Backend`]) so that the
//! interpreter itself stays free of graphics dependencies. The
//! `cantle-ui-lang` crate installs a backend that turns a [`SceneSnapshot`]
//! into real `cantle-ui` elements and renders PNG, SVG or HTML output.
//!
//! Typical program:
//!
//! ```text
//! use std.ui
//!
//! fn view(app: Int, count: Int) -> Int {
//!     ui.column()
//!         .gap(12.0)
//!         .padding(24.0)
//!         .child(ui.heading("Counter"))
//!         .child(ui.bound(app, count, "Count: \{v\}"))
//!         .child(ui.button("+1").on_click(app, || { ui.add(app, count, 1) }))
//! }
//!
//! fn main() {
//!     let app = ui.app(480.0, 320.0)
//!     let count = ui.signal(app, 0)
//!     ui.mount(app, view(app, count))
//!     ui.run(app)
//! }
//! ```

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::OnceLock;

use cantle_diag::Span;

use crate::error::Signal;
use crate::interp::Interpreter;
use crate::value::{StructVal, Value};

/// Opaque integer handle for an app, signal or element.
pub type Handle = i64;

// ---------------------------------------------------------------------------
// Built-in names
// ---------------------------------------------------------------------------

macro_rules! ui_fns {
    ($($name:ident),* $(,)?) => {
        /// Every `std.ui` built-in, with its full `std.ui.` prefix.
        pub const FNS: &[&str] = &[$(concat!("std.ui.", stringify!($name))),*];
    };
}

ui_fns!(
    // app lifecycle
    app,
    theme,
    window_title,
    size,
    mount,
    update,
    run,
    screenshot,
    export_svg,
    export_html,
    outline,
    // signals
    signal,
    get,
    set,
    add,
    toggle,
    // widgets
    column,
    row,
    stack,
    grid,
    card,
    spacer,
    divider,
    vdivider,
    scroll,
    text,
    heading,
    title,
    display,
    subheading,
    label,
    caption,
    overline,
    bound,
    button,
    icon_button,
    text_input,
    text_area,
    checkbox,
    switch,
    slider,
    dropdown,
    tabs,
    segmented,
    progress,
    badge,
    alert,
    avatar,
    image,
    icon,
    spinner,
    sparkline,
    // headless helpers (tests, scripts)
    click,
    select,
    set_text,
    submit,
);

/// Element chain methods, callable on any element handle.
pub const CHAIN_FNS: &[&str] = &[
    "child",
    "children",
    "gap",
    "padding",
    "padding_xy",
    "padding_each",
    "margin",
    "width",
    "height",
    "min_width",
    "max_width",
    "min_height",
    "max_height",
    "grow",
    "fill_width",
    "fill_height",
    "fill",
    "background",
    "color",
    "radius",
    "border",
    "shadow",
    "opacity",
    "align",
    "align_self",
    "justify",
    "font_size",
    "weight",
    "bold",
    "medium",
    "text_align",
    "tone",
    "variant",
    "disabled",
    "error",
    "mask",
    "placeholder",
    "hint",
    "with_icon",
    "bind",
    "id",
    "on_click",
    "on_change",
    "on_submit",
    "on_select",
    "on_dismiss",
];

/// Icon names accepted by `ui.icon`, `ui.icon_button` and `.with_icon`.
pub const ICONS: &[&str] = &[
    "plus",
    "minus",
    "check",
    "x",
    "chevron-down",
    "chevron-up",
    "chevron-right",
    "chevron-left",
    "arrow-right",
    "arrow-up",
    "arrow-down",
    "arrow-up-right",
    "search",
    "info",
    "bell",
    "user",
    "home",
    "settings",
    "chart",
    "trend-up",
    "calendar",
    "star",
    "menu",
    "trash",
    "edit",
    "mail",
    "lock",
    "grid",
    "layers",
    "sparkles",
    "folder",
    "eye",
    "cpu",
    "database",
    "globe",
    "sun",
    "moon",
    "image",
    "filter",
    "refresh",
    "play",
    "download",
    "dots",
    "shield",
    "code",
    "clock",
    "check-circle",
    "alert-circle",
    "shield-check",
    "send",
    "paperclip",
    "smile",
    "target",
];

/// Theme color tokens usable wherever a color is expected.
pub const THEME_TOKENS: &[&str] = &[
    "bg",
    "surface",
    "surface_alt",
    "surface_raised",
    "border",
    "border_strong",
    "text",
    "text_muted",
    "text_faint",
    "accent",
    "accent_hover",
    "accent_pressed",
    "accent_soft",
    "on_accent",
    "success",
    "success_soft",
    "warning",
    "warning_soft",
    "danger",
    "danger_soft",
    "focus_ring",
    "shadow",
    "scrim",
];

/// Named colors accepted by every color-taking API.
pub fn named_color(name: &str) -> Option<(u8, u8, u8)> {
    let c = match name {
        "white" => (0xff, 0xff, 0xff),
        "black" => (0x00, 0x00, 0x00),
        "transparent" => (0x00, 0x00, 0x00),
        "red" => (0xef, 0x44, 0x44),
        "green" => (0x22, 0xc5, 0x5e),
        "blue" => (0x3b, 0x82, 0xf6),
        "yellow" => (0xfa, 0xcc, 0x15),
        "orange" => (0xf9, 0x73, 0x16),
        "purple" => (0x8b, 0x5c, 0xf6),
        "pink" => (0xec, 0x48, 0x99),
        "gray" | "grey" => (0x6b, 0x72, 0x80),
        "teal" => (0x14, 0xb8, 0xa6),
        "cyan" => (0x06, 0xb6, 0xd4),
        "magenta" => (0xd9, 0x46, 0xef),
        "indigo" => (0x63, 0x66, 0xf1),
        "lime" => (0x84, 0xcc, 0x16),
        "amber" => (0xf5, 0x9e, 0x0b),
        "slate" => (0x64, 0x74, 0x8b),
        _ => return None,
    };
    Some(c)
}

fn is_hex_digits(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_hexdigit())
}

/// True when `spec` is `#rrggbb` or `#rrggbbaa`.
pub fn is_hex_color(spec: &str) -> bool {
    match spec.strip_prefix('#') {
        Some(hex) => (hex.len() == 6 || hex.len() == 8) && is_hex_digits(hex),
        None => false,
    }
}

/// True when `spec` is a hex color, a named color or a theme token.
pub fn is_valid_color(spec: &str) -> bool {
    is_hex_color(spec) || named_color(spec).is_some() || THEME_TOKENS.contains(&spec)
}

/// Validates a color specification and explains the accepted forms on error.
fn check_color(spec: &str, what: &str, span: Span) -> Result<String, Signal> {
    if is_valid_color(spec) {
        Ok(spec.to_string())
    } else {
        Err(ui_err(
            format!(
                "unknown color `{spec}` for {what}; use a hex color like \"#4f46e5\", a named color (white, black, red, green, blue, yellow, orange, purple, pink, gray, teal, cyan, magenta, indigo, lime, amber, slate, transparent) or a theme token ({})",
                THEME_TOKENS.join(", ")
            ),
            span,
        ))
    }
}

/// Parsed theme selector.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ThemeChoice {
    /// Built-in light theme.
    Light,
    /// Built-in dark theme.
    Dark,
    /// Theme derived from a seed color (`from_seed:#hex`, `from_seed_light:#hex`, `from_seed_dark:#hex`).
    FromSeed { color: String, dark: bool },
}

/// Parses a theme specification string.
pub fn parse_theme_spec(spec: &str) -> Result<ThemeChoice, String> {
    let s = spec.trim();
    match s {
        "light" => Ok(ThemeChoice::Light),
        "dark" => Ok(ThemeChoice::Dark),
        _ => {
            for (prefix, dark) in [
                ("from_seed_dark:", true),
                ("from_seed_light:", false),
                ("from_seed:", false),
            ] {
                if let Some(hex) = s.strip_prefix(prefix) {
                    if hex.len() == 7 && is_hex_color(hex) {
                        return Ok(ThemeChoice::FromSeed { color: hex.to_string(), dark });
                    }
                    return Err(format!(
                        "invalid seed color `{hex}` in theme `{spec}`; expected a hex color like #4f46e5"
                    ));
                }
            }
            Err(format!(
                "unknown theme `{spec}`; expected \"light\", \"dark\", \"from_seed:#rrggbb\", \"from_seed_light:#rrggbb\" or \"from_seed_dark:#rrggbb\""
            ))
        }
    }
}

// ---------------------------------------------------------------------------
// Values, styles and nodes
// ---------------------------------------------------------------------------

/// A scalar signal value.
#[derive(Clone, Debug, PartialEq)]
pub enum UiValue {
    /// Integer signal (counters, tabs, dropdown selections).
    Int(i64),
    /// Floating point signal (sliders, progress).
    Float(f64),
    /// String signal (text inputs).
    Str(String),
    /// Boolean signal (checkboxes, switches).
    Bool(bool),
}

impl UiValue {
    /// Dynamic type name used in diagnostics.
    pub fn type_name(&self) -> &'static str {
        match self {
            UiValue::Int(_) => "Int",
            UiValue::Float(_) => "Float",
            UiValue::Str(_) => "String",
            UiValue::Bool(_) => "Bool",
        }
    }

    /// Converts a Cantle value into a signal value.
    pub fn from_value(v: &Value) -> Result<UiValue, String> {
        match v.deref_ref() {
            Value::Int(i) => Ok(UiValue::Int(*i)),
            Value::Float(f) => Ok(UiValue::Float(*f)),
            Value::Str(s) => Ok(UiValue::Str(s.to_string())),
            Value::Bool(b) => Ok(UiValue::Bool(*b)),
            other => Err(format!(
                "signals hold Int, Float, String or Bool values, got {}; pass a number, string or boolean",
                other.type_name()
            )),
        }
    }

    /// Converts back into a Cantle value.
    pub fn to_value(&self) -> Value {
        match self {
            UiValue::Int(i) => Value::Int(*i),
            UiValue::Float(f) => Value::Float(*f),
            UiValue::Str(s) => Value::string(s),
            UiValue::Bool(b) => Value::Bool(*b),
        }
    }

    /// Display form used when a signal is interpolated into bound text.
    pub fn to_display(&self) -> String {
        match self {
            UiValue::Int(i) => i.to_string(),
            UiValue::Float(f) => format_number(*f),
            UiValue::Str(s) => s.clone(),
            UiValue::Bool(b) => b.to_string(),
        }
    }
}

/// Formats a float without trailing zeros (at most two decimals).
pub fn format_number(f: f64) -> String {
    if !f.is_finite() {
        return format!("{f}");
    }
    let rounded = (f * 100.0).round() / 100.0;
    if (rounded - rounded.round()).abs() < 1e-9 {
        format!("{}", rounded.round() as i64)
    } else {
        let s = format!("{rounded:.2}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

/// Replaces `{v}` in a bound text template with the signal's display value.
pub fn render_template(template: &str, value: &UiValue) -> String {
    template.replace("{v}", &value.to_display())
}

/// The kind of a widget node.
#[derive(Clone, Debug, PartialEq)]
pub enum NodeKind {
    /// Vertical layout container.
    Column,
    /// Horizontal layout container.
    Row,
    /// Overlapping layers.
    Stack,
    /// Grid with a fixed number of columns.
    Grid { columns: usize },
    /// Surface container with border and padding.
    Card,
    /// Flexible empty space.
    Spacer,
    /// Horizontal or vertical rule.
    Divider { vertical: bool },
    /// Scrollable container.
    Scroll,
    /// Text label. `bound` links the text to a signal and turns it into a `{v}` template.
    Text { text: String, style: String, bound: Option<Handle> },
    /// Push button.
    Button { label: String },
    /// Icon-only button with an accessibility label.
    IconButton { icon: String, label: String },
    /// Single-line (`rows == 0`) or multi-line text input bound to a String signal.
    TextInput { signal: Handle, placeholder: String, rows: usize },
    /// Checkbox bound to a Bool signal.
    Checkbox { signal: Handle, label: String },
    /// Toggle switch bound to a Bool signal.
    Switch { signal: Handle, label: String },
    /// Slider bound to a Float signal.
    Slider { signal: Handle, min: f32, max: f32, step: f32 },
    /// Dropdown bound to an Int signal holding the selected index.
    Dropdown { signal: Handle, options: Vec<String> },
    /// Tabs bound to an Int signal holding the active index.
    Tabs { signal: Handle, labels: Vec<String> },
    /// Segmented control bound to an Int signal holding the selected index.
    Segmented { signal: Handle, labels: Vec<String> },
    /// Progress bar, value in `0.0..=1.0`.
    Progress { value: f32 },
    /// Small status badge.
    Badge { label: String },
    /// Alert banner with an optional message set through `.hint(...)`.
    Alert { title: String },
    /// Initials avatar.
    Avatar { initials: String, size: f32 },
    /// Image placeholder.
    Image { width: f32, height: f32, label: String },
    /// Vector icon.
    Icon { name: String, size: f32 },
    /// Loading spinner.
    Spinner { size: f32 },
    /// Small line chart.
    Sparkline { values: Vec<f32>, width: f32, height: f32 },
}

impl NodeKind {
    /// Human readable widget name used in diagnostics.
    pub fn widget_name(&self) -> &'static str {
        match self {
            NodeKind::Column => "column",
            NodeKind::Row => "row",
            NodeKind::Stack => "stack",
            NodeKind::Grid { .. } => "grid",
            NodeKind::Card => "card",
            NodeKind::Spacer => "spacer",
            NodeKind::Divider { vertical: false } => "divider",
            NodeKind::Divider { vertical: true } => "vdivider",
            NodeKind::Scroll => "scroll",
            NodeKind::Text { .. } => "text",
            NodeKind::Button { .. } => "button",
            NodeKind::IconButton { .. } => "icon_button",
            NodeKind::TextInput { rows: 0, .. } => "text_input",
            NodeKind::TextInput { .. } => "text_area",
            NodeKind::Checkbox { .. } => "checkbox",
            NodeKind::Switch { .. } => "switch",
            NodeKind::Slider { .. } => "slider",
            NodeKind::Dropdown { .. } => "dropdown",
            NodeKind::Tabs { .. } => "tabs",
            NodeKind::Segmented { .. } => "segmented",
            NodeKind::Progress { .. } => "progress",
            NodeKind::Badge { .. } => "badge",
            NodeKind::Alert { .. } => "alert",
            NodeKind::Avatar { .. } => "avatar",
            NodeKind::Image { .. } => "image",
            NodeKind::Icon { .. } => "icon",
            NodeKind::Spinner { .. } => "spinner",
            NodeKind::Sparkline { .. } => "sparkline",
        }
    }

    /// The signal a widget edits, if any.
    pub fn bound_signal(&self) -> Option<Handle> {
        match self {
            NodeKind::TextInput { signal, .. }
            | NodeKind::Checkbox { signal, .. }
            | NodeKind::Switch { signal, .. }
            | NodeKind::Slider { signal, .. }
            | NodeKind::Dropdown { signal, .. }
            | NodeKind::Tabs { signal, .. }
            | NodeKind::Segmented { signal, .. } => Some(*signal),
            NodeKind::Text { bound: Some(sig), .. } => Some(*sig),
            _ => None,
        }
    }

    /// Whether the widget accepts children.
    pub fn is_container(&self) -> bool {
        matches!(
            self,
            NodeKind::Column
                | NodeKind::Row
                | NodeKind::Stack
                | NodeKind::Grid { .. }
                | NodeKind::Card
                | NodeKind::Scroll
        )
    }
}

/// Chainable style properties collected by element methods.
#[derive(Clone, Debug, Default)]
pub struct NodeStyle {
    /// Spacing between children.
    pub gap: Option<f32>,
    /// Padding as `[top, right, bottom, left]`.
    pub padding: Option<[f32; 4]>,
    /// Outer margin.
    pub margin: Option<f32>,
    /// Fixed width.
    pub width: Option<f32>,
    /// Fixed height.
    pub height: Option<f32>,
    /// Minimum width.
    pub min_width: Option<f32>,
    /// Maximum width.
    pub max_width: Option<f32>,
    /// Minimum height.
    pub min_height: Option<f32>,
    /// Maximum height.
    pub max_height: Option<f32>,
    /// Flex grow factor.
    pub grow: Option<f32>,
    /// Stretch to the parent's width.
    pub fill_width: bool,
    /// Stretch to the parent's height.
    pub fill_height: bool,
    /// Background color specification.
    pub background: Option<String>,
    /// Foreground (text or icon) color specification.
    pub foreground: Option<String>,
    /// Corner radius.
    pub radius: Option<f32>,
    /// Border `(width, color)`.
    pub border: Option<(f32, Option<String>)>,
    /// Elevation shadow level.
    pub shadow: Option<String>,
    /// Layer opacity.
    pub opacity: Option<f32>,
    /// Cross-axis alignment of children.
    pub align_items: Option<String>,
    /// Alignment of this element inside its parent.
    pub align_self: Option<String>,
    /// Main-axis distribution of children.
    pub justify: Option<String>,
    /// Font size override.
    pub font_size: Option<f32>,
    /// Font weight override.
    pub weight: Option<String>,
    /// Text alignment.
    pub text_align: Option<String>,
    /// Semantic tone.
    pub tone: Option<String>,
    /// Button variant.
    pub variant: Option<String>,
    /// Disabled state.
    pub disabled: bool,
    /// Error state.
    pub error: bool,
    /// Masked input.
    pub mask: bool,
    /// Placeholder override.
    pub placeholder: Option<String>,
    /// Helper text.
    pub hint: Option<String>,
    /// Icon override.
    pub icon: Option<String>,
    /// Stable identifier used by tests and `ui.click`.
    pub id: Option<String>,
}

/// Callbacks attached to an element. All of them are Cantle closures.
#[derive(Clone, Debug, Default)]
pub struct Callbacks {
    /// Click handler.
    pub on_click: Option<Value>,
    /// Value-change handler.
    pub on_change: Option<Value>,
    /// Enter / submit handler.
    pub on_submit: Option<Value>,
    /// Selection handler; receives the index.
    pub on_select: Option<Value>,
    /// Dismiss handler.
    pub on_dismiss: Option<Value>,
}

impl Callbacks {
    /// True when no callback is attached.
    pub fn is_empty(&self) -> bool {
        self.on_click.is_none()
            && self.on_change.is_none()
            && self.on_submit.is_none()
            && self.on_select.is_none()
            && self.on_dismiss.is_none()
    }
}

#[derive(Clone, Debug)]
struct Node {
    owner: Handle,
    kind: NodeKind,
    style: NodeStyle,
    children: Vec<Handle>,
    callbacks: Callbacks,
}

/// A snapshot of one node, without callbacks, ready to be rendered.
#[derive(Clone, Debug)]
pub struct SceneNode {
    /// Widget kind with bound text already rendered.
    pub kind: NodeKind,
    /// Style properties.
    pub style: NodeStyle,
    /// Child handles in order.
    pub children: Vec<Handle>,
}

/// A complete, cloneable picture of an app: everything a renderer needs.
#[derive(Clone, Debug)]
pub struct SceneSnapshot {
    /// App handle.
    pub app: Handle,
    /// Canvas width in logical pixels.
    pub width: f32,
    /// Canvas height in logical pixels.
    pub height: f32,
    /// Theme specification (see [`parse_theme_spec`]).
    pub theme: String,
    /// Window title.
    pub title: String,
    /// Root element handle.
    pub root: Option<Handle>,
    /// Reachable nodes by handle.
    pub nodes: HashMap<Handle, SceneNode>,
    /// Signal values by handle.
    pub signals: HashMap<Handle, UiValue>,
}

#[derive(Clone, Debug)]
struct AppState {
    width: f32,
    height: f32,
    theme: String,
    title: String,
    root: Option<Handle>,
    /// Nodes reachable from the last mounted root (pruned when the tree changes).
    mounted: HashSet<Handle>,
    run_requested: bool,
    dirty: bool,
}

#[derive(Clone, Debug)]
struct SignalCell {
    owner: Handle,
    value: UiValue,
}

struct State {
    next_id: Handle,
    apps: HashMap<Handle, AppState>,
    signals: HashMap<Handle, SignalCell>,
    nodes: HashMap<Handle, Node>,
    last_app: Option<Handle>,
    last_run: Option<Handle>,
}

impl State {
    fn new() -> State {
        State {
            next_id: 1,
            apps: HashMap::new(),
            signals: HashMap::new(),
            nodes: HashMap::new(),
            last_app: None,
            last_run: None,
        }
    }

    fn alloc(&mut self) -> Handle {
        let id = self.next_id;
        self.next_id += 1;
        id
    }
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::new());
}

fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

/// Clears every app, signal and element. Mainly useful for tests.
pub fn reset() {
    with_state(|st| *st = State::new());
}

// ---------------------------------------------------------------------------
// Backend hook
// ---------------------------------------------------------------------------

/// Rendering functions installed by the host (the `cantle-ui-lang` bridge).
pub struct Backend {
    /// Renders a snapshot to a PNG file: `(snapshot, path, scale)`.
    pub render_png: fn(&SceneSnapshot, &str, f32) -> Result<(), String>,
    /// Renders a snapshot to an SVG file.
    pub render_svg: fn(&SceneSnapshot, &str) -> Result<(), String>,
    /// Renders a snapshot to a standalone HTML file.
    pub render_html: fn(&SceneSnapshot, &str) -> Result<(), String>,
}

static BACKEND: OnceLock<Backend> = OnceLock::new();

/// Installs the rendering backend. Returns `false` if one is already installed.
pub fn install_backend(backend: Backend) -> bool {
    BACKEND.set(backend).is_ok()
}

/// Returns the installed backend, if any.
pub fn backend() -> Option<&'static Backend> {
    BACKEND.get()
}

/// True when a rendering backend is installed.
pub fn has_backend() -> bool {
    BACKEND.get().is_some()
}

// ---------------------------------------------------------------------------
// Public host API
// ---------------------------------------------------------------------------

fn app_ref<'a>(st: &'a State, app: Handle) -> Result<&'a AppState, String> {
    st.apps.get(&app).ok_or_else(|| not_an_app(app))
}

fn app_mut<'a>(st: &'a mut State, app: Handle) -> Result<&'a mut AppState, String> {
    if st.apps.contains_key(&app) {
        st.apps.get_mut(&app).ok_or_else(|| not_an_app(app))
    } else {
        Err(not_an_app(app))
    }
}

fn not_an_app(handle: Handle) -> String {
    format!("{handle} is not a UI app handle; create one with `ui.app(800.0, 600.0)`")
}

/// True when `app` is a live app handle.
pub fn has_app(app: Handle) -> bool {
    with_state(|st| st.apps.contains_key(&app))
}

/// The most recently created app, if any.
pub fn last_app() -> Option<Handle> {
    with_state(|st| st.last_app)
}

/// Consumes the pending `ui.run(app)` request.
pub fn take_run_request() -> Option<Handle> {
    with_state(|st| st.last_run.take())
}

/// Width and height of an app.
pub fn app_size(app: Handle) -> Option<(f32, f32)> {
    with_state(|st| st.apps.get(&app).map(|a| (a.width, a.height)))
}

/// Theme specification of an app.
pub fn app_theme(app: Handle) -> Option<String> {
    with_state(|st| st.apps.get(&app).map(|a| a.theme.clone()))
}

/// Window title of an app.
pub fn app_title(app: Handle) -> Option<String> {
    with_state(|st| st.apps.get(&app).map(|a| a.title.clone()))
}

/// Whether `ui.run(app)` was requested for this app.
pub fn app_wants_window(app: Handle) -> bool {
    with_state(|st| st.apps.get(&app).map(|a| a.run_requested).unwrap_or(false))
}

/// Overrides the theme of an app from the host (CLI `--theme`).
pub fn host_set_theme(app: Handle, spec: &str) -> Result<(), String> {
    parse_theme_spec(spec)?;
    with_state(|st| {
        let a = app_mut(st, app)?;
        a.theme = spec.trim().to_string();
        Ok(())
    })
}

/// Overrides the size of an app from the host (CLI `--size`).
pub fn host_set_size(app: Handle, width: f32, height: f32) -> Result<(), String> {
    if !(width.is_finite() && height.is_finite()) || width <= 0.0 || height <= 0.0 {
        return Err(format!("invalid app size {width}x{height}; width and height must be positive"));
    }
    with_state(|st| {
        let a = app_mut(st, app)?;
        a.width = width;
        a.height = height;
        Ok(())
    })
}

/// Marks an app as needing a rebuild.
pub fn mark_dirty(app: Handle) {
    with_state(|st| {
        if let Some(a) = st.apps.get_mut(&app) {
            a.dirty = true;
        }
    });
}

/// Returns and clears the dirty flag of an app.
pub fn take_dirty(app: Handle) -> bool {
    with_state(|st| {
        st.apps
            .get_mut(&app)
            .map(|a| std::mem::take(&mut a.dirty))
            .unwrap_or(false)
    })
}

/// True when a root tree has been mounted.
pub fn has_root(app: Handle) -> bool {
    with_state(|st| st.apps.get(&app).map(|a| a.root.is_some()).unwrap_or(false))
}

/// The root element handle of an app.
pub fn root(app: Handle) -> Option<Handle> {
    with_state(|st| st.apps.get(&app).and_then(|a| a.root))
}

/// Dynamic type name of the value held by a signal.
pub fn signal_kind(app: Handle, sig: Handle) -> Option<&'static str> {
    with_state(|st| {
        st.signals
            .get(&sig)
            .filter(|c| c.owner == app)
            .map(|c| c.value.type_name())
    })
}

/// Current value of a signal.
pub fn signal_value(app: Handle, sig: Handle) -> Option<UiValue> {
    with_state(|st| {
        st.signals
            .get(&sig)
            .filter(|c| c.owner == app)
            .map(|c| c.value.clone())
    })
}

/// Updates a signal from the host (a widget edit). Marks the app dirty.
pub fn set_signal_from_host(app: Handle, sig: Handle, value: UiValue) -> Result<(), String> {
    with_state(|st| {
        let cell = st
            .signals
            .get_mut(&sig)
            .filter(|c| c.owner == app)
            .ok_or_else(|| not_a_signal(sig))?;
        if std::mem::discriminant(&cell.value) != std::mem::discriminant(&value) {
            return Err(format!(
                "signal holds {} but the widget produced {}",
                cell.value.type_name(),
                value.type_name()
            ));
        }
        cell.value = value;
        if let Some(a) = st.apps.get_mut(&app) {
            a.dirty = true;
        }
        Ok(())
    })
}

/// Callbacks attached to an element.
pub fn callbacks(app: Handle, node: Handle) -> Option<Callbacks> {
    with_state(|st| {
        st.nodes
            .get(&node)
            .filter(|n| n.owner == app)
            .map(|n| n.callbacks.clone())
    })
}

fn not_a_signal(handle: Handle) -> String {
    format!("{handle} is not a signal handle; create one with `ui.signal(app, initial_value)`")
}

/// Builds a snapshot of an app for rendering.
pub fn snapshot(app: Handle) -> Result<SceneSnapshot, String> {
    with_state(|st| {
        let a = app_ref(st, app)?;
        let root = a.root.ok_or_else(|| {
            "no UI tree has been mounted; call ui.mount(app, root) before rendering".to_string()
        })?;
        let mut nodes = HashMap::new();
        let mut stack = vec![root];
        let mut signals = HashMap::new();
        while let Some(h) = stack.pop() {
            if nodes.contains_key(&h) {
                continue;
            }
            let Some(n) = st.nodes.get(&h) else { continue };
            if n.owner != app {
                continue;
            }
            let mut kind = n.kind.clone();
            if let Some(sig) = kind.bound_signal() {
                if let Some(cell) = st.signals.get(&sig) {
                    signals.insert(sig, cell.value.clone());
                }
            }
            if let NodeKind::Text { text, bound: Some(sig), .. } = &mut kind {
                if let Some(cell) = st.signals.get(sig) {
                    *text = render_template(text, &cell.value);
                }
            }
            for c in &n.children {
                stack.push(*c);
            }
            nodes.insert(
                h,
                SceneNode { kind, style: n.style.clone(), children: n.children.clone() },
            );
        }
        for (h, cell) in &st.signals {
            if cell.owner == app {
                signals.entry(*h).or_insert_with(|| cell.value.clone());
            }
        }
        Ok(SceneSnapshot {
            app,
            width: a.width,
            height: a.height,
            theme: a.theme.clone(),
            title: a.title.clone(),
            root: Some(root),
            nodes,
            signals,
        })
    })
}

// ---------------------------------------------------------------------------
// Argument helpers
// ---------------------------------------------------------------------------

/// Builds a runtime error carrying `span`.
fn ui_err(message: impl Into<String>, span: Span) -> Signal {
    Signal::error(message, Some(span))
}

fn want_args(name: &str, args: &[Value], min: usize, max: usize, span: Span) -> Result<(), Signal> {
    if args.len() < min || args.len() > max {
        let expect = if min == max {
            format!("{min}")
        } else if max == usize::MAX {
            format!("at least {min}")
        } else {
            format!("{min} to {max}")
        };
        return Err(ui_err(
            format!("ui.{name} expects {expect} argument(s), got {}", args.len()),
            span,
        ));
    }
    Ok(())
}

fn as_f32(v: &Value, what: &str, span: Span) -> Result<f32, Signal> {
    match v.deref_ref() {
        Value::Int(i) => Ok(*i as f32),
        Value::Float(f) => Ok(*f as f32),
        other => Err(ui_err(
            format!("{what} must be a number, got {}", other.type_name()),
            span,
        )),
    }
}

fn as_i64(v: &Value, what: &str, span: Span) -> Result<i64, Signal> {
    match v.deref_ref() {
        Value::Int(i) => Ok(*i),
        Value::Float(f) if f.fract() == 0.0 => Ok(*f as i64),
        other => Err(ui_err(
            format!("{what} must be an integer, got {}", other.type_name()),
            span,
        )),
    }
}

fn as_str_arg(v: &Value, what: &str, span: Span) -> Result<String, Signal> {
    match v.deref_ref() {
        Value::Str(s) => Ok(s.to_string()),
        Value::Char(c) => Ok(c.to_string()),
        other => Err(ui_err(
            format!("{what} must be a string, got {}", other.type_name()),
            span,
        )),
    }
}

fn as_bool_arg(v: &Value, what: &str, span: Span) -> Result<bool, Signal> {
    match v.deref_ref() {
        Value::Bool(b) => Ok(*b),
        other => Err(ui_err(
            format!("{what} must be a Bool, got {}", other.type_name()),
            span,
        )),
    }
}

fn as_string_list(v: &Value, what: &str, span: Span) -> Result<Vec<String>, Signal> {
    match v.deref_ref() {
        Value::List(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items.iter() {
                match item.deref_ref() {
                    Value::Str(s) => out.push(s.to_string()),
                    other => {
                        return Err(ui_err(
                            format!("{what} must contain only strings, found {}", other.type_name()),
                            span,
                        ))
                    }
                }
            }
            Ok(out)
        }
        other => Err(ui_err(
            format!("{what} must be a list of strings, got {}", other.type_name()),
            span,
        )),
    }
}

fn as_number_list(v: &Value, what: &str, span: Span) -> Result<Vec<f32>, Signal> {
    match v.deref_ref() {
        Value::List(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items.iter() {
                out.push(as_f32(item, what, span)?);
            }
            Ok(out)
        }
        other => Err(ui_err(
            format!("{what} must be a list of numbers, got {}", other.type_name()),
            span,
        )),
    }
}

fn one_of(field: &str, value: &str, allowed: &[&str], span: Span) -> Result<String, Signal> {
    let norm = value.trim().to_ascii_lowercase().replace('-', "_");
    if allowed.contains(&norm.as_str()) {
        Ok(norm)
    } else {
        Err(ui_err(
            format!("unknown {field} `{value}`; expected one of: {}", allowed.join(", ")),
            span,
        ))
    }
}

const TONES: &[&str] = &["neutral", "accent", "success", "warning", "danger"];
const VARIANTS: &[&str] = &["primary", "secondary", "soft", "ghost", "danger"];
const ALIGNS: &[&str] = &["start", "center", "end", "stretch"];
const JUSTIFIES: &[&str] = &["start", "center", "end", "space_between"];
const TEXT_ALIGNS: &[&str] = &["left", "center", "right"];
const SHADOWS: &[&str] = &["xs", "sm", "md", "lg", "xl"];
const WEIGHTS: &[&str] = &["regular", "medium", "bold"];

fn check_icon(name: &str, span: Span) -> Result<String, Signal> {
    if ICONS.contains(&name) {
        Ok(name.to_string())
    } else {
        Err(ui_err(
            format!("unknown icon `{name}`; available icons: {}", ICONS.join(", ")),
            span,
        ))
    }
}

fn as_app(st: &State, v: &Value, fname: &str, span: Span) -> Result<Handle, Signal> {
    let h = as_i64(v, &format!("the first argument of `ui.{fname}` (an app handle)"), span)?;
    if st.apps.contains_key(&h) {
        Ok(h)
    } else {
        Err(ui_err(format!("ui.{fname}: {}", not_an_app(h)), span))
    }
}

fn as_elem(st: &State, app: Handle, v: &Value, what: &str, span: Span) -> Result<Handle, Signal> {
    let h = match v.deref_ref() {
        Value::Int(i) => *i,
        other => {
            return Err(ui_err(
                format!(
                    "{what} must be a UI element handle, got {}; create elements with ui.column(), ui.text(...), ui.button(...), ...",
                    other.type_name()
                ),
                span,
            ))
        }
    };
    match st.nodes.get(&h) {
        Some(n) if n.owner == app => Ok(h),
        Some(_) => Err(ui_err(
            format!(
                "{what}: element {h} belongs to a different app; elements can only be used with the app that created them"
            ),
            span,
        )),
        None => Err(ui_err(
            format!(
                "{what}: {h} is not a UI element handle; create elements with ui.column(), ui.text(...), ui.button(...), ..."
            ),
            span,
        )),
    }
}

fn as_sig(st: &State, app: Handle, v: &Value, what: &str, span: Span) -> Result<Handle, Signal> {
    let h = match v.deref_ref() {
        Value::Int(i) => *i,
        other => {
            return Err(ui_err(
                format!(
                    "{what} must be a signal handle, got {}; create one with ui.signal(app, initial_value)",
                    other.type_name()
                ),
                span,
            ))
        }
    };
    match st.signals.get(&h) {
        Some(c) if c.owner == app => Ok(h),
        Some(_) => Err(ui_err(
            format!("{what}: signal {h} belongs to a different app"),
            span,
        )),
        None => Err(ui_err(format!("{what}: {}", not_a_signal(h)), span)),
    }
}

/// Ensures a signal holds the expected type, with a helpful message.
fn expect_kind(st: &State, sig: Handle, kind: &str, widget: &str, span: Span) -> Result<(), Signal> {
    let cell = st.signals.get(&sig).expect("validated signal");
    let ok = match (kind, &cell.value) {
        ("String", UiValue::Str(_)) => true,
        ("Bool", UiValue::Bool(_)) => true,
        ("Float", UiValue::Float(_)) => true,
        ("Int", UiValue::Int(_)) => true,
        _ => false,
    };
    if ok {
        Ok(())
    } else {
        let hint = match kind {
            "String" => "ui.signal(app, \"\")",
            "Bool" => "ui.signal(app, false)",
            "Float" => "ui.signal(app, 0.0)",
            _ => "ui.signal(app, 0)",
        };
        Err(ui_err(
            format!(
                "ui.{widget} needs a {kind} signal, but this one holds {}; create it with {hint}",
                cell.value.type_name()
            ),
            span,
        ))
    }
}

fn is_callable(v: &Value) -> bool {
    matches!(v.deref_ref(), Value::Closure(_) | Value::Fn(_) | Value::Builtin(_))
}

fn as_callback(v: &Value, what: &str, span: Span) -> Result<Value, Signal> {
    if is_callable(v) {
        Ok(v.clone())
    } else {
        Err(ui_err(
            format!("{what} expects a function, got {}", v.type_name()),
            span,
        ))
    }
}

// ---------------------------------------------------------------------------
// Node creation
// ---------------------------------------------------------------------------

fn new_node(st: &mut State, app: Handle, kind: NodeKind) -> Handle {
    let id = st.alloc();
    st.nodes.insert(
        id,
        Node {
            owner: app,
            kind,
            style: NodeStyle::default(),
            children: Vec::new(),
            callbacks: Callbacks::default(),
        },
    );
    id
}

/// Collects every node reachable from `root` within `app`.
fn reachable(st: &State, app: Handle, root: Handle) -> HashSet<Handle> {
    let mut seen = HashSet::new();
    let mut stack = vec![root];
    while let Some(h) = stack.pop() {
        if !seen.insert(h) {
            continue;
        }
        if let Some(n) = st.nodes.get(&h) {
            if n.owner == app {
                for c in &n.children {
                    stack.push(*c);
                }
            }
        }
    }
    seen
}

/// True when `ancestor` can be reached from `start` by walking children.
fn contains_descendant(st: &State, start: Handle, ancestor: Handle) -> bool {
    let mut seen = HashSet::new();
    let mut stack = vec![start];
    while let Some(h) = stack.pop() {
        if h == ancestor {
            return true;
        }
        if !seen.insert(h) {
            continue;
        }
        if let Some(n) = st.nodes.get(&h) {
            for c in &n.children {
                stack.push(*c);
            }
        }
    }
    false
}

fn mount_root(st: &mut State, app: Handle, root: Handle) -> Result<(), String> {
    let new_reach = reachable(st, app, root);
    // Prune nodes that belonged to the previous mounted tree and are gone now.
    let stale: Vec<Handle> = app_ref(st, app)?
        .mounted
        .difference(&new_reach)
        .copied()
        .collect();
    for h in stale {
        st.nodes.remove(&h);
    }
    // Duplicate ids would make ui.click ambiguous.
    let mut ids: HashMap<&str, Handle> = HashMap::new();
    let mut sorted: Vec<Handle> = new_reach.iter().copied().collect();
    sorted.sort_unstable();
    for h in sorted {
        if let Some(id) = st.nodes.get(&h).and_then(|n| n.style.id.as_deref()) {
            if let Some(prev) = ids.insert(id, h) {
                return Err(format!(
                    "duplicate element id `{id}` (elements {prev} and {h}); ids must be unique within an app"
                ));
            }
        }
    }
    let a = app_mut(st, app)?;
    a.root = Some(root);
    a.mounted = new_reach;
    a.dirty = true;
    Ok(())
}

/// Finds a node by its `.id(...)` within the app's mounted tree.
fn find_by_id(st: &State, app: Handle, id: &str) -> Option<Handle> {
    let a = st.apps.get(&app)?;
    a.root?;
    let mut found: Vec<Handle> = a
        .mounted
        .iter()
        .copied()
        .filter(|h| {
            st.nodes
                .get(h)
                .map(|n| n.style.id.as_deref() == Some(id))
                .unwrap_or(false)
        })
        .collect();
    found.sort_unstable();
    found.first().copied()
}

/// Finds the mounted element handle with the given `.id(...)` (used by tests
/// and the window bridge to click elements by id).
pub fn node_by_id(app: Handle, id: &str) -> Option<Handle> {
    with_state(|st| find_by_id(st, app, id))
}

// ---------------------------------------------------------------------------
// Callback firing (shared by builtins and the UI bridge)
// ---------------------------------------------------------------------------

fn take_callback(app: Handle, node: Handle, pick: fn(&Callbacks) -> Option<&Value>) -> Option<Value> {
    with_state(|st| {
        let n = st.nodes.get(&node)?;
        if n.owner != app {
            return None;
        }
        pick(&n.callbacks).cloned()
    })
}

fn toggle_bool_signal(st: &mut State, app: Handle, sig: Handle) -> Option<bool> {
    let cell = st.signals.get_mut(&sig)?;
    if cell.owner != app {
        return None;
    }
    if let UiValue::Bool(b) = &mut cell.value {
        *b = !*b;
        let v = *b;
        if let Some(a) = st.apps.get_mut(&app) {
            a.dirty = true;
        }
        Some(v)
    } else {
        None
    }
}

fn set_signal_in_state(st: &mut State, app: Handle, sig: Handle, value: UiValue) -> bool {
    let Some(cell) = st.signals.get_mut(&sig) else { return false };
    if cell.owner != app {
        return false;
    }
    let changed = cell.value != value;
    cell.value = value;
    if changed {
        if let Some(a) = st.apps.get_mut(&app) {
            a.dirty = true;
        }
    }
    changed
}

/// Fires the click handler of a node. Checkboxes and switches also flip their
/// bound signal and fire their change handler first, mirroring what the real
/// widgets do.
pub fn fire_click(interp: &mut Interpreter, app: Handle, node: Handle) -> Result<(), Signal> {
    let kind = with_state(|st| {
        st.nodes.get(&node).filter(|n| n.owner == app).map(|n| n.kind.clone())
    });
    let Some(kind) = kind else { return Ok(()) };
    mark_dirty(app);
    match &kind {
        NodeKind::Checkbox { signal, .. } | NodeKind::Switch { signal, .. } => {
            with_state(|st| {
                toggle_bool_signal(st, app, *signal);
            });
            fire_change(interp, app, node)?;
        }
        _ => {}
    }
    fire_click_callback(interp, app, node)
}

/// Fires only the `on_click` handler of a node.
pub fn fire_click_callback(interp: &mut Interpreter, app: Handle, node: Handle) -> Result<(), Signal> {
    if let Some(cb) = take_callback(app, node, |c| c.on_click.as_ref()) {
        interp.call_value(&cb, Vec::new())?;
    }
    Ok(())
}

/// Fires the change handler of a node after its value was already updated.
pub fn fire_change(interp: &mut Interpreter, app: Handle, node: Handle) -> Result<(), Signal> {
    mark_dirty(app);
    if let Some(cb) = take_callback(app, node, |c| c.on_change.as_ref()) {
        interp.call_value(&cb, Vec::new())?;
    }
    Ok(())
}

/// Fires the submit (Enter) handler of a node.
pub fn fire_submit(interp: &mut Interpreter, app: Handle, node: Handle) -> Result<(), Signal> {
    if let Some(cb) = take_callback(app, node, |c| c.on_submit.as_ref()) {
        interp.call_value(&cb, Vec::new())?;
    }
    Ok(())
}

/// Fires the selection handler of a node with the chosen index.
pub fn fire_select(interp: &mut Interpreter, app: Handle, node: Handle, index: usize) -> Result<(), Signal> {
    mark_dirty(app);
    if let Some(cb) = take_callback(app, node, |c| c.on_select.as_ref()) {
        interp.call_value(&cb, vec![Value::Int(index as i64)])?;
    }
    Ok(())
}

/// Fires the dismiss handler of a node.
pub fn fire_dismiss(interp: &mut Interpreter, app: Handle, node: Handle) -> Result<(), Signal> {
    mark_dirty(app);
    if let Some(cb) = take_callback(app, node, |c| c.on_dismiss.as_ref()) {
        interp.call_value(&cb, Vec::new())?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Built-in dispatch
// ---------------------------------------------------------------------------

/// Calls a `std.ui.*` built-in.
pub fn call(interp: &mut Interpreter, name: &str, args: &[Value], span: Span) -> Result<Value, Signal> {
    let short = name.strip_prefix("std.ui.").unwrap_or(name);
    match short {
        "app" => bi_app(args, span),
        "theme" => bi_theme(args, span),
        "window_title" => bi_window_title(args, span),
        "size" => bi_size(args, span),
        "mount" | "update" => bi_mount(args, span),
        "run" => bi_run(args, span),
        "screenshot" => bi_screenshot(args, span),
        "export_svg" => bi_export(args, span, ExportKind::Svg),
        "export_html" => bi_export(args, span, ExportKind::Html),
        "outline" => bi_outline(args, span),
        "signal" => bi_signal(args, span),
        "get" => bi_get(args, span),
        "set" => bi_set(args, span),
        "add" => bi_add(args, span),
        "toggle" => bi_toggle(args, span),
        "column" | "row" | "stack" | "card" | "spacer" | "divider" | "vdivider" | "scroll" => {
            bi_container(short, args, span)
        }
        "grid" => bi_grid(args, span),
        "text" | "heading" | "title" | "display" | "subheading" | "label" | "caption" | "overline" => {
            bi_text(short, args, span)
        }
        "bound" => bi_bound(args, span),
        "button" => bi_button(args, span),
        "icon_button" => bi_icon_button(args, span),
        "text_input" | "text_area" => bi_text_input(short, args, span),
        "checkbox" | "switch" => bi_check(short, args, span),
        "slider" => bi_slider(args, span),
        "dropdown" => bi_choice(short, args, span),
        "tabs" | "segmented" => bi_choice(short, args, span),
        "progress" => bi_progress(args, span),
        "badge" => bi_badge(args, span),
        "alert" => bi_alert(args, span),
        "avatar" => bi_avatar(args, span),
        "image" => bi_image(args, span),
        "icon" => bi_icon(args, span),
        "spinner" => bi_spinner(args, span),
        "sparkline" => bi_sparkline(args, span),
        "click" => bi_click(interp, args, span),
        "select" => bi_select(interp, args, span),
        "set_text" => bi_set_text(interp, args, span),
        "submit" => bi_submit(interp, args, span),
        _ => Err(ui_err(
            format!("`std.ui.{short}` is not part of the UI library; run `cantle ui --help` or see docs/UI-LANGUAGE.md for the list of ui functions"),
            span,
        )),
    }
}

fn check_dim(w: f32, h: f32, what: &str, span: Span) -> Result<(f32, f32), Signal> {
    if !(w.is_finite() && h.is_finite()) || w <= 0.0 || h <= 0.0 {
        return Err(ui_err(
            format!("{what} must be positive numbers, got {w} x {h}"),
            span,
        ));
    }
    Ok((w, h))
}

fn bi_app(args: &[Value], span: Span) -> Result<Value, Signal> {
    want_args("app", args, 0, 2, span)?;
    let w = if args.is_empty() { 800.0 } else { as_f32(&args[0], "ui.app width", span)? };
    let h = if args.len() < 2 { 600.0 } else { as_f32(&args[1], "ui.app height", span)? };
    let (w, h) = check_dim(w, h, "ui.app width and height", span)?;
    let app = with_state(|st| {
        let id = st.alloc();
        st.apps.insert(
            id,
            AppState {
                width: w,
                height: h,
                theme: "light".to_string(),
                title: String::new(),
                root: None,
                mounted: HashSet::new(),
                run_requested: false,
                dirty: true,
            },
        );
        st.last_app = Some(id);
        id
    });
    Ok(Value::Int(app))
}

fn bi_theme(args: &[Value], span: Span) -> Result<Value, Signal> {
    want_args("theme", args, 2, 2, span)?;
    let spec = as_str_arg(&args[1], "ui.theme spec", span)?;
    if let Err(e) = parse_theme_spec(&spec) {
        return Err(ui_err(format!("ui.theme: {e}"), span));
    }
    let app = with_state(|st| {
        let app = as_app(st, &args[0], "theme", span)?;
        if let Some(a) = st.apps.get_mut(&app) {
            a.theme = spec.trim().to_string();
            a.dirty = true;
        }
        Ok::<Handle, Signal>(app)
    })?;
    Ok(Value::Int(app))
}

fn bi_window_title(args: &[Value], span: Span) -> Result<Value, Signal> {
    want_args("window_title", args, 2, 2, span)?;
    let title = as_str_arg(&args[1], "ui.window_title text", span)?;
    let app = with_state(|st| {
        let app = as_app(st, &args[0], "window_title", span)?;
        if let Some(a) = st.apps.get_mut(&app) {
            a.title = title;
        }
        Ok::<Handle, Signal>(app)
    })?;
    Ok(Value::Int(app))
}

fn bi_size(args: &[Value], span: Span) -> Result<Value, Signal> {
    want_args("size", args, 3, 3, span)?;
    let w = as_f32(&args[1], "ui.size width", span)?;
    let h = as_f32(&args[2], "ui.size height", span)?;
    let (w, h) = check_dim(w, h, "ui.size width and height", span)?;
    let app = with_state(|st| {
        let app = as_app(st, &args[0], "size", span)?;
        if let Some(a) = st.apps.get_mut(&app) {
            a.width = w;
            a.height = h;
            a.dirty = true;
        }
        Ok::<Handle, Signal>(app)
    })?;
    Ok(Value::Int(app))
}

fn bi_mount(args: &[Value], span: Span) -> Result<Value, Signal> {
    want_args("mount", args, 2, 2, span)?;
    with_state(|st| {
        let app = as_app(st, &args[0], "mount", span)?;
        let root = as_elem(st, app, &args[1], "ui.mount root", span)?;
        if let Err(e) = mount_root(st, app, root) {
            return Err(ui_err(format!("ui.mount: {e}"), span));
        }
        Ok(Value::Int(app))
    })
}

fn bi_run(args: &[Value], span: Span) -> Result<Value, Signal> {
    want_args("run", args, 1, 1, span)?;
    let app = with_state(|st| {
        let app = as_app(st, &args[0], "run", span)?;
        if let Some(a) = st.apps.get_mut(&app) {
            a.run_requested = true;
        }
        st.last_run = Some(app);
        Ok::<Handle, Signal>(app)
    })?;
    if !has_backend() {
        eprintln!(
            "note: ui.run({app}) asks for an interactive window, which `cantle run` does not provide; run this program with `cantle ui run <file>`"
        );
    }
    Ok(Value::Unit)
}

fn bi_screenshot(args: &[Value], span: Span) -> Result<Value, Signal> {
    want_args("screenshot", args, 2, 3, span)?;
    let app = with_state(|st| as_app(st, &args[0], "screenshot", span))?;
    let path = as_str_arg(&args[1], "ui.screenshot path", span)?;
    let scale = if args.len() >= 3 {
        let s = as_f32(&args[2], "ui.screenshot scale", span)?;
        if !(s.is_finite() && s > 0.0 && s <= 8.0) {
            return Err(ui_err(
                format!("ui.screenshot scale must be between 0.1 and 8, got {s}"),
                span,
            ));
        }
        s
    } else {
        1.0
    };
    render_with_backend(app, &path, "screenshot", span, |b, snap| (b.render_png)(snap, &path, scale))
}

enum ExportKind {
    Svg,
    Html,
}

fn bi_export(args: &[Value], span: Span, kind: ExportKind) -> Result<Value, Signal> {
    let name = match kind {
        ExportKind::Svg => "export_svg",
        ExportKind::Html => "export_html",
    };
    want_args(name, args, 2, 2, span)?;
    let app = with_state(|st| as_app(st, &args[0], name, span))?;
    let path = as_str_arg(&args[1], &format!("ui.{name} path"), span)?;
    render_with_backend(app, &path, name, span, |b, snap| match kind {
        ExportKind::Svg => (b.render_svg)(snap, &path),
        ExportKind::Html => (b.render_html)(snap, &path),
    })
}

fn render_with_backend(
    app: Handle,
    path: &str,
    what: &str,
    span: Span,
    f: impl FnOnce(&'static Backend, &SceneSnapshot) -> Result<(), String>,
) -> Result<Value, Signal> {
    let Some(backend) = backend() else {
        return Err(ui_err(
            format!(
                "ui.{what} needs the Cantle UI renderer, which is not available in this host; run the program with `cantle ui run <file> --screenshot {path}`"
            ),
            span,
        ));
    };
    let snap = snapshot(app).map_err(|e| ui_err(format!("ui.{what}: {e}"), span))?;
    if let Some(parent) = std::path::Path::new(path).parent() {
        if !parent.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(parent);
        }
    }
    f(backend, &snap).map_err(|e| ui_err(format!("ui.{what}: {e}"), span))?;
    Ok(Value::Unit)
}

fn bi_outline(args: &[Value], span: Span) -> Result<Value, Signal> {
    want_args("outline", args, 1, 1, span)?;
    let app = with_state(|st| as_app(st, &args[0], "outline", span))?;
    let snap = snapshot(app).map_err(|e| ui_err(format!("ui.outline: {e}"), span))?;
    let mut out = String::new();
    out.push_str(&format!(
        "app {} ({}x{}, theme {}){}\n",
        snap.app,
        format_number(snap.width as f64),
        format_number(snap.height as f64),
        snap.theme,
        if snap.title.is_empty() { String::new() } else { format!(", title \"{}\"", snap.title) }
    ));
    if let Some(root) = snap.root {
        outline_node(&snap, root, 0, &mut out);
    }
    Ok(Value::string(out))
}

fn outline_node(snap: &SceneSnapshot, h: Handle, depth: usize, out: &mut String) {
    let Some(n) = snap.nodes.get(&h) else { return };
    for _ in 0..depth {
        out.push_str("  ");
    }
    out.push_str(n.kind.widget_name());
    match &n.kind {
        NodeKind::Text { text, .. } => {
            out.push_str(&format!(" \"{}\"", text.replace('\n', "\\n")));
        }
        NodeKind::Button { label } => out.push_str(&format!(" \"{label}\"")),
        NodeKind::Badge { label } => out.push_str(&format!(" \"{label}\"")),
        NodeKind::Alert { title } => out.push_str(&format!(" \"{title}\"")),
        NodeKind::TextInput { signal, .. }
        | NodeKind::Checkbox { signal, .. }
        | NodeKind::Switch { signal, .. }
        | NodeKind::Slider { signal, .. }
        | NodeKind::Dropdown { signal, .. }
        | NodeKind::Tabs { signal, .. }
        | NodeKind::Segmented { signal, .. } => {
            let v = snap
                .signals
                .get(signal)
                .map(|v| match v {
                    UiValue::Str(s) => format!("\"{}\"", s.replace('\n', "\\n")),
                    other => other.to_display(),
                })
                .unwrap_or_else(|| "?".to_string());
            out.push_str(&format!(" = {v}"));
        }
        _ => {}
    }
    if let Some(id) = &n.style.id {
        out.push_str(&format!(" #{id}"));
    }
    out.push('\n');
    for c in &n.children {
        outline_node(snap, *c, depth + 1, out);
    }
}

fn bi_signal(args: &[Value], span: Span) -> Result<Value, Signal> {
    want_args("signal", args, 2, 2, span)?;
    let value = UiValue::from_value(&args[1]).map_err(|e| ui_err(format!("ui.signal: {e}"), span))?;
    let sig = with_state(|st| {
        let app = as_app(st, &args[0], "signal", span)?;
        let id = st.alloc();
        st.signals.insert(id, SignalCell { owner: app, value });
        Ok::<Handle, Signal>(id)
    })?;
    Ok(Value::Int(sig))
}

fn bi_get(args: &[Value], span: Span) -> Result<Value, Signal> {
    want_args("get", args, 2, 2, span)?;
    with_state(|st| {
        let app = as_app(st, &args[0], "get", span)?;
        let sig = as_sig(st, app, &args[1], "ui.get", span)?;
        Ok(st.signals.get(&sig).expect("validated").value.to_value())
    })
}

fn bi_set(args: &[Value], span: Span) -> Result<Value, Signal> {
    want_args("set", args, 3, 3, span)?;
    let value = UiValue::from_value(&args[2]).map_err(|e| ui_err(format!("ui.set: {e}"), span))?;
    with_state(|st| {
        let app = as_app(st, &args[0], "set", span)?;
        let sig = as_sig(st, app, &args[1], "ui.set", span)?;
        let current = &st.signals.get(&sig).expect("validated").value;
        if std::mem::discriminant(current) != std::mem::discriminant(&value) {
            return Err(ui_err(
                format!(
                    "ui.set: signal holds {}, but the new value is {}; use a matching value or create a signal of that type",
                    current.type_name(),
                    value.type_name()
                ),
                span,
            ));
        }
        set_signal_in_state(st, app, sig, value);
        Ok(Value::Unit)
    })
}

fn bi_add(args: &[Value], span: Span) -> Result<Value, Signal> {
    want_args("add", args, 3, 3, span)?;
    with_state(|st| {
        let app = as_app(st, &args[0], "add", span)?;
        let sig = as_sig(st, app, &args[1], "ui.add", span)?;
        let delta = &args[2];
        let current = st.signals.get(&sig).expect("validated").value.clone();
        let next = match (&current, delta.deref_ref()) {
            (UiValue::Int(i), Value::Int(d)) => UiValue::Int(i.wrapping_add(*d)),
            (UiValue::Float(f), Value::Float(d)) => UiValue::Float(f + d),
            (UiValue::Float(f), Value::Int(d)) => UiValue::Float(f + *d as f64),
            _ => {
                return Err(ui_err(
                    format!(
                        "ui.add needs a numeric signal (Int or Float) and a numeric delta; got {} signal and {}",
                        current.type_name(),
                        delta.type_name()
                    ),
                    span,
                ))
            }
        };
        set_signal_in_state(st, app, sig, next);
        Ok(Value::Unit)
    })
}

fn bi_toggle(args: &[Value], span: Span) -> Result<Value, Signal> {
    want_args("toggle", args, 2, 2, span)?;
    with_state(|st| {
        let app = as_app(st, &args[0], "toggle", span)?;
        let sig = as_sig(st, app, &args[1], "ui.toggle", span)?;
        if toggle_bool_signal(st, app, sig).is_none() {
            let kind = st.signals.get(&sig).expect("validated").value.type_name();
            return Err(ui_err(
                format!("ui.toggle needs a Bool signal, but this one holds {kind}"),
                span,
            ));
        }
        Ok(Value::Unit)
    })
}

fn bi_container(short: &str, args: &[Value], span: Span) -> Result<Value, Signal> {
    want_args(short, args, 0, 0, span)?;
    let app = with_state(|st| st.last_app.ok_or(()));
    let app = match app {
        Ok(a) => a,
        Err(()) => {
            return Err(ui_err(
                format!("ui.{short} needs an app: create one with `ui.app(800.0, 600.0)` first"),
                span,
            ))
        }
    };
    let kind = match short {
        "column" => NodeKind::Column,
        "row" => NodeKind::Row,
        "stack" => NodeKind::Stack,
        "card" => NodeKind::Card,
        "spacer" => NodeKind::Spacer,
        "divider" => NodeKind::Divider { vertical: false },
        "vdivider" => NodeKind::Divider { vertical: true },
        _ => NodeKind::Scroll,
    };
    let id = with_state(|st| new_node(st, app, kind));
    Ok(Value::Int(id))
}

fn bi_grid(args: &[Value], span: Span) -> Result<Value, Signal> {
    want_args("grid", args, 1, 2, span)?;
    let columns = as_i64(&args[0], "ui.grid columns", span)?;
    if columns < 1 || columns > 24 {
        return Err(ui_err(
            format!("ui.grid columns must be between 1 and 24, got {columns}"),
            span,
        ));
    }
    let gap = if args.len() >= 2 { Some(as_f32(&args[1], "ui.grid gap", span)?) } else { None };
    let app = with_state(|st| {
        st.last_app.ok_or_else(|| {
            ui_err("ui.grid needs an app: create one with `ui.app(800.0, 600.0)` first", span)
        })
    })?;
    let id = with_state(|st| {
        let id = new_node(st, app, NodeKind::Grid { columns: columns as usize });
        if let Some(g) = gap {
            if let Some(n) = st.nodes.get_mut(&id) {
                n.style.gap = Some(g);
            }
        }
        id
    });
    Ok(Value::Int(id))
}

fn text_style_for(short: &str) -> &'static str {
    match short {
        "display" => "display",
        "title" => "title",
        "heading" => "heading",
        "subheading" => "subheading",
        "label" => "label",
        "caption" => "caption",
        "overline" => "overline",
        _ => "body",
    }
}

fn bi_text(short: &str, args: &[Value], span: Span) -> Result<Value, Signal> {
    want_args(short, args, 1, 1, span)?;
    let text = as_str_arg(&args[0], &format!("ui.{short} text"), span)?;
    let app = with_state(|st| {
        st.last_app.ok_or_else(|| {
            ui_err(
                format!("ui.{short} needs an app: create one with `ui.app(800.0, 600.0)` first"),
                span,
            )
        })
    })?;
    let id = with_state(|st| {
        new_node(
            st,
            app,
            NodeKind::Text { text, style: text_style_for(short).to_string(), bound: None },
        )
    });
    Ok(Value::Int(id))
}

fn bi_bound(args: &[Value], span: Span) -> Result<Value, Signal> {
    want_args("bound", args, 3, 3, span)?;
    let template = as_str_arg(&args[2], "ui.bound template", span)?;
    let id = with_state(|st| {
        let app = as_app(st, &args[0], "bound", span)?;
        let sig = as_sig(st, app, &args[1], "ui.bound", span)?;
        Ok::<Handle, Signal>(new_node(
            st,
            app,
            NodeKind::Text { text: template, style: "body".to_string(), bound: Some(sig) },
        ))
    })?;
    Ok(Value::Int(id))
}

fn bi_button(args: &[Value], span: Span) -> Result<Value, Signal> {
    want_args("button", args, 1, 1, span)?;
    let label = as_str_arg(&args[0], "ui.button label", span)?;
    let app = with_state(|st| {
        st.last_app.ok_or_else(|| {
            ui_err("ui.button needs an app: create one with `ui.app(800.0, 600.0)` first", span)
        })
    })?;
    let id = with_state(|st| new_node(st, app, NodeKind::Button { label }));
    Ok(Value::Int(id))
}

fn bi_icon_button(args: &[Value], span: Span) -> Result<Value, Signal> {
    want_args("icon_button", args, 2, 2, span)?;
    let icon = as_str_arg(&args[0], "ui.icon_button icon name", span)?;
    let icon = check_icon(&icon, span)?;
    let label = as_str_arg(&args[1], "ui.icon_button label", span)?;
    let app = with_state(|st| {
        st.last_app.ok_or_else(|| {
            ui_err("ui.icon_button needs an app: create one with `ui.app(800.0, 600.0)` first", span)
        })
    })?;
    let id = with_state(|st| new_node(st, app, NodeKind::IconButton { icon, label }));
    Ok(Value::Int(id))
}

fn bi_text_input(short: &str, args: &[Value], span: Span) -> Result<Value, Signal> {
    want_args(short, args, 1, 2, span)?;
    let (app, sig) = with_state(|st| {
        let (app, sig) = as_sig_any(st, &args[0], &format!("ui.{short}"), span)?;
        expect_kind(st, sig, "String", short, span)?;
        Ok::<(Handle, Handle), Signal>((app, sig))
    })?;
    let mut placeholder = String::new();
    let mut rows = 0usize;
    if short == "text_input" {
        if args.len() >= 2 {
            placeholder = as_str_arg(&args[1], "ui.text_input placeholder", span)?;
        }
    } else if args.len() >= 2 {
        let r = as_i64(&args[1], "ui.text_area rows", span)?;
        if r < 1 || r > 40 {
            return Err(ui_err(
                format!("ui.text_area rows must be between 1 and 40, got {r}"),
                span,
            ));
        }
        rows = r as usize;
    }
    let id = with_state(|st| new_node(st, app, NodeKind::TextInput { signal: sig, placeholder, rows }));
    Ok(Value::Int(id))
}

fn as_sig_any(st: &State, v: &Value, what: &str, span: Span) -> Result<(Handle, Handle), Signal> {
    let h = match v.deref_ref() {
        Value::Int(i) => *i,
        other => {
            return Err(ui_err(
                format!(
                    "{what} expects a signal handle, got {}; create one with ui.signal(app, initial_value)",
                    other.type_name()
                ),
                span,
            ))
        }
    };
    match st.signals.get(&h) {
        Some(c) => Ok((c.owner, h)),
        None => Err(ui_err(format!("{what}: {}", not_a_signal(h)), span)),
    }
}

fn bi_check(short: &str, args: &[Value], span: Span) -> Result<Value, Signal> {
    want_args(short, args, 2, 2, span)?;
    let label = as_str_arg(&args[1], &format!("ui.{short} label"), span)?;
    let (app, sig) = with_state(|st| {
        let (app, sig) = as_sig_any(st, &args[0], &format!("ui.{short}"), span)?;
        expect_kind(st, sig, "Bool", short, span)?;
        Ok::<(Handle, Handle), Signal>((app, sig))
    })?;
    let kind = if short == "checkbox" {
        NodeKind::Checkbox { signal: sig, label }
    } else {
        NodeKind::Switch { signal: sig, label }
    };
    let id = with_state(|st| new_node(st, app, kind));
    Ok(Value::Int(id))
}

fn bi_slider(args: &[Value], span: Span) -> Result<Value, Signal> {
    want_args("slider", args, 3, 4, span)?;
    let min = as_f32(&args[1], "ui.slider min", span)?;
    let max = as_f32(&args[2], "ui.slider max", span)?;
    if !(min.is_finite() && max.is_finite()) || max <= min {
        return Err(ui_err(
            format!("ui.slider needs a max greater than min, got min {min} and max {max}"),
            span,
        ));
    }
    let step = if args.len() >= 4 { as_f32(&args[3], "ui.slider step", span)? } else { 0.0 };
    if !(step.is_finite() && step >= 0.0) {
        return Err(ui_err(
            format!("ui.slider step must be zero (continuous) or a positive number, got {step}"),
            span,
        ));
    }
    let (app, sig) = with_state(|st| {
        let (app, sig) = as_sig_any(st, &args[0], "ui.slider", span)?;
        expect_kind(st, sig, "Float", "slider", span)?;
        Ok::<(Handle, Handle), Signal>((app, sig))
    })?;
    let id = with_state(|st| new_node(st, app, NodeKind::Slider { signal: sig, min, max, step }));
    Ok(Value::Int(id))
}

fn bi_choice(short: &str, args: &[Value], span: Span) -> Result<Value, Signal> {
    want_args(short, args, 2, 2, span)?;
    let items = as_string_list(&args[1], &format!("ui.{short} options"), span)?;
    if items.is_empty() {
        return Err(ui_err(
            format!("ui.{short} needs at least one option, got an empty list"),
            span,
        ));
    }
    let (app, sig) = with_state(|st| {
        let (app, sig) = as_sig_any(st, &args[0], &format!("ui.{short}"), span)?;
        expect_kind(st, sig, "Int", short, span)?;
        Ok::<(Handle, Handle), Signal>((app, sig))
    })?;
    let kind = match short {
        "dropdown" => NodeKind::Dropdown { signal: sig, options: items },
        "tabs" => NodeKind::Tabs { signal: sig, labels: items },
        _ => NodeKind::Segmented { signal: sig, labels: items },
    };
    let id = with_state(|st| new_node(st, app, kind));
    Ok(Value::Int(id))
}

fn bi_progress(args: &[Value], span: Span) -> Result<Value, Signal> {
    want_args("progress", args, 1, 1, span)?;
    let v = as_f32(&args[0], "ui.progress value", span)?;
    if !v.is_finite() || !(0.0..=1.0).contains(&v) {
        return Err(ui_err(
            format!(
                "ui.progress takes a fraction between 0.0 and 1.0, got {v}; for a percentage pass {v}/100.0"
            ),
            span,
        ));
    }
    let app = with_state(|st| default_app(st, span, "progress"))?;
    let id = with_state(|st| new_node(st, app, NodeKind::Progress { value: v }));
    Ok(Value::Int(id))
}

fn bi_badge(args: &[Value], span: Span) -> Result<Value, Signal> {
    want_args("badge", args, 1, 2, span)?;
    let label = as_str_arg(&args[0], "ui.badge label", span)?;
    let tone = if args.len() >= 2 {
        one_of("tone", &as_str_arg(&args[1], "ui.badge tone", span)?, TONES, span)?
    } else {
        "neutral".to_string()
    };
    let app = with_state(|st| default_app(st, span, "badge"))?;
    let id = with_state(|st| {
        let id = new_node(st, app, NodeKind::Badge { label });
        if let Some(n) = st.nodes.get_mut(&id) {
            n.style.tone = Some(tone);
        }
        id
    });
    Ok(Value::Int(id))
}

fn bi_alert(args: &[Value], span: Span) -> Result<Value, Signal> {
    want_args("alert", args, 1, 1, span)?;
    let title = as_str_arg(&args[0], "ui.alert title", span)?;
    let app = with_state(|st| default_app(st, span, "alert"))?;
    let id = with_state(|st| new_node(st, app, NodeKind::Alert { title }));
    Ok(Value::Int(id))
}

fn bi_avatar(args: &[Value], span: Span) -> Result<Value, Signal> {
    want_args("avatar", args, 1, 2, span)?;
    let initials = as_str_arg(&args[0], "ui.avatar initials", span)?;
    let size = if args.len() >= 2 { as_f32(&args[1], "ui.avatar size", span)? } else { 40.0 };
    if !(size.is_finite() && size > 0.0) {
        return Err(ui_err(format!("ui.avatar size must be positive, got {size}"), span));
    }
    let app = with_state(|st| default_app(st, span, "avatar"))?;
    let id = with_state(|st| new_node(st, app, NodeKind::Avatar { initials, size }));
    Ok(Value::Int(id))
}

fn bi_image(args: &[Value], span: Span) -> Result<Value, Signal> {
    want_args("image", args, 2, 3, span)?;
    let w = as_f32(&args[0], "ui.image width", span)?;
    let h = as_f32(&args[1], "ui.image height", span)?;
    let (w, h) = check_dim(w, h, "ui.image width and height", span)?;
    let label = if args.len() >= 3 { as_str_arg(&args[2], "ui.image label", span)? } else { String::new() };
    let app = with_state(|st| default_app(st, span, "image"))?;
    let id = with_state(|st| new_node(st, app, NodeKind::Image { width: w, height: h, label }));
    Ok(Value::Int(id))
}

fn bi_icon(args: &[Value], span: Span) -> Result<Value, Signal> {
    want_args("icon", args, 1, 2, span)?;
    let name = as_str_arg(&args[0], "ui.icon name", span)?;
    let name = check_icon(&name, span)?;
    let size = if args.len() >= 2 { as_f32(&args[1], "ui.icon size", span)? } else { 18.0 };
    if !(size.is_finite() && size > 0.0) {
        return Err(ui_err(format!("ui.icon size must be positive, got {size}"), span));
    }
    let app = with_state(|st| default_app(st, span, "icon"))?;
    let id = with_state(|st| new_node(st, app, NodeKind::Icon { name, size }));
    Ok(Value::Int(id))
}

fn bi_spinner(args: &[Value], span: Span) -> Result<Value, Signal> {
    want_args("spinner", args, 0, 1, span)?;
    let size = if let Some(a) = args.first() { as_f32(a, "ui.spinner size", span)? } else { 20.0 };
    if !(size.is_finite() && size > 0.0) {
        return Err(ui_err(format!("ui.spinner size must be positive, got {size}"), span));
    }
    let app = with_state(|st| default_app(st, span, "spinner"))?;
    let id = with_state(|st| new_node(st, app, NodeKind::Spinner { size }));
    Ok(Value::Int(id))
}

fn bi_sparkline(args: &[Value], span: Span) -> Result<Value, Signal> {
    want_args("sparkline", args, 1, 3, span)?;
    let values = as_number_list(&args[0], "ui.sparkline values", span)?;
    if values.len() < 2 {
        return Err(ui_err(
            format!("ui.sparkline needs at least two values, got {}", values.len()),
            span,
        ));
    }
    let width = if args.len() >= 2 { as_f32(&args[1], "ui.sparkline width", span)? } else { 160.0 };
    let height = if args.len() >= 3 { as_f32(&args[2], "ui.sparkline height", span)? } else { 44.0 };
    let (width, height) = check_dim(width, height, "ui.sparkline width and height", span)?;
    let app = with_state(|st| default_app(st, span, "sparkline"))?;
    let id = with_state(|st| new_node(st, app, NodeKind::Sparkline { values, width, height }));
    Ok(Value::Int(id))
}

/// The app widgets without an explicit app argument belong to.
fn default_app(st: &State, span: Span, what: &str) -> Result<Handle, Signal> {
    st.last_app.ok_or_else(|| {
        ui_err(
            format!("ui.{what} needs an app: create one with `ui.app(800.0, 600.0)` first"),
            span,
        )
    })
}

// ---------------------------------------------------------------------------
// Headless helpers
// ---------------------------------------------------------------------------

fn lookup_id(st: &State, app: Handle, id: &str, what: &str, span: Span) -> Result<Handle, Signal> {
    find_by_id(st, app, id).ok_or_else(|| {
        ui_err(
            format!("{what}: no element with id `{id}` in this app; give an element an id with .id(\"{id}\")"),
            span,
        )
    })
}

fn bi_click(interp: &mut Interpreter, args: &[Value], span: Span) -> Result<Value, Signal> {
    want_args("click", args, 2, 2, span)?;
    let app = with_state(|st| as_app(st, &args[0], "click", span))?;
    let id = as_str_arg(&args[1], "ui.click id", span)?;
    let node = with_state(|st| lookup_id(st, app, &id, "ui.click", span))?;
    fire_click(interp, app, node)?;
    Ok(Value::Unit)
}

fn bi_select(interp: &mut Interpreter, args: &[Value], span: Span) -> Result<Value, Signal> {
    want_args("select", args, 3, 3, span)?;
    let app = with_state(|st| as_app(st, &args[0], "select", span))?;
    let id = as_str_arg(&args[1], "ui.select id", span)?;
    let index = as_i64(&args[2], "ui.select index", span)?;
    let (node, sig, count) = with_state(|st| {
        let node = lookup_id(st, app, &id, "ui.select", span)?;
        let n = st.nodes.get(&node).expect("validated element");
        let (sig, count) = match &n.kind {
            NodeKind::Dropdown { signal, options } => (*signal, options.len()),
            NodeKind::Tabs { signal, labels } | NodeKind::Segmented { signal, labels } => {
                (*signal, labels.len())
            }
            other => {
                return Err(ui_err(
                    format!(
                        "ui.select works on dropdown, tabs and segmented elements; `{id}` is a {}",
                        other.widget_name()
                    ),
                    span,
                ))
            }
        };
        Ok::<(Handle, Handle, usize), Signal>((node, sig, count))
    })?;
    if index < 0 || index as usize >= count {
        return Err(ui_err(
            format!("ui.select index {index} is out of range; `{id}` has {count} option(s) (0 to {})", count - 1),
            span,
        ));
    }
    with_state(|st| set_signal_in_state(st, app, sig, UiValue::Int(index)));
    fire_change(interp, app, node)?;
    fire_select(interp, app, node, index as usize)?;
    Ok(Value::Unit)
}

fn bi_set_text(interp: &mut Interpreter, args: &[Value], span: Span) -> Result<Value, Signal> {
    want_args("set_text", args, 3, 3, span)?;
    let app = with_state(|st| as_app(st, &args[0], "set_text", span))?;
    let id = as_str_arg(&args[1], "ui.set_text id", span)?;
    let text = as_str_arg(&args[2], "ui.set_text text", span)?;
    let (node, sig) = with_state(|st| {
        let node = lookup_id(st, app, &id, "ui.set_text", span)?;
        let n = st.nodes.get(&node).expect("validated element");
        match &n.kind {
            NodeKind::TextInput { signal, .. } => Ok::<(Handle, Handle), Signal>((node, *signal)),
            other => Err(ui_err(
                format!(
                    "ui.set_text works on text_input and text_area elements; `{id}` is a {}",
                    other.widget_name()
                ),
                span,
            )),
        }
    })?;
    with_state(|st| set_signal_in_state(st, app, sig, UiValue::Str(text)));
    fire_change(interp, app, node)?;
    Ok(Value::Unit)
}

fn bi_submit(interp: &mut Interpreter, args: &[Value], span: Span) -> Result<Value, Signal> {
    want_args("submit", args, 2, 2, span)?;
    let app = with_state(|st| as_app(st, &args[0], "submit", span))?;
    let id = as_str_arg(&args[1], "ui.submit id", span)?;
    let node = with_state(|st| lookup_id(st, app, &id, "ui.submit", span))?;
    fire_submit(interp, app, node)?;
    Ok(Value::Unit)
}

// ---------------------------------------------------------------------------
// Namespace value (`use std.ui` then `ui.app(...)`)
// ---------------------------------------------------------------------------

/// The `ui` namespace value: a struct whose fields are every `std.ui` built-in.
pub fn namespace() -> Value {
    let fields: Vec<(Rc<str>, Value)> = FNS
        .iter()
        .map(|full| {
            let short = full.strip_prefix("std.ui.").unwrap_or(full);
            (Rc::from(short), Value::Builtin(Rc::from(*full)))
        })
        .collect();
    Value::Struct(Rc::new(StructVal { name: Rc::from("ui"), fields }))
}

// ---------------------------------------------------------------------------
// Element chain methods
// ---------------------------------------------------------------------------

fn want_chain(name: &str, args: &[Value], min: usize, max: usize, span: Span) -> Result<(), Signal> {
    if args.len() < min || args.len() > max {
        let expect = if min == max {
            format!("{min}")
        } else if max == usize::MAX {
            format!("at least {min}")
        } else {
            format!("{min} to {max}")
        };
        return Err(ui_err(
            format!("`.{name}(...)` expects {expect} argument(s), got {}", args.len()),
            span,
        ));
    }
    Ok(())
}

/// Dispatches an element chain method (`elem.gap(8.0)`, `elem.on_click(fn() { … })`).
///
/// Returns `Ok(None)` when `name` is not a chain method so the caller can fall
/// back to its normal "no method" error.
pub fn element_method(
    handle: Handle,
    name: &str,
    args: &[Value],
    span: Span,
) -> Result<Option<Value>, Signal> {
    if !CHAIN_FNS.contains(&name) {
        return Ok(None);
    }
    with_state(|st| {
        let Some(node) = st.nodes.get(&handle) else {
            return Err(ui_err(
                format!(
                    "{handle} is not a UI element handle, so `.{name}(...)` cannot be called on it; create elements with ui.column(), ui.text(...), ui.button(...), ..."
                ),
                span,
            ));
        };
        let app = node.owner;
        let label = format!("`.{name}(...)`");
        match name {
            "child" => {
                want_chain(name, args, 1, 1, span)?;
                let c = as_elem(st, app, &args[0], &label, span)?;
                if c == handle || contains_descendant(st, c, handle) {
                    return Err(ui_err(
                        "cannot add an element as a child of itself or of one of its own descendants",
                        span,
                    ));
                }
                let n = st.nodes.get_mut(&handle).expect("validated element");
                if !n.kind.is_container() {
                    return Err(ui_err(
                        format!(
                            "`.child(...)` only works on containers (column, row, stack, grid, card, scroll); this element is a {}",
                            n.kind.widget_name()
                        ),
                        span,
                    ));
                }
                n.children.push(c);
            }
            "children" => {
                want_chain(name, args, 1, 1, span)?;
                let items: Vec<Value> = match args[0].deref_ref() {
                    Value::List(items) => items.iter().cloned().collect(),
                    other => {
                        return Err(ui_err(
                            format!("`.children(...)` expects a list of elements, got {}", other.type_name()),
                            span,
                        ))
                    }
                };
                let mut kids = Vec::with_capacity(items.len());
                for item in &items {
                    let c = as_elem(st, app, item, &label, span)?;
                    if c == handle || contains_descendant(st, c, handle) {
                        return Err(ui_err(
                            "cannot add an element as a child of itself or of one of its own descendants",
                            span,
                        ));
                    }
                    kids.push(c);
                }
                let n = st.nodes.get_mut(&handle).expect("validated element");
                if !n.kind.is_container() {
                    return Err(ui_err(
                        format!(
                            "`.children(...)` only works on containers (column, row, stack, grid, card, scroll); this element is a {}",
                            n.kind.widget_name()
                        ),
                        span,
                    ));
                }
                n.children.extend(kids);
            }
            "gap" => {
                want_chain(name, args, 1, 1, span)?;
                let v = non_negative(&label, as_f32(&args[0], &label, span)?, span)?;
                st.nodes.get_mut(&handle).expect("validated element").style.gap = Some(v);
            }
            "padding" => {
                want_chain(name, args, 1, 1, span)?;
                let v = non_negative(&label, as_f32(&args[0], &label, span)?, span)?;
                st.nodes.get_mut(&handle).expect("validated element").style.padding = Some([v, v, v, v]);
            }
            "padding_xy" => {
                want_chain(name, args, 2, 2, span)?;
                let x = non_negative(&label, as_f32(&args[0], &label, span)?, span)?;
                let y = non_negative(&label, as_f32(&args[1], &label, span)?, span)?;
                st.nodes.get_mut(&handle).expect("validated element").style.padding = Some([y, x, y, x]);
            }
            "padding_each" => {
                want_chain(name, args, 4, 4, span)?;
                let mut p = [0.0f32; 4];
                for (i, a) in args.iter().enumerate() {
                    p[i] = non_negative(&label, as_f32(a, &label, span)?, span)?;
                }
                st.nodes.get_mut(&handle).expect("validated element").style.padding = Some(p);
            }
            "margin" => {
                want_chain(name, args, 1, 1, span)?;
                let v = non_negative(&label, as_f32(&args[0], &label, span)?, span)?;
                st.nodes.get_mut(&handle).expect("validated element").style.margin = Some(v);
            }
            "width" | "height" | "min_width" | "max_width" | "min_height" | "max_height" => {
                want_chain(name, args, 1, 1, span)?;
                let v = as_f32(&args[0], &label, span)?;
                if !(v.is_finite() && v > 0.0) {
                    return Err(ui_err(
                        format!("{label} must be a positive number, got {v}"),
                        span,
                    ));
                }
                let style = &mut st.nodes.get_mut(&handle).expect("validated element").style;
                match name {
                    "width" => style.width = Some(v),
                    "height" => style.height = Some(v),
                    "min_width" => style.min_width = Some(v),
                    "max_width" => style.max_width = Some(v),
                    "min_height" => style.min_height = Some(v),
                    _ => style.max_height = Some(v),
                }
            }
            "grow" => {
                want_chain(name, args, 0, 1, span)?;
                let v = if let Some(a) = args.first() {
                    non_negative(&label, as_f32(a, &label, span)?, span)?
                } else {
                    1.0
                };
                st.nodes.get_mut(&handle).expect("validated element").style.grow = Some(v);
            }
            "fill_width" => {
                want_chain(name, args, 0, 0, span)?;
                st.nodes.get_mut(&handle).expect("validated element").style.fill_width = true;
            }
            "fill_height" => {
                want_chain(name, args, 0, 0, span)?;
                st.nodes.get_mut(&handle).expect("validated element").style.fill_height = true;
            }
            "fill" => {
                want_chain(name, args, 0, 0, span)?;
                let style = &mut st.nodes.get_mut(&handle).expect("validated element").style;
                style.fill_width = true;
                style.fill_height = true;
            }
            "background" | "color" => {
                want_chain(name, args, 1, 1, span)?;
                let spec = as_str_arg(&args[0], &label, span)?;
                let spec = check_color(&spec, &label, span)?;
                let style = &mut st.nodes.get_mut(&handle).expect("validated element").style;
                if name == "background" {
                    style.background = Some(spec);
                } else {
                    style.foreground = Some(spec);
                }
            }
            "radius" => {
                want_chain(name, args, 1, 1, span)?;
                let v = non_negative(&label, as_f32(&args[0], &label, span)?, span)?;
                st.nodes.get_mut(&handle).expect("validated element").style.radius = Some(v);
            }
            "border" => {
                want_chain(name, args, 1, 2, span)?;
                let w = non_negative(&label, as_f32(&args[0], &label, span)?, span)?;
                let color = if args.len() >= 2 {
                    let spec = as_str_arg(&args[1], &label, span)?;
                    Some(check_color(&spec, &label, span)?)
                } else {
                    None
                };
                st.nodes.get_mut(&handle).expect("validated element").style.border = Some((w, color));
            }
            "shadow" => {
                want_chain(name, args, 1, 1, span)?;
                let v = one_of("shadow level", &as_str_arg(&args[0], &label, span)?, SHADOWS, span)?;
                st.nodes.get_mut(&handle).expect("validated element").style.shadow = Some(v);
            }
            "opacity" => {
                want_chain(name, args, 1, 1, span)?;
                let v = as_f32(&args[0], &label, span)?;
                if !(v.is_finite() && (0.0..=1.0).contains(&v)) {
                    return Err(ui_err(
                        format!("{label} must be between 0.0 and 1.0, got {v}"),
                        span,
                    ));
                }
                st.nodes.get_mut(&handle).expect("validated element").style.opacity = Some(v);
            }
            "align" | "align_self" | "justify" | "text_align" | "tone" | "variant" => {
                want_chain(name, args, 1, 1, span)?;
                let raw = as_str_arg(&args[0], &label, span)?;
                let (field, allowed): (&str, &[&str]) = match name {
                    "align" | "align_self" => ("alignment", ALIGNS),
                    "justify" => ("justification", JUSTIFIES),
                    "text_align" => ("text alignment", TEXT_ALIGNS),
                    "tone" => ("tone", TONES),
                    _ => ("variant", VARIANTS),
                };
                let v = one_of(field, &raw, allowed, span)?;
                let style = &mut st.nodes.get_mut(&handle).expect("validated element").style;
                match name {
                    "align" => style.align_items = Some(v),
                    "align_self" => style.align_self = Some(v),
                    "justify" => style.justify = Some(v),
                    "text_align" => style.text_align = Some(v),
                    "tone" => style.tone = Some(v),
                    _ => style.variant = Some(v),
                }
            }
            "font_size" => {
                want_chain(name, args, 1, 1, span)?;
                let v = as_f32(&args[0], &label, span)?;
                if !(v.is_finite() && v > 0.0) {
                    return Err(ui_err(
                        format!("{label} must be a positive number, got {v}"),
                        span,
                    ));
                }
                st.nodes.get_mut(&handle).expect("validated element").style.font_size = Some(v);
            }
            "bold" | "medium" => {
                want_chain(name, args, 0, 0, span)?;
                let w = if name == "bold" { "bold" } else { "medium" };
                st.nodes.get_mut(&handle).expect("validated element").style.weight = Some(w.to_string());
            }
            "weight" => {
                want_chain(name, args, 1, 1, span)?;
                let raw = as_str_arg(&args[0], &label, span)?;
                let w = one_of("font weight", &raw, WEIGHTS, span)?;
                st.nodes.get_mut(&handle).expect("validated element").style.weight = Some(w);
            }
            "disabled" | "error" | "mask" => {
                want_chain(name, args, 0, 1, span)?;
                let v = if let Some(a) = args.first() {
                    as_bool_arg(a, &label, span)?
                } else {
                    true
                };
                let style = &mut st.nodes.get_mut(&handle).expect("validated element").style;
                match name {
                    "disabled" => style.disabled = v,
                    "error" => style.error = v,
                    _ => style.mask = v,
                }
            }
            "placeholder" | "hint" | "with_icon" => {
                want_chain(name, args, 1, 1, span)?;
                let raw = as_str_arg(&args[0], &label, span)?;
                let style = &mut st.nodes.get_mut(&handle).expect("validated element").style;
                match name {
                    "placeholder" => style.placeholder = Some(raw),
                    "hint" => style.hint = Some(raw),
                    _ => style.icon = Some(check_icon(&raw, span)?),
                }
            }
            "bind" => {
                want_chain(name, args, 2, 2, span)?;
                let given_app = as_i64(&args[0], "the app argument of `.bind(app, signal)`", span)?;
                if given_app != app {
                    return Err(ui_err(
                        format!(
                            "`.bind(app, signal)` was given app {given_app}, but this element belongs to app {app}"
                        ),
                        span,
                    ));
                }
                let sig = as_sig(st, app, &args[1], "`.bind(app, signal)`", span)?;
                let n = st.nodes.get_mut(&handle).expect("validated element");
                match &mut n.kind {
                    NodeKind::Text { bound, .. } => *bound = Some(sig),
                    other => {
                        return Err(ui_err(
                            format!(
                                "`.bind(app, signal)` only works on text elements; this element is a {}; use ui.bound(app, signal, \"Count: {{v}}\") or ui.text(...).bind(app, signal)",
                                other.widget_name()
                            ),
                            span,
                        ))
                    }
                }
            }
            "id" => {
                want_chain(name, args, 1, 1, span)?;
                let raw = as_str_arg(&args[0], &label, span)?;
                if raw.trim().is_empty() {
                    return Err(ui_err("`.id(...)` must not be empty", span));
                }
                st.nodes.get_mut(&handle).expect("validated element").style.id = Some(raw);
            }
            "on_click" | "on_change" | "on_submit" | "on_select" | "on_dismiss" => {
                want_chain(name, args, 1, 2, span)?;
                let cb_val = if args.len() == 2 {
                    let given_app = as_i64(&args[0], &format!("the app argument of `.{name}(app, fn)`"), span)?;
                    if given_app != app {
                        return Err(ui_err(
                            format!(
                                "`.{name}(app, fn)` was given app {given_app}, but this element belongs to app {app}"
                            ),
                            span,
                        ));
                    }
                    &args[1]
                } else {
                    &args[0]
                };
                let cb = as_callback(cb_val, &label, span)?;
                let cbs = &mut st.nodes.get_mut(&handle).expect("validated element").callbacks;
                match name {
                    "on_click" => cbs.on_click = Some(cb),
                    "on_change" => cbs.on_change = Some(cb),
                    "on_submit" => cbs.on_submit = Some(cb),
                    "on_select" => cbs.on_select = Some(cb),
                    _ => cbs.on_dismiss = Some(cb),
                }
            }
            _ => return Ok(None),
        }
        Ok(Some(Value::Int(handle)))
    })
}

fn non_negative(label: &str, v: f32, span: Span) -> Result<f32, Signal> {
    if v.is_finite() && v >= 0.0 {
        Ok(v)
    } else {
        Err(ui_err(
            format!("{label} must be a non-negative number, got {v}"),
            span,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::program::Program;
    use crate::RunError;
    use std::rc::Rc;

    fn run(src: &str) -> Result<(), String> {
        reset();
        let parsed = cantle_parser::parse(src, "test.cnt");
        let errors: Vec<String> = parsed
            .diagnostics
            .iter()
            .filter(|d| d.is_error())
            .map(|d| d.message.clone())
            .collect();
        assert!(errors.is_empty(), "unexpected syntax errors: {errors:?}");
        let program = Program::build(&parsed.tree.root, src);
        let mut interp = Interpreter::new(Rc::new(program), "test.cnt", Rc::from(src), Vec::new());
        match interp.run_main() {
            Ok(()) => Ok(()),
            Err(RunError::Runtime(e)) => Err(interp.render_error(&e)),
            Err(RunError::Exit(c)) => Err(format!("exit({c})")),
        }
    }

    fn ok(src: &str) {
        if let Err(e) = run(src) {
            panic!("program failed unexpectedly:\n{e}");
        }
    }

    fn err(src: &str) -> String {
        match run(src) {
            Ok(()) => panic!("expected the program to fail, but it succeeded"),
            Err(e) => e,
        }
    }

    const COUNTER: &str = r#"
use std.ui

fn view(app: Int, count: Int) -> Int {
    ui.column()
        .gap(8.0)
        .padding(16.0)
        .id("root")
        .child(ui.heading("Counter"))
        .child(ui.bound(app, count, "Count: \{v\}").id("count"))
        .child(ui.button("+1").id("inc").on_click(app, || { ui.add(app, count, 1) }))
}

fn main() {
    let app = ui.app(400.0, 300.0)
    let count = ui.signal(app, 0)
    ui.mount(app, view(app, count))
    ui.click(app, "inc")
    ui.click(app, "inc")
}
"#;

    #[test]
    fn namespace_widgets_and_click() {
        ok(COUNTER);
        let app = last_app().expect("app created");
        assert_eq!(signal_value(app, 3).is_none(), true, "signal handle 3 is not created in this test");
        let snap = snapshot(app).expect("snapshot");
        assert_eq!((snap.width, snap.height), (400.0, 300.0));
        assert_eq!(snap.theme, "light");
        // The bound text is rendered from the signal value (0 + 1 + 1).
        let texts: Vec<String> = snap
            .nodes
            .values()
            .filter_map(|n| match &n.kind {
                NodeKind::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect();
        assert!(texts.contains(&"Count: 2".to_string()), "texts: {texts:?}");
        // The outline shows the structure.
        let outline = {
            let mut out = String::new();
            outline_node(&snap, snap.root.unwrap(), 0, &mut out);
            out
        };
        assert!(outline.contains("column #root"), "{outline}");
        assert!(outline.contains("button \"+1\" #inc"), "{outline}");
    }

    #[test]
    fn glob_import_binds_bare_names() {
        ok(r#"
use std.ui.*
fn main() {
    let app = app(320.0, 200.0)
    let name = signal(app, "")
    mount(app, column().padding(12.0).child(heading("Hi")).child(text_input(name, "Your name")))
}
"#);
        let app = last_app().unwrap();
        let snap = snapshot(app).unwrap();
        assert_eq!(snap.width, 320.0);
        assert_eq!(snap.nodes.len(), 3);
    }

    #[test]
    fn signal_helpers_and_kinds() {
        ok(r#"
use std.ui
fn main() {
    let app = ui.app(200.0, 100.0)
    let n = ui.signal(app, 0)
    let f = ui.signal(app, 0.5)
    let s = ui.signal(app, "a")
    let b = ui.signal(app, false)
    ui.add(app, n, 5)
    ui.add(app, f, 0.25)
    ui.toggle(app, b)
    ui.set(app, s, "hello")
    assert(ui.get(app, n) == 5)
    assert(ui.get(app, s) == "hello")
    assert(ui.get(app, b) == true)
    ui.mount(app, ui.column().child(ui.bound(app, f, "f=\{v\}")).child(ui.bound(app, b, "b=\{v\}")))
}
"#);
        let app = last_app().unwrap();
        let snap = snapshot(app).unwrap();
        assert!(snap.signals.values().any(|v| *v == UiValue::Int(5)), "{:?}", snap.signals);
        assert!(snap.signals.values().any(|v| *v == UiValue::Str("hello".into())), "{:?}", snap.signals);
        let texts: Vec<String> = snap
            .nodes
            .values()
            .filter_map(|n| match &n.kind {
                NodeKind::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect();
        assert!(texts.contains(&"f=0.75".to_string()), "{texts:?}");
        assert!(texts.contains(&"b=true".to_string()), "{texts:?}");
    }

    #[test]
    fn theme_and_size_specs() {
        ok(r#"
use std.ui
fn main() {
    let app = ui.app()
    ui.theme(app, "from_seed:#4f46e5")
    ui.window_title(app, "Demo")
    ui.size(app, 640.0, 480.0)
}
"#);
        let app = last_app().unwrap();
        assert_eq!(app_theme(app).unwrap(), "from_seed:#4f46e5");
        assert_eq!(app_title(app).unwrap(), "Demo");
        assert_eq!(app_size(app).unwrap(), (640.0, 480.0));
    }

    #[test]
    fn unknown_member_lists_supported_api() {
        let e = err(r#"
use std.ui
fn main() {
    let app = ui.app(100.0, 100.0)
    ui.table(app, ["a"])
}
"#);
        assert!(e.contains("has no member `table`"), "{e}");
        assert!(e.contains("column"), "{e}");
    }

    #[test]
    fn wrong_signal_kind_is_explained() {
        let e = err(r#"
use std.ui
fn main() {
    let app = ui.app(100.0, 100.0)
    let n = ui.signal(app, 0)
    ui.text_input(n, "name")
}
"#);
        assert!(e.contains("needs a String signal"), "{e}");
        assert!(e.contains("ui.signal(app, \"\")"), "{e}");
    }

    #[test]
    fn invalid_color_icon_and_range_errors() {
        let e = err(r##"
use std.ui
fn main() {
    let app = ui.app(100.0, 100.0)
    ui.button("x").background("#zzz")
}
"##);
        assert!(e.contains("unknown color `#zzz`"), "{e}");
        let e = err(r#"
use std.ui
fn main() {
    let app = ui.app(100.0, 100.0)
    ui.icon("rocket")
}
"#);
        assert!(e.contains("unknown icon `rocket`"), "{e}");
        let e = err(r#"
use std.ui
fn main() {
    let app = ui.app(100.0, 100.0)
    ui.progress(50.0)
}
"#);
        assert!(e.contains("between 0.0 and 1.0"), "{e}");
    }

    #[test]
    fn chain_errors_are_clear() {
        let e = err(r#"
use std.ui
fn main() {
    let app = ui.app(100.0, 100.0)
    ui.button("x").child(ui.text("y"))
}
"#);
        assert!(e.contains("only works on containers"), "{e}");
        let e = err(r#"
use std.ui
fn main() {
    let app = ui.app(100.0, 100.0)
    ui.text("x").on_click(123)
}
"#);
        assert!(e.contains("expects a function"), "{e}");
        let e = err(r#"
use std.ui
fn main() {
    let app = ui.app(100.0, 100.0)
    ui.mount(app, ui.column().child(ui.text("a").id("dup")).child(ui.text("b").id("dup")))
}
"#);
        assert!(e.contains("duplicate element id `dup`"), "{e}");
    }

    #[test]
    fn text_input_change_and_submit_fire_callbacks() {
        ok(r#"
use std.ui
fn main() {
    let app = ui.app(300.0, 200.0)
    let name = ui.signal(app, "")
    let hits = ui.signal(app, 0)
    ui.mount(app, ui.column()
        .child(ui.text_input(name, "Name").id("name").on_change(app, || { ui.add(app, hits, 1) }))
        .child(ui.checkbox(ui.signal(app, false), "Remember").id("remember").on_change(app, || { ui.add(app, hits, 10) })))
    ui.set_text(app, "name", "Ada")
    ui.click(app, "remember")
}
"#);
        let app = last_app().unwrap();
        let snap = snapshot(app).unwrap();
        let kinds: Vec<&NodeKind> = snap.nodes.values().map(|n| &n.kind).collect();
        assert!(kinds.iter().any(|k| matches!(k, NodeKind::TextInput { placeholder, .. } if placeholder == "Name")));
        // hits = 1 (text change) + 10 (checkbox) and the checkbox signal flipped.
        let hits = snap
            .signals
            .values()
            .find_map(|v| match v {
                UiValue::Int(i) if *i == 11 => Some(*i),
                _ => None,
            });
        assert_eq!(hits, Some(11), "signals: {:?}", snap.signals);
        assert!(snap.signals.values().any(|v| *v == UiValue::Bool(true)));
        assert!(snap.signals.values().any(|v| *v == UiValue::Str("Ada".into())));
    }

    #[test]
    fn closures_can_modify_captured_vars() {
        ok(r#"
use std.ui
fn main() {
    let app = ui.app(300.0, 200.0)
    let hits = ui.signal(app, 0)
    var items: List<String> = ["a", "b"]
    ui.mount(app, ui.column().child(ui.button("Add").id("add").on_click(app, || {
        items.push("c")
        ui.add(app, hits, items.len())
    })))
    ui.click(app, "add")
    ui.click(app, "add")
}
"#);
        let app = last_app().unwrap();
        let snap = snapshot(app).unwrap();
        assert!(
            snap.signals.values().any(|v| *v == UiValue::Int(7)),
            "expected hits = 3 + 4, signals: {:?}",
            snap.signals
        );
    }

    #[test]
    fn a_render_closure_can_rebuild_itself_from_callbacks() {
        ok(r#"
use std.ui
fn main() {
    let app = ui.app(300.0, 200.0)
    let count = ui.signal(app, 0)
    var items: List<String> = ["first"]
    var render = || {}
    render = || {
        var col = ui.column().padding(8.0)
        for i in 0..<items.len() {
            col.child(ui.text("{items[i]}"))
        }
        col.child(ui.bound(app, count, "n=\{v\}").id("n"))
        col.child(ui.button("Add").id("add").on_click(app, || {
            items.push("more")
            ui.set(app, count, items.len())
            render()
        }))
        ui.update(app, col)
    }
    render()
    ui.click(app, "add")
    ui.click(app, "add")
}
"#);
        let app = last_app().unwrap();
        let snap = snapshot(app).unwrap();
        assert!(snap.signals.values().any(|v| *v == UiValue::Int(3)), "{:?}", snap.signals);
        let texts: Vec<String> = snap
            .nodes
            .values()
            .filter_map(|n| match &n.kind {
                NodeKind::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(texts.iter().filter(|t| *t == "more").count(), 2, "{texts:?}");
        assert!(texts.contains(&"n=3".to_string()), "{texts:?}");
    }

    #[test]
    fn tabs_select_updates_index_and_reports() {
        ok(r#"
use std.ui
fn main() {
    let app = ui.app(300.0, 200.0)
    let tab = ui.signal(app, 0)
    let picked = ui.signal(app, -1)
    ui.mount(app, ui.tabs(tab, ["Overview", "Members", "Billing"]).id("tabs").on_select(app, |i| { ui.set(app, picked, i) }))
    ui.select(app, "tabs", 2)
}
"#);
        let app = last_app().unwrap();
        let snap = snapshot(app).unwrap();
        assert!(snap.signals.values().any(|v| *v == UiValue::Int(2)));
        assert!(snap.signals.values().any(|v| *v == UiValue::Int(2)));
    }

    #[test]
    fn remount_prunes_old_nodes() {
        ok(r#"
use std.ui
fn view(app: Int, n: Int) -> Int {
    let c = ui.column()
    var i = 0
    while i < n {
        c.child(ui.text("row {i}"))
        i = i + 1
    }
    c
}
fn main() {
    let app = ui.app(300.0, 200.0)
    ui.mount(app, view(app, 3))
    ui.mount(app, view(app, 1))
}
"#);
        let app = last_app().unwrap();
        let snap = snapshot(app).unwrap();
        // root + one text row
        assert_eq!(snap.nodes.len(), 2, "{:?}", snap.nodes.keys().collect::<Vec<_>>());
    }

    #[test]
    fn screenshot_without_backend_explains_how_to_run() {
        let e = err(r#"
use std.ui
fn main() {
    let app = ui.app(100.0, 100.0)
    ui.mount(app, ui.text("hi"))
    ui.screenshot(app, "/tmp/nope.png")
}
"#);
        assert!(e.contains("cantle ui run"), "{e}");
    }
}
