//! The layout engine: a flexbox-like subset written from scratch.
//!
//! Two phases per node:
//! 1. `measure_node(id, avail_w, avail_h)` → the node's desired outer size
//!    (memoized per layout generation).
//! 2. `layout_node(id, x, y, w, h)` → assigns the final rect and arranges the
//!    children (flex grow/shrink, gap, alignment, absolute positioning).
//!
//! The root is laid out at `(0, 0, width, height)`; overlay widgets (dialogs,
//! sheets, toasts) are positioned separately by `layout_overlays`.

use crate::app::{overlay_body_rect, Ui, OVERLAY_PAD, OVERLAY_TITLE_H};
use crate::components::*;
use crate::arena::Id;
use crate::layout::*;
use crate::node::{MeasureCache, Node};
use crate::theme::Weight;
use crate::widget::*;

impl Ui {
    /// Measure a node: desired outer (border-box) size given the available
    /// space from its parent. Results are memoized for the current layout
    /// generation.
    pub(crate) fn measure_node(&mut self, id: Id<Node>, avail_w: Option<f32>, avail_h: Option<f32>) -> (f32, f32) {
        let gen = self.layout_gen;
        if let Some(n) = self.arena.get(id) {
            if let Some(c) = n.cache {
                if c.gen == gen && c.avail_w == avail_w && c.avail_h == avail_h {
                    return (c.w, c.h);
                }
            }
        } else {
            return (0.0, 0.0);
        }
        let ls = self.arena.get(id).unwrap().layout_style.clone();
        let outer_w = avail_w.map(|w| (w - ls.margin.horizontal()).max(0.0));
        let outer_h = avail_h.map(|h| (h - ls.margin.vertical()).max(0.0));
        let pad = ls.padding;
        let explicit_w = resolve_size(ls.width, outer_w, outer_w);
        let explicit_h = resolve_size(ls.height, outer_h, outer_h);
        let wrap_w = match explicit_w {
            Some(w) => Some((w - pad.horizontal()).max(0.0)),
            None => outer_w.map(|w| (w - pad.horizontal()).max(0.0)),
        };
        let inner_h = explicit_h.map(|h| (h - pad.vertical()).max(0.0));
        let (cw, ch) = self.intrinsic_content(id, wrap_w, inner_h);
        let mut w = explicit_w.unwrap_or(cw + pad.horizontal());
        let mut h = explicit_h.unwrap_or(ch + pad.vertical());
        w = clamp_size(w, ls.min_width, ls.max_width);
        h = clamp_size(h, ls.min_height, ls.max_height);
        if let Some(n) = self.arena.get_mut(id) {
            n.cache = Some(MeasureCache { avail_w, avail_h, w, h, gen });
        }
        (w, h)
    }

    fn margin_of(&self, id: Id<Node>) -> EdgeInsets {
        self.arena.get(id).map(|n| n.layout_style.margin).unwrap_or(EdgeInsets::ZERO)
    }

    fn is_absolute(&self, id: Id<Node>) -> bool {
        self.arena
            .get(id)
            .map(|n| {
                n.layout_style.position == Position::Absolute
                    // A dismissed alert leaves the flow entirely: it takes no
                    // space and no gap, exactly like an absolutely positioned
                    // zero-size node.
                    || matches!(&n.widget, Widget::Alert(p) if p.dismissed.get())
            })
            .unwrap_or(false)
    }

    /// Intrinsic content size of a widget (border box minus its own padding).
    pub(crate) fn intrinsic_content(&mut self, id: Id<Node>, avail_w: Option<f32>, avail_h: Option<f32>) -> (f32, f32) {
        let (widget, children, gap) = match self.arena.get(id) {
            Some(n) => (n.widget.clone(), n.children.clone(), n.layout_style.gap),
            None => return (0.0, 0.0),
        };
        match &widget {
            Widget::Column | Widget::Card => self.measure_flow(&children, Direction::Column, gap, avail_w, avail_h),
            Widget::Row => self.measure_flow(&children, Direction::Row, gap, avail_w, avail_h),
            Widget::Stack => {
                let mut mw = 0.0f32;
                let mut mh = 0.0f32;
                let flow: Vec<Id<Node>> = children.iter().copied().filter(|c| !self.is_absolute(*c)).collect();
                for c in flow {
                    let m = self.margin_of(c);
                    let (w, h) = self.measure_node(c, avail_w, avail_h);
                    mw = mw.max(w + m.horizontal());
                    mh = mh.max(h + m.vertical());
                }
                (mw, mh)
            }
            Widget::Grid(g) => {
                let cols = g.columns.max(1);
                let col_w = avail_w.map(|w| ((w - g.column_gap * (cols as f32 - 1.0)) / cols as f32).max(0.0));
                let mut row_h: Vec<f32> = Vec::new();
                let mut max_child_w = 0.0f32;
                let mut i = 0usize;
                let flow: Vec<Id<Node>> = children.iter().copied().filter(|c| !self.is_absolute(*c)).collect();
                for c in flow {
                    let m = self.margin_of(c);
                    let (w, h) = self.measure_node(c, col_w, None);
                    max_child_w = max_child_w.max(w + m.horizontal());
                    let r = i / cols;
                    if row_h.len() <= r {
                        row_h.push(0.0);
                    }
                    row_h[r] = row_h[r].max(h + m.vertical());
                    i += 1;
                }
                let total_h: f32 = row_h.iter().sum::<f32>() + g.row_gap * (row_h.len().saturating_sub(1)) as f32;
                let total_w = match col_w {
                    Some(cw) => cw * cols as f32 + g.column_gap * (cols as f32 - 1.0),
                    None => max_child_w * cols as f32 + g.column_gap * (cols as f32 - 1.0),
                };
                (total_w, total_h)
            }
            Widget::Scroll(p) => match p.direction {
                ScrollDirection::Horizontal => self.measure_flow(&children, Direction::Row, gap, None, avail_h),
                _ => self.measure_flow(&children, Direction::Column, gap, avail_w, avail_h),
            },
            Widget::Divider(d) => {
                if d.vertical {
                    (d.thickness, avail_h.unwrap_or(24.0))
                } else {
                    (avail_w.unwrap_or(0.0), d.thickness)
                }
            }
            Widget::Spacer => (0.0, 0.0),
            Widget::Text(p) => {
                let (role_size, role_weight, _) = self.theme.text_metrics(p.style);
                let (fs, fw) = self.arena.get(id).map(|n| (n.style.font_size, n.style.font_weight)).unwrap_or((None, None));
                let size = fs.unwrap_or(role_size);
                let weight = fw.unwrap_or(role_weight);
                self.measure.measure(&p.value.get(), size, weight, avail_w)
            }
            Widget::RichText(p) => {
                let (role_size, _, _) = self.theme.text_metrics(p.style);
                let mut w = 0.0f32;
                let mut h = 0.0f32;
                for s in &p.spans {
                    let size = s.size.unwrap_or(role_size);
                    let weight = s.weight.unwrap_or(Weight::Regular);
                    w += self.measure.measure(&s.text, size, weight, None).0;
                    h = h.max(self.measure.line_height(size, weight));
                }
                (w, h)
            }
            Widget::Button(p) => {
                let tw = self.measure.measure(&p.label.get(), p.size.font_size(), Weight::Medium, None).0;
                let icon_w = if p.icon.is_some() { 16.0 + 6.0 } else { 0.0 };
                (tw + icon_w + p.size.pad_x() * 2.0, p.size.height())
            }
            Widget::IconButton(p) => (p.size, p.size),
            Widget::TextInput(p) => {
                let icon_w = if p.icon.is_some() { 20.0 } else { 0.0 };
                let w = match avail_w {
                    Some(a) => a,
                    None => 220.0 + icon_w,
                };
                (w, 38.0)
            }
            Widget::TextArea(_) => {
                let w = avail_w.unwrap_or(260.0);
                let p = match &widget {
                    Widget::TextArea(p) => p,
                    _ => unreachable!(),
                };
                (w, p.rows as f32 * self.measure.line_height(14.5, Weight::Regular) + 20.0)
            }
            Widget::Checkbox(p) => {
                let lw = self.measure.measure(&p.label, 13.5, Weight::Regular, avail_w).0;
                ((20.0 + 10.0 + lw).max(20.0), 20.0f32.max(self.measure.line_height(13.5, Weight::Regular)))
            }
            Widget::Radio(p) => {
                let lw = self.measure.measure(&p.label, 13.5, Weight::Regular, avail_w).0;
                ((20.0 + 10.0 + lw).max(20.0), 20.0f32.max(self.measure.line_height(13.5, Weight::Regular)))
            }
            Widget::Switch(p) => {
                let lw = self.measure.measure(&p.label, 13.5, Weight::Regular, avail_w).0;
                ((40.0 + 10.0 + lw).max(40.0), 24.0f32.max(self.measure.line_height(13.5, Weight::Regular)))
            }
            Widget::Slider(_) => (avail_w.unwrap_or(200.0).max(80.0), 24.0),
            Widget::Dropdown(_) => (avail_w.unwrap_or(200.0), 38.0),
            Widget::List(p) => {
                let content = p.items.len() as f32 * p.item_height;
                let h = match avail_h {
                    Some(a) => content.min(a),
                    None => content,
                };
                (avail_w.unwrap_or(260.0), h)
            }
            Widget::Table(p) => {
                let w: f32 = p.columns.iter().map(|c| c.width.unwrap_or(140.0)).sum();
                let h = p.row_height * (p.rows.len() as f32 + 1.0);
                (w, h)
            }
            Widget::Tabs(p) => {
                let w: f32 = p
                    .tabs
                    .iter()
                    .map(|t| self.measure.measure(t, 13.5, Weight::Medium, None).0 + 28.0)
                    .sum();
                let h = if matches!(p.variant, TabsVariant::Pills) { 40.0 } else { 42.0 };
                (w, h)
            }
            Widget::Menu(p) => (p.width, p.items.len() as f32 * 34.0 + 12.0),
            Widget::Tooltip(_) => (20.0, 20.0),
            Widget::ProgressBar(p) => (avail_w.unwrap_or(160.0), p.height),
            Widget::Spinner(p) => (p.size, p.size),
            Widget::Image(p) => (p.width, p.height),
            Widget::Icon(p) => (p.size, p.size),
            Widget::Canvas(p) => (p.width, p.height),
            Widget::Badge(p) => {
                let tw = self.measure.measure(&p.label.get(), 12.0, Weight::Medium, None).0;
                let dot = if p.dot { 12.0 } else { 0.0 };
                (tw + dot + 18.0, 22.0)
            }
            Widget::Avatar(p) => (p.size, p.size),
            Widget::Segmented(p) => {
                let w: f32 = p.options.iter().map(|o| self.measure.measure(o, 13.0, Weight::Medium, None).0 + 26.0).sum::<f32>() + 8.0;
                (w.max(80.0), 36.0)
            }
            Widget::Rating(p) => (p.max as f32 * (p.size + 4.0), p.size + 6.0),
            Widget::NumberInput(_) => (avail_w.unwrap_or(150.0), 38.0),
            Widget::Collapsible(p) => {
                let w = avail_w.unwrap_or(280.0);
                if p.open.get() && !children.is_empty() {
                    let (cw, ch) = self.measure_flow(&children, Direction::Column, gap, avail_w, avail_h.map(|h| (h - COLLAPSIBLE_HEADER).max(0.0)));
                    (w.max(cw), COLLAPSIBLE_HEADER + gap + ch)
                } else {
                    (w, COLLAPSIBLE_HEADER)
                }
            }
            Widget::Alert(p) => {
                if p.dismissed.get() {
                    return (0.0, 0.0);
                }
                let w = avail_w.unwrap_or(340.0);
                let text_w = (w - 52.0 - if p.dismissible { 32.0 } else { 14.0 }).max(40.0);
                let th = self.measure.measure(&p.title, 13.5, Weight::Medium, Some(text_w)).1;
                let mh = match &p.message {
                    Some(m) => 4.0 + self.measure.measure(m, 13.0, Weight::Regular, Some(text_w)).1,
                    None => 0.0,
                };
                (w, 14.0 + th + mh + 14.0)
            }
            Widget::Chip(p) => {
                let tw = self.measure.measure(&p.label, 12.5, Weight::Medium, None).0;
                (tw + 22.0 + if p.removable { CHIP_REMOVE_W } else { 4.0 }, 28.0)
            }
            Widget::Pagination(p) => {
                let (_, count) = pagination_window(p.pages, p.page.get());
                (PAGINATION_ARROW * 2.0 + count as f32 * PAGINATION_BTN, 32.0)
            }
            Widget::Breadcrumb(p) => {
                let w: f32 = p
                    .items
                    .iter()
                    .map(|t| self.measure.measure(t, 13.5, Weight::Medium, None).0)
                    .sum::<f32>()
                    + BREADCRUMB_GAP * p.items.len().saturating_sub(1) as f32;
                (w, 22.0)
            }
            Widget::ColorPicker(p) => (p.width, p.height),
            Widget::Stepper(p) => (avail_w.unwrap_or(p.steps.len() as f32 * 120.0), 52.0),
            Widget::VirtualList(p) => {
                let content = p.count as f32 * p.row_height;
                let h = match avail_h {
                    Some(a) => content.min(a),
                    None => content,
                };
                (avail_w.unwrap_or(320.0), h)
            }
            Widget::CircularProgress(p) => (p.size, p.size),
            Widget::Sparkline(p) => (p.width, p.height),
            Widget::Dialog(_) | Widget::Sheet(_) | Widget::Toast(_) => (0.0, 0.0),
        }
    }

    fn measure_flow(&mut self, children: &[Id<Node>], dir: Direction, gap: f32, avail_w: Option<f32>, avail_h: Option<f32>) -> (f32, f32) {
        let flow: Vec<Id<Node>> = children.iter().copied().filter(|c| !self.is_absolute(*c)).collect();
        let n = flow.len();
        if n == 0 {
            return (0.0, 0.0);
        }
        let gap_total = if n > 1 { gap * (n as f32 - 1.0) } else { 0.0 };
        match dir {
            Direction::Column => {
                let mut main = 0.0f32;
                let mut cross = 0.0f32;
                for c in flow {
                    let m = self.margin_of(c);
                    // `avail_h` lets percentage heights resolve against the
                    // parent's content height.
                    let (w, h) = self.measure_node(c, avail_w, avail_h);
                    main += h + m.vertical();
                    cross = cross.max(w + m.horizontal());
                }
                (cross, main + gap_total)
            }
            Direction::Row => {
                // Pass 1: intrinsic widths.
                let mut base = Vec::with_capacity(n);
                let mut grows = Vec::with_capacity(n);
                let mut shrinks = Vec::with_capacity(n);
                let mut margins = Vec::with_capacity(n);
                let mut intrinsic_w = 0.0f32;
                for c in &flow {
                    let cl = self.arena.get(*c).map(|n| n.layout_style.clone()).unwrap_or_default();
                    let m = cl.margin;
                    // Percentage widths need the row's available width to
                    // resolve; auto-width children are measured unconstrained so
                    // that a `Fill` descendant does not inflate their intrinsic
                    // width (the row distributes the remaining space itself).
                    let mw = if matches!(cl.width, Size::Percent(_)) { avail_w } else { None };
                    let (w, _) = self.measure_node(*c, mw, avail_h);
                    let fill = cl.width == Size::Fill;
                    let main_size = w + m.horizontal();
                    let basis = if fill { 0.0 } else { cl.basis.map(|b| b + m.vertical().max(m.horizontal())).unwrap_or(main_size) };
                    base.push(basis);
                    grows.push(cl.grow + if fill { 1.0 } else { 0.0 });
                    shrinks.push(cl.shrink);
                    margins.push(m);
                    intrinsic_w += main_size;
                }
                intrinsic_w += gap_total;
                // Pass 2: when the available width is known, mirror the final
                // distribution (grow / shrink) and re-measure heights at the
                // widths the children will actually receive. Without this a
                // growing card would be measured at its intrinsic (unwrapped)
                // width and its wrapped text would overflow the row.
                let cross = match avail_w {
                    None => {
                        let mut cross = 0.0f32;
                        for (i, c) in flow.iter().enumerate() {
                            let (_, h) = self.measure_node(*c, avail_w, avail_h);
                            cross = cross.max(h + margins[i].vertical());
                        }
                        cross
                    }
                    Some(aw) => {
                        let mut final_main = base.clone();
                        let free = aw - (base.iter().sum::<f32>() + gap_total);
                        if free > 0.0 {
                            let total_grow: f32 = grows.iter().sum();
                            if total_grow > 0.0 {
                                for i in 0..n {
                                    final_main[i] += free * grows[i] / total_grow;
                                }
                            }
                        } else if free < 0.0 {
                            let total_weight: f32 = (0..n).map(|i| shrinks[i] * base[i]).sum();
                            if total_weight > 0.0 {
                                for i in 0..n {
                                    let reduction = (-free) * shrinks[i] * base[i] / total_weight;
                                    final_main[i] = (final_main[i] - reduction).max(0.0);
                                }
                            }
                        }
                        let mut cross = 0.0f32;
                        for i in 0..n {
                            let cw = (final_main[i] - margins[i].horizontal()).max(0.0);
                            let (_, h) = self.measure_node(flow[i], Some(cw), avail_h);
                            cross = cross.max(h + margins[i].vertical());
                        }
                        cross
                    }
                };
                (intrinsic_w, cross)
            }
        }
    }

    /// Assign the final rect of `id` and arrange its children.
    pub(crate) fn layout_node(&mut self, id: Id<Node>, x: f32, y: f32, w: f32, h: f32) {
        let new_rect = Rect::new(x, y, w, h);
        if self.laid_out {
            // Incremental layout: any node whose box moves or resizes leaves
            // pixels behind at its old position, so both boxes become damage.
            let moved = match self.arena.get(id) {
                Some(n) if n.rect != new_rect => {
                    let old = self.effect_bounds_for(n, n.rect);
                    let new_b = self.effect_bounds_for(n, new_rect);
                    Some((old, new_b))
                }
                _ => None,
            };
            if let Some((old, new_b)) = moved {
                self.layout_damage.push(old);
                self.layout_damage.push(new_b);
            }
        }
        let (widget, children, ls) = match self.arena.get_mut(id) {
            Some(n) => {
                n.rect = Rect::new(x, y, w, h);
                n.popup.clear();
                (n.widget.clone(), n.children.clone(), n.layout_style.clone())
            }
            None => return,
        };
        let rect = Rect::new(x, y, w, h);
        let inner = rect.inset(ls.padding);
        match &widget {
            Widget::Column | Widget::Card => self.flow_children(&children, inner, Direction::Column, &ls),
            Widget::Row => self.flow_children(&children, inner, Direction::Row, &ls),
            Widget::Stack => self.stack_children(&children, inner, &ls),
            Widget::Grid(g) => self.grid_children(&children, inner, g),
            Widget::Scroll(p) => self.scroll_children(id, &children, inner, &ls, p),
            Widget::List(p) => {
                let content_h = p.items.len() as f32 * p.item_height;
                let max_y = (content_h - inner.h).max(0.0);
                if let Some(n) = self.arena.get_mut(id) {
                    n.content_size = (inner.w, content_h);
                    n.scroll.0 = 0.0;
                    n.scroll.1 = n.scroll.1.clamp(0.0, max_y);
                }
            }
            Widget::Collapsible(p) => {
                if p.open.get() {
                    let body = Rect::new(inner.x, inner.y + COLLAPSIBLE_HEADER + ls.gap, inner.w, (inner.h - COLLAPSIBLE_HEADER - ls.gap).max(0.0));
                    self.flow_children(&children, body, Direction::Column, &ls);
                } else {
                    // Closed: collapse the children to zero size so they
                    // neither paint nor hit-test.
                    for c in children.iter().copied() {
                        self.layout_node(c, inner.x, inner.y + COLLAPSIBLE_HEADER, 0.0, 0.0);
                    }
                }
            }
            Widget::VirtualList(p) => {
                let content_h = p.count as f32 * p.row_height;
                let max_y = (content_h - inner.h).max(0.0);
                if let Some(n) = self.arena.get_mut(id) {
                    n.content_size = (inner.w, content_h);
                    n.scroll.0 = 0.0;
                    n.scroll.1 = n.scroll.1.clamp(0.0, max_y);
                }
            }
            Widget::Dropdown(p) => {
                if p.open.get() && !p.options.is_empty() {
                    let item_h = 36.0;
                    let list_h = p.options.len() as f32 * item_h + 8.0;
                    let below = rect.bottom() + 6.0;
                    let y0 = if below + list_h <= self.height || rect.y - 6.0 - list_h < 0.0 {
                        below
                    } else {
                        rect.y - 6.0 - list_h
                    };
                    let popup_w = rect.w.max(160.0);
                    let popup: Vec<Rect> = (0..p.options.len())
                        .map(|i| Rect::new(rect.x, y0 + 4.0 + i as f32 * item_h, popup_w, item_h))
                        .collect();
                    if let Some(n) = self.arena.get_mut(id) {
                        n.popup = popup;
                    }
                }
            }
            Widget::Dialog(p) => {
                let title_h = if p.description.is_some() { OVERLAY_TITLE_H + 20.0 } else { OVERLAY_TITLE_H };
                let body = overlay_body_rect(rect, title_h);
                self.flow_children(&children, body, Direction::Column, &ls);
            }
            Widget::Sheet(p) => {
                let title_h = if p.side == SheetSide::Bottom { 52.0 } else { OVERLAY_TITLE_H };
                let body = overlay_body_rect(rect, title_h);
                self.flow_children(&children, body, Direction::Column, &ls);
            }
            _ => {}
        }
        self.layout_absolute_children(&children, inner);
    }

    fn layout_absolute_children(&mut self, children: &[Id<Node>], inner: Rect) {
        for c in children.iter().copied() {
            if !self.is_absolute(c) {
                continue;
            }
            let ls = match self.arena.get(c) {
                Some(n) => n.layout_style.clone(),
                None => continue,
            };
            let (w, h) = self.measure_node(c, Some(inner.w), Some(inner.h));
            let x = match (ls.inset_left, ls.inset_right) {
                (Some(l), _) => inner.x + l,
                (None, Some(r)) => inner.right() - r - w,
                _ => inner.x,
            };
            let y = match (ls.inset_top, ls.inset_bottom) {
                (Some(t), _) => inner.y + t,
                (None, Some(b)) => inner.bottom() - b - h,
                _ => inner.y,
            };
            self.layout_node(c, x, y, w, h);
        }
    }

    fn flow_children(&mut self, children: &[Id<Node>], inner: Rect, dir: Direction, ls: &LayoutStyle) {
        let flow: Vec<Id<Node>> = children.iter().copied().filter(|c| !self.is_absolute(*c)).collect();
        let n = flow.len();
        if n == 0 {
            return;
        }
        let gap = ls.gap;
        let mut base = Vec::with_capacity(n);
        let mut grows = Vec::with_capacity(n);
        let mut shrinks = Vec::with_capacity(n);
        let mut margins = Vec::with_capacity(n);
        let mut sizes: Vec<(f32, f32)> = Vec::with_capacity(n);
        let mut child_styles: Vec<LayoutStyle> = Vec::with_capacity(n);
        for c in &flow {
            let cl = self.arena.get(*c).map(|n| n.layout_style.clone()).unwrap_or_default();
            let m = cl.margin;
            // Percentage sizes resolve against the parent's content box. A
            // row child without an explicit percentage width is measured
            // unconstrained: a `Fill` descendant would otherwise report the
            // full row width as its intrinsic size and crowd out its siblings
            // when the row distributes space. Columns keep the constraint so
            // `Fill` children still stretch to the column width.
            let mw = if dir == Direction::Row && !matches!(cl.width, Size::Percent(_)) { None } else { Some(inner.w) };
            let (w, h) = self.measure_node(*c, mw, Some(inner.h));
            let (main_size, fill) = match dir {
                Direction::Column => (h + m.vertical(), cl.height == Size::Fill),
                Direction::Row => (w + m.horizontal(), cl.width == Size::Fill),
            };
            let basis = if fill {
                0.0
            } else {
                cl.basis.map(|b| b + m.vertical().max(m.horizontal())).unwrap_or(main_size)
            };
            base.push(basis);
            grows.push(cl.grow + if fill { 1.0 } else { 0.0 });
            shrinks.push(cl.shrink);
            margins.push(m);
            sizes.push((w, h));
            child_styles.push(cl);
        }
        let (main_start, main_avail) = match dir {
            Direction::Column => (inner.y, inner.h),
            Direction::Row => (inner.x, inner.w),
        };
        let total_base: f32 = base.iter().sum::<f32>() + gap * (n as f32 - 1.0);
        let free = main_avail - total_base;
        let mut final_main = base.clone();
        if free > 0.0 {
            let total_grow: f32 = grows.iter().sum();
            if total_grow > 0.0 {
                for i in 0..n {
                    final_main[i] += free * grows[i] / total_grow;
                }
            }
        } else if free < 0.0 {
            let total_weight: f32 = (0..n).map(|i| shrinks[i] * base[i]).sum();
            if total_weight > 0.0 {
                for i in 0..n {
                    let reduction = (-free) * shrinks[i] * base[i] / total_weight;
                    final_main[i] = (final_main[i] - reduction).max(0.0);
                }
            }
        }
        let used: f32 = final_main.iter().sum::<f32>() + gap * (n as f32 - 1.0);
        let (mut cursor, extra_gap) = match ls.justify_content {
            Justify::Start => (main_start, 0.0),
            Justify::Center => (main_start + (main_avail - used) * 0.5, 0.0),
            Justify::End => (main_start + (main_avail - used), 0.0),
            Justify::SpaceBetween => {
                let eg = if n > 1 { ((main_avail - used) / (n as f32 - 1.0)).max(0.0) } else { 0.0 };
                (main_start, eg)
            }
        };
        for i in 0..n {
            let c = flow[i];
            let m = margins[i];
            let (w, _h) = sizes[i];
            let align = child_styles[i].align_self.unwrap_or(ls.align_items);
            match dir {
                Direction::Column => {
                    let ch = (final_main[i] - m.vertical()).max(0.0);
                    let (cx, cw) = match align {
                        Align::Start => (inner.x + m.left, w),
                        Align::Center => (inner.x + (inner.w - w - m.horizontal()) * 0.5 + m.left, w),
                        Align::End => (inner.x + inner.w - w - m.right, w),
                        Align::Stretch => (inner.x + m.left, (inner.w - m.horizontal()).max(0.0)),
                    };
                    self.layout_node(c, cx, cursor + m.top, cw, ch);
                    cursor += final_main[i] + gap + extra_gap;
                }
                Direction::Row => {
                    let cw = (final_main[i] - m.horizontal()).max(0.0);
                    // The height measured in pass 1 used the intrinsic width;
                    // re-measure at the width this child actually receives so
                    // wrapped text is not clipped or overlapped.
                    let h = self.measure_node(c, Some(cw), Some(inner.h)).1;
                    let (cy, ch) = match align {
                        Align::Start => (inner.y + m.top, h),
                        Align::Center => (inner.y + (inner.h - h - m.vertical()) * 0.5 + m.top, h),
                        Align::End => (inner.y + inner.h - h - m.bottom, h),
                        Align::Stretch => (inner.y + m.top, (inner.h - m.vertical()).max(0.0)),
                    };
                    self.layout_node(c, cursor + m.left, cy, cw, ch);
                    cursor += final_main[i] + gap + extra_gap;
                }
            }
        }
    }

    fn stack_children(&mut self, children: &[Id<Node>], inner: Rect, ls: &LayoutStyle) {
        for c in children.iter().copied() {
            if self.is_absolute(c) {
                continue;
            }
            let cl = self.arena.get(c).map(|n| n.layout_style.clone()).unwrap_or_default();
            let m = cl.margin;
            let (w, h) = self.measure_node(c, Some(inner.w), Some(inner.h));
            let cw = if cl.width == Size::Fill { (inner.w - m.horizontal()).max(0.0) } else { w };
            let ch = if cl.height == Size::Fill { (inner.h - m.vertical()).max(0.0) } else { h };
            let align = cl.align_self.unwrap_or(ls.align_items);
            let x = match align {
                Align::Start | Align::Stretch => inner.x + m.left,
                Align::Center => inner.x + (inner.w - cw) * 0.5,
                Align::End => inner.x + inner.w - cw - m.right,
            };
            let y = match ls.justify_content {
                Justify::Start | Justify::SpaceBetween => inner.y + m.top,
                Justify::Center => inner.y + (inner.h - ch) * 0.5,
                Justify::End => inner.y + inner.h - ch - m.bottom,
            };
            self.layout_node(c, x, y, cw, ch);
        }
    }

    fn grid_children(&mut self, children: &[Id<Node>], inner: Rect, g: &GridProps) {
        let flow: Vec<Id<Node>> = children.iter().copied().filter(|c| !self.is_absolute(*c)).collect();
        let cols = g.columns.max(1);
        if flow.is_empty() {
            return;
        }
        let col_w = ((inner.w - g.column_gap * (cols as f32 - 1.0)) / cols as f32).max(0.0);
        let rows = flow.len().div_ceil(cols);
        let mut y = inner.y;
        for r in 0..rows {
            let start = r * cols;
            let end = (start + cols).min(flow.len());
            let mut row_h = 0.0f32;
            for c in &flow[start..end] {
                let (_, h) = self.measure_node(*c, Some(col_w), None);
                row_h = row_h.max(h);
            }
            for (i, c) in flow[start..end].iter().enumerate() {
                let x = inner.x + i as f32 * (col_w + g.column_gap);
                let (_, h) = self.measure_node(*c, Some(col_w), None);
                // Grid cells stretch to the column width and keep their
                // measured height inside the row.
                self.layout_node(*c, x, y, col_w, h);
            }
            y += row_h + g.row_gap;
        }
    }

    fn scroll_children(&mut self, id: Id<Node>, children: &[Id<Node>], inner: Rect, ls: &LayoutStyle, p: &ScrollProps) {
        let flow: Vec<Id<Node>> = children.iter().copied().filter(|c| !self.is_absolute(*c)).collect();
        let vertical = !matches!(p.direction, ScrollDirection::Horizontal);
        let gap = ls.gap;
        let mut content_h = 0.0f32;
        let mut content_w = 0.0f32;
        let mut sizes: Vec<(f32, f32)> = Vec::with_capacity(flow.len());
        for c in &flow {
            let m = self.margin_of(*c);
            let (w, h) = if vertical {
                self.measure_node(*c, Some(inner.w), None)
            } else {
                self.measure_node(*c, None, None)
            };
            if vertical {
                content_h += h + m.vertical();
                content_w = content_w.max(w + m.horizontal());
            } else {
                content_w += w + m.horizontal();
                content_h = content_h.max(h + m.vertical());
            }
            sizes.push((w, h));
        }
        if flow.len() > 1 {
            if vertical {
                content_h += gap * (flow.len() as f32 - 1.0);
            } else {
                content_w += gap * (flow.len() as f32 - 1.0);
            }
        }
        if vertical {
            content_w = content_w.max(inner.w);
        } else {
            content_h = content_h.max(inner.h);
        }
        let (sx_old, sy_old) = self.arena.get(id).map(|n| n.scroll).unwrap_or((0.0, 0.0));
        let sx = sx_old.clamp(0.0, (content_w - inner.w).max(0.0));
        let sy = sy_old.clamp(0.0, (content_h - inner.h).max(0.0));
        if let Some(n) = self.arena.get_mut(id) {
            n.content_size = (content_w, content_h);
            n.scroll = (sx, sy);
        }
        if vertical {
            let mut cy = inner.y - sy;
            for (i, c) in flow.iter().enumerate() {
                let m = self.margin_of(*c);
                let (w, h) = sizes[i];
                let cw = if self.arena.get(*c).map(|n| n.layout_style.width == Size::Fill).unwrap_or(false) {
                    (inner.w - m.horizontal()).max(0.0)
                } else {
                    w
                };
                self.layout_node(*c, inner.x + m.left, cy + m.top, cw, h);
                cy += h + m.vertical() + gap;
            }
        } else {
            let mut cx = inner.x - sx;
            for (i, c) in flow.iter().enumerate() {
                let m = self.margin_of(*c);
                let (w, h) = sizes[i];
                let ch = if self.arena.get(*c).map(|n| n.layout_style.height == Size::Fill).unwrap_or(false) {
                    (inner.h - m.vertical()).max(0.0)
                } else {
                    h
                };
                self.layout_node(*c, cx + m.left, inner.y + m.top, w, ch);
                cx += w + m.horizontal() + gap;
            }
        }
    }

    /// Position and size the open overlays (dialogs, sheets, toasts).
    pub(crate) fn layout_overlays(&mut self) {
        let all: Vec<Id<Node>> = self.find_all(|n| n.widget.is_overlay());
        let mut open: Vec<Id<Node>> = Vec::new();
        for id in all {
            let is_open = match self.arena.get(id).map(|n| n.widget.clone()) {
                Some(Widget::Dialog(p)) => p.open.get(),
                Some(Widget::Sheet(p)) => p.open.get(),
                Some(Widget::Toast(p)) => p.visible.get(),
                _ => false,
            };
            if is_open {
                open.push(id);
            }
        }
        self.overlays = open.clone();
        for id in open {
            let widget = match self.arena.get(id) {
                Some(n) => n.widget.clone(),
                None => continue,
            };
            let children = self.arena.get(id).map(|n| n.children.clone()).unwrap_or_default();
            let gap = self.arena.get(id).map(|n| n.layout_style.gap).unwrap_or(0.0);
            match widget {
                Widget::Dialog(p) => {
                    let w = p.max_width.min(self.width - 48.0).max(220.0);
                    let title_h = if p.description.is_some() { OVERLAY_TITLE_H + 20.0 } else { OVERLAY_TITLE_H };
                    let body_w = w - OVERLAY_PAD * 2.0;
                    let (_, body_h) = self.measure_flow(&children, Direction::Column, gap, Some(body_w), None);
                    let h = title_h + body_h + OVERLAY_PAD;
                    let x = ((self.width - w) * 0.5).round();
                    let y = ((self.height - h) * 0.42).max(24.0).round();
                    self.layout_node(id, x, y, w, h);
                }
                Widget::Sheet(p) => {
                    let sw = p.width.min(self.width * 0.92).max(220.0);
                    let sh = (self.height * 0.52).min(440.0).max(200.0);
                    let (w, h, x, y) = match p.side {
                        SheetSide::Right => (sw, self.height, self.width - sw, 0.0),
                        SheetSide::Left => (sw, self.height, 0.0, 0.0),
                        SheetSide::Bottom => (self.width, sh, 0.0, self.height - sh),
                    };
                    self.layout_node(id, x, y, w, h);
                }
                Widget::Toast(p) => {
                    let msg = p.message.get();
                    let tw = self.measure.measure(&msg, 13.5, Weight::Medium, None).0;
                    let w = (tw + 28.0 + 24.0 + 22.0).max(220.0);
                    let h = 48.0;
                    let x = ((self.width - w) * 0.5).round();
                    let y = self.height - h - 28.0;
                    self.layout_node(id, x, y, w, h);
                }
                _ => {}
            }
        }
    }
}
