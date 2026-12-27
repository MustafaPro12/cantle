//! The `Ui` application object: arena + signals + dirty set + event loop.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::a11y::{A11y, A11yNode, Role};
use crate::animation::Easing;
use crate::components::*;
use crate::arena::{Arena, Id};
use crate::event::{Event, EventKind, Key, MouseButton};
use crate::layout::{EdgeInsets, Position, Rect, Size};
use crate::signal::Signal;
use crate::theme::{Color, Style, Weight};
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
    /// Damage rectangles reported by the last frame.
    pub damage_rects: usize,
    /// Total damaged area (in pixels², clamped to the window) of the last frame.
    pub damage_area: f32,
    /// Nodes whose cached command list was reused without walking them.
    pub cached_nodes: usize,
    /// Style transitions running when the last frame was painted.
    pub transitions: usize,
    /// Merged commands removed by the command-merging pass in the last frame.
    pub merged_commands: usize,
}

/// A time-based animation callback driven by [`Ui::tick`].
pub(crate) struct Driver {
    elapsed_ms: f32,
    duration_ms: f32,
    delay_ms: f32,
    easing: Easing,
    callback: Box<dyn FnMut(f32) -> bool>,
}

/// A running style transition for one node.
struct NodeTransition {
    from: Style,
    to: Style,
    elapsed_ms: f32,
    duration_ms: f32,
    delay_ms: f32,
    easing: Easing,
}

/// Commands of a static subtree kept between frames, plus how many nodes the
/// cached list covers (so cache hits can be reported as skipped nodes).
pub(crate) struct CachedPaint {
    pub(crate) cmds: Vec<RenderCommand>,
    pub(crate) nodes: usize,
}

/// Minimum number of commands a static subtree must emit before its command
/// list is worth caching.
pub(crate) const PAINT_CACHE_MIN: usize = 12;
/// Maximum number of damage rectangles before falling back to the full window.
const MAX_DAMAGE_RECTS: usize = 16;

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
    pub(crate) laid_out: bool,
    /// Milliseconds of animation time driven by [`Ui::tick`].
    clock_ms: f64,
    /// Disable style transitions and animation drivers (accessibility).
    reduced_motion: bool,
    /// Running time-based animation callbacks.
    drivers: Vec<Driver>,
    /// Style transitions currently running, keyed by node.
    transitions: HashMap<Id<Node>, NodeTransition>,
    /// Cached command lists for static subtrees.
    pub(crate) paint_cache: RefCell<HashMap<Id<Node>, CachedPaint>>,
    /// Nodes touched this frame: their subtree cache entries are invalid.
    /// Nodes whose own signal fired since the last frame: their content changed
    /// even if their layout box did not, so they repaint (and damage) themselves.
    signal_dirty: Rc<RefCell<Vec<Id<Node>>>>,
    /// Nodes served from the paint cache in the current frame.
    pub(crate) frame_cached: Cell<usize>,
    /// Damage accumulated between frames (for example from freed nodes).
    pending_damage: Vec<Rect>,
    pub(crate) layout_damage: Vec<Rect>,
    /// Force the next frame to report the whole window as damaged.
    needs_full_damage: bool,
    /// Damage rectangles reported by the last painted frame.
    last_damage: Vec<Rect>,
    /// Reused scratch buffer of per-node paint records (see `paint.rs`).
    pub(crate) paint_records: Vec<crate::paint::PaintRecord>,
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
            clock_ms: 0.0,
            reduced_motion: false,
            drivers: Vec::new(),
            transitions: HashMap::new(),
            paint_cache: RefCell::new(HashMap::new()),
            signal_dirty: Rc::new(RefCell::new(Vec::new())),
            frame_cached: Cell::new(0),
            pending_damage: Vec::new(),
            layout_damage: Vec::new(),
            needs_full_damage: true,
            last_damage: Vec::new(),
            paint_records: Vec::new(),
        }
    }

    // -----------------------------------------------------------------------
    // Animation clock
    // -----------------------------------------------------------------------

    /// Advance the animation clock by `dt_ms` milliseconds.
    ///
    /// Runs style transitions and the callbacks registered with
    /// [`Ui::animate`] / [`Ui::tween`]. Returns `true` when anything changed,
    /// i.e. another frame should be painted. Call it once per host frame with
    /// the elapsed wall-clock time.
    pub fn tick(&mut self, dt_ms: f32) -> bool {
        let dt = if dt_ms.is_finite() && dt_ms > 0.0 { dt_ms } else { 0.0 };
        self.clock_ms += dt as f64;
        let mut changed = false;
        if !self.drivers.is_empty() {
            let mut drivers = std::mem::take(&mut self.drivers);
            let mut keep = Vec::with_capacity(drivers.len());
            for mut d in drivers.drain(..) {
                d.elapsed_ms += dt;
                let total = d.delay_ms + d.duration_ms;
                let raw = if d.elapsed_ms <= d.delay_ms {
                    0.0
                } else if d.duration_ms <= 0.0 {
                    1.0
                } else {
                    ((d.elapsed_ms - d.delay_ms) / d.duration_ms).clamp(0.0, 1.0)
                };
                let t = d.easing.ease(raw);
                let again = (d.callback)(t);
                changed = true;
                if again && d.elapsed_ms < total {
                    keep.push(d);
                }
            }
            self.drivers = keep;
        }
        if !self.transitions.is_empty() {
            let ids: Vec<Id<Node>> = self.transitions.keys().copied().collect();
            let motion = self.theme.motion_scale.max(0.0);
            for id in ids {
                let (from, to, eased, finished, delay_ok) = match self.transitions.get_mut(&id) {
                    Some(tr) => {
                        tr.elapsed_ms += dt;
                        let dur = (tr.duration_ms * motion).max(0.0);
                        let raw = if tr.elapsed_ms <= tr.delay_ms {
                            0.0
                        } else if dur <= 0.0 {
                            1.0
                        } else {
                            ((tr.elapsed_ms - tr.delay_ms) / dur).clamp(0.0, 1.0)
                        };
                        let eased = tr.easing.ease(raw);
                        let finished = raw >= 1.0;
                        (tr.from.clone(), tr.to.clone(), eased, finished, tr.elapsed_ms > tr.delay_ms)
                    }
                    None => continue,
                };
                if let Some(n) = self.arena.get_mut(id) {
                    if finished {
                        n.anim_style = None;
                    } else if delay_ok {
                        n.anim_style = Some(Box::new(Style::interpolate(&from, &to, eased)));
                    }
                    n.paint_dirty = true;
                }
                if finished {
                    self.transitions.remove(&id);
                }
                changed = true;
            }
        }
        changed
    }

    /// Register a time-based animation. `callback` receives the eased progress
    /// in `0..=1` on every [`Ui::tick`] and returns `true` to keep running.
    pub fn animate(&mut self, duration_ms: f32, delay_ms: f32, easing: Easing, callback: impl FnMut(f32) -> bool + 'static) {
        self.drivers.push(Driver {
            elapsed_ms: 0.0,
            duration_ms: duration_ms.max(0.0),
            delay_ms: delay_ms.max(0.0),
            easing,
            callback: Box::new(callback),
        });
    }

    /// Animate a `Signal<f32>` from its current value (or `from`) to `to` over
    /// `duration_ms`, writing each eased step back into the signal.
    pub fn tween(&mut self, signal: Signal<f32>, from: f32, to: f32, duration_ms: f32, easing: Easing) {
        self.animate(duration_ms, 0.0, easing, move |t| {
            signal.set(from + (to - from) * t);
            true
        });
    }

    /// Milliseconds elapsed on the animation clock.
    pub fn time_ms(&self) -> f64 {
        self.clock_ms
    }

    /// True while a transition or animation driver is still running.
    pub fn is_animating(&self) -> bool {
        !self.drivers.is_empty() || !self.transitions.is_empty()
    }

    /// Number of style transitions currently running.
    pub fn transition_count(&self) -> usize {
        self.transitions.len()
    }

    /// Enable or disable reduced motion. Turning it on finishes every running
    /// transition and animation immediately at its end state; new transitions
    /// are skipped (styles jump straight to their target).
    pub fn set_reduced_motion(&mut self, reduced: bool) {
        self.reduced_motion = reduced;
        if reduced {
            let drivers = std::mem::take(&mut self.drivers);
            for mut d in drivers {
                (d.callback)(1.0);
            }
            let ids: Vec<Id<Node>> = self.transitions.keys().copied().collect();
            for id in ids {
                if let Some(n) = self.arena.get_mut(id) {
                    n.anim_style = None;
                    n.paint_dirty = true;
                }
            }
            self.transitions.clear();
        }
    }

    /// Whether reduced motion is enabled.
    pub fn reduced_motion(&self) -> bool {
        self.reduced_motion
    }

    /// Damage rectangles reported by the last painted frame. A host can pass
    /// these straight to `Surface::render_damaged`.
    pub fn last_damage(&self) -> &[Rect] {
        &self.last_damage
    }

    /// Replace the text measurer (e.g. with the font-accurate one from
    /// `cantle-ui-render`). Marks the tree for full relayout.
    pub fn set_measure(&mut self, measure: Rc<dyn TextMeasure>) {
        self.measure = measure;
        self.invalidate_all_caches();
        if let Some(root) = self.root {
            self.dirty.borrow_mut().mark(root);
        }
    }

    /// Drop every cached command list and force a full-window damage report.
    fn invalidate_all_caches(&mut self) {
        self.paint_cache.borrow_mut().clear();
        self.needs_full_damage = true;
    }

    /// Replace the theme and request a full relayout + repaint.
    pub fn set_theme(&mut self, theme: Theme) {
        self.theme = theme;
        self.invalidate_all_caches();
        if let Some(root) = self.root {
            if let Some(n) = self.arena.get_mut(root) {
                n.dirty = true;
                n.paint_dirty = true;
            }
            self.relayout_all();
        }
    }

    /// Resize the window.
    pub fn resize(&mut self, width: f32, height: f32) {
        self.width = width;
        self.height = height;
        self.invalidate_all_caches();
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
        self.transitions.clear();
        self.drivers.clear();
        self.paint_cache.borrow_mut().clear();
        self.needs_full_damage = true;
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

    fn merge_a11y(widget: &Widget, ov: Option<&A11y>) -> A11y {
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
        let signal_dirty = self.signal_dirty.clone();
        let mut subs = Vec::new();
        if let Some(node) = self.arena.get(id) {
            node.widget.tracks(&mut |t| {
                let dirty = dirty.clone();
                let signal_dirty = signal_dirty.clone();
                subs.push(t.subscribe_raw(Rc::new(move || {
                    dirty.borrow_mut().mark(id);
                    signal_dirty.borrow_mut().push(id);
                })));
            });
        }
        subs
    }

    fn build_node(&mut self, el: &Element, parent: Option<Id<Node>>) -> Id<Node> {
        let mut node = Node::new(Id::from_raw(0, 0), el.widget.clone(), el.layout.clone(), el.style.clone());
        node.key = el.key.clone();
        node.a11y = Self::merge_a11y(&el.widget, el.a11y.as_ref());
        node.a11y_override = el.a11y.clone().map(Box::new);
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
        let (children, bounds) = match self.arena.get(id) {
            Some(n) => (n.children.clone(), self.effect_bounds(n)),
            None => return,
        };
        // Whatever the subtree painted last frame is now stale: report its
        // area as damage so the host clears it.
        if bounds.w > 0.0 && bounds.h > 0.0 {
            self.pending_damage.push(bounds);
        }
        for c in children {
            self.free_subtree(c);
        }
        self.paint_cache.borrow_mut().remove(&id);
        self.transitions.remove(&id);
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
                (*n.style).clone(),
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
        let new_a11y = Self::merge_a11y(&el.widget, el.a11y.as_ref());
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
                n.a11y_override = el.a11y.clone().map(Box::new);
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
            let mut start: Option<(Style, crate::animation::Transition)> = None;
            if style_changed {
                if let Some(tr) = el.style.transition {
                    if !self.reduced_motion && old_style.visually_differs(&el.style) {
                        start = Some((old_style.clone(), tr));
                    }
                }
            }
            if let Some(n) = self.arena.get_mut(id) {
                n.layout_style = el.layout.clone();
                n.style = Box::new(el.style.clone());
            }
            if let Some((old, tr)) = start {
                let from = self
                    .arena
                    .get(id)
                    .and_then(|n| n.anim_style.as_deref().cloned())
                    .unwrap_or(old);
                if let Some(n) = self.arena.get_mut(id) {
                    n.anim_style = Some(Box::new(from.clone()));
                }
                self.transitions.insert(
                    id,
                    NodeTransition {
                        from,
                        to: el.style.clone(),
                        elapsed_ms: 0.0,
                        duration_ms: tr.duration_ms.max(0.0),
                        delay_ms: tr.delay_ms.max(0.0),
                        easing: tr.easing,
                    },
                );
            } else {
                self.transitions.remove(&id);
                if let Some(n) = self.arena.get_mut(id) {
                    n.anim_style = None;
                }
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

    /// Number of subtrees currently kept in the paint cache.
    pub fn cached_subtrees(&self) -> usize {
        self.paint_cache.borrow().len()
    }
    /// Mark every node for repaint on the next frame.
    ///
    /// Hosts need this when an immediate-mode `Canvas` closure reads state
    /// the engine cannot track (for example a signal captured by the
    /// closure): the canvas has no declarative binding, so the host asks for
    /// a repaint after changing that state. Cached subtrees are dropped for
    /// the frame and the damage rectangles cover the whole window.
    pub fn invalidate_paint(&mut self) {
        for (_, n) in self.arena.iter_mut() {
            n.paint_dirty = true;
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
    /// Mutable access to a mounted node. Hosts that drive custom canvas
    /// widgets use it together with [`Ui::invalidate_node`] to schedule a
    /// repaint of just that node.
    pub fn node_mut(&mut self, id: Id<Node>) -> Option<&mut Node> {
        self.arena.get_mut(id)
    }

    /// Schedule a repaint of one node's bounds on the next frame without
    /// touching the rest of the tree. Returns `false` when `id` is stale.
    ///
    /// The node's paint cache entry (and those of its ancestors) is dropped by
    /// the next [`Ui::frame_into`], so canvas closures inside it run again
    /// while sibling subtrees are replayed from the cache.
    pub fn invalidate_node(&mut self, id: Id<Node>) -> bool {
        match self.arena.get_mut(id) {
            Some(n) => {
                n.paint_dirty = true;
                true
            }
            None => false,
        }
    }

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
            children: n
                .children
                .iter()
                .filter(|c| !self.is_dismissed_alert(**c))
                .map(|c| self.a11y_of(*c))
                .collect(),
        }
    }

    /// A dismissible alert the user already closed is gone from the a11y tree.
    fn is_dismissed_alert(&self, id: Id<Node>) -> bool {
        matches!(self.arena.get(id).map(|n| &n.widget), Some(Widget::Alert(p)) if p.dismissed.get())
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
        self.handle_event_inner(event);
        self.frame()
    }

    /// Conservative painted bounds of a node (its rect expanded for shadows,
    /// blur and transform), used for damage tracking.
    fn effect_bounds(&self, n: &Node) -> Rect {
        self.effect_bounds_for(n, n.rect)
    }

    /// Like [`Self::effect_bounds`] but for an arbitrary rect (used to damage
    /// the previous position of a node that moved during layout).
    pub(crate) fn effect_bounds_for(&self, n: &Node, rect: Rect) -> Rect {
        let style = self.node_style(n);
        let mut r = rect;
        if let Some(list) = &style.shadows {
            let mut pad = 0.0f32;
            for s in list {
                if !s.inset {
                    pad = pad.max(s.blur * 1.5 + s.spread.abs() + s.x.abs().max(s.y.abs()));
                }
            }
            if pad > 0.0 {
                r = r.outset(EdgeInsets::all(pad + 1.0));
            }
        }
        if let Some(s) = &style.shadow {
            let pad = s.blur + s.y.abs().max(s.x.abs()) + 1.0;
            r = r.outset(EdgeInsets::all(pad));
        }
        if let Some(b) = style.blur {
            r = r.outset(EdgeInsets::all(b * 2.0 + 1.0));
        }
        if let Some(b) = style.backdrop_blur {
            r = r.outset(EdgeInsets::all(b * 2.0 + 1.0));
        }
        if let Some(t) = Self::node_transform(rect, style) {
            r = t.map_rect(r);
        }
        r
    }

    /// Merge overlapping damage rectangles and clamp them to the window.
    fn coalesce_damage(rects: Vec<Rect>, w: f32, h: f32) -> Vec<Rect> {
        let full = Rect::new(0.0, 0.0, w, h);
        let mut out: Vec<Rect> = Vec::new();
        for r in rects {
            let r = r.intersect(full);
            if r.w <= 0.0 || r.h <= 0.0 {
                continue;
            }
            let mut merged = r;
            let mut i = 0;
            while i < out.len() {
                let o = out[i];
                let overlap = o.x < merged.right() && merged.x < o.right() && o.y < merged.bottom() && merged.y < o.bottom();
                if overlap {
                    let u = Rect::new(
                        o.x.min(merged.x),
                        o.y.min(merged.y),
                        o.right().max(merged.right()) - o.x.min(merged.x),
                        o.bottom().max(merged.bottom()) - o.y.min(merged.y),
                    );
                    // Only merge when the union is not much larger than the parts.
                    if u.w * u.h <= (o.w * o.h + merged.w * merged.h) * 1.6 {
                        merged = u;
                        out.remove(i);
                        i = 0;
                        continue;
                    }
                }
                i += 1;
            }
            out.push(merged);
        }
        if out.len() > MAX_DAMAGE_RECTS {
            return vec![full];
        }
        out
    }

    /// Process pending dirty nodes and paint the current frame.
    pub fn frame(&mut self) -> Vec<RenderCommand> {
        let mut out = Vec::with_capacity(self.stats.commands + 64);
        self.frame_into(&mut out);
        out
    }

    /// Incremental frame: relayout only what changed, repaint only what is
    /// invalid (static subtrees come from the paint cache) and write the
    /// display list into `out`.
    ///
    /// Returns `true` when `out` was rewritten. When nothing changed since the
    /// previous frame, `out` is left untouched and `false` is returned so a
    /// host can skip rasterization entirely.
    pub fn frame_into(&mut self, out: &mut Vec<RenderCommand>) -> bool {
        let t0 = crate::clock::now_ms();
        self.layout_gen = self.layout_gen.wrapping_add(1).max(1);

        // 1. Collect every node that needs layout or paint work this frame.
        //    A node whose own signal fired has new content, so it repaints
        //    even when its box stays the same size.
        let signalled: Vec<Id<Node>> = std::mem::take(&mut *self.signal_dirty.borrow_mut());
        for id in signalled {
            if let Some(n) = self.arena.get_mut(id) {
                n.paint_dirty = true;
            }
        }
        let mut dirty_ids: Vec<Id<Node>> = Vec::new();
        for (id, n) in self.arena.iter() {
            if n.dirty || n.paint_dirty || n.anim_style.is_some() {
                dirty_ids.push(id);
            }
        }
        if !self.laid_out {
            self.needs_full_damage = true;
        }
        // Nothing changed and the host already holds the previous display
        // list: skip layout, paint and rasterization entirely.
        if dirty_ids.is_empty() && !self.needs_full_damage && self.laid_out && !out.is_empty() {
            return false;
        }

        // 2. Old painted bounds of the changing nodes contribute to damage.
        let mut damage: Vec<Rect> = self.pending_damage.drain(..).collect();
        let mut force_full = self.needs_full_damage || self.root.is_none();
        if !dirty_ids.is_empty() && !self.overlays.is_empty() {
            // An overlay changed: its scrim covers the window.
            force_full = true;
        }
        // Nodes that repaint themselves: their own content or style changed
        // (signal-driven content, hover/press/focus, prop changes) or a
        // transition is animating them. Nodes that only moved are reported by
        // the layout pass, removed nodes by `pending_damage`, and pure layout
        // containers do not damage their whole box.
        let mut repainted: Vec<Id<Node>> = Vec::new();
        for id in &dirty_ids {
            if let Some(n) = self.arena.get(*id) {
                if n.paint_dirty || n.anim_style.is_some() {
                    repainted.push(*id);
                    if !force_full {
                        damage.push(self.effect_bounds(n));
                    }
                }
            }
        }
        // 3. Layout: only dirty subtrees, unless nothing was laid out yet.
        if !self.laid_out {
            self.relayout_all();
            self.layout_damage.clear();
        } else {
            self.process_dirty();
            damage.append(&mut self.layout_damage);
        }
        let t_layout = crate::clock::now_ms();
        // 4. Invalidate cache entries for the changing nodes and their
        //    ancestors, and clear the dirty flags before painting so cached
        //    subtrees can be stored again on this frame.
        {
            let mut visited: HashSet<Id<Node>> = HashSet::new();
            let mut cache = self.paint_cache.borrow_mut();
            for id in &dirty_ids {
                let mut cur = Some(*id);
                while let Some(c) = cur {
                    if !visited.insert(c) {
                        break;
                    }
                    cache.remove(&c);
                    cur = self.arena.get(c).and_then(|n| n.parent);
                }
            }
        }
        for id in &dirty_ids {
            if let Some(n) = self.arena.get_mut(*id) {
                n.dirty = false;
                n.paint_dirty = false;
                // Refresh dynamic accessibility values (slider position,
                // selected tab, page number, ...) so screen readers always
                // read the current state, not the state at build time.
                n.a11y = Self::merge_a11y(&n.widget, n.a11y_override.as_deref());
            }
        }
        // 5. New painted bounds of the changed nodes.
        if !force_full {
            for id in &repainted {
                if let Some(n) = self.arena.get(*id) {
                    damage.push(self.effect_bounds(n));
                }
            }
        }
        self.needs_full_damage = false;
        self.last_damage = if force_full {
            self.layout_damage.clear();
            vec![Rect::new(0.0, 0.0, self.width, self.height)]
        } else {
            Self::coalesce_damage(damage, self.width, self.height)
        };

        // 6. Paint.
        self.frame_cached.set(0);
        out.clear();
        self.paint_frame(out);
        let merged = Self::merge_commands(out);
        let t_end = crate::clock::now_ms();

        let total_area: f32 = self.last_damage.iter().map(|r| r.w * r.h).sum();
        self.stats.frames += 1;
        self.stats.commands = out.len();
        self.stats.layout_ms = (t_layout - t0) as f32;
        self.stats.paint_ms = (t_end - t_layout) as f32;
        self.stats.frame_ms = (t_end - t0) as f32;
        self.stats.damage_rects = self.last_damage.len();
        self.stats.damage_area = total_area;
        self.stats.cached_nodes = self.frame_cached.get();
        self.stats.transitions = self.transitions.len();
        self.stats.merged_commands = merged;
        true
    }

    /// Merge adjacent compatible commands and drop fully transparent fills.
    /// Returns the number of commands removed.
    ///
    /// Works in place: commands are inspected by reference and only moved
    /// (swapped) when the compacted write position differs from the read
    /// position, so the pass performs no clones and no allocations.
    pub fn merge_commands(cmds: &mut Vec<RenderCommand>) -> usize {
        enum Action {
            Keep,
            Drop,
            MergeX(f32),
            MergeY(f32),
        }
        let before = cmds.len();
        let mut write = 0usize;
        for read in 0..before {
            // Decide what to do with `cmds[read]`. The borrow ends with the
            // match, before anything is mutated.
            let action = match &cmds[read] {
                RenderCommand::Rect { rect, color, radius, border, shadow } => {
                    let plain = *radius <= 0.0 && border.is_none() && shadow.is_none();
                    // Drop invisible fills.
                    if color.a == 0 && plain {
                        Action::Drop
                    } else if plain && color.a >= 255 && write > 0 {
                        // `write - 1` is always strictly before `read`.
                        let mut act = Action::Keep;
                        if let RenderCommand::Rect { rect: pr, color: pc, radius: pr_r, border: pb, shadow: ps } = &cmds[write - 1] {
                            if *pr_r <= 0.0 && pb.is_none() && ps.is_none() && *pc == *color {
                                let same_rows = (pr.y - rect.y).abs() < 1e-4 && (pr.h - rect.h).abs() < 1e-4;
                                let same_cols = (pr.x - rect.x).abs() < 1e-4 && (pr.w - rect.w).abs() < 1e-4;
                                if same_rows && (pr.x + pr.w - rect.x).abs() < 1e-4 {
                                    act = Action::MergeX(rect.w);
                                } else if same_cols && (pr.y + pr.h - rect.y).abs() < 1e-4 {
                                    act = Action::MergeY(rect.h);
                                }
                            }
                        }
                        act
                    } else {
                        Action::Keep
                    }
                }
                _ => Action::Keep,
            };
            match action {
                Action::Drop => continue,
                Action::MergeX(w) => {
                    if let RenderCommand::Rect { rect: pr, .. } = &mut cmds[write - 1] {
                        pr.w += w;
                    }
                    continue;
                }
                Action::MergeY(h) => {
                    if let RenderCommand::Rect { rect: pr, .. } = &mut cmds[write - 1] {
                        pr.h += h;
                    }
                    continue;
                }
                Action::Keep => {}
            }
            if write != read {
                cmds.swap(write, read);
            }
            write += 1;
        }
        cmds.truncate(write);
        before - write
    }

    /// Render commands without dispatching an event.
    pub fn render_commands(&mut self) -> Vec<RenderCommand> {
        self.frame()
    }

    /// Apply an input event without painting a frame.
    ///
    /// This is the non-allocating half of [`Ui::dispatch`]: the event updates
    /// signals, focus and dirty flags, and the next [`Ui::frame_into`] paints
    /// the result. Window and web hosts call it for every input event and
    /// draw once per animation frame instead of once per event.
    pub fn handle_event(&mut self, event: Event) {
        self.handle_event_inner(event);
    }
    fn handle_event_inner(&mut self, event: Event) {
        match event.kind {
            EventKind::PointerMove { x, y } => {
                self.pointer = (x, y);
                if let Some(drag) = self.drag {
                    let is_picker = self.arena.get(drag).map(|n| matches!(n.widget, Widget::ColorPicker(_))).unwrap_or(false);
                    if is_picker {
                        self.color_picker_set(drag, x, y);
                    } else {
                        self.slider_set_from_x(drag, x);
                    }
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
                                let widget_kind = self.arena.get(t).map(|n| n.widget.clone());
                                match widget_kind {
                                    Some(Widget::Slider(_)) => {
                                        self.drag = Some(t);
                                        self.slider_set_from_x(t, x);
                                    }
                                    Some(Widget::ColorPicker(_)) => {
                                        self.drag = Some(t);
                                        self.color_picker_set(t, x, y);
                                    }
                                    _ => {}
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
        // Map the pointer into the node's local space when the node (or an
        // ancestor) is transformed; children share this local space.
        let (lx, ly) = match Self::node_transform(n.rect, self.node_style(n)) {
            Some(t) => match t.inverse() {
                Some(inv) => inv.apply(x, y),
                None => return None,
            },
            None => (x, y),
        };
        let clips = matches!(n.widget, Widget::Scroll(_) | Widget::List(_) | Widget::Table(_) | Widget::VirtualList(_));
        if clips && !n.rect.contains(lx, ly) {
            return None;
        }
        // Children are tested before the node itself and are allowed to
        // extend beyond their parent (overflow is visible, like CSS), so a
        // translated or scaled child stays clickable where it is drawn.
        for c in n.children.iter().rev() {
            if let Some(found) = self.hit_test_node(*c, lx, ly) {
                return Some(found);
            }
        }
        if n.rect.contains(lx, ly) {
            Some(id)
        } else {
            None
        }
    }

    /// Convert a window-space point into the local space of node `id`,
    /// applying the inverse of every transform from the root down to it.
    fn local_point(&self, id: Id<Node>, x: f32, y: f32) -> (f32, f32) {
        let mut chain: Vec<Id<Node>> = Vec::new();
        let mut cur = Some(id);
        while let Some(c) = cur {
            let Some(n) = self.arena.get(c) else { break };
            chain.push(c);
            cur = n.parent;
        }
        let mut px = x;
        let mut py = y;
        for c in chain.iter().rev() {
            if let Some(n) = self.arena.get(*c) {
                if let Some(t) = Self::node_transform(n.rect, self.node_style(n)) {
                    if let Some(inv) = t.inverse() {
                        let (nx, ny) = inv.apply(px, py);
                        px = nx;
                        py = ny;
                    }
                }
            }
        }
        (px, py)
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
                        | Widget::Segmented(_)
                        | Widget::Rating(_)
                        | Widget::NumberInput(_)
                        | Widget::Collapsible(_)
                        | Widget::Chip(_)
                        | Widget::Pagination(_)
                        | Widget::ColorPicker(_)
                        | Widget::Stepper(_)
                        | Widget::VirtualList(_)
                )
                || matches!(&n.widget, Widget::Breadcrumb(p) if p.on_select.is_some())
                || matches!(&n.widget, Widget::Alert(p) if p.dismissible);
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
        let (x, y) = self.local_point(id, x, y);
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
            Widget::Segmented(p) => {
                if p.disabled || p.options.is_empty() {
                    return;
                }
                let mut cx = rect.x + 4.0;
                let mut hit = None;
                for (i, o) in p.options.iter().enumerate() {
                    let w = self.measure.measure(o, 13.0, Weight::Medium, None).0 + 26.0;
                    if x >= cx && x < cx + w {
                        hit = Some(i);
                        break;
                    }
                    cx += w;
                }
                let idx = hit.unwrap_or_else(|| p.selected.get().min(p.options.len() - 1));
                if idx != p.selected.get() || hit.is_some() {
                    p.selected.set(idx);
                    if let Some(cb) = p.on_change {
                        cb();
                    }
                }
                if let Some(cb) = click {
                    cb();
                }
            }
            Widget::Rating(p) => {
                if p.disabled {
                    return;
                }
                let cell = p.size + 4.0;
                let idx = (((x - rect.x) / cell).floor() as i64 + 1).clamp(1, p.max as i64) as u8;
                p.value.set(idx);
                if let Some(cb) = p.on_change {
                    cb();
                }
                if let Some(cb) = click {
                    cb();
                }
            }
            Widget::NumberInput(p) => {
                if p.disabled {
                    return;
                }
                let btn_w = 32.0;
                let delta = if x >= rect.right() - btn_w {
                    p.step
                } else if x >= rect.right() - btn_w * 2.0 {
                    -p.step
                } else {
                    0.0
                };
                if delta != 0.0 {
                    let v = (p.value.get() + delta).clamp(p.min, p.max);
                    p.value.set(v);
                    if let Some(cb) = p.on_change {
                        cb();
                    }
                }
                if let Some(cb) = click {
                    cb();
                }
            }
            Widget::Collapsible(p) => {
                if y <= rect.y + COLLAPSIBLE_HEADER {
                    p.open.set(!p.open.get());
                    if let Some(cb) = p.on_change {
                        cb();
                    }
                    if let Some(cb) = click {
                        cb();
                    }
                }
            }
            Widget::Alert(p) => {
                if p.dismissible && x >= rect.right() - 44.0 {
                    p.dismissed.set(true);
                    if let Some(cb) = p.on_dismiss {
                        cb();
                    }
                }
                if let Some(cb) = click {
                    cb();
                }
            }
            Widget::Chip(p) => {
                if p.disabled {
                    return;
                }
                if p.removable && x >= rect.right() - CHIP_REMOVE_W {
                    if let Some(cb) = p.on_remove {
                        cb();
                    }
                    return;
                }
                if let Some(s) = &p.selected {
                    s.set(!s.get());
                    if let Some(cb) = p.on_change {
                        cb();
                    }
                }
                if let Some(cb) = click {
                    cb();
                }
            }
            Widget::Pagination(p) => {
                let pages = p.pages.max(1);
                let cur = p.page.get().min(pages - 1);
                let (start, count) = pagination_window(pages, cur);
                let next = if x < rect.x + PAGINATION_ARROW {
                    cur.saturating_sub(1)
                } else if x >= rect.x + PAGINATION_ARROW + count as f32 * PAGINATION_BTN {
                    (cur + 1).min(pages - 1)
                } else {
                    let i = (((x - rect.x - PAGINATION_ARROW) / PAGINATION_BTN).floor().max(0.0) as usize).min(count.saturating_sub(1));
                    (start + i).min(pages - 1)
                };
                if next != cur {
                    p.page.set(next);
                    if let Some(cb) = p.on_change {
                        cb();
                    }
                }
                if let Some(cb) = click {
                    cb();
                }
            }
            Widget::Breadcrumb(p) => {
                let mut cx = rect.x;
                let mut hit = None;
                for (i, item) in p.items.iter().enumerate() {
                    let w = self.measure.measure(item, 13.5, Weight::Medium, None).0;
                    if x >= cx && x < cx + w {
                        hit = Some(i);
                        break;
                    }
                    cx += w + BREADCRUMB_GAP;
                }
                if let Some(i) = hit {
                    if i + 1 < p.items.len() {
                        if let Some(cb) = p.on_select.clone() {
                            cb(i);
                        }
                        if let Some(cb) = click {
                            cb();
                        }
                    }
                }
            }
            Widget::ColorPicker(_) => {
                self.color_picker_set(id, x, y);
            }
            Widget::Stepper(p) => {
                if p.steps.is_empty() {
                    return;
                }
                let seg = rect.w / p.steps.len() as f32;
                let idx = (((x - rect.x) / seg.max(1.0)).floor() as i64).clamp(0, p.steps.len() as i64 - 1) as usize;
                p.active.set(idx);
                if let Some(cb) = p.on_change {
                    cb();
                }
                if let Some(cb) = click {
                    cb();
                }
            }
            Widget::VirtualList(p) => {
                let offset = self.arena.get(id).map(|n| n.scroll.1).unwrap_or(0.0);
                let ly = y - rect.y + offset;
                if ly >= 0.0 {
                    let idx = (ly / p.row_height.max(1.0)) as usize;
                    if idx < p.count {
                        p.selected.set(Some(idx));
                        if let Some(cb) = p.on_select.clone() {
                            cb(idx);
                        }
                        if let Some(cb) = p.on_activate.clone() {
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
                    Widget::Collapsible(_) | Widget::Chip(_) => {
                        let r = self.arena.get(f).map(|n| n.rect).unwrap_or(Rect::ZERO);
                        self.activate(f, r.x + 8.0, r.y + 8.0);
                    }
                    Widget::Alert(p) => {
                        // Enter / Space dismisses a focused alert through its
                        // close button, the same hit zone a pointer click uses.
                        if p.dismissible {
                            let r = self.arena.get(f).map(|n| n.rect).unwrap_or(Rect::ZERO);
                            self.activate(f, r.right() - 8.0, r.center_y());
                        }
                    }
                    Widget::VirtualList(p) => {
                        if let Some(i) = p.selected.get() {
                            if let Some(cb) = p.on_activate.clone() {
                                cb(i);
                            }
                        } else {
                            self.virtual_move(f, Key::ArrowDown);
                        }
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
                    Widget::Segmented(p) => {
                        let n = p.options.len();
                        if n > 0 && !p.disabled {
                            let cur = p.selected.get().min(n - 1);
                            let next = match key {
                                Key::ArrowLeft => (cur + n - 1) % n,
                                Key::ArrowRight => (cur + 1) % n,
                                Key::Home => 0,
                                Key::End => n - 1,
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
                    Widget::Rating(p) => {
                        if !p.disabled {
                            let cur = p.value.get().min(p.max);
                            let next = match key {
                                Key::ArrowLeft | Key::ArrowDown => cur.saturating_sub(1),
                                Key::ArrowRight | Key::ArrowUp => (cur + 1).min(p.max),
                                Key::Home => 0,
                                Key::End => p.max,
                                _ => cur,
                            };
                            if next != cur {
                                p.value.set(next);
                                if let Some(cb) = p.on_change {
                                    cb();
                                }
                            }
                        }
                    }
                    Widget::NumberInput(p) => {
                        if !p.disabled {
                            let cur = p.value.get();
                            let next = match key {
                                Key::ArrowDown | Key::ArrowLeft => (cur - p.step).clamp(p.min, p.max),
                                Key::ArrowUp | Key::ArrowRight => (cur + p.step).clamp(p.min, p.max),
                                Key::Home => p.min,
                                Key::End => p.max,
                                _ => cur,
                            };
                            if (next - cur).abs() > 1e-6 {
                                p.value.set(next);
                                if let Some(cb) = p.on_change {
                                    cb();
                                }
                            }
                        }
                    }
                    Widget::Pagination(p) => {
                        let pages = p.pages.max(1);
                        let cur = p.page.get().min(pages - 1);
                        let next = match key {
                            Key::ArrowLeft => cur.saturating_sub(1),
                            Key::ArrowRight => (cur + 1).min(pages - 1),
                            Key::Home => 0,
                            Key::End => pages - 1,
                            _ => cur,
                        };
                        if next != cur {
                            p.page.set(next);
                            if let Some(cb) = p.on_change {
                                cb();
                            }
                        }
                    }
                    Widget::Stepper(p) => {
                        let n = p.steps.len();
                        if n > 0 {
                            let cur = p.active.get().min(n - 1);
                            let next = match key {
                                Key::ArrowLeft => cur.saturating_sub(1),
                                Key::ArrowRight => (cur + 1).min(n - 1),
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
                    Widget::VirtualList(_) => {
                        self.virtual_move(f, key);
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

    /// Update a color picker from a pointer position: the upper area is the
    /// saturation/value square, the bottom strip is the hue slider.
    fn color_picker_set(&mut self, id: Id<Node>, x: f32, y: f32) {
        let (x, y) = self.local_point(id, x, y);
        let Some(n) = self.arena.get(id) else { return };
        let rect = n.rect;
        let p = match &n.widget {
            Widget::ColorPicker(p) => p.clone(),
            _ => return,
        };
        let strip_h = HUE_STRIP_H.min(rect.h * 0.4);
        let sv_h = (rect.h - strip_h - 8.0).max(1.0);
        let cur = p.value.get();
        let (mut h, mut s, mut v) = rgb_to_hsv(cur.r as f32 / 255.0, cur.g as f32 / 255.0, cur.b as f32 / 255.0);
        if y >= rect.y + rect.h - strip_h {
            h = ((x - rect.x) / rect.w.max(1.0)).clamp(0.0, 1.0) * 360.0;
        } else {
            s = ((x - rect.x) / rect.w.max(1.0)).clamp(0.0, 1.0);
            v = (1.0 - (y - rect.y) / sv_h).clamp(0.0, 1.0);
        }
        let (r, g, b) = hsv_to_rgb(h, s, v);
        let c = Color::rgba((r * 255.0).round() as u8, (g * 255.0).round() as u8, (b * 255.0).round() as u8, cur.a);
        p.value.set(c);
        if let Some(cb) = p.on_change {
            cb();
        }
    }

    /// Move the selection of a virtual list with the keyboard and keep the
    /// selected row in view.
    fn virtual_move(&mut self, id: Id<Node>, key: Key) {
        let Some(n) = self.arena.get(id) else { return };
        let rect = n.rect;
        let p = match &n.widget {
            Widget::VirtualList(p) => p.clone(),
            _ => return,
        };
        if p.count == 0 {
            return;
        }
        let cur = p.selected.get();
        let next: Option<usize> = match key {
            Key::ArrowDown => Some(cur.map(|c| (c + 1).min(p.count - 1)).unwrap_or(0)),
            Key::ArrowUp => cur.map(|c| c.saturating_sub(1)),
            Key::Home => Some(0),
            Key::End => Some(p.count - 1),
            _ => cur,
        };
        if next != cur {
            p.selected.set(next);
            if let Some(i) = next {
                if let Some(cb) = p.on_select.clone() {
                    cb(i);
                }
                let row_h = p.row_height;
                let (_, sy) = self.scroll_offset(id);
                let top = i as f32 * row_h;
                let mut ny = sy;
                if top < sy {
                    ny = top;
                } else if top + row_h > sy + rect.h {
                    ny = top + row_h - rect.h;
                }
                if (ny - sy).abs() > 0.01 {
                    self.set_scroll(id, 0.0, ny);
                }
            }
        }
    }

    fn slider_set_from_x(&mut self, id: Id<Node>, x: f32) {
        // Map the window-space pointer into the slider's own space so a
        // transformed (scaled, rotated) slider still tracks the pointer.
        let (x, _) = self.local_point(id, x, self.pointer.1);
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
                Widget::VirtualList(_) => {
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
        let (mut w, mut h) = self.measure_node(id, avail_w, avail_h);
        if ls.position == Position::Absolute {
            let x = ls.inset_left.map(|l| inner.x + l).or_else(|| ls.inset_right.map(|r| inner.right() - r - w)).unwrap_or(old_rect.x);
            let y = ls.inset_top.map(|t| inner.y + t).or_else(|| ls.inset_bottom.map(|b| inner.bottom() - b - h)).unwrap_or(old_rect.y);
            self.layout_node(id, x, y, w, h);
            return;
        }
        if parent_kind == "row" && (ls.grow > 0.0 || ls.width == Size::Fill) {
            w = old_rect.w;
        }
        if matches!(parent_kind, "column" | "card" | "scroll") && (ls.grow > 0.0 || ls.height == Size::Fill) {
            // A vertically growing child keeps the height the flow gave it;
            // incremental relayout must not shrink it to its content height.
            h = old_rect.h;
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
