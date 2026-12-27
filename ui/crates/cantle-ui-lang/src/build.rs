//! Translates a `std.ui` scene snapshot into a `cantle-ui` element tree.
//!
//! Every rebuild produces a fresh element tree; `Ui::update` reconciles it
//! against the previous one, so widgets keep their focus and animation state.
//! Signal-backed widgets (text inputs, checkboxes, sliders, …) share typed
//! adapter signals that are kept in sync with the Cantle signal values.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use cantle_interp::ui::{
    self as scene, Callbacks, Handle, NodeKind, NodeStyle, SceneNode, SceneSnapshot, UiValue,
};
use cantle_interp::Interpreter;
use cantle_ui::prelude::*;

use crate::color::resolve_color;

/// A typed `cantle-ui` signal mirroring one Cantle signal.
#[derive(Clone)]
pub enum Adapter {
    /// Mirrors a `String` signal (text inputs).
    Str(Signal<String>),
    /// Mirrors a `Bool` signal (checkboxes, switches).
    Bool(Signal<bool>),
    /// Mirrors a `Float` signal (sliders).
    Float(Signal<f32>),
    /// Mirrors an `Int` signal used as a selection index (tabs, dropdowns, segmented controls).
    Int(Signal<usize>),
}

impl Adapter {
    /// Pulls the Cantle value into the adapter signal.
    fn pull(&self, value: &UiValue) {
        match (self, value) {
            (Adapter::Str(s), UiValue::Str(v)) => s.set_if_changed(v.clone()),
            (Adapter::Bool(s), UiValue::Bool(v)) => s.set_if_changed(*v),
            (Adapter::Float(s), UiValue::Float(v)) => s.set_if_changed(*v as f32),
            (Adapter::Float(s), UiValue::Int(v)) => s.set_if_changed(*v as f32),
            (Adapter::Int(s), UiValue::Int(v)) => s.set_if_changed((*v).max(0) as usize),
            _ => {}
        }
    }

    /// Pushes the adapter signal value back into Cantle form.
    pub fn value(&self) -> UiValue {
        match self {
            Adapter::Str(s) => UiValue::Str(s.get()),
            Adapter::Bool(s) => UiValue::Bool(s.get()),
            Adapter::Float(s) => UiValue::Float(s.get() as f64),
            Adapter::Int(s) => UiValue::Int(s.get() as i64),
        }
    }
}

/// Adapter signals that survive rebuilds, keyed by Cantle signal handle.
#[derive(Default)]
pub struct Adapters {
    signals: HashMap<Handle, Adapter>,
    /// Open/closed state of dropdown popups, keyed by element handle.
    open: HashMap<Handle, Signal<bool>>,
}

impl Adapters {
    /// Returns the adapter for `sig`, creating it on first use and pulling
    /// the current Cantle value into it.
    fn get(&mut self, sig: Handle, value: &UiValue) -> Adapter {
        if let Some(a) = self.signals.get(&sig) {
            a.pull(value);
            return a.clone();
        }
        let a = match value {
            UiValue::Str(s) => Adapter::Str(signal(s.clone())),
            UiValue::Bool(b) => Adapter::Bool(signal(*b)),
            UiValue::Float(f) => Adapter::Float(signal(*f as f32)),
            UiValue::Int(i) => Adapter::Int(signal((*i).max(0) as usize)),
        };
        self.signals.insert(sig, a.clone());
        a
    }

    fn dropdown_open(&mut self, node: Handle) -> Signal<bool> {
        self.open.entry(node).or_insert_with(|| signal(false)).clone()
    }

    /// Number of live adapter signals (used by tests).
    pub fn len(&self) -> usize {
        self.signals.len()
    }

    /// True when no adapter signal exists yet.
    pub fn is_empty(&self) -> bool {
        self.signals.is_empty()
    }
}

/// Prints a Cantle runtime error raised inside a UI callback.
pub fn report_error(interp: &Interpreter, sig: cantle_interp::Signal) {
    match sig {
        cantle_interp::Signal::Exit(code) => std::process::exit(code),
        other => {
            let err = other.into_runtime_error();
            eprintln!("error: {}", interp.render_error(&err));
        }
    }
}

/// A widget event hook: pushes the widget value into the Cantle signal and
/// fires the matching Cantle callbacks.
#[derive(Clone)]
struct Hook {
    interp: Option<Rc<RefCell<Interpreter>>>,
    app: Handle,
    node: Handle,
    sig: Handle,
    adapter: Adapter,
    /// Also fire `on_select(index)` (tabs, segmented controls, dropdowns).
    select: bool,
    /// Also fire `on_click` (checkboxes, switches).
    click: bool,
}

impl Hook {
    fn changed(&self) {
        let value = self.adapter.value();
        let _ = scene::set_signal_from_host(self.app, self.sig, value.clone());
        let Some(interp) = &self.interp else {
            scene::mark_dirty(self.app);
            return;
        };
        let mut i = interp.borrow_mut();
        let outcome = (|| -> Result<(), cantle_interp::Signal> {
            scene::fire_change(&mut i, self.app, self.node)?;
            if self.select {
                if let UiValue::Int(idx) = value {
                    scene::fire_select(&mut i, self.app, self.node, idx.max(0) as usize)?;
                }
            }
            if self.click {
                scene::fire_click_callback(&mut i, self.app, self.node)?;
            }
            Ok(())
        })();
        if let Err(sig) = outcome {
            report_error(&i, sig);
        }
    }
}

/// Builds a fresh element tree from a scene snapshot.
///
/// `interp` is the running Cantle interpreter used to invoke callbacks; pass
/// `None` for static renders (for example `ui.screenshot` inside a program).
pub fn build(
    snap: &SceneSnapshot,
    theme: &Theme,
    adapters: &mut Adapters,
    interp: Option<Rc<RefCell<Interpreter>>>,
) -> Element {
    let ctx = Ctx { snap, theme, interp, app: snap.app };
    // The page background always comes from the active theme, so a program
    // only paints the surfaces it cares about and still looks right in both
    // light and dark themes. The mounted tree sits on top of it.
    let page = column()
        .fill_width()
        .fill_height()
        .style(Style::new().background(theme.bg));
    match snap.root {
        Some(root) => page.child(ctx.element(root, adapters)),
        None => page,
    }
}

struct Ctx<'a> {
    snap: &'a SceneSnapshot,
    theme: &'a Theme,
    interp: Option<Rc<RefCell<Interpreter>>>,
    app: Handle,
}

impl<'a> Ctx<'a> {
    fn signal_value(&self, sig: Handle) -> UiValue {
        self.snap.signals.get(&sig).cloned().unwrap_or(UiValue::Int(0))
    }

    fn children(&self, n: &SceneNode, adapters: &mut Adapters) -> Vec<Element> {
        n.children.iter().map(|c| self.element(*c, adapters)).collect()
    }

    fn element(&self, node: Handle, adapters: &mut Adapters) -> Element {
        let Some(n) = self.snap.nodes.get(&node) else {
            return column();
        };
        let mut el = self.widget(node, n, adapters);
        el = el.key(node.to_string());
        self.apply_style(el, n)
    }

    fn widget(&self, node: Handle, n: &SceneNode, adapters: &mut Adapters) -> Element {
        let st = &n.style;
        match &n.kind {
            NodeKind::Column => column().children(self.children(n, adapters)),
            NodeKind::Row => row().children(self.children(n, adapters)),
            NodeKind::Stack => stack().children(self.children(n, adapters)),
            NodeKind::Grid { columns } => {
                grid((*columns).max(1), st.gap.unwrap_or(8.0)).children(self.children(n, adapters))
            }
            NodeKind::Card => card().children(self.children(n, adapters)),
            NodeKind::Spacer => spacer(),
            NodeKind::Divider { vertical: false } => divider(),
            NodeKind::Divider { vertical: true } => divider_vertical(),
            NodeKind::Scroll => scroll().children(self.children(n, adapters)),
            NodeKind::Text { text: content, style, .. } => {
                text(content.clone()).text_style(text_style(style))
            }
            NodeKind::Button { label } => {
                let mut el = button(label.clone());
                // A plain `ui.button(...)` is the primary action of its
                // screen; other looks are opt-in through `.variant(...)`.
                el = el.variant(button_variant(st.variant.as_deref().unwrap_or("primary")));
                if let Some(icon) = &st.icon {
                    el = el.icon(icon_name(icon));
                }
                if let Some(cb) = self.click_hook(node) {
                    el = el.on_click(cb);
                }
                el
            }
            NodeKind::IconButton { icon, label } => {
                let mut el = icon_button(icon_name(icon), label.clone());
                if let Some(cb) = self.click_hook(node) {
                    el = el.on_click(cb);
                }
                el
            }
            NodeKind::TextInput { signal, placeholder, rows } => {
                let adapter = adapters.get(*signal, &self.signal_value(*signal));
                let Adapter::Str(sig) = adapter.clone() else {
                    return text("");
                };
                let ph = st.placeholder.clone().unwrap_or_else(|| placeholder.clone());
                let mut el = if *rows == 0 {
                    text_input(&sig, ph)
                } else {
                    text_area(&sig, ph, *rows)
                };
                el = el.on_change(self.change_hook(node, *signal, adapter.clone(), false, false));
                if let Some(sub) = self.submit_hook(node) {
                    el = el.on_submit(sub);
                }
                el
            }
            NodeKind::Checkbox { signal, label } => {
                let adapter = adapters.get(*signal, &self.signal_value(*signal));
                let Adapter::Bool(sig) = adapter.clone() else {
                    return text("");
                };
                let mut el = checkbox(&sig, label.clone());
                el = el.on_change(self.change_hook(node, *signal, adapter.clone(), false, true));
                if let Some(cb) = self.click_hook(node) {
                    el = el.on_click(cb);
                }
                el
            }
            NodeKind::Switch { signal, label } => {
                let adapter = adapters.get(*signal, &self.signal_value(*signal));
                let Adapter::Bool(sig) = adapter.clone() else {
                    return text("");
                };
                let mut el = switch(&sig, label.clone());
                el = el.on_change(self.change_hook(node, *signal, adapter.clone(), false, true));
                if let Some(cb) = self.click_hook(node) {
                    el = el.on_click(cb);
                }
                el
            }
            NodeKind::Slider { signal, min, max, step } => {
                let adapter = adapters.get(*signal, &self.signal_value(*signal));
                let Adapter::Float(sig) = adapter.clone() else {
                    return text("");
                };
                let mut el = slider(&sig, *min, *max, *step);
                el = el.on_change(self.change_hook(node, *signal, adapter.clone(), false, false));
                el
            }
            NodeKind::Dropdown { signal, options } => {
                let adapter = adapters.get(*signal, &self.signal_value(*signal));
                let Adapter::Int(sig) = adapter.clone() else {
                    return text("");
                };
                let open = adapters.dropdown_open(node);
                let mut el = dropdown(options.clone(), &sig, &open);
                el = el.on_change(self.change_hook(node, *signal, adapter.clone(), true, false));
                el
            }
            NodeKind::Tabs { signal, labels } => {
                let adapter = adapters.get(*signal, &self.signal_value(*signal));
                let Adapter::Int(sig) = adapter.clone() else {
                    return text("");
                };
                let mut el = tabs(labels.clone(), &sig);
                el = el.on_change(self.change_hook(node, *signal, adapter.clone(), true, false));
                el
            }
            NodeKind::Segmented { signal, labels } => {
                let adapter = adapters.get(*signal, &self.signal_value(*signal));
                let Adapter::Int(sig) = adapter.clone() else {
                    return text("");
                };
                let mut el = segmented(labels.clone(), &sig);
                el = el.on_change(self.change_hook(node, *signal, adapter.clone(), true, false));
                el
            }
            NodeKind::Progress { value } => progress(value.clamp(0.0, 1.0)),
            NodeKind::Badge { label } => {
                let mut el = badge(label.clone());
                el = el.tone(tone(st.tone.as_deref().unwrap_or("neutral")));
                el
            }
            NodeKind::Alert { title } => {
                let mut el = alert(title.clone());
                el = el.tone(tone(st.tone.as_deref().unwrap_or("accent")));
                if let Some(msg) = &st.hint {
                    el = el.hint(msg.clone());
                }
                if self.has_dismiss(node) {
                    el = el.dismissible(true);
                    if let Some(cb) = self.dismiss_hook(node) {
                        el = el.on_dismiss(cb);
                    }
                }
                el
            }
            NodeKind::Avatar { initials, size } => avatar(initials.clone(), *size),
            NodeKind::Image { width, height, label } => image(*width, *height, label.clone()),
            NodeKind::Icon { name, size } => icon(icon_name(name), *size),
            NodeKind::Spinner { size } => spinner(*size),
            NodeKind::Sparkline { values, width, height } => {
                let mut el = sparkline(values.clone()).size(*width).height(*height);
                if let Some(t) = &st.tone {
                    el = el.tone(tone(t));
                }
                el
            }
        }
    }

    fn apply_style(&self, mut el: Element, n: &SceneNode) -> Element {
        let st: &NodeStyle = &n.style;
        let theme = self.theme;
        let mut style = match &n.kind {
            NodeKind::Card => Style::card(theme),
            _ => Style::new(),
        };
        if let Some(bg) = &st.background {
            style.background = Some(resolve_color(bg, theme));
        }
        if let Some(fg) = &st.foreground {
            let c = resolve_color(fg, theme);
            style.foreground = Some(c);
            el = el.color(c);
        }
        if let Some(r) = st.radius {
            style.radius = Some(r);
        }
        if let Some((w, c)) = &st.border {
            let color = c.as_deref().map(|c| resolve_color(c, theme)).unwrap_or(theme.border);
            style.border = Some(Border::new(*w, color));
        }
        if let Some(level) = &st.shadow {
            style.shadows = Some(theme.elevation(elevation(level)));
        }
        if let Some(o) = st.opacity {
            style.opacity = Some(o);
        }
        if let Some(fs) = st.font_size {
            style.font_size = Some(fs);
            el = el.font_size(fs);
        }
        if let Some(w) = &st.weight {
            let w = weight(w);
            style.font_weight = Some(w);
            el = el.font_weight(w);
        }
        el = el.style(style);
        if let Some(p) = st.padding {
            el = el.padding_each(p[0], p[1], p[2], p[3]);
        }
        if let Some(m) = st.margin {
            el = el.margin(m);
        }
        if let Some(g) = st.gap {
            if !matches!(n.kind, NodeKind::Grid { .. }) {
                el = el.gap(g);
            }
        }
        if let Some(w) = st.width {
            el = el.width(w);
        }
        if let Some(h) = st.height {
            el = el.height(h);
        }
        if let Some(w) = st.min_width {
            el = el.min_width(w);
        }
        if let Some(w) = st.max_width {
            el = el.max_width(w);
        }
        if let Some(h) = st.min_height {
            el = el.min_height(h);
        }
        if let Some(h) = st.max_height {
            el = el.max_height(h);
        }
        if let Some(g) = st.grow {
            el = el.grow(g);
        }
        if st.fill_width {
            el = el.fill_width();
        }
        if st.fill_height {
            el = el.fill_height();
        }
        if let Some(a) = &st.align_items {
            el = el.align_items(align(a));
        }
        if let Some(a) = &st.align_self {
            el = el.align_self(align(a));
        }
        if let Some(j) = &st.justify {
            el = el.justify(justify(j));
        }
        if let Some(t) = &st.text_align {
            el = el.text_align(text_align(t));
        }
        if st.disabled {
            el = el.disabled(true);
        }
        if st.error {
            el = el.error(true);
        }
        if st.mask {
            el = el.mask(true);
        }
        el
    }

    // -- callback hooks ----------------------------------------------------

    fn has_dismiss(&self, node: Handle) -> bool {
        scene::callbacks(self.app, node).map(|c| c.on_dismiss.is_some()).unwrap_or(false)
    }

    fn click_hook(&self, node: Handle) -> Option<Box<dyn Fn()>> {
        let Callbacks { on_click, .. } = scene::callbacks(self.app, node)?;
        on_click?;
        let interp = self.interp.clone()?;
        let app = self.app;
        Some(Box::new(move || {
            let mut i = interp.borrow_mut();
            if let Err(sig) = scene::fire_click_callback(&mut i, app, node) {
                report_error(&i, sig);
            }
        }))
    }

    fn submit_hook(&self, node: Handle) -> Option<Box<dyn Fn()>> {
        let Callbacks { on_submit, .. } = scene::callbacks(self.app, node)?;
        on_submit?;
        let interp = self.interp.clone()?;
        let app = self.app;
        Some(Box::new(move || {
            let mut i = interp.borrow_mut();
            if let Err(sig) = scene::fire_submit(&mut i, app, node) {
                report_error(&i, sig);
            }
        }))
    }

    fn dismiss_hook(&self, node: Handle) -> Option<Box<dyn Fn()>> {
        let Callbacks { on_dismiss, .. } = scene::callbacks(self.app, node)?;
        on_dismiss?;
        let interp = self.interp.clone()?;
        let app = self.app;
        Some(Box::new(move || {
            let mut i = interp.borrow_mut();
            if let Err(sig) = scene::fire_dismiss(&mut i, app, node) {
                report_error(&i, sig);
            }
        }))
    }

    fn change_hook(
        &self,
        node: Handle,
        sig: Handle,
        adapter: Adapter,
        select: bool,
        click: bool,
    ) -> Box<dyn Fn()> {
        let hook = Hook { interp: self.interp.clone(), app: self.app, node, sig, adapter, select, click };
        Box::new(move || hook.changed())
    }
}

// ---------------------------------------------------------------------------
// Enum mapping
// ---------------------------------------------------------------------------

fn text_style(name: &str) -> TextStyle {
    match name {
        "display" => TextStyle::Display,
        "title" => TextStyle::Title,
        "heading" => TextStyle::Heading,
        "subheading" => TextStyle::Subheading,
        "label" => TextStyle::Label,
        "caption" => TextStyle::Caption,
        "overline" => TextStyle::Overline,
        _ => TextStyle::Body,
    }
}

fn tone(name: &str) -> Tone {
    match name {
        "accent" => Tone::Accent,
        "success" => Tone::Success,
        "warning" => Tone::Warning,
        "danger" => Tone::Danger,
        _ => Tone::Neutral,
    }
}

fn button_variant(name: &str) -> ButtonVariant {
    match name {
        "secondary" => ButtonVariant::Secondary,
        "soft" => ButtonVariant::Soft,
        "ghost" => ButtonVariant::Ghost,
        "danger" => ButtonVariant::Danger,
        _ => ButtonVariant::Primary,
    }
}

fn align(name: &str) -> Align {
    match name {
        "center" => Align::Center,
        "end" => Align::End,
        "stretch" => Align::Stretch,
        _ => Align::Start,
    }
}

fn justify(name: &str) -> Justify {
    match name {
        "center" => Justify::Center,
        "end" => Justify::End,
        "space_between" => Justify::SpaceBetween,
        _ => Justify::Start,
    }
}

fn text_align(name: &str) -> TextAlign {
    match name {
        "center" => TextAlign::Center,
        "right" => TextAlign::Right,
        _ => TextAlign::Left,
    }
}

fn weight(name: &str) -> Weight {
    match name {
        "bold" => Weight::Bold,
        "medium" => Weight::Medium,
        _ => Weight::Regular,
    }
}

fn elevation(level: &str) -> Elevation {
    match level {
        "xs" => Elevation::Xs,
        "sm" => Elevation::Sm,
        "lg" => Elevation::Lg,
        "xl" => Elevation::Xl,
        _ => Elevation::Md,
    }
}

/// Maps an icon name to the `'static` name `cantle-ui` expects.
///
/// The interpreter validates icon names against the same list, so this only
/// needs a fallback for robustness.
fn icon_name(name: &str) -> &'static str {
    for icon in cantle_interp::ui::ICONS {
        if *icon == name {
            return icon;
        }
    }
    "info"
}
