//! The `Ui` application object: arena + signals + dirty set + event loop.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use crate::a11y::{A11y, A11yNode, Role};
use crate::arena::{Arena, Id};
use crate::event::{Event, EventKind, Key, MouseButton};
use crate::layout::{Position, Rect, Size};
use crate::node::{default_a11y, Node};
use crate::render_cmd::RenderCommand;
use crate::signal::Subscription;
use crate::text::{HeuristicMeasure, TextMeasure};
use crate::theme::Theme;
use crate::widget::{Element, ScrollDirection, Widget};

/// Nodes that must be re-laid-out / repainted on the next frame. Signals mark
/// nodes here through their subscriptions; the `Ui` drains it in `frame()`.
#[derive(Default, Debug, Clone)]
pub struct DirtySet {
    nodes: Vec<Id<Node>>,
}

impl DirtySet {
    /// Mark a node dirty (deduplicated).
    pub fn mark(&mut self, id: Id<Node>) {
        if !self.nodes.contains(&id) {
            self.nodes.push(id);
        }
    }
    /// Take and clear the pending set.
    pub fn take(&mut self) -> Vec<Id<Node>> {
        std::mem::take(&mut self.nodes)
    }
    pub fn len(&self) -> usize {
        self.nodes.len()
    }
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }
}

/// Result of reconciling a new element tree with the mounted tree.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DiffStats {
    /// Nodes newly allocated.
    pub created: usize,
    /// Nodes freed.
    pub removed: usize,
    /// Existing nodes whose props changed.
    pub updated: usize,
    /// Existing nodes left untouched.
    pub kept: usize,
    /// Existing nodes whose kind changed (freed and rebuilt in place).
    pub replaced: usize,
}

impl DiffStats {
    pub fn total(&self) -> usize {
        self.created + self.removed + self.updated + self.kept + self.replaced
    }
}

/// Per-frame counters for tests and benchmarks.
#[derive(Clone, Debug, Default)]
pub struct FrameStats {
    pub frames: u64,
    /// Nodes visited by the last layout pass.
    pub layout_nodes: usize,
    /// Nodes painted in the last frame.
    pub paint_nodes: usize,
    /// Render commands in the last frame.
    pub commands: usize,
    /// Duration of the last full `frame()` call in milliseconds.
    pub frame_ms: f32,
    pub layout_ms: f32,
    pub paint_ms: f32,
    /// Number of partial relayouts (dirty subtree roots) in the last frame.
    pub dirty_roots: usize,
}

enum HitResult {
    Hit(Id<Node>),
    /// Point landed on the scrim of an open dialog/sheet.
    Scrim(Id<Node>),
    None,
}

/// The Cantle UI application object.
///
/// It owns the arena of mounted nodes, the theme, the text measurer and the
/// focus/interaction state. Signals live outside (they are value handles); a
/// widget that reads a signal subscribes to it, and the subscription marks the
/// node dirty when the signal changes.
pub struct Ui {
    pub arena: Arena<Node>,
    pub root: Option<Id<Node>>,
    pub theme: Theme,
    pub measure: Rc<dyn TextMeasure>,
    pub width: f32,
    pub height: f32,
    /// Shared dirty set: signal subscriptions hold a clone of this `Rc`.
    pub dirty: Rc<RefCell<DirtySet>>,
    pub focus: Option<Id<Node>>,
    pub hovered: Option<Id<Node>>,
    pub pressed: Option<Id<Node>>,
    /// Slider currently being dragged.
    pub drag: Option<Id<Node>>,
    /// Open overlay nodes (dialogs, sheets, toasts) in paint order.
    pub overlays: Vec<Id<Node>>,
    pub layout_gen: u32,
    pub stats: FrameStats,
    /// Show focus rings (set when focus came from the keyboard).
    pub focus_visible: bool,
    /// Last known pointer position.
    pub pointer: (f32, f32),
    /// True once a layout pass has run for the current tree.
    laid_out: bool,
}

impl Ui {
    /// Create an empty app with the heuristic text measurer.
    pub fn new(theme: Theme, width: f32, height: f32) -> Ui {
        Ui {
            arena: Arena::new(),
            root: None,
            theme,
            measure: Rc::new(HeuristicMeasure::new()),
            width,
            height,
            dirty: Rc::new(RefCell::new(DirtySet::default())),
            focus: None,
            hovered: None,
            pressed: None,
            drag: None,
            overlays: Vec::new(),
            layout_gen: 1,
            stats: FrameStats::default(),
            focus_visible: false,
            pointer: (0.0, 0.0),
            laid_out: false,
        }
    }

    /// Replace the text measurer (e.g. with the font-accurate one from
    /// `cantle-ui-render`). Marks the tree for full relayout.
    pub fn set_measure(&mut self, measure: Rc<dyn TextMeasure>) {
        self.measure = measure;
        if let Some(root) = self.root {
            self.dirty.borrow_mut().mark(root);
        }
    }

    /// Replace the theme and request a full relayout + repaint.
    pub fn set_theme(&mut self, theme: Theme) {
        self.theme = theme;
        if let Some(root) = self.root {
            if let Some(n) = self.arena.get_mut(root) {
                n.dirty = true;
            }
            self.relayout_all();
        }
    }

    /// Resize the window.
    pub fn resize(&mut self, width: f32, height: f32) {
        self.width = width;
        self.height = height;
        if self.root.is_some() {
            self.relayout_all();
        }
    }

    // -----------------------------------------------------------------------
    // Mounting and reconciliation
    // -----------------------------------------------------------------------

    /// Mount a fresh element tree, freeing whatever was mounted before.
    pub fn mount(&mut self, element: Element) {
        if let Some(root) = self.root.take() {
            self.free_subtree(root);
        }
        self.focus = None;
        self.hovered = None;
        self.pressed = None;
        self.overlays.clear();
        let root = self.build_node(&element, None);
        self.root = Some(root);
        self.laid_out = false;
        self.relayout_all();
    }

    /// Reconcile `element` with the mounted tree (keyed diff), updating only
    /// what changed. Returns the diff statistics.
    pub fn update(&mut self, element: Element) -> DiffStats {
        let mut stats = DiffStats::default();
        match self.root {
            None => {
                let root = self.build_node(&element, None);
                self.root = Some(root);
                self.laid_out = false;
                self.relayout_all();
                stats.created = self.count_nodes();
            }
            Some(root) => {
                let new_root = self.reconcile(root, &element, &mut stats);
                self.root = Some(new_root);
            }
        }
        stats
    }

    fn merge_a11y(widget: &Widget, ov: &Option<A11y>) -> A11y {
        let mut a = default_a11y(widget);
        if let Some(ov) = ov {
            if !ov.label.is_empty() {
                a.label = ov.label.clone();
            }
            if ov.role != Role::Generic {
                a.role = ov.role;
            }
            if ov.description.is_some() {
                a.description = ov.description.clone();
            }
            if ov.value.is_some() {
                a.value = ov.value.clone();
            }
            if ov.checked.is_some() {
                a.checked = ov.checked;
            }
            if ov.level.is_some() {
                a.level = ov.level;
            }
            if ov.hidden {
                a.hidden = true;
            }
            if ov.focusable {
                a.focusable = true;
            }
        }
        a.focusable = a.focusable || widget.is_focusable();
        a
    }

    fn subscribe_tracks(&self, id: Id<Node>) -> Vec<Subscription> {
        let dirty = self.dirty.clone();
        let mut subs = Vec::new();
        if let Some(node) = self.arena.get(id) {
            node.widget.tracks(&mut |t| {
                let dirty = dirty.clone();
                subs.push(t.subscribe_raw(Rc::new(move || dirty.borrow_mut().mark(id))));
            });
        }
        subs
    }

    fn build_node(&mut self, el: &Element, parent: Option<Id<Node>>) -> Id<Node> {
        let mut node = Node::new(Id::from_raw(0, 0), el.widget.clone(), el.layout.clone(), el.style.clone());
        node.key = el.key.clone();
        node.a11y = Self::merge_a11y(&el.widget, &el.a11y);
        node.on_click = el.on_click.clone();
        node.parent = parent;
        node.dirty = true;
        node.paint_dirty = true;
        let id = self.arena.alloc(node);
        if let Some(n) = self.arena.get_mut(id) {
            n.id = id;
        }
        let subs = self.subscribe_tracks(id);
        if let Some(n) = self.arena.get_mut(id) {
            n.subs = subs;
        }
        let mut child_ids = Vec::with_capacity(el.children.len());
        for child in &el.children {
            child_ids.push(self.build_node(child, Some(id)));
        }
        if let Some(n) = self.arena.get_mut(id) {
            n.children = child_ids;
        }
        id
    }

    /// Free a node and its whole subtree (children first, then the node).
    pub fn free_subtree(&mut self, id: Id<Node>) {
        let children = match self.arena.get(id) {
            Some(n) => n.children.clone(),
            None => return,
        };
        for c in children {
            self.free_subtree(c);
        }
        if let Some(n) = self.arena.get_mut(id) {
            n.subs.clear();
            n.children.clear();
        }
        self.arena.free(id);
        if self.focus == Some(id) {
            self.focus = None;
        }
        if self.hovered == Some(id) {
            self.hovered = None;
        }
        if self.pressed == Some(id) {
            self.pressed = None;
        }
        if self.drag == Some(id) {
            self.drag = None;
        }
    }

    fn reconcile(&mut self, id: Id<Node>, el: &Element, stats: &mut DiffStats) -> Id<Node> {
        let (same_kind, old_widget, old_layout, old_style, old_key, old_a11y, old_click) = match self.arena.get(id) {
            Some(n) => (
                n.widget.name() == el.widget.name(),
                n.widget.clone(),
                n.layout_style.clone(),
                n.style.clone(),
                n.key.clone(),
                n.a11y.clone(),
                n.on_click.clone(),
            ),
            None => return self.build_node(el, None),
        };
        if !same_kind {
            let parent = self.arena.get(id).and_then(|n| n.parent);
            let new_id = self.build_node(el, parent);
            self.free_subtree(id);
            stats.replaced += 1;
            return new_id;
        }
        let new_a11y = Self::merge_a11y(&el.widget, &el.a11y);
        let widget_changed = !old_widget.same_as(&el.widget);
        let a11y_changed = new_a11y != old_a11y;
        let key_changed = old_key != el.key;
        let layout_changed = old_layout != el.layout;
        let style_changed = old_style != el.style;
        let click_changed = match (&old_click, &el.on_click) {
            (None, None) => false,
            (Some(a), Some(b)) => !Rc::ptr_eq(a, b),
            _ => true,
        };
        let mut mark_dirty = false;
        if widget_changed || key_changed || a11y_changed || click_changed {
            if let Some(n) = self.arena.get_mut(id) {
                n.widget = el.widget.clone();
                n.key = el.key.clone();
                n.a11y = new_a11y;
                n.on_click = el.on_click.clone();
            }
            let subs = self.subscribe_tracks(id);
            if let Some(n) = self.arena.get_mut(id) {
                n.subs = subs;
            }
            mark_dirty = true;
            stats.updated += 1;
        } else {
            stats.kept += 1;
        }
        if layout_changed || style_changed {
            if let Some(n) = self.arena.get_mut(id) {
                n.layout_style = el.layout.clone();
                n.style = el.style.clone();
            }
            mark_dirty = true;
        }
        if mark_dirty {
            if let Some(n) = self.arena.get_mut(id) {
                n.dirty = true;
                n.paint_dirty = true;
            }
            // Schedule the node for the next `frame()`: `process_dirty`
            // relayouts it and bubbles up if its size changed.
            self.dirty.borrow_mut().mark(id);
        }
        self.reconcile_children(id, &el.children, stats);
        id
    }

    fn reconcile_children(&mut self, parent: Id<Node>, new_children: &[Element], stats: &mut DiffStats) {
        let old_ids = match self.arena.get(parent) {
            Some(n) => n.children.clone(),
            None => return,
        };
        let old_len = old_ids.len();
        let mut used = vec![false; old_len];
        let mut result: Vec<Id<Node>> = Vec::with_capacity(new_children.len());
        for (i, cel) in new_children.iter().enumerate() {
            let mut match_idx: Option<usize> = None;
            if let Some(key) = &cel.key {
                for (j, oid) in old_ids.iter().enumerate() {
                    if used[j] {
                        continue;
                    }
                    if let Some(on) = self.arena.get(*oid) {
                        if on.key.as_deref() == Some(key.as_str()) {
                            match_idx = Some(j);
                            break;
                        }
                    }
                }
            } else if i < old_len && !used[i] {
                if let Some(on) = self.arena.get(old_ids[i]) {
                    if on.key.is_none() && on.widget.name() == cel.widget.name() {
                        match_idx = Some(i);
                    }
                }
            }
            match match_idx {
                Some(j) => {
                    used[j] = true;
                    let nid = self.reconcile(old_ids[j], cel, stats);
                    result.push(nid);
                }
                None => {
                    let nid = self.build_node(cel, Some(parent));
                    stats.created += 1;
                    result.push(nid);
                }
            }
        }
        for (j, oid) in old_ids.iter().enumerate() {
            if !used[j] {
                self.free_subtree(*oid);
                stats.removed += 1;
            }
        }
        let changed = result != old_ids;
        let new_children = result.clone();
        if let Some(p) = self.arena.get_mut(parent) {
            p.children = result;
            if changed {
                p.dirty = true;
            }
        }
        if changed {
            // Child order or count changed: the parent's flow layout must run
            // again on the next frame.
            self.dirty.borrow_mut().mark(parent);
        }
        for cid in new_children {
            if let Some(c) = self.arena.get_mut(cid) {
                c.parent = Some(parent);
            }
        }
    }

    /// Number of live nodes.
    pub fn node_count(&self) -> usize {
        self.arena.len()
    }

    fn count_nodes(&self) -> usize {
        self.arena.len()
    }

    // -----------------------------------------------------------------------
    // Queries
    // -----------------------------------------------------------------------

    /// Find the first node (pre-order) matching `pred`.
    pub fn find(&self, pred: impl Fn(&Node) -> bool) -> Option<Id<Node>> {
        let root = self.root?;
        self.find_in(root, &pred)
    }

    fn find_in(&self, id: Id<Node>, pred: &impl Fn(&Node) -> bool) -> Option<Id<Node>> {
        let n = self.arena.get(id)?;
        if pred(n) {
            return Some(id);
        }
        for c in &n.children {
            if let Some(found) = self.find_in(*c, pred) {
                return Some(found);
            }
        }
        None
    }

    /// Find the node with the given reconciliation key.
    pub fn find_by_key(&self, key: &str) -> Option<Id<Node>> {
        self.find(|n| n.key.as_deref() == Some(key))
    }

    /// Read-only access to a node by id.
    pub fn node(&self, id: Id<Node>) -> Option<&Node> {
        self.arena.get(id)
    }
    /// The laid-out rectangle of a node in window coordinates.
    pub fn rect_of(&self, id: Id<Node>) -> Option<Rect> {
        self.arena.get(id).map(|n| n.rect)
    }
    /// Find the first node of a widget kind (`"button"`, `"text"`, ...).
    pub fn find_kind(&self, kind: &str) -> Option<Id<Node>> {
        self.find(|n| n.widget.name() == kind)
    }

    /// Collect all nodes matching `pred` in pre-order.
    pub fn find_all(&self, pred: impl Fn(&Node) -> bool) -> Vec<Id<Node>> {
        let mut out = Vec::new();
        if let Some(root) = self.root {
            self.collect_in(root, &pred, &mut out);
        }
        out
    }

    fn collect_in(&self, id: Id<Node>, pred: &impl Fn(&Node) -> bool, out: &mut Vec<Id<Node>>) {
        if let Some(n) = self.arena.get(id) {
            if pred(n) {
                out.push(id);
            }
            for c in &n.children {
                self.collect_in(*c, pred, out);
            }
        }
    }

    /// Depth of a node (root = 0).
    pub fn depth(&self, id: Id<Node>) -> usize {
        let mut d = 0;
        let mut cur = self.arena.get(id).and_then(|n| n.parent);
        while let Some(p) = cur {
            d += 1;
            cur = self.arena.get(p).and_then(|n| n.parent);
        }
        d
    }

    /// Is `ancestor` an ancestor of (or equal to) `id`?
    pub fn is_ancestor(&self, ancestor: Id<Node>, id: Id<Node>) -> bool {
        let mut cur = Some(id);
        while let Some(c) = cur {
            if c == ancestor {
                return true;
            }
            cur = self.arena.get(c).and_then(|n| n.parent);
        }
        false
    }

    /// Text content of a node (for tests: `ui.text_of(label_id)`).
    pub fn text_of(&self, id: Id<Node>) -> Option<String> {
        let n = self.arena.get(id)?;
        match &n.widget {
            Widget::Text(p) => Some(p.value.get()),
            Widget::Badge(p) => Some(p.label.get()),
            Widget::Button(p) => Some(p.label.get()),
            Widget::Toast(p) => Some(p.message.get()),
            Widget::TextInput(p) => Some(p.value.get()),
            Widget::TextArea(p) => Some(p.value.get()),
            _ => None,
        }
    }

    /// Concatenated visible text of the whole tree (rough snapshot for tests).
    pub fn all_text(&self) -> String {
        let mut out = String::new();
        if let Some(root) = self.root {
            self.collect_text(root, &mut out);
        }
        out
    }

    fn collect_text(&self, id: Id<Node>, out: &mut String) {
        if let Some(n) = self.arena.get(id) {
            match &n.widget {
                Widget::Text(p) => {
                    out.push_str(&p.value.get());
                    out.push('\n');
                }
                Widget::RichText(p) => {
                    for s in &p.spans {
                        out.push_str(&s.text);
                    }
                    out.push('\n');
                }
                Widget::Button(p) => {
                    out.push_str(&p.label.get());
                    out.push('\n');
                }
                Widget::Badge(p) => {
                    out.push_str(&p.label.get());
                    out.push('\n');
                }
                _ => {}
            }
            for c in &n.children {
                self.collect_text(*c, out);
            }
        }
    }

    /// Accessibility snapshot of the mounted tree.
    pub fn a11y_tree(&self) -> Option<A11yNode> {
        let root = self.root?;
        Some(self.a11y_of(root))
    }

    fn a11y_of(&self, id: Id<Node>) -> A11yNode {
        let n = match self.arena.get(id) {
            Some(n) => n,
            None => {
                return A11yNode {
                    role: Role::Generic,
                    label: String::new(),
                    value: None,
                    description: None,
                    disabled: false,
                    checked: None,
                    level: None,
                    focused: false,
                    children: vec![],
                }
            }
        };
        let a = &n.a11y;
        A11yNode {
            role: a.role,
            label: a.label.clone(),
            value: a.value.clone(),
            description: a.description.clone(),
            disabled: a.disabled || n.widget.is_disabled(),
            checked: a.checked,
            level: a.level,
            focused: n.state.focused,
            children: n.children.iter().map(|c| self.a11y_of(*c)).collect(),
        }
    }

    /// Indented text dump of the mounted tree (for debugging and tests).
    pub fn debug_tree(&self) -> String {
        let mut out = String::new();
        if let Some(root) = self.root {
            self.dump(root, 0, &mut out);
        }
        out
    }

    fn dump(&self, id: Id<Node>, depth: usize, out: &mut String) {
        if let Some(n) = self.arena.get(id) {
            let r = n.rect;
            out.push_str(&format!(
                "{}{} {} rect=({:.0},{:.0},{:.0}x{:.0}){}",
                "  ".repeat(depth),
                n.widget.name(),
                n.id,
                r.x,
                r.y,
                r.w,
                r.h,
                n.key.as_ref().map(|k| format!(" key={k}")).unwrap_or_default()
            ));
            if n.dirty {
                out.push_str(" *dirty*");
            }
            out.push('\n');
            for c in &n.children {
                self.dump(*c, depth + 1, out);
            }
        }
    }

    // -----------------------------------------------------------------------
    // Focus
    // -----------------------------------------------------------------------

    fn focusables_in(&self, id: Id<Node>, out: &mut Vec<Id<Node>>) {
        if let Some(n) = self.arena.get(id) {
            if n.widget.is_focusable() && !n.widget.is_disabled() && n.visible {
                out.push(id);
            }
            for c in &n.children {
                self.focusables_in(*c, out);
            }
        }
    }

    /// Focusable nodes in tab order. When a dialog or sheet is open, only its
    /// subtree participates (modal focus trap).
    pub fn focus_order(&self) -> Vec<Id<Node>> {
        let mut out = Vec::new();
        if let Some(overlay) = self.modal_overlay() {
            self.focusables_in(overlay, &mut out);
            return out;
        }
        if let Some(root) = self.root {
            self.focusables_in(root, &mut out);
        }
        out
    }

    /// The topmost open dialog/sheet overlay, if any.
    pub fn modal_overlay(&self) -> Option<Id<Node>> {
        self.overlays.iter().rev().find(|id| {
            self.arena
                .get(**id)
                .map(|n| matches!(n.widget, Widget::Dialog(_) | Widget::Sheet(_)))
                .unwrap_or(false)
        }).copied()
    }

    /// Move focus to `id` (or clear it). `visible` shows the focus ring.
    pub fn set_focus(&mut self, id: Option<Id<Node>>, visible: bool) {
        let old = self.focus;
        if old == id {
            self.focus_visible = visible;
            return;
        }
        if let Some(o) = old {
            if let Some(n) = self.arena.get_mut(o) {
                n.state.focused = false;
                n.paint_dirty = true;
            }
        }
        self.focus = id;
        self.focus_visible = visible;
        if let Some(nid) = id {
            if let Some(n) = self.arena.get_mut(nid) {
                n.state.focused = true;
                n.paint_dirty = true;
            }
        }
    }

    /// Move focus by `delta` steps in the tab order (wraps around).
    pub fn focus_step(&mut self, delta: isize) -> Option<Id<Node>> {
        let order = self.focus_order();
        if order.is_empty() {
            self.set_focus(None, true);
            return None;
        }
        let cur = self.focus.and_then(|f| order.iter().position(|id| *id == f));
        let next = match cur {
            Some(i) => ((i as isize + delta).rem_euclid(order.len() as isize)) as usize,
            None => {
                if delta >= 0 {
                    0
                } else {
                    order.len() - 1
                }
            }
        };
        let id = order[next];
        self.set_focus(Some(id), true);
        Some(id)
    }

    // -----------------------------------------------------------------------
    // Event dispatch
    // -----------------------------------------------------------------------

    /// Handle an event and produce the render commands for the new frame.
    pub fn dispatch(&mut self, event: Event) -> Vec<RenderCommand> {
        self.handle_event(event);
        self.frame()
    }

    /// Process pending dirty nodes and paint the current frame.
    pub fn frame(&mut self) -> Vec<RenderCommand> {
        let t0 = Instant::now();
        self.layout_gen = self.layout_gen.wrapping_add(1).max(1);
        if !self.laid_out {
            self.relayout_all();
        } else {
            self.process_dirty();
        }
        let t_layout = Instant::now();
        let cmds = self.paint_frame();
        let t_end = Instant::now();
        self.stats.frames += 1;
        self.stats.commands = cmds.len();
        self.stats.layout_ms = (t_layout - t0).as_secs_f32() * 1000.0;
        self.stats.paint_ms = (t_end - t_layout).as_secs_f32() * 1000.0;
        self.stats.frame_ms = (t_end - t0).as_secs_f32() * 1000.0;
        cmds
    }

    /// Render commands without dispatching an event.
    pub fn render_commands(&mut self) -> Vec<RenderCommand> {
        self.frame()
    }

    fn handle_event(&mut self, event: Event) {
        match event.kind {
            EventKind::PointerMove { x, y } => {
                self.pointer = (x, y);
                if let Some(drag) = self.drag {
                    self.slider_set_from_x(drag, x);
                    return;
                }
                let target = self.interactive_at(x, y);
                self.update_hover(target);
            }
            EventKind::PointerDown { x, y, button } => {
                self.pointer = (x, y);
                if button != MouseButton::Left {
                    return;
                }
                // 1. Open dropdown popups capture clicks first.
                if self.popup_click(x, y) {
                    return;
                }
                // 2. Overlays.
                match self.hit_test(x, y) {
                    HitResult::Scrim(oid) => {
                        self.dismiss_overlay(oid);
                        return;
                    }
                    HitResult::Hit(id) => {
                        let target = self.interactive_from(id);
                        self.set_pressed(target);
                        match target {
                            Some(t) => {
                                let focusable = self.arena.get(t).map(|n| n.widget.is_focusable()).unwrap_or(false);
                                if focusable {
                                    self.set_focus(Some(t), false);
                                } else if let Some(f) = self.focus {
                                    if !self.is_ancestor(f, t) && !self.is_ancestor(t, f) {
                                        self.set_focus(None, false);
                                    }
                                } else {
                                    self.set_focus(None, false);
                                }
                                if self.arena.get(t).map(|n| matches!(n.widget, Widget::Slider(_))).unwrap_or(false) {
                                    self.drag = Some(t);
                                    self.slider_set_from_x(t, x);
                                }
                            }
                            None => self.set_focus(None, false),
                        }
                    }
                    HitResult::None => {
                        self.set_pressed(None);
                        self.set_focus(None, false);
                    }
                }
            }
            EventKind::PointerUp { x, y, .. } => {
                self.pointer = (x, y);
                let pressed = self.pressed.take();
                if let Some(p) = pressed {
                    if let Some(n) = self.arena.get_mut(p) {
                        n.state.pressed = false;
                        n.paint_dirty = true;
                    }
                }
                let was_drag = self.drag.take();
                if let Some(d) = was_drag {
                    if let Some(n) = self.arena.get_mut(d) {
                        n.state.pressed = false;
                        n.paint_dirty = true;
                    }
                    return;
                }
                let target = self.interactive_at(x, y);
                if let (Some(p), Some(t)) = (pressed, target) {
                    if p == t {
                        self.activate(t, x, y);
                    }
                }
                let hover = self.interactive_at(x, y);
                self.update_hover(hover);
            }
            EventKind::PointerLeave => {
                self.update_hover(None);
            }
            EventKind::KeyDown(key) => self.handle_key(key, event.shift, event.ctrl),
            EventKind::KeyUp(_) => {}
            EventKind::TextInput(text) => self.handle_text_input(&text),
            EventKind::Scroll { x, y, dx, dy } => {
                self.handle_scroll(x, y, dx, dy);
            }
            EventKind::Resize { width, height } => {
                self.resize(width, height);
            }
        }
    }

    fn set_pressed(&mut self, target: Option<Id<Node>>) {
        if self.pressed == target {
            return;
        }
        if let Some(old) = self.pressed {
            if let Some(n) = self.arena.get_mut(old) {
                n.state.pressed = false;
                n.paint_dirty = true;
            }
        }
        self.pressed = target;
        if let Some(t) = target {
            if let Some(n) = self.arena.get_mut(t) {
                n.state.pressed = true;
                n.paint_dirty = true;
            }
        }
    }

    fn update_hover(&mut self, target: Option<Id<Node>>) {
        if self.hovered == target {
            return;
        }
        if let Some(old) = self.hovered {
            if let Some(n) = self.arena.get_mut(old) {
                n.state.hovered = false;
                n.paint_dirty = true;
            }
        }
        self.hovered = target;
        if let Some(t) = target {
            if let Some(n) = self.arena.get_mut(t) {
                n.state.hovered = true;
                n.paint_dirty = true;
            }
        }
    }

    fn dismiss_overlay(&mut self, id: Id<Node>) {
        let cb = self.arena.get(id).and_then(|n| match &n.widget {
            Widget::Dialog(p) => Some((p.open.clone(), p.on_dismiss.clone())),
            Widget::Sheet(p) => Some((p.open.clone(), p.on_dismiss.clone())),
            Widget::Toast(p) => Some((p.visible.clone(), p.on_dismiss.clone())),
            _ => None,
        });
        if let Some((open, cb)) = cb {
            if let Some(cb) = cb {
                cb();
            } else {
                open.set(false);
            }
        }
    }

    // -----------------------------------------------------------------------
    // Hit testing
    // -----------------------------------------------------------------------

    fn hit_test(&self, x: f32, y: f32) -> HitResult {
        // Overlays first, topmost first.
        for oid in self.overlays.iter().rev() {
            if let Some(n) = self.arena.get(*oid) {
                if n.rect.contains(x, y) {
                    return match self.hit_test_node(*oid, x, y) {
                        Some(id) => HitResult::Hit(id),
                        None => HitResult::Hit(*oid),
                    };
                }
                match n.widget {
                    Widget::Dialog(_) | Widget::Sheet(_) => return HitResult::Scrim(*oid),
                    _ => {}
                }
            }
        }
        if let Some(root) = self.root {
            if let Some(id) = self.hit_test_node(root, x, y) {
                return HitResult::Hit(id);
            }
        }
        HitResult::None
    }

    fn hit_test_node(&self, id: Id<Node>, x: f32, y: f32) -> Option<Id<Node>> {
        let n = self.arena.get(id)?;
        if !n.visible {
            return None;
        }
        let clips = matches!(n.widget, Widget::Scroll(_) | Widget::List(_) | Widget::Table(_));
        if clips && !n.rect.contains(x, y) {
            return None;
        }
        if !n.rect.contains(x, y) {
            return None;
        }
        for c in n.children.iter().rev() {
            if let Some(found) = self.hit_test_node(*c, x, y) {
                return Some(found);
            }
        }
        Some(id)
    }

    /// Deepest hit node, then walk up to the nearest interactive target.
    fn interactive_at(&self, x: f32, y: f32) -> Option<Id<Node>> {
        match self.hit_test(x, y) {
            HitResult::Hit(id) => self.interactive_from(id),
            _ => None,
        }
    }

    fn interactive_from(&self, id: Id<Node>) -> Option<Id<Node>> {
        let mut cur = Some(id);
        while let Some(c) = cur {
            let n = self.arena.get(c)?;
            let interactive = n.on_click.is_some()
                || matches!(
                    n.widget,
                    Widget::Checkbox(_)
                        | Widget::Radio(_)
                        | Widget::Switch(_)
                        | Widget::Slider(_)
                        | Widget::TextInput(_)
                        | Widget::TextArea(_)
                        | Widget::Dropdown(_)
                        | Widget::Tabs(_)
                        | Widget::List(_)
                        | Widget::Menu(_)
                );
            if interactive && !n.widget.is_disabled() {
                return Some(c);
            }
            cur = n.parent;
        }
        None
    }

    // -----------------------------------------------------------------------
    // Activation
    // -----------------------------------------------------------------------

    fn activate(&mut self, id: Id<Node>, x: f32, y: f32) {
        let widget = match self.arena.get(id) {
            Some(n) => n.widget.clone(),
            None => return,
        };
        let click = self.arena.get(id).and_then(|n| n.on_click.clone());
        let rect = self.arena.get(id).map(|n| n.rect).unwrap_or(Rect::ZERO);
        match widget {
            Widget::Button(_) | Widget::IconButton(_) => {
                if let Some(cb) = click {
                    cb();
                }
            }
            Widget::Checkbox(p) => {
                p.checked.set(!p.checked.get());
                if let Some(cb) = p.on_change {
                    cb();
                }
                if let Some(cb) = click {
                    cb();
                }
            }
            Widget::Switch(p) => {
                p.checked.set(!p.checked.get());
                if let Some(cb) = p.on_change {
                    cb();
                }
                if let Some(cb) = click {
                    cb();
                }
            }
            Widget::Radio(p) => {
                p.selected.set(p.index);
                if let Some(cb) = p.on_change {
                    cb();
                }
                if let Some(cb) = click {
                    cb();
                }
            }
            Widget::Tabs(p) => {
                if let Some(idx) = self.tab_index_at(id, x) {
                    p.active.set(idx);
                    if let Some(cb) = p.on_change {
                        cb();
                    }
                }
            }
            Widget::List(p) => {
                let offset = self.arena.get(id).map(|n| n.scroll.1).unwrap_or(0.0);
                let local_y = y - rect.y + offset;
                if local_y >= 0.0 {
                    let idx = (local_y / p.item_height.max(1.0)) as usize;
                    if idx < p.items.len() {
                        p.selected.set(idx);
                        if let Some(cb) = p.on_select {
                            cb(idx);
                        }
                        if let Some(cb) = click {
                            cb();
                        }
                    }
                }
            }
            Widget::Menu(p) => {
                let local_y = y - rect.y - 6.0;
                if local_y >= 0.0 {
                    let idx = (local_y / 34.0) as usize;
                    if let Some(item) = p.items.get(idx) {
                        if !item.disabled {
                            if let Some(cb) = p.on_select {
                                cb(idx);
                            }
                            if let Some(cb) = click {
                                cb();
                            }
                        }
                    }
                }
            }
            Widget::Dropdown(p) => {
                p.open.set(!p.open.get());
                if let Some(cb) = click {
                    cb();
                }
            }
            _ => {
                if let Some(cb) = click {
                    cb();
                }
            }
        }
    }

    fn tab_index_at(&self, id: Id<Node>, x: f32) -> Option<usize> {
        let n = self.arena.get(id)?;
        if !matches!(&n.widget, Widget::Tabs(_)) {
            return None;
        }
        let widths = self.tab_widths(id);
        let mut cx = n.rect.x;
        for (i, w) in widths.iter().enumerate() {
            if x >= cx && x < cx + w {
                return Some(i);
            }
            cx += w;
        }
        if widths.is_empty() {
            None
        } else {
            Some(widths.len() - 1)
        }
    }

    /// Width of each tab header of a `Tabs` node, in declaration order.
    pub fn tab_widths(&self, id: Id<Node>) -> Vec<f32> {
        let n = match self.arena.get(id) {
            Some(n) => n,
            None => return Vec::new(),
        };
        let p = match &n.widget {
            Widget::Tabs(p) => p,
            _ => return Vec::new(),
        };
        let pad = if matches!(p.variant, crate::widget::TabsVariant::Pills) { 14.0 } else { 14.0 };
        p.tabs
            .iter()
            .map(|t| self.measure.measure(t, 13.5, crate::theme::Weight::Medium, None).0 + pad * 2.0)
            .collect()
    }

    fn popup_click(&mut self, x: f32, y: f32) -> bool {
        // Dropdowns with an open popup, in paint order (reverse tree order).
        let ids: Vec<Id<Node>> = self.arena.iter().filter(|(_, n)| !n.popup.is_empty()).map(|(id, _)| id).collect();
        for id in ids.into_iter().rev() {
            let popup = self.arena.get(id).map(|n| n.popup.clone()).unwrap_or_default();
            for (i, r) in popup.iter().enumerate() {
                if r.contains(x, y) {
                    if let Some(n) = self.arena.get(id) {
                        if let Widget::Dropdown(p) = &n.widget {
                            p.selected.set(i);
                            p.open.set(false);
                            if let Some(cb) = p.on_change.clone() {
                                cb();
                            }
                        }
                    }
                    return true;
                }
            }
            // Click outside an open popup closes it.
            if let Some(n) = self.arena.get(id) {
                if let Widget::Dropdown(p) = &n.widget {
                    if p.open.get() {
                        p.open.set(false);
                        return false;
                    }
                }
            }
        }
        false
    }

    // -----------------------------------------------------------------------
    // Keyboard and text input
    // -----------------------------------------------------------------------

    fn handle_key(&mut self, key: Key, shift: bool, _ctrl: bool) {
        match key {
            Key::Tab => {
                self.focus_step(if shift { -1 } else { 1 });
            }
            Key::Escape => {
                if let Some(overlay) = self.modal_overlay() {
                    self.dismiss_overlay(overlay);
                } else if let Some(open_dd) = self.find(|n| match &n.widget {
                    Widget::Dropdown(p) => p.open.get(),
                    _ => false,
                }) {
                    if let Some(n) = self.arena.get(open_dd) {
                        if let Widget::Dropdown(p) = &n.widget {
                            p.open.set(false);
                        }
                    }
                } else {
                    self.set_focus(None, self.focus_visible);
                }
            }
            Key::Enter | Key::Space => {
                let Some(f) = self.focus else { return };
                let widget = match self.arena.get(f) {
                    Some(n) => n.widget.clone(),
                    None => return,
                };
                match &widget {
                    Widget::TextInput(p) => {
                        if key == Key::Enter {
                            if let Some(cb) = p.on_submit.clone() {
                                cb();
                            }
                        }
                    }
                    Widget::TextArea(_) => {
                        if key == Key::Enter {
                            self.append_text(f, "\n");
                        }
                    }
                    Widget::Button(_) | Widget::IconButton(_) | Widget::Checkbox(_) | Widget::Switch(_) | Widget::Radio(_) | Widget::Dropdown(_) => {
                        let r = self.arena.get(f).map(|n| n.rect).unwrap_or(Rect::ZERO);
                        self.activate(f, r.center_x(), r.center_y());
                    }
                    Widget::Tabs(_) => {
                        if key == Key::Space {
                            let r = self.arena.get(f).map(|n| n.rect).unwrap_or(Rect::ZERO);
                            self.activate(f, r.center_x(), r.center_y());
                        }
                    }
                    _ => {}
                }
            }
            Key::Backspace => {
                if let Some(f) = self.focus {
                    let is_text = self.arena.get(f).map(|n| matches!(n.widget, Widget::TextInput(_) | Widget::TextArea(_))).unwrap_or(false);
                    if is_text {
                        let value = self.text_of(f).unwrap_or_default();
                        let mut chars: Vec<char> = value.chars().collect();
                        if chars.pop().is_some() {
                            let new_value: String = chars.into_iter().collect();
                            self.set_text_value(f, new_value);
                        }
                    }
                }
            }
            Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown | Key::Home | Key::End => {
                let Some(f) = self.focus else { return };
                let widget = match self.arena.get(f) {
                    Some(n) => n.widget.clone(),
                    None => return,
                };
                match widget {
                    Widget::Slider(p) => {
                        let dir = match key {
                            Key::ArrowLeft | Key::ArrowDown => -1.0,
                            Key::ArrowRight | Key::ArrowUp => 1.0,
                            Key::Home => -1e9,
                            Key::End => 1e9,
                            _ => 0.0,
                        };
                        let v = if key == Key::Home {
                            p.min
                        } else if key == Key::End {
                            p.max
                        } else {
                            (p.value.get() + dir * p.step).clamp(p.min, p.max)
                        };
                        p.value.set(v);
                        if let Some(cb) = p.on_change {
                            cb();
                        }
                    }
                    Widget::Tabs(p) => {
                        let n = p.tabs.len();
                        if n > 0 {
                            let cur = p.active.get().min(n - 1);
                            let next = match key {
                                Key::ArrowLeft => (cur + n - 1) % n,
                                Key::ArrowRight => (cur + 1) % n,
                                Key::Home => 0,
                                Key::End => n - 1,
                                _ => cur,
                            };
                            if next != cur {
                                p.active.set(next);
                                if let Some(cb) = p.on_change {
                                    cb();
                                }
                            }
                        }
                    }
                    Widget::Radio(p) => {
                        let n = self.count_radios(f);
                        if n > 0 {
                            let cur = p.selected.get();
                            let next = match key {
                                Key::ArrowUp | Key::ArrowLeft => cur.saturating_sub(1),
                                Key::ArrowDown | Key::ArrowRight => (cur + 1).min(n - 1),
                                _ => cur,
                            };
                            if next != cur {
                                p.selected.set(next);
                                if let Some(cb) = p.on_change {
                                    cb();
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            Key::Delete => {
                if let Some(f) = self.focus {
                    let is_text = self.arena.get(f).map(|n| matches!(n.widget, Widget::TextInput(_) | Widget::TextArea(_))).unwrap_or(false);
                    if is_text {
                        self.set_text_value(f, String::new());
                    }
                }
            }
            Key::Char(_) => {}
        }
    }

    fn count_radios(&self, id: Id<Node>) -> usize {
        let n = match self.arena.get(id) {
            Some(n) => n,
            None => return 0,
        };
        match (&n.widget, n.parent) {
            (Widget::Radio(p), Some(parent)) => self
                .arena
                .get(parent)
                .map(|pn| {
                    pn.children
                        .iter()
                        .filter(|c| {
                            self.arena
                                .get(**c)
                                .map(|cn| match &cn.widget {
                                    Widget::Radio(q) => q.selected.ptr_eq(&p.selected),
                                    _ => false,
                                })
                                .unwrap_or(false)
                        })
                        .count()
                })
                .unwrap_or(1),
            _ => 1,
        }
    }

    fn append_text(&mut self, id: Id<Node>, text: &str) {
        let value = self.text_of(id).unwrap_or_default();
        self.set_text_value(id, format!("{value}{text}"));
    }

    fn set_text_value(&mut self, id: Id<Node>, value: String) {
        let cb = match self.arena.get(id).map(|n| n.widget.clone()) {
            Some(Widget::TextInput(p)) => {
                p.value.set(value);
                p.on_change
            }
            Some(Widget::TextArea(p)) => {
                p.value.set(value);
                p.on_change
            }
            _ => None,
        };
        if let Some(cb) = cb {
            cb();
        }
    }

    fn handle_text_input(&mut self, text: &str) {
        let Some(f) = self.focus else { return };
        let is_text = self
            .arena
            .get(f)
            .map(|n| matches!(n.widget, Widget::TextInput(_) | Widget::TextArea(_)) && !n.widget.is_disabled())
            .unwrap_or(false);
        if !is_text {
            return;
        }
        let sanitized: String = match self.arena.get(f).map(|n| matches!(n.widget, Widget::TextInput(_))) {
            Some(true) => text.chars().filter(|c| !c.is_control()).collect(),
            _ => text.to_string(),
        };
        if sanitized.is_empty() {
            return;
        }
        self.append_text(f, &sanitized);
    }

    fn slider_set_from_x(&mut self, id: Id<Node>, x: f32) {
        let (props, rect) = match self.arena.get(id) {
            Some(n) => match &n.widget {
                Widget::Slider(p) => (p.clone(), n.rect),
                _ => return,
            },
            None => return,
        };
        let thumb = 8.0;
        let track = (rect.w - thumb * 2.0).max(1.0);
        let t = ((x - rect.x - thumb) / track).clamp(0.0, 1.0);
        let raw = props.min + t * (props.max - props.min);
        let value = if props.step > 0.0 {
            let steps = ((raw - props.min) / props.step).round();
            (props.min + steps * props.step).clamp(props.min, props.max)
        } else {
            raw
        };
        props.value.set(value);
        if let Some(cb) = props.on_change {
            cb();
        }
    }

    fn handle_scroll(&mut self, x: f32, y: f32, dx: f32, dy: f32) {
        let Some(hit) = self.hit_test_node_any(x, y) else { return };
        let mut cur = Some(hit);
        while let Some(c) = cur {
            let Some(n) = self.arena.get(c) else { break };
            match &n.widget {
                Widget::Scroll(p) => {
                    let (mut sx, mut sy) = n.scroll;
                    if matches!(p.direction, ScrollDirection::Vertical | ScrollDirection::Both) {
                        sy += dy;
                    }
                    if matches!(p.direction, ScrollDirection::Horizontal | ScrollDirection::Both) {
                        sx += dx;
                    }
                    self.set_scroll(c, sx, sy);
                    return;
                }
                Widget::List(_) => {
                    let sy = n.scroll.1 + dy;
                    self.set_scroll(c, 0.0, sy);
                    return;
                }
                _ => {}
            }
            cur = n.parent;
        }
    }

    fn hit_test_node_any(&self, x: f32, y: f32) -> Option<Id<Node>> {
        // Scroll events ignore overlay scrims.
        if let Some(root) = self.root {
            for oid in self.overlays.iter().rev() {
                if let Some(n) = self.arena.get(*oid) {
                    if n.rect.contains(x, y) {
                        return self.hit_test_node(*oid, x, y);
                    }
                }
            }
            return self.hit_test_node(root, x, y);
        }
        None
    }

    /// Set the scroll offset of a scroll container / list, clamped to content.
    pub fn set_scroll(&mut self, id: Id<Node>, sx: f32, sy: f32) {
        if let Some(n) = self.arena.get_mut(id) {
            let inner = n.rect.inset(n.layout_style.padding);
            let max_x = (n.content_size.0 - inner.w).max(0.0);
            let max_y = (n.content_size.1 - inner.h).max(0.0);
            let nx = if matches!(n.widget, Widget::List(_)) { 0.0 } else { sx.clamp(0.0, max_x) };
            let ny = sy.clamp(0.0, max_y);
            if (nx - n.scroll.0).abs() > 0.001 || (ny - n.scroll.1).abs() > 0.001 {
                n.scroll = (nx, ny);
                n.dirty = true;
                n.paint_dirty = true;
            }
        }
    }

    /// Scroll offset of a scroll container / list.
    pub fn scroll_offset(&self, id: Id<Node>) -> (f32, f32) {
        self.arena.get(id).map(|n| n.scroll).unwrap_or((0.0, 0.0))
    }

    /// Move a node's scroll container by `(dx, dy)` (convenience for tests).
    pub fn scroll_by(&mut self, id: Id<Node>, dx: f32, dy: f32) {
        let (sx, sy) = self.scroll_offset(id);
        self.set_scroll(id, sx + dx, sy + dy);
    }

    // -----------------------------------------------------------------------
    // Layout entry points (implemented in layout_engine.rs)
    // -----------------------------------------------------------------------

    /// Full relayout of the tree from the root, plus overlays.
    pub fn relayout_all(&mut self) {
        self.layout_gen = self.layout_gen.wrapping_add(1).max(1);
        if let Some(root) = self.root {
            self.layout_node(root, 0.0, 0.0, self.width, self.height);
        }
        self.layout_overlays();
        self.laid_out = true;
    }

    /// Relayout only the dirty subtrees; bubbles up when a subtree's size
    /// changed. Returns the number of dirty roots processed.
    pub fn process_dirty(&mut self) -> usize {
        let mut processed = 0;
        let mut overlay_dirty = false;
        for _round in 0..64 {
            let nodes = self.dirty.borrow_mut().take();
            if nodes.is_empty() {
                break;
            }
            let mut live: Vec<Id<Node>> = nodes.into_iter().filter(|id| self.arena.contains(*id)).collect();
            live.sort_by_key(|id| self.depth(*id));
            live.dedup();
            // Keep only nodes with no ancestor in the set.
            let all = live.clone();
            let mut roots: Vec<Id<Node>> = Vec::new();
            for id in live {
                let has_ancestor = all.iter().any(|a| *a != id && self.is_ancestor(*a, id));
                if !has_ancestor {
                    roots.push(id);
                }
            }
            if roots.is_empty() {
                break;
            }
            for id in &roots {
                let is_overlay = self.arena.get(*id).map(|n| n.widget.is_overlay()).unwrap_or(false);
                if is_overlay {
                    overlay_dirty = true;
                    continue;
                }
                processed += 1;
                self.relayout_node_from_parent(*id);
            }
            if overlay_dirty {
                self.layout_overlays();
            }
        }
        self.stats.dirty_roots = processed;
        processed
    }

    fn relayout_node_from_parent(&mut self, id: Id<Node>) {
        let (parent, old_rect, ls) = match self.arena.get(id) {
            Some(n) => (n.parent, n.rect, n.layout_style.clone()),
            None => return,
        };
        let Some(parent) = parent else {
            self.layout_node(id, 0.0, 0.0, self.width, self.height);
            return;
        };
        let (inner, parent_kind, parent_gap) = match self.arena.get(parent) {
            Some(p) => {
                let inner = p.rect.inset(p.layout_style.padding);
                (inner, p.widget.name(), p.layout_style.gap)
            }
            None => return,
        };
        let _ = parent_gap;
        let (avail_w, avail_h) = match parent_kind {
            "column" | "card" | "scroll" => (Some(inner.w), None),
            "row" => (None, Some(inner.h)),
            "stack" | "grid" => (Some(inner.w), Some(inner.h)),
            _ => (Some(inner.w), None),
        };
        let (mut w, h) = self.measure_node(id, avail_w, avail_h);
        if ls.position == Position::Absolute {
            let x = ls.inset_left.map(|l| inner.x + l).or_else(|| ls.inset_right.map(|r| inner.right() - r - w)).unwrap_or(old_rect.x);
            let y = ls.inset_top.map(|t| inner.y + t).or_else(|| ls.inset_bottom.map(|b| inner.bottom() - b - h)).unwrap_or(old_rect.y);
            self.layout_node(id, x, y, w, h);
            return;
        }
        if parent_kind == "row" && (ls.grow > 0.0 || ls.width == Size::Fill) {
            w = old_rect.w;
        }
        let x = old_rect.x;
        let y = old_rect.y;
        self.layout_node(id, x, y, w, h);
        let new_rect = self.arena.get(id).map(|n| n.rect).unwrap_or(old_rect);
        if (new_rect.w - old_rect.w).abs() > 0.01 || (new_rect.h - old_rect.h).abs() > 0.01 {
            self.dirty.borrow_mut().mark(parent);
        }
    }
}

impl Default for Ui {
    fn default() -> Self {
        Ui::new(Theme::light(), 800.0, 600.0)
    }
}

/// Default padding used by overlay dialogs.
pub(crate) const OVERLAY_TITLE_H: f32 = 60.0;
pub(crate) const OVERLAY_PAD: f32 = 24.0;

/// Body rectangle of a dialog / sheet below its title area.
pub(crate) fn overlay_body_rect(rect: Rect, title_h: f32) -> Rect {
    Rect::new(
        rect.x + OVERLAY_PAD,
        rect.y + title_h,
        (rect.w - OVERLAY_PAD * 2.0).max(0.0),
        (rect.h - title_h - OVERLAY_PAD).max(0.0),
    )
}

