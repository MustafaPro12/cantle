//! The paint pass: turns laid-out nodes into [`RenderCommand`]s.
//!
//! Painting is a single pre-order walk of the arena tree. Each node first
//! paints its box (background, border, shadow — resolved from the widget
//! default plus any [`Style`] override), then its widget content, then its
//! children (clipped for scroll containers). Overlays are painted last.

use crate::app::{overlay_body_rect, Ui, OVERLAY_PAD, OVERLAY_TITLE_H};
use crate::arena::Id;
use crate::node::Node;
use std::sync::Arc;
use crate::layout::Rect;
use crate::render_cmd::{BoxShadow, DrawCtx, RenderCommand, TextAlign, Transform};
use crate::theme::{Border, Color, Shadow, Style, Theme, Weight};
use crate::widget::*;

/// Where a painted node's commands ended up in the frame's command list.
/// Collected during the paint walk and consumed by `commit_paint_cache`.
pub(crate) struct PaintRecord {
    id: Id<Node>,
    start: usize,
    len: usize,
    nodes: usize,
    /// Children served from the paint cache (the node is then not cached).
    hits: usize,
    /// Records pushed for this subtree, including its own (post-order blocks
    /// are contiguous, so a chosen subtree can skip its descendants in O(1)).
    rec_count: usize,
}

struct BoxPaint {
    bg: Option<Color>,
    radius: f32,
    border: Option<Border>,
    shadow: Option<Shadow>,
}

pub(crate) fn tone_colors(tone: Tone, theme: &Theme) -> (Color, Color) {
    // (soft background, strong foreground)
    match tone {
        Tone::Neutral => (theme.surface_alt, theme.text_muted),
        Tone::Accent => (theme.accent_soft, theme.accent),
        Tone::Success => (theme.success_soft, theme.success),
        Tone::Warning => (theme.warning_soft, theme.warning),
        Tone::Danger => (theme.danger_soft, theme.danger),
    }
}

fn button_palette(variant: ButtonVariant, theme: &Theme, hovered: bool, pressed: bool) -> (Color, Color, Option<Border>, Option<Shadow>) {
    match variant {
        ButtonVariant::Primary => {
            let bg = if pressed {
                theme.accent_pressed
            } else if hovered {
                theme.accent_hover
            } else {
                theme.accent
            };
            (bg, theme.on_accent, None, Some(Shadow::new(8.0, 2.0, 0.30).with_color(bg)))
        }
        ButtonVariant::Secondary => {
            let bg = if pressed {
                theme.surface_alt.mix(theme.border_strong, 0.5)
            } else if hovered {
                theme.surface_alt
            } else {
                theme.surface
            };
            (bg, theme.text, Some(Border::new(1.0, theme.border_strong)), None)
        }
        ButtonVariant::Soft => {
            let bg = if pressed {
                theme.accent_soft.mix(theme.accent, 0.22)
            } else if hovered {
                theme.accent_soft.mix(theme.accent, 0.12)
            } else {
                theme.accent_soft
            };
            (bg, theme.accent, None, None)
        }
        ButtonVariant::Ghost => {
            let bg = if pressed {
                theme.surface_alt.mix(theme.border_strong, 0.4)
            } else if hovered {
                theme.surface_alt
            } else {
                Color::TRANSPARENT
            };
            (bg, theme.text, None, None)
        }
        ButtonVariant::Danger => {
            let bg = if pressed {
                theme.danger.mix(Color::BLACK, 0.18)
            } else if hovered {
                theme.danger.mix(Color::WHITE, 0.1)
            } else {
                theme.danger
            };
            (bg, Color::WHITE, None, None)
        }
    }
}

impl Ui {
    /// Paint the current tree into `out` (cleared by the caller). Static
    /// subtrees with a valid cache entry are copied from the paint cache
    /// instead of being walked node by node.
    pub(crate) fn paint_frame(&mut self, out: &mut Vec<RenderCommand>) {
        let mut nodes = 0usize;
        // Reuse the record buffer across frames (no allocation once warm).
        let mut records = std::mem::take(&mut self.paint_records);
        records.clear();
        if let Some(root) = self.root {
            self.paint_node(root, out, &mut nodes, &mut records);
        }
        self.paint_overlays(out, &mut nodes, &mut records);
        self.commit_paint_cache(out, &records);
        self.stats.paint_nodes = nodes;
        self.paint_records = records;
    }

    /// Copy a cached static subtree into `out` when one exists.
    fn paint_cached_subtree(&self, id: Id<Node>, out: &mut Vec<RenderCommand>, nodes: &mut usize) -> bool {
        let cache = self.paint_cache.borrow();
        match cache.get(&id) {
            Some(entry) => {
                out.extend(entry.cmds.iter().cloned());
                self.frame_cached.set(self.frame_cached.get() + entry.nodes);
                *nodes += entry.nodes;
                true
            }
            None => false,
        }
    }

    /// Store the commands emitted by a clean subtree so later frames can reuse
    /// them. Descendant entries are dropped so only the largest static
    /// subtrees stay cached.
    ///
    /// Runs once per frame over the paint records (post-order, walked in
    /// reverse so parents come first): the top-most eligible subtrees are
    /// cloned into the cache and everything below them is skipped, so no
    /// command list is ever cloned twice. A subtree is eligible when it
    /// emitted at least [`crate::app::PAINT_CACHE_MIN`] commands, is not the
    /// mounted root, and was painted in full (no child came from the cache —
    /// otherwise the entry would duplicate the child's cached commands).
    fn commit_paint_cache(&self, out: &[RenderCommand], records: &[PaintRecord]) {
        if records.is_empty() {
            return;
        }
        let mut cache = self.paint_cache.borrow_mut();
        let mut i = records.len();
        while i > 0 {
            i -= 1;
            let rec = &records[i];
            if rec.hits > 0 || rec.len < crate::app::PAINT_CACHE_MIN {
                continue;
            }
            // The mounted root is never cached (its children cover the screen).
            if !self.arena.get(rec.id).map(|n| n.parent.is_some()).unwrap_or(false) {
                continue;
            }
            // This subtree wins over any entry stored for its descendants.
            if !cache.is_empty() {
                let mut stack = vec![rec.id];
                while let Some(nid) = stack.pop() {
                    if let Some(n) = self.arena.get(nid) {
                        for &c in &n.children {
                            cache.remove(&c);
                            stack.push(c);
                        }
                    }
                }
            }
            cache.insert(
                rec.id,
                crate::app::CachedPaint { cmds: out[rec.start..rec.start + rec.len].to_vec(), nodes: rec.nodes },
            );
            // Descendant records form a contiguous block right before this one.
            i -= rec.rec_count.saturating_sub(1).min(i);
        }
    }
    fn paint_overlays(&self, out: &mut Vec<RenderCommand>, nodes: &mut usize, records: &mut Vec<PaintRecord>) {
        for &oid in &self.overlays {
            let Some(n) = self.arena.get(oid) else { continue };
            match &n.widget {
                Widget::Dialog(_) | Widget::Sheet(_) => {
                    out.push(RenderCommand::fill(Rect::new(0.0, 0.0, self.width, self.height), self.theme.scrim, 0.0));
                }
                _ => {}
            }
            self.paint_node(oid, out, nodes, records);
        }
    }
    /// Style actually painted for a node: the animated style while a
    /// transition runs, otherwise the node's target style.
    pub(crate) fn node_style<'a>(&self, n: &'a Node) -> &'a Style {
        n.anim_style.as_deref().unwrap_or(&n.style)
    }

    /// Conservative bounding box of a node's whole subtree (used to size
    /// opacity / blur layers).
    fn subtree_bounds(&self, id: Id<Node>) -> Rect {
        let Some(n) = self.arena.get(id) else { return Rect::ZERO };
        let style = self.node_style(n);
        let mut b = n.rect;
        let shadow_pad = style
            .shadows
            .as_ref()
            .map(|list| {
                list.iter()
                    .filter(|s| !s.inset)
                    .map(|s| s.blur + s.spread.abs() + s.x.abs().max(s.y.abs()))
                    .fold(0.0f32, f32::max)
            })
            .unwrap_or(0.0)
            + style.shadow.map(|s| s.blur + s.x.abs().max(s.y.abs())).unwrap_or(0.0);
        if shadow_pad > 0.0 {
            b = b.outset(crate::layout::EdgeInsets::all(shadow_pad + 2.0));
        }
        if let Some(t) = Self::node_transform(n.rect, style) {
            b = t.map_rect(b);
        }
        if style.backdrop_blur.is_some() {
            b = b.outset(crate::layout::EdgeInsets::all(style.backdrop_blur.unwrap_or(0.0) * 2.0));
        }
        for &c in &n.children {
            let cb = self.subtree_bounds(c);
            let x0 = b.x.min(cb.x);
            let y0 = b.y.min(cb.y);
            let x1 = b.right().max(cb.right());
            let y1 = b.bottom().max(cb.bottom());
            b = Rect::new(x0, y0, x1 - x0, y1 - y0);
        }
        b
    }

    /// Effective transform of a node: its style transform applied around
    /// `transform_origin`. Shared by painting and hit-testing.
    pub(crate) fn node_transform(rect: Rect, style: &Style) -> Option<Transform> {
        let t = style.transform?;
        if t.is_identity() {
            return None;
        }
        let (ox, oy) = style.transform_origin.unwrap_or((0.5, 0.5));
        Some(t.around(rect.x + rect.w * ox, rect.y + rect.h * oy))
    }

    /// Paint one node and its subtree. Takes `&self`: the paint pass never
    /// mutates the tree, so nodes are borrowed in place and nothing is cloned
    /// per node (a steady frame allocates only the text payloads it emits).
    fn paint_node(&self, id: Id<Node>, out: &mut Vec<RenderCommand>, nodes: &mut usize, records: &mut Vec<PaintRecord>) {
        let my_start = out.len();
        let nodes_before = *nodes;
        let rec_start = records.len();
        let n = match self.arena.get(id) {
            Some(n) => n,
            None => return,
        };
        if !n.visible {
            return;
        }
        let widget = &n.widget;
        let rect = n.rect;
        let (hovered, pressed, focused) = (n.state.hovered, n.state.pressed, n.state.focused);
        let (scroll, content_size) = (n.scroll, n.content_size);
        *nodes += 1;
        let theme = &self.theme;

        // Theme-level per-component override merges on top of the node style.
        let merged;
        let base_style = self.node_style(n);
        let style = match theme.component(widget.name()) {
            Some(comp) => {
                merged = base_style.merge(comp);
                &merged
            }
            None => base_style,
        };

        // 0. Group effects around the whole node: transform, then opacity,
        //    then blur, so the subtree is composited as one layer.
        let transform = Self::node_transform(rect, style);
        if let Some(t) = transform {
            out.push(RenderCommand::PushTransform(t));
        }
        let opacity = style.opacity.unwrap_or(1.0) * if widget.is_disabled() { 0.5 } else { 1.0 };
        let group_opacity = opacity < 0.999;
        let layer_bounds = if group_opacity || style.blur.map(|b| b > 0.05).unwrap_or(false) {
            self.subtree_bounds(id)
        } else {
            rect
        };
        if group_opacity {
            out.push(RenderCommand::PushOpacity { opacity: opacity.clamp(0.0, 1.0), bounds: layer_bounds });
        }
        let blur = style.blur.filter(|b| *b > 0.05);
        if let Some(b) = blur {
            out.push(RenderCommand::PushBlur { radius: b, bounds: layer_bounds.outset(crate::layout::EdgeInsets::all(b * 2.0)) });
        }

        // Frosted glass: blur what is already behind this node.
        if let Some(b) = style.backdrop_blur.filter(|b| *b > 0.05) {
            let radius = style.radius.unwrap_or(0.0);
            out.push(RenderCommand::BackdropBlur {
                rect,
                radius,
                blur: b,
                tint: style.backdrop_tint.unwrap_or(Color::TRANSPARENT),
            });
        }

        // 1. Box: outer shadows → fill / gradient → inset shadows.
        if let Some(bp) = self.resolve_box(widget, style, hovered, pressed, focused) {
            let bg = bp.bg.unwrap_or(Color::TRANSPARENT);
            let radius = bp.radius;
            let border = bp.border;
            let shadow = bp.shadow;
            if let Some(list) = &style.shadows {
                let outer: Vec<BoxShadow> = list.iter().copied().filter(|s| !s.inset).collect();
                if !outer.is_empty() {
                    out.push(RenderCommand::shadows(rect, radius, outer));
                }
            }
            if let Some(g) = &style.gradient {
                if bg.a > 0 {
                    out.push(RenderCommand::fill(rect, bg, radius));
                }
                out.push(RenderCommand::Gradient { rect, radius, gradient: g.clone(), border });
            } else if bg.a > 0 || border.is_some() || shadow.is_some() {
                out.push(RenderCommand::boxed(rect, bg, radius, border, shadow));
            }
            if let Some(list) = &style.shadows {
                let inset: Vec<BoxShadow> = list.iter().copied().filter(|s| s.inset).collect();
                if !inset.is_empty() {
                    out.push(RenderCommand::shadows(rect, radius, inset));
                }
            }
        }

        // 2. Focus ring
        if focused && self.focus_visible && widget.is_focusable() {
            let ring = rect.outset(crate::layout::EdgeInsets::all(2.0));
            let radius = style.radius.unwrap_or(theme.radius_md) + 2.0;
            out.push(RenderCommand::boxed(
                ring,
                Color::TRANSPARENT,
                radius,
                Some(Border::new(2.0, theme.focus_ring.fade(0.85))),
                None,
            ));
        }

        // 3. Content
        self.paint_content(id, widget, rect, style, hovered, pressed, focused, scroll, content_size, theme, out);

        // 4. Children, optionally clipped to the node's rounded box and to the
        //    scroll viewport for scroll containers.
        let pushed_round = if let Some(r) = style.clip_radius {
            out.push(RenderCommand::PushClipRounded { rect, radius: r.max(0.0) });
            true
        } else {
            false
        };
        let clip = matches!(widget, Widget::Scroll(_) | Widget::List(_) | Widget::Table(_));
        if clip {
            out.push(RenderCommand::PushClip(rect));
        }
        let skip_children = matches!(&n.widget, Widget::Collapsible(p) if !p.open.get());
        let mut hits = 0usize;
        for &c in n.children.iter().filter(|_| !skip_children) {
            if self.paint_cached_subtree(c, out, nodes) {
                hits += 1;
                continue;
            }
            self.paint_node(c, out, nodes, records);
        }
        if clip {
            out.push(RenderCommand::PopClip);
        }
        if pushed_round {
            out.push(RenderCommand::PopClip);
        }

        if blur.is_some() {
            out.push(RenderCommand::PopBlur);
        }
        if group_opacity {
            out.push(RenderCommand::PopOpacity);
        }
        if transform.is_some() {
            out.push(RenderCommand::PopTransform);
        }
        records.push(PaintRecord {
            id,
            start: my_start,
            len: out.len() - my_start,
            nodes: *nodes - nodes_before,
            hits,
            rec_count: records.len() - rec_start + 1,
        });
    }

    fn resolve_box(&self, widget: &Widget, style: &Style, hovered: bool, pressed: bool, focused: bool) -> Option<BoxPaint> {
        let theme = &self.theme;
        let mut bp: Option<BoxPaint> = match widget {
            Widget::Card => Some(BoxPaint {
                bg: Some(theme.surface),
                radius: theme.radius_lg,
                border: Some(Border::new(1.0, theme.border)),
                shadow: Some(theme.card_shadow()),
            }),
            Widget::Button(p) => {
                let (bg, _, border, shadow) = button_palette(p.variant, theme, hovered, pressed);
                Some(BoxPaint { bg: Some(bg), radius: theme.radius_md, border, shadow })
            }
            Widget::IconButton(p) => {
                let (bg, _, border, shadow) = button_palette(p.variant, theme, hovered, pressed);
                Some(BoxPaint { bg: Some(bg), radius: theme.radius_md, border, shadow })
            }
            Widget::TextInput(p) => {
                let border_color = if p.error {
                    theme.danger
                } else if focused {
                    theme.accent
                } else {
                    theme.border_strong
                };
                Some(BoxPaint {
                    bg: Some(if p.disabled { theme.surface_alt } else { theme.surface }),
                    radius: theme.radius_md,
                    border: Some(Border::new(if focused || p.error { 1.5 } else { 1.0 }, border_color)),
                    shadow: None,
                    })
            }
            Widget::TextArea(p) => Some(BoxPaint {
                bg: Some(if p.disabled { theme.surface_alt } else { theme.surface }),
                radius: theme.radius_md,
                border: Some(Border::new(if focused { 1.5 } else { 1.0 }, if focused { theme.accent } else { theme.border_strong })),
                shadow: None,
            }),
            Widget::Dropdown(p) => {
                let open = p.open.get();
                Some(BoxPaint {
                    bg: Some(theme.surface),
                    radius: theme.radius_md,
                    border: Some(Border::new(if focused || open { 1.5 } else { 1.0 }, if focused || open { theme.accent } else { theme.border_strong })),
                    shadow: None,
                    })
            }
            Widget::Badge(p) => Some(BoxPaint {
                bg: Some(tone_colors(p.tone, theme).0),
                radius: theme.radius_pill,
                border: None,
                shadow: None,
            }),
            Widget::Menu(_) => Some(BoxPaint {
                bg: Some(theme.surface_raised),
                radius: theme.radius_md,
                border: Some(Border::new(1.0, theme.border)),
                shadow: Some(Shadow { x: 0.0, y: 8.0, blur: 28.0, color: theme.shadow }),
            }),
            Widget::Tabs(p) if matches!(p.variant, TabsVariant::Pills) => Some(BoxPaint {
                bg: Some(theme.surface_alt),
                radius: theme.radius_md,
                border: None,
                shadow: None,
            }),
            Widget::Dialog(_) => Some(BoxPaint {
                bg: Some(theme.surface),
                radius: theme.radius_xl,
                border: Some(Border::new(1.0, theme.border)),
                shadow: Some(Shadow { x: 0.0, y: 18.0, blur: 56.0, color: Color::rgba(0, 0, 0, if theme.mode == crate::theme::ThemeMode::Light { 0x38 } else { 0x88 }) }),
            }),
            Widget::Sheet(p) => Some(BoxPaint {
                bg: Some(theme.surface),
                radius: match p.side {
                    SheetSide::Bottom => theme.radius_xl,
                    _ => 0.0,
                },
                border: Some(Border::new(1.0, theme.border)),
                shadow: Some(Shadow { x: 0.0, y: 0.0, blur: 40.0, color: Color::rgba(0, 0, 0, 0x50) }),
            }),
            Widget::Toast(_) => Some(BoxPaint {
                bg: Some(theme.surface_raised),
                radius: theme.radius_lg,
                border: Some(Border::new(1.0, theme.border)),
                shadow: Some(Shadow { x: 0.0, y: 8.0, blur: 28.0, color: theme.shadow }),
            }),
            Widget::Image(p) => Some(BoxPaint {
                bg: Some(tone_colors(p.tone, theme).0),
                radius: p.radius.unwrap_or(theme.radius_md),
                border: None,
                shadow: None,
            }),
            _ => None,
        };
        if style.background.is_some() || style.border.is_some() || style.shadow.is_some() || style.radius.is_some() {
            let mut b = bp.unwrap_or(BoxPaint { bg: None, radius: 0.0, border: None, shadow: None });
            if let Some(c) = style.background {
                b.bg = Some(c);
            }
            if let Some(r) = style.radius {
                b.radius = r;
            }
            if let Some(bd) = style.border {
                b.border = Some(bd);
            }
            if let Some(sh) = style.shadow {
                b.shadow = Some(sh);
            }
            bp = Some(b);
        }
        bp
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_content(
        &self,
        id: Id<Node>,
        widget: &Widget,
        rect: Rect,
        style: &Style,
        hovered: bool,
        pressed: bool,
        focused: bool,
        scroll: (f32, f32),
        content_size: (f32, f32),
        theme: &Theme,
        out: &mut Vec<RenderCommand>,
    ) {
        match widget {
            Widget::Text(p) => {
                let (role_size, role_weight, _) = theme.text_metrics(p.style);
                let size = style.font_size.unwrap_or(role_size);
                let weight = style.font_weight.unwrap_or(role_weight);
                let color = p.color.or(style.foreground).unwrap_or(theme.text);
                let lh = self.measure.line_height(size, weight);
                out.push(RenderCommand::Text {
                    x: rect.x,
                    y: rect.y,
                    max_width: Some(rect.w),
                    text: p.value.shared(),
                    size,
                    weight,
                    color,
                    align: p.align,
                    line_height: lh,
                });
            }
            Widget::RichText(p) => {
                let (role_size, _, _) = theme.text_metrics(p.style);
                let base_lh = self.measure.line_height(role_size, Weight::Regular);
                let mut x = rect.x;
                for s in &p.spans {
                    let size = s.size.unwrap_or(role_size);
                    let weight = s.weight.unwrap_or(Weight::Regular);
                    let color = s.color.unwrap_or(theme.text);
                    let lh = self.measure.line_height(size, weight);
                    let w = self.measure.measure(&s.text, size, weight, None).0;
                    let y = rect.y + (base_lh - lh) * 0.5;
                    out.push(RenderCommand::Text { x, y, max_width: None, text: s.text.clone().into(), size, weight, color, align: TextAlign::Left, line_height: lh });
                    x += w;
                }
            }
            Widget::Button(p) => {
                let (_, fg, _, _) = button_palette(p.variant, theme, hovered, pressed);
                let size = p.size.font_size();
                let label = p.label.shared();
                let tw = self.measure.measure(&label, size, Weight::Medium, None).0;
                let icon_w = if p.icon.is_some() { 16.0 + 6.0 } else { 0.0 };
                let total = tw + icon_w;
                let mut x = rect.center_x() - total * 0.5;
                if let Some(ic) = p.icon {
                    let ir = Rect::new(x, rect.center_y() - 8.0, 16.0, 16.0);
                    draw_icon(out, ic, ir, fg);
                    x += icon_w;
                }
                let lh = self.measure.line_height(size, Weight::Medium);
                out.push(RenderCommand::Text {
                    x,
                    y: rect.center_y() - lh * 0.5,
                    max_width: None,
                    text: label,
                    size,
                    weight: Weight::Medium,
                    color: fg,
                    align: TextAlign::Left,
                    line_height: lh,
                });
            }
            Widget::IconButton(p) => {
                let (_, fg, _, _) = button_palette(p.variant, theme, hovered, pressed);
                let isize = p.size * 0.5;
                let ir = Rect::new(rect.center_x() - isize * 0.5, rect.center_y() - isize * 0.5, isize, isize);
                draw_icon(out, p.icon, ir, fg);
            }
            Widget::TextInput(p) => {
                let value = p.value.get();
                let is_disabled = p.disabled;
                let text_color = if is_disabled { theme.text_faint } else { theme.text };
                let mut x = rect.x + 12.0;
                if let Some(ic) = p.icon {
                    draw_icon(out, ic, Rect::new(x, rect.center_y() - 8.0, 16.0, 16.0), theme.text_faint);
                    x += 22.0;
                }
                let size = 14.0;
                let lh = self.measure.line_height(size, Weight::Regular);
                let ty = rect.center_y() - lh * 0.5;
                out.push(RenderCommand::PushClip(rect.inset(crate::layout::EdgeInsets::new(1.0, 6.0, 1.0, 1.0))));
                if value.is_empty() {
                    out.push(RenderCommand::Text {
                        x,
                        y: ty,
                        max_width: None,
                        text: (p.placeholder.clone()).into(),
                        size,
                        weight: Weight::Regular,
                        color: theme.text_faint,
                        align: TextAlign::Left,
                        line_height: lh,
                    });
                } else {
                    let shown = if p.mask { "•".repeat(value.chars().count()) } else { value.clone() };
                    let w = self.measure.measure(&shown, size, Weight::Regular, None).0;
                    out.push(RenderCommand::Text {
                        x,
                        y: ty,
                        max_width: None,
                        text: (shown).into(),
                        size,
                        weight: Weight::Regular,
                        color: text_color,
                        align: TextAlign::Left,
                        line_height: lh,
                    });
                    if focused {
                        let cx = (x + w + 1.5).min(rect.right() - 8.0);
                        out.push(RenderCommand::Line { x1: cx, y1: rect.y + 10.0, x2: cx, y2: rect.bottom() - 10.0, color: theme.accent, width: 1.5 });
                    }
                }
                out.push(RenderCommand::PopClip);
            }
            Widget::TextArea(p) => {
                let value = p.value.get();
                let size = 14.0;
                let lh = self.measure.line_height(size, Weight::Regular);
                let inner = rect.inset(crate::layout::EdgeInsets::all(12.0));
                out.push(RenderCommand::PushClip(rect));
                if value.is_empty() {
                    out.push(RenderCommand::Text {
                        x: inner.x,
                        y: inner.y,
                        max_width: Some(inner.w),
                        text: (p.placeholder.clone()).into(),
                        size,
                        weight: Weight::Regular,
                        color: theme.text_faint,
                        align: TextAlign::Left,
                        line_height: lh,
                    });
                } else {
                    out.push(RenderCommand::Text {
                        x: inner.x,
                        y: inner.y,
                        max_width: Some(inner.w),
                        text: (value).into(),
                        size,
                        weight: Weight::Regular,
                        color: theme.text,
                        align: TextAlign::Left,
                        line_height: lh,
                    });
                }
                out.push(RenderCommand::PopClip);
            }
            Widget::Checkbox(p) => {
                let checked = p.checked.get();
                let bs = 18.0;
                let bx = rect.x;
                let by = rect.center_y() - bs * 0.5;
                let br = Rect::new(bx, by, bs, bs);
                if checked {
                    let bg = if p.disabled { theme.accent.fade(0.5) } else { theme.accent };
                    out.push(RenderCommand::boxed(br, bg, 5.0, Some(Border::new(1.5, bg)), None));
                    draw_icon(out, "check", Rect::new(bx + 2.5, by + 2.5, 13.0, 13.0), theme.on_accent);
                } else {
                    out.push(RenderCommand::boxed(br, theme.surface, 5.0, Some(Border::new(1.5, if focused { theme.accent } else { theme.border_strong })), None));
                }
                let size = 13.5;
                let lh = self.measure.line_height(size, Weight::Regular);
                out.push(RenderCommand::Text {
                    x: rect.x + 28.0,
                    y: rect.center_y() - lh * 0.5,
                    max_width: Some((rect.w - 28.0).max(0.0)),
                    text: (p.label.clone()).into(),
                    size,
                    weight: Weight::Regular,
                    color: if p.disabled { theme.text_faint } else { theme.text },
                    align: TextAlign::Left,
                    line_height: lh,
                });
            }
            Widget::Radio(p) => {
                let selected = p.selected.get() == p.index;
                let cx = rect.x + 9.0;
                let cy = rect.center_y();
                let ring = if selected { theme.accent } else if focused { theme.accent } else { theme.border_strong };
                out.push(RenderCommand::Circle { cx, cy, r: 9.0, color: if selected { theme.accent_soft } else { theme.surface }, border: Some(Border::new(if selected { 5.0 } else { 1.5 }, ring)) });
                let size = 13.5;
                let lh = self.measure.line_height(size, Weight::Regular);
                out.push(RenderCommand::Text {
                    x: rect.x + 28.0,
                    y: rect.center_y() - lh * 0.5,
                    max_width: Some((rect.w - 28.0).max(0.0)),
                    text: (p.label.clone()).into(),
                    size,
                    weight: Weight::Regular,
                    color: if p.disabled { theme.text_faint } else { theme.text },
                    align: TextAlign::Left,
                    line_height: lh,
                });
            }
            Widget::Switch(p) => {
                let checked = p.checked.get();
                let tw = 40.0;
                let th = 22.0;
                let tx = rect.x;
                let ty = rect.center_y() - th * 0.5;
                let track = Rect::new(tx, ty, tw, th);
                let bg = if checked {
                    if p.disabled { theme.accent.fade(0.5) } else { theme.accent }
                } else if focused {
                    theme.border_strong.mix(theme.accent, 0.3)
                } else {
                    theme.border_strong
                };
                out.push(RenderCommand::boxed(track, bg, th * 0.5, None, None));
                let thumb_x = if checked { tx + tw - 11.0 } else { tx + 11.0 };
                out.push(RenderCommand::Circle { cx: thumb_x, cy: ty + th * 0.5, r: 8.0, color: Color::WHITE, border: None });
                let size = 13.5;
                let lh = self.measure.line_height(size, Weight::Regular);
                out.push(RenderCommand::Text {
                    x: rect.x + 50.0,
                    y: rect.center_y() - lh * 0.5,
                    max_width: Some((rect.w - 50.0).max(0.0)),
                    text: (p.label.clone()).into(),
                    size,
                    weight: Weight::Regular,
                    color: if p.disabled { theme.text_faint } else { theme.text },
                    align: TextAlign::Left,
                    line_height: lh,
                });
            }
            Widget::Slider(p) => {
                let value = p.value.get();
                let t = if p.max > p.min { ((value - p.min) / (p.max - p.min)).clamp(0.0, 1.0) } else { 0.0 };
                let x0 = rect.x + 8.0;
                let x1 = rect.right() - 8.0;
                let cy = rect.center_y();
                let cx = x0 + (x1 - x0) * t;
                let track = Rect::new(x0, cy - 2.0, x1 - x0, 4.0);
                let track_color = if p.disabled { theme.border } else { theme.border_strong };
                out.push(RenderCommand::boxed(track, track_color, 2.0, None, None));
                let active = Rect::new(x0, cy - 2.0, (cx - x0).max(0.0), 4.0);
                out.push(RenderCommand::boxed(active, if p.disabled { theme.accent.fade(0.4) } else { theme.accent }, 2.0, None, None));
                let thumb_r = if p.disabled { 6.5 } else { 8.0 };
                out.push(RenderCommand::boxed(
                    Rect::new(cx - thumb_r, cy - thumb_r, thumb_r * 2.0, thumb_r * 2.0),
                    theme.surface,
                    thumb_r,
                    Some(Border::new(2.0, if p.disabled { theme.border_strong } else { theme.accent })),
                    Some(Shadow::new(4.0, 1.0, 0.18)),
                ));
            }
            Widget::Dropdown(p) => {
                let selected = p.selected.get();
                let label = p.options.get(selected).cloned();
                let size = 14.0;
                let lh = self.measure.line_height(size, Weight::Regular);
                let ty = rect.center_y() - lh * 0.5;
                let has_selection = label.is_some() && selected < p.options.len();
                out.push(RenderCommand::PushClip(rect.inset(crate::layout::EdgeInsets::new(0.0, 36.0, 0.0, 0.0))));
                out.push(RenderCommand::Text {
                    x: rect.x + 12.0,
                    y: ty,
                    max_width: None,
                    text: (if has_selection { label.clone().unwrap_or_default() } else { p.placeholder.clone() }).into(),
                    size,
                    weight: Weight::Regular,
                    color: if has_selection { theme.text } else { theme.text_faint },
                    align: TextAlign::Left,
                    line_height: lh,
                });
                out.push(RenderCommand::PopClip);
                draw_icon(out, if p.open.get() { "chevron-up" } else { "chevron-down" }, Rect::new(rect.right() - 28.0, rect.center_y() - 8.0, 16.0, 16.0), theme.text_muted);
                // Popup
                if p.open.get() && !p.options.is_empty() {
                    let popup: Vec<Rect> = self.arena.get(id).map(|n| n.popup.clone()).unwrap_or_default();
                    if !popup.is_empty() {
                        let first = popup[0];
                        let last = *popup.last().unwrap();
                        let panel = Rect::new(first.x, first.y - 4.0, first.w, last.bottom() - first.y + 8.0);
                        out.push(RenderCommand::boxed(panel, theme.surface_raised, theme.radius_md, Some(Border::new(1.0, theme.border)), Some(Shadow { x: 0.0, y: 8.0, blur: 24.0, color: theme.shadow })));
                        for (i, r) in popup.iter().enumerate() {
                            let is_sel = i == selected;
                            if is_sel {
                                out.push(RenderCommand::fill(r.inset(crate::layout::EdgeInsets::symmetric(4.0, 2.0)), theme.accent_soft, 6.0));
                            }
                            let lh = self.measure.line_height(14.0, Weight::Regular);
                            out.push(RenderCommand::Text {
                                x: r.x + 12.0,
                                y: r.center_y() - lh * 0.5,
                                max_width: None,
                                text: (p.options[i].clone()).into(),
                                size: 14.0,
                                weight: if is_sel { Weight::Medium } else { Weight::Regular },
                                color: if is_sel { theme.accent } else { theme.text },
                                align: TextAlign::Left,
                                line_height: lh,
                            });
                        }
                    }
                }
            }
            Widget::List(p) => {
                let selected = p.selected.get();
                let item_h = p.item_height.max(1.0);
                let first = (scroll.1 / item_h).floor().max(0.0) as usize;
                let visible = (rect.h / item_h).ceil() as usize + 1;
                let last = (first + visible).min(p.items.len());
                for i in first..last {
                    let item = &p.items[i];
                    let y = rect.y + i as f32 * item_h - scroll.1;
                    let row = Rect::new(rect.x, y, rect.w, item_h);
                    if row.bottom() < rect.y || row.y > rect.bottom() {
                        continue;
                    }
                    if i == selected {
                        out.push(RenderCommand::fill(row.inset(crate::layout::EdgeInsets::new(3.0, 4.0, 3.0, 4.0)), theme.accent_soft, theme.radius_sm + 2.0));
                    }
                    let mut tx = row.x + 14.0;
                    if let Some(ic) = item.icon {
                        let (_, fg) = tone_colors(item.tone.unwrap_or(Tone::Neutral), theme);
                        draw_icon(out, ic, Rect::new(tx, row.center_y() - 8.0, 16.0, 16.0), if i == selected { theme.accent } else { fg });
                        tx += 24.0;
                    }
                    let has_sub = item.subtitle.is_some();
                    let title_lh = self.measure.line_height(13.5, Weight::Medium);
                    let ty = if has_sub { row.y + 9.0 } else { row.center_y() - title_lh * 0.5 };
                    out.push(RenderCommand::Text {
                        x: tx,
                        y: ty,
                        max_width: Some((row.w - (tx - row.x) - 60.0).max(0.0)),
                        text: (item.title.clone()).into(),
                        size: 13.5,
                        weight: Weight::Medium,
                        color: if i == selected { theme.accent } else { theme.text },
                        align: TextAlign::Left,
                        line_height: title_lh,
                    });
                    if let Some(sub) = &item.subtitle {
                        let lh = self.measure.line_height(12.0, Weight::Regular);
                        out.push(RenderCommand::Text {
                            x: tx,
                            y: ty + title_lh + 1.0,
                            max_width: Some((row.w - (tx - row.x) - 60.0).max(0.0)),
                            text: (sub.clone()).into(),
                            size: 12.0,
                            weight: Weight::Regular,
                            color: theme.text_muted,
                            align: TextAlign::Left,
                            line_height: lh,
                        });
                    }
                    if let Some(tr) = &item.trailing {
                        let lh = self.measure.line_height(12.0, Weight::Regular);
                        out.push(RenderCommand::Text {
                            x: row.x + 8.0,
                            y: row.center_y() - lh * 0.5,
                            max_width: Some(row.w - 22.0),
                            text: (tr.clone()).into(),
                            size: 12.0,
                            weight: Weight::Regular,
                            color: theme.text_faint,
                            align: TextAlign::Right,
                            line_height: lh,
                        });
                    }
                    if p.show_separator && i + 1 < p.items.len() {
                        out.push(RenderCommand::Line { x1: row.x + 12.0, y1: row.bottom(), x2: row.right() - 12.0, y2: row.bottom(), color: theme.border, width: 1.0 });
                    }
                }
                if content_size.1 > rect.h + 0.5 {
                    paint_scrollbar(out, rect, content_size.1, scroll.1, theme);
                }
            }
            Widget::Table(p) => {
                let row_h = p.row_height;
                // Header
                let header = Rect::new(rect.x, rect.y, rect.w, row_h);
                out.push(RenderCommand::fill(header, theme.surface_alt, 0.0));
                let mut cx = rect.x;
                for col in &p.columns {
                    let cw = col.width.unwrap_or(140.0);
                    let lh = self.measure.line_height(12.0, Weight::Medium);
                    out.push(RenderCommand::Text {
                        x: cx + 12.0,
                        y: header.center_y() - lh * 0.5,
                        max_width: Some((cw - 24.0).max(0.0)),
                        text: (col.title.clone()).into(),
                        size: 12.0,
                        weight: Weight::Medium,
                        color: theme.text_muted,
                        align: col.align,
                        line_height: lh,
                    });
                    cx += cw;
                }
                for (ri, row) in p.rows.iter().enumerate() {
                    let y = rect.y + row_h * (ri as f32 + 1.0);
                    let rr = Rect::new(rect.x, y, rect.w, row_h);
                    if rr.y > rect.bottom() {
                        break;
                    }
                    if p.striped && ri % 2 == 1 {
                        out.push(RenderCommand::fill(rr, theme.surface_alt.fade(0.55), 0.0));
                    }
                    let mut cx = rect.x;
                    for (ci, col) in p.columns.iter().enumerate() {
                        let cw = col.width.unwrap_or(140.0);
                        let cell = row.get(ci).cloned().unwrap_or_default();
                        let lh = self.measure.line_height(13.0, Weight::Regular);
                        let is_first = ci == 0;
                        out.push(RenderCommand::Text {
                            x: cx + 12.0,
                            y: rr.center_y() - lh * 0.5,
                            max_width: Some((cw - 24.0).max(0.0)),
                            text: (cell).into(),
                            size: 13.0,
                            weight: if is_first { Weight::Medium } else { Weight::Regular },
                            color: if is_first { theme.text } else { theme.text_muted },
                            align: col.align,
                            line_height: lh,
                        });
                        cx += cw;
                    }
                    out.push(RenderCommand::Line { x1: rect.x, y1: rr.bottom(), x2: rect.right(), y2: rr.bottom(), color: theme.border, width: 1.0 });
                }
            }
            Widget::Tabs(p) => {
                let active = p.active.get();
                let widths = self.tab_widths(id);
                let pills = matches!(p.variant, TabsVariant::Pills);
                let mut cx = rect.x;
                for (i, w) in widths.iter().enumerate() {
                    let is_active = i == active;
                    let tab_rect = Rect::new(cx, rect.y, *w, rect.h);
                    let lh = self.measure.line_height(13.5, Weight::Medium);
                    if pills {
                        if is_active {
                            out.push(RenderCommand::boxed(
                                tab_rect.inset(crate::layout::EdgeInsets::all(3.0)),
                                theme.surface,
                                theme.radius_sm + 2.0,
                                None,
                                Some(Shadow::new(4.0, 1.0, 0.12)),
                            ));
                        }
                    }
                    out.push(RenderCommand::Text {
                        x: cx,
                        y: rect.center_y() - lh * 0.5,
                        max_width: Some(*w),
                        text: (p.tabs[i].clone()).into(),
                        size: 13.5,
                        weight: Weight::Medium,
                        color: if is_active { if pills { theme.text } else { theme.accent } } else { theme.text_muted },
                        align: TextAlign::Center,
                        line_height: lh,
                    });
                    if !pills && is_active {
                        let bar = Rect::new(cx + 10.0, rect.bottom() - 2.5, (w - 20.0).max(8.0), 2.5);
                        out.push(RenderCommand::boxed(bar, theme.accent, 1.25, None, None));
                    }
                    cx += w;
                }
            }
            Widget::Dialog(p) => {
                let title_h = if p.description.is_some() { OVERLAY_TITLE_H + 20.0 } else { OVERLAY_TITLE_H };
                let title_lh = self.measure.line_height(18.0, Weight::Medium);
                out.push(RenderCommand::Text {
                    x: rect.x + OVERLAY_PAD,
                    y: rect.y + 22.0,
                    max_width: Some(rect.w - OVERLAY_PAD * 2.0 - 32.0),
                    text: (p.title.clone()).into(),
                    size: 18.0,
                    weight: Weight::Medium,
                    color: theme.text,
                    align: TextAlign::Left,
                    line_height: title_lh,
                });
                if let Some(desc) = &p.description {
                    let lh = self.measure.line_height(13.0, Weight::Regular);
                    out.push(RenderCommand::Text {
                        x: rect.x + OVERLAY_PAD,
                        y: rect.y + 50.0,
                        max_width: Some(rect.w - OVERLAY_PAD * 2.0),
                        text: (desc.clone()).into(),
                        size: 13.0,
                        weight: Weight::Regular,
                        color: theme.text_muted,
                        align: TextAlign::Left,
                        line_height: lh,
                    });
                }
                draw_icon(out, "x", Rect::new(rect.right() - 40.0, rect.y + 22.0, 16.0, 16.0), theme.text_faint);
                let _ = title_h;
            }
            Widget::Sheet(p) => {
                let title_lh = self.measure.line_height(18.0, Weight::Medium);
                out.push(RenderCommand::Text {
                    x: rect.x + OVERLAY_PAD,
                    y: rect.y + 22.0,
                    max_width: Some(rect.w - OVERLAY_PAD * 2.0),
                    text: (p.title.clone()).into(),
                    size: 18.0,
                    weight: Weight::Medium,
                    color: theme.text,
                    align: TextAlign::Left,
                    line_height: title_lh,
                });
                draw_icon(out, "x", Rect::new(rect.right() - 40.0, rect.y + 22.0, 16.0, 16.0), theme.text_faint);
                let _ = overlay_body_rect(rect, OVERLAY_TITLE_H);
            }
            Widget::Menu(p) => {
                for (i, item) in p.items.iter().enumerate() {
                    let y = rect.y + 6.0 + i as f32 * 34.0;
                    let row = Rect::new(rect.x, y, rect.w, 34.0);
                    let color = if item.disabled {
                        theme.text_faint
                    } else if item.danger {
                        theme.danger
                    } else {
                        theme.text
                    };
                    let mut tx = row.x + 14.0;
                    if let Some(ic) = item.icon {
                        draw_icon(out, ic, Rect::new(tx, row.center_y() - 8.0, 16.0, 16.0), color);
                        tx += 24.0;
                    }
                    let lh = self.measure.line_height(13.5, Weight::Regular);
                    out.push(RenderCommand::Text {
                        x: tx,
                        y: row.center_y() - lh * 0.5,
                        max_width: Some((row.w - (tx - row.x) - 60.0).max(0.0)),
                        text: (item.label.clone()).into(),
                        size: 13.5,
                        weight: Weight::Regular,
                        color,
                        align: TextAlign::Left,
                        line_height: lh,
                    });
                    if let Some(sc) = &item.shortcut {
                        let lh = self.measure.line_height(12.0, Weight::Regular);
                        out.push(RenderCommand::Text {
                            x: row.x + 8.0,
                            y: row.center_y() - lh * 0.5,
                            max_width: Some(row.w - 22.0),
                            text: (sc.clone()).into(),
                            size: 12.0,
                            weight: Weight::Regular,
                            color: theme.text_faint,
                            align: TextAlign::Right,
                            line_height: lh,
                        });
                    }
                }
            }
            Widget::Tooltip(p) => {
                let bg = if hovered { theme.accent_soft } else { theme.surface_alt };
                let fg = if hovered { theme.accent } else { theme.text_muted };
                out.push(RenderCommand::Circle { cx: rect.center_x(), cy: rect.center_y(), r: rect.w.min(rect.h) * 0.5, color: bg, border: Some(Border::new(1.0, theme.border)) });
                draw_icon(out, p.icon, Rect::new(rect.center_x() - 6.0, rect.center_y() - 6.0, 12.0, 12.0), fg);
                if hovered {
                    let size = 12.0;
                    let tw = self.measure.measure(&p.text, size, Weight::Regular, None).0;
                    let bw = tw + 20.0;
                    let bh = 28.0;
                    let bx = (rect.center_x() - bw * 0.5).clamp(4.0, (self.width - bw - 4.0).max(4.0));
                    let by = rect.y - bh - 8.0;
                    let bubble_bg = if theme.mode == crate::theme::ThemeMode::Light { Color::rgb(0x1B, 0x1F, 0x2A) } else { theme.surface_raised };
                    out.push(RenderCommand::boxed(Rect::new(bx, by, bw, bh), bubble_bg, 8.0, Some(Border::new(1.0, theme.border)), Some(Shadow::new(10.0, 3.0, 0.22))));
                    let lh = self.measure.line_height(size, Weight::Regular);
                    out.push(RenderCommand::Text {
                        x: bx,
                        y: by + bh * 0.5 - lh * 0.5,
                        max_width: Some(bw),
                        text: (p.text.clone()).into(),
                        size,
                        weight: Weight::Regular,
                        color: if theme.mode == crate::theme::ThemeMode::Light { Color::WHITE } else { theme.text },
                        align: TextAlign::Center,
                        line_height: lh,
                    });
                }
            }
            Widget::Toast(p) => {
                let (_, fg) = tone_colors(p.tone, theme);
                let icon_name = match p.tone {
                    Tone::Success => "check-circle",
                    Tone::Danger | Tone::Warning => "alert-circle",
                    _ => "info",
                };
                out.push(RenderCommand::Circle { cx: rect.x + 28.0, cy: rect.center_y(), r: 12.0, color: tone_colors(p.tone, theme).0, border: None });
                draw_icon(out, icon_name, Rect::new(rect.x + 21.0, rect.center_y() - 7.0, 14.0, 14.0), fg);
                let lh = self.measure.line_height(13.5, Weight::Medium);
                out.push(RenderCommand::Text {
                    x: rect.x + 50.0,
                    y: rect.center_y() - lh * 0.5,
                    max_width: Some((rect.w - 50.0 - 30.0).max(0.0)),
                    text: (p.message.get()).into(),
                    size: 13.5,
                    weight: Weight::Medium,
                    color: theme.text,
                    align: TextAlign::Left,
                    line_height: lh,
                });
                draw_icon(out, "x", Rect::new(rect.right() - 30.0, rect.center_y() - 7.0, 14.0, 14.0), theme.text_faint);
            }
            Widget::ProgressBar(p) => {
                let value = p.value.get().clamp(0.0, 1.0);
                let (track_color, fill_color) = match p.tone {
                    Tone::Neutral => (theme.surface_alt, theme.text_muted),
                    Tone::Accent => (theme.surface_alt, theme.accent),
                    Tone::Success => (theme.surface_alt, theme.success),
                    Tone::Warning => (theme.surface_alt, theme.warning),
                    Tone::Danger => (theme.surface_alt, theme.danger),
                };
                let r = p.height * 0.5;
                out.push(RenderCommand::boxed(rect, track_color, r, None, None));
                let fw = rect.w * value;
                if fw > 0.5 {
                    out.push(RenderCommand::boxed(Rect::new(rect.x, rect.y, fw.max(p.height.min(fw)), rect.h), fill_color, r, None, None));
                }
                if p.show_label {
                    let lh = self.measure.line_height(12.0, Weight::Medium);
                    out.push(RenderCommand::Text {
                        x: rect.x,
                        y: rect.y - lh - 4.0,
                        max_width: Some(rect.w),
                        text: (format!("{:.0}%", value * 100.0)).into(),
                        size: 12.0,
                        weight: Weight::Medium,
                        color: theme.text_muted,
                        align: TextAlign::Right,
                        line_height: lh,
                    });
                }
            }
            Widget::Spinner(p) => {
                let color = p.color.unwrap_or(theme.accent);
                let r = (p.size * 0.5 - 2.0).max(2.0);
                let cx = rect.center_x();
                let cy = rect.center_y();
                out.push(RenderCommand::Circle { cx, cy, r, color: Color::TRANSPARENT, border: Some(Border::new(2.5, theme.border_strong.fade(0.5))) });
                out.push(RenderCommand::Arc { cx, cy, r, start_deg: -90.0, sweep_deg: 250.0, color, width: 2.5 });
            }
            Widget::Image(p) => {
                let (_, fg) = tone_colors(p.tone, theme);
                let icon_size = 26.0f32.min(rect.w * 0.3).min(rect.h * 0.4);
                draw_icon(out, p.icon, Rect::new(rect.center_x() - icon_size * 0.5, rect.center_y() - icon_size * 0.5 - 8.0, icon_size, icon_size), fg.fade(0.9));
                if !p.label.is_empty() {
                    let lh = self.measure.line_height(11.5, Weight::Medium);
                    out.push(RenderCommand::Text {
                        x: rect.x,
                        y: rect.center_y() + icon_size * 0.5 - 4.0,
                        max_width: Some(rect.w),
                        text: (p.label.clone()).into(),
                        size: 11.5,
                        weight: Weight::Medium,
                        color: fg,
                        align: TextAlign::Center,
                        line_height: lh,
                    });
                }
            }
            Widget::Icon(p) => {
                let color = p.color.or(style.foreground).unwrap_or(theme.text_muted);
                draw_icon(out, p.name, rect, color);
            }
            Widget::Scroll(p) => {
                if p.show_scrollbar && content_size.1 > rect.h + 0.5 && matches!(p.direction, ScrollDirection::Vertical | ScrollDirection::Both) {
                    paint_scrollbar(out, rect, content_size.1, scroll.1, theme);
                }
            }
            Widget::Canvas(p) => {
                let mut ctx = DrawCtx::new(rect.w, rect.h);
                (p.on_draw)(&mut ctx);
                for cmd in ctx.commands {
                    out.push(translate_cmd(cmd, rect.x, rect.y));
                }
            }
            Widget::Divider(p) => {
                let color = style.background.unwrap_or(theme.border);
                if p.vertical {
                    let w = p.thickness.max(1.0);
                    out.push(RenderCommand::fill(Rect::new(rect.center_x() - w * 0.5, rect.y, w, rect.h), color, 0.0));
                } else {
                    let h = p.thickness.max(1.0);
                    out.push(RenderCommand::fill(Rect::new(rect.x, rect.center_y() - h * 0.5, rect.w, h), color, 0.0));
                }
            }
            Widget::Badge(p) => {
                let (_, fg) = tone_colors(p.tone, theme);
                let lh = self.measure.line_height(12.0, Weight::Medium);
                let dot = if p.dot {
                    out.push(RenderCommand::Circle { cx: rect.x + 11.0, cy: rect.center_y(), r: 3.0, color: fg, border: None });
                    8.0
                } else {
                    0.0
                };
                let label = p.label.shared();
                if dot > 0.0 {
                    out.push(RenderCommand::Text {
                        x: rect.x + 18.0,
                        y: rect.center_y() - lh * 0.5,
                        max_width: Some((rect.w - 26.0).max(0.0)),
                        text: label,
                        size: 12.0,
                        weight: Weight::Medium,
                        color: fg,
                        align: TextAlign::Left,
                        line_height: lh,
                    });
                } else {
                    out.push(RenderCommand::Text {
                        x: rect.x,
                        y: rect.center_y() - lh * 0.5,
                        max_width: Some(rect.w),
                        text: label,
                        size: 12.0,
                        weight: Weight::Medium,
                        color: fg,
                        align: TextAlign::Center,
                        line_height: lh,
                    });
                }
            }
            Widget::Avatar(p) => {
                let r = p.size * 0.5;
                let cx = rect.center_x();
                let cy = rect.center_y();
                let (bg, fg) = match p.tone {
                    Tone::Accent => (theme.accent, theme.on_accent),
                    t => tone_colors(t, theme),
                };
                out.push(RenderCommand::Circle { cx, cy, r, color: bg, border: None });
                let size = (p.size * 0.38).clamp(10.0, 16.0);
                let lh = self.measure.line_height(size, Weight::Bold);
                out.push(RenderCommand::Text {
                    x: rect.x,
                    y: cy - lh * 0.5,
                    max_width: Some(rect.w),
                    text: Arc::clone(&p.initials),
                    size,
                    weight: Weight::Bold,
                    color: fg,
                    align: TextAlign::Center,
                    line_height: lh,
                });
                if p.online {
                    let dot = Rect::new(rect.right() - 11.0, rect.bottom() - 11.0, 10.0, 10.0);
                    out.push(RenderCommand::Circle { cx: dot.center_x(), cy: dot.center_y(), r: 5.0, color: theme.success, border: Some(Border::new(2.0, theme.surface)) });
                }
            }
            Widget::Spacer | Widget::Column | Widget::Row | Widget::Stack | Widget::Grid(_) | Widget::Card => {}
            other => self.paint_extra_content(other, rect, style, hovered, pressed, focused, scroll, theme, out),
        }
    }
}

pub(crate) fn paint_scrollbar(out: &mut Vec<RenderCommand>, rect: Rect, content_h: f32, scroll: f32, theme: &Theme) {
    let track = Rect::new(rect.right() - 8.0, rect.y + 4.0, 4.0, rect.h - 8.0);
    out.push(RenderCommand::fill(track, theme.surface_alt, 2.0));
    let thumb_h = ((rect.h / content_h) * track.h).max(24.0).min(track.h);
    let max_scroll = (content_h - rect.h).max(1.0);
    let ty = track.y + (scroll / max_scroll) * (track.h - thumb_h);
    out.push(RenderCommand::fill(Rect::new(track.x, ty, track.w, thumb_h), theme.border_strong, 2.0));
}

fn translate_cmd(cmd: RenderCommand, dx: f32, dy: f32) -> RenderCommand {
    match cmd {
        RenderCommand::Rect { rect, color, radius, border, shadow } => RenderCommand::Rect {
            rect: rect.translate(dx, dy),
            color,
            radius,
            border,
            shadow: shadow.map(|s| Shadow { x: s.x, y: s.y, ..s }),
        },
        RenderCommand::Gradient { rect, radius, gradient, border } => {
            RenderCommand::Gradient { rect: rect.translate(dx, dy), radius, gradient, border }
        }
        RenderCommand::Shadows { rect, radius, shadows } => {
            RenderCommand::Shadows { rect: rect.translate(dx, dy), radius, shadows }
        }
        RenderCommand::Text { x, y, max_width, text, size, weight, color, align, line_height } => {
            RenderCommand::Text { x: x + dx, y: y + dy, max_width, text, size, weight, color, align, line_height }
        }
        RenderCommand::Circle { cx, cy, r, color, border } => RenderCommand::Circle { cx: cx + dx, cy: cy + dy, r, color, border },
        RenderCommand::Line { x1, y1, x2, y2, color, width } => RenderCommand::Line { x1: x1 + dx, y1: y1 + dy, x2: x2 + dx, y2: y2 + dy, color, width },
        RenderCommand::Polyline { points, color, width } => {
            RenderCommand::Polyline { points: points.into_iter().map(|(x, y)| (x + dx, y + dy)).collect(), color, width }
        }
        RenderCommand::Arc { cx, cy, r, start_deg, sweep_deg, color, width } => RenderCommand::Arc { cx: cx + dx, cy: cy + dy, r, start_deg, sweep_deg, color, width },
        RenderCommand::Path { path, fill, stroke } => RenderCommand::Path {
            path: Arc::new((*path).clone().translated(dx, dy)),
            fill,
            stroke,
        },
        RenderCommand::Image { rect, data, fit, radius } => RenderCommand::Image { rect: rect.translate(dx, dy), data, fit, radius },
        RenderCommand::BackdropBlur { rect, radius, blur, tint } => {
            RenderCommand::BackdropBlur { rect: rect.translate(dx, dy), radius, blur, tint }
        }
        RenderCommand::PushClip(r) => RenderCommand::PushClip(r.translate(dx, dy)),
        RenderCommand::PushClipRounded { rect, radius } => RenderCommand::PushClipRounded { rect: rect.translate(dx, dy), radius },
        RenderCommand::PopClip => RenderCommand::PopClip,
        RenderCommand::PushOpacity { opacity, bounds } => {
            RenderCommand::PushOpacity { opacity, bounds: bounds.translate(dx, dy) }
        }
        RenderCommand::PopOpacity => RenderCommand::PopOpacity,
        RenderCommand::PushTransform(t) => RenderCommand::PushTransform(t.then(Transform::translate(dx, dy))),
        RenderCommand::PopTransform => RenderCommand::PopTransform,
        RenderCommand::PushBlur { radius, bounds } => RenderCommand::PushBlur { radius, bounds: bounds.translate(dx, dy) },
        RenderCommand::PopBlur => RenderCommand::PopBlur,
    }
}

// ---------------------------------------------------------------------------
// Vector icon set (24×24 grid, 2 px rounded strokes, Lucide-like)
// ---------------------------------------------------------------------------

/// Draw a named vector icon inside `rect` (keeps aspect ratio, centered).
/// Unknown names draw a small dot so nothing panics on a typo.
pub fn draw_icon(out: &mut Vec<RenderCommand>, name: &str, rect: Rect, color: Color) {
    let s = rect.w.min(rect.h) / 24.0;
    if s <= 0.0 {
        return;
    }
    let ox = rect.x + (rect.w - 24.0 * s) * 0.5;
    let oy = rect.y + (rect.h - 24.0 * s) * 0.5;
    let w = (2.0 * s).max(1.1);
    let p = |x: f32, y: f32| (ox + x * s, oy + y * s);
    let line = |out: &mut Vec<RenderCommand>, x1: f32, y1: f32, x2: f32, y2: f32| {
        let (a, b) = p(x1, y1);
        let (c, d) = p(x2, y2);
        out.push(RenderCommand::Line { x1: a, y1: b, x2: c, y2: d, color, width: w });
    };
    let poly = |out: &mut Vec<RenderCommand>, pts: &[(f32, f32)], closed: bool| {
        let mut v: Vec<(f32, f32)> = pts.iter().map(|(x, y)| p(*x, *y)).collect();
        if closed && v.len() > 2 {
            v.push(v[0]);
        }
        out.push(RenderCommand::Polyline { points: v, color, width: w });
    };
    let ring = |out: &mut Vec<RenderCommand>, cx: f32, cy: f32, r: f32| {
        let (c, d) = p(cx, cy);
        out.push(RenderCommand::Circle { cx: c, cy: d, r: r * s, color: Color::TRANSPARENT, border: Some(Border::new(w, color)) });
    };
    let dot = |out: &mut Vec<RenderCommand>, cx: f32, cy: f32, r: f32| {
        let (c, d) = p(cx, cy);
        out.push(RenderCommand::Circle { cx: c, cy: d, r: r * s, color, border: None });
    };
    let srect = |out: &mut Vec<RenderCommand>, x: f32, y: f32, ww: f32, hh: f32, r: f32| {
        let (a, b) = p(x, y);
        out.push(RenderCommand::Rect {
            rect: Rect::new(a, b, ww * s, hh * s),
            color: Color::TRANSPARENT,
            radius: r * s,
            border: Some(Border::new(w, color)),
            shadow: None,
        });
    };
    match name {
        "plus" => {
            line(out, 12.0, 5.0, 12.0, 19.0);
            line(out, 5.0, 12.0, 19.0, 12.0);
        }
        "minus" => line(out, 5.0, 12.0, 19.0, 12.0),
        "check" => poly(out, &[(5.0, 12.5), (10.0, 17.5), (19.0, 7.0)], false),
        "x" => {
            line(out, 6.0, 6.0, 18.0, 18.0);
            line(out, 18.0, 6.0, 6.0, 18.0);
        }
        "chevron-down" => poly(out, &[(6.0, 9.0), (12.0, 15.0), (18.0, 9.0)], false),
        "chevron-up" => poly(out, &[(6.0, 15.0), (12.0, 9.0), (18.0, 15.0)], false),
        "chevron-right" => poly(out, &[(9.0, 6.0), (15.0, 12.0), (9.0, 18.0)], false),
        "chevron-left" => poly(out, &[(15.0, 6.0), (9.0, 12.0), (15.0, 18.0)], false),
        "arrow-right" => {
            line(out, 4.0, 12.0, 20.0, 12.0);
            poly(out, &[(13.0, 5.0), (20.0, 12.0), (13.0, 19.0)], false);
        }
        "arrow-up" => {
            line(out, 12.0, 20.0, 12.0, 4.0);
            poly(out, &[(5.0, 11.0), (12.0, 4.0), (19.0, 11.0)], false);
        }
        "arrow-down" => {
            line(out, 12.0, 4.0, 12.0, 20.0);
            poly(out, &[(5.0, 13.0), (12.0, 20.0), (19.0, 13.0)], false);
        }
        "arrow-up-right" => {
            line(out, 7.0, 17.0, 17.0, 7.0);
            poly(out, &[(8.0, 7.0), (17.0, 7.0), (17.0, 16.0)], false);
        }
        "search" => {
            ring(out, 11.0, 11.0, 7.0);
            line(out, 16.0, 16.0, 21.0, 21.0);
        }
        "info" => {
            ring(out, 12.0, 12.0, 9.0);
            line(out, 12.0, 11.0, 12.0, 16.0);
            dot(out, 12.0, 8.0, 1.2);
        }
        "bell" => {
            poly(out, &[(6.0, 17.0), (7.5, 14.5), (7.5, 10.0), (9.5, 6.5), (12.0, 5.5), (14.5, 6.5), (16.5, 10.0), (16.5, 14.5), (18.0, 17.0)], true);
            line(out, 10.0, 20.0, 14.0, 20.0);
        }
        "user" => {
            ring(out, 12.0, 8.0, 4.0);
            poly(out, &[(5.0, 20.0), (7.0, 16.0), (12.0, 14.0), (17.0, 16.0), (19.0, 20.0)], false);
        }
        "home" => {
            poly(out, &[(3.0, 11.0), (12.0, 4.0), (21.0, 11.0)], false);
            poly(out, &[(6.0, 10.0), (6.0, 20.0), (18.0, 20.0), (18.0, 10.0)], false);
        }
        "settings" => {
            ring(out, 12.0, 12.0, 3.0);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::PI / 4.0;
                line(out, 12.0 + a.cos() * 6.5, 12.0 + a.sin() * 6.5, 12.0 + a.cos() * 9.0, 12.0 + a.sin() * 9.0);
            }
        }
        "chart" => {
            line(out, 4.0, 20.0, 20.0, 20.0);
            poly(out, &[(6.5, 17.0), (6.5, 12.0)], false);
            poly(out, &[(12.0, 17.0), (12.0, 7.0)], false);
            poly(out, &[(17.5, 17.0), (17.5, 10.0)], false);
        }
        "trend-up" => {
            poly(out, &[(3.0, 17.0), (9.0, 11.0), (13.0, 15.0), (21.0, 7.0)], false);
            poly(out, &[(15.0, 7.0), (21.0, 7.0), (21.0, 13.0)], false);
        }
        "calendar" => {
            srect(out, 4.0, 6.0, 16.0, 14.0, 2.0);
            line(out, 4.0, 10.0, 20.0, 10.0);
            line(out, 8.0, 4.0, 8.0, 8.0);
            line(out, 16.0, 4.0, 16.0, 8.0);
        }
        "star" => poly(out, &[(12.0, 3.0), (14.7, 9.0), (21.0, 9.7), (16.5, 14.0), (17.7, 20.3), (12.0, 17.2), (6.3, 20.3), (7.5, 14.0), (3.0, 9.7), (9.3, 9.0)], true),
        "menu" => {
            line(out, 4.0, 7.0, 20.0, 7.0);
            line(out, 4.0, 12.0, 20.0, 12.0);
            line(out, 4.0, 17.0, 20.0, 17.0);
        }
        "trash" => {
            line(out, 4.0, 7.0, 20.0, 7.0);
            poly(out, &[(9.0, 7.0), (9.0, 4.5), (15.0, 4.5), (15.0, 7.0)], false);
            poly(out, &[(6.5, 7.0), (7.5, 20.0), (16.5, 20.0), (17.5, 7.0)], false);
            line(out, 10.0, 11.0, 10.0, 17.0);
            line(out, 14.0, 11.0, 14.0, 17.0);
        }
        "edit" => {
            poly(out, &[(4.0, 20.0), (5.0, 15.0), (16.0, 4.0), (20.0, 8.0), (9.0, 19.0)], true);
            line(out, 14.0, 6.0, 18.0, 10.0);
        }
        "mail" => {
            srect(out, 3.0, 5.0, 18.0, 14.0, 2.0);
            poly(out, &[(3.0, 7.0), (12.0, 13.0), (21.0, 7.0)], false);
        }
        "lock" => {
            srect(out, 5.0, 11.0, 14.0, 9.0, 2.0);
            poly(out, &[(8.0, 11.0), (8.0, 8.0), (9.5, 5.5), (12.0, 5.0), (14.5, 5.5), (16.0, 8.0), (16.0, 11.0)], false);
        }
        "grid" => {
            srect(out, 4.0, 4.0, 7.0, 7.0, 1.5);
            srect(out, 13.0, 4.0, 7.0, 7.0, 1.5);
            srect(out, 4.0, 13.0, 7.0, 7.0, 1.5);
            srect(out, 13.0, 13.0, 7.0, 7.0, 1.5);
        }
        "layers" => {
            poly(out, &[(12.0, 3.0), (21.0, 8.0), (12.0, 13.0), (3.0, 8.0)], true);
            poly(out, &[(3.0, 13.0), (12.0, 18.0), (21.0, 13.0)], false);
            poly(out, &[(3.0, 17.0), (12.0, 22.0), (21.0, 17.0)], false);
        }
        "bolt" | "zap" => poly(out, &[(13.0, 2.0), (4.0, 14.0), (11.0, 14.0), (10.0, 22.0), (20.0, 10.0), (13.0, 10.0)], true),
        "sparkles" => {
            line(out, 10.0, 3.0, 10.0, 9.0);
            line(out, 7.0, 6.0, 13.0, 6.0);
            line(out, 17.5, 12.0, 17.5, 18.0);
            line(out, 14.5, 15.0, 20.5, 15.0);
            line(out, 7.0, 15.0, 7.0, 19.0);
            line(out, 5.0, 17.0, 9.0, 17.0);
        }
        "folder" => poly(out, &[(3.0, 7.0), (3.0, 19.0), (21.0, 19.0), (21.0, 8.0), (11.0, 8.0), (9.0, 5.0), (3.0, 5.0)], true),
        "eye" => {
            poly(out, &[(2.0, 12.0), (7.0, 7.0), (12.0, 6.0), (17.0, 7.0), (22.0, 12.0), (17.0, 17.0), (12.0, 18.0), (7.0, 17.0)], true);
            ring(out, 12.0, 12.0, 3.0);
        }
        "cpu" => {
            srect(out, 6.0, 6.0, 12.0, 12.0, 2.0);
            srect(out, 9.5, 9.5, 5.0, 5.0, 1.0);
            for v in [9.0, 15.0] {
                line(out, v, 2.5, v, 6.0);
                line(out, v, 18.0, v, 21.5);
                line(out, 2.5, v, 6.0, v);
                line(out, 18.0, v, 21.5, v);
            }
        }
        "database" => {
            poly(out, &[(5.0, 7.0), (12.0, 4.0), (19.0, 7.0), (19.0, 17.0), (12.0, 20.0), (5.0, 17.0)], true);
            poly(out, &[(5.0, 12.0), (12.0, 15.0), (19.0, 12.0)], false);
            line(out, 12.0, 4.0, 12.0, 8.0);
        }
        "globe" => {
            ring(out, 12.0, 12.0, 9.0);
            line(out, 3.0, 12.0, 21.0, 12.0);
            poly(out, &[(12.0, 3.0), (8.0, 12.0), (12.0, 21.0), (16.0, 12.0), (12.0, 3.0)], false);
        }
        "sun" => {
            ring(out, 12.0, 12.0, 4.0);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::PI / 4.0;
                line(out, 12.0 + a.cos() * 7.0, 12.0 + a.sin() * 7.0, 12.0 + a.cos() * 10.0, 12.0 + a.sin() * 10.0);
            }
        }
        "moon" => {
            out.push(RenderCommand::Arc { cx: ox + 12.0 * s, cy: oy + 12.0 * s, r: 8.5 * s, start_deg: 55.0, sweep_deg: 250.0, color, width: w });
            out.push(RenderCommand::Arc { cx: ox + 16.5 * s, cy: oy + 10.0 * s, r: 6.5 * s, start_deg: 120.0, sweep_deg: 125.0, color, width: w });
        }
        "image" => {
            srect(out, 3.0, 5.0, 18.0, 14.0, 2.0);
            dot(out, 8.5, 10.0, 1.8);
            poly(out, &[(4.0, 17.5), (9.0, 12.5), (13.0, 15.5), (16.0, 12.5), (20.0, 16.5)], false);
        }
        "filter" => {
            line(out, 4.0, 6.0, 20.0, 6.0);
            line(out, 7.0, 12.0, 17.0, 12.0);
            line(out, 10.0, 18.0, 14.0, 18.0);
        }
        "refresh" => {
            out.push(RenderCommand::Arc { cx: ox + 12.0 * s, cy: oy + 12.0 * s, r: 8.0 * s, start_deg: 40.0, sweep_deg: 290.0, color, width: w });
            poly(out, &[(13.0, 3.5), (18.5, 6.0), (16.5, 11.5)], false);
        }
        "play" => poly(out, &[(7.0, 4.0), (20.0, 12.0), (7.0, 20.0)], true),
        "download" => {
            line(out, 12.0, 4.0, 12.0, 15.0);
            poly(out, &[(7.0, 11.0), (12.0, 16.0), (17.0, 11.0)], false);
            line(out, 4.0, 20.0, 20.0, 20.0);
        }
        "dots" => {
            dot(out, 5.0, 12.0, 1.6);
            dot(out, 12.0, 12.0, 1.6);
            dot(out, 19.0, 12.0, 1.6);
        }
        "shield" => {
            poly(out, &[(12.0, 3.0), (20.0, 6.0), (20.0, 12.0), (16.0, 18.0), (12.0, 21.0), (8.0, 18.0), (4.0, 12.0), (4.0, 6.0)], true);
            poly(out, &[(8.5, 12.0), (11.0, 14.5), (15.5, 9.5)], false);
        }
        "code" => {
            poly(out, &[(8.0, 6.0), (3.0, 12.0), (8.0, 18.0)], false);
            poly(out, &[(16.0, 6.0), (21.0, 12.0), (16.0, 18.0)], false);
            line(out, 14.0, 4.0, 10.0, 20.0);
        }
        "clock" => {
            ring(out, 12.0, 12.0, 9.0);
            poly(out, &[(12.0, 7.0), (12.0, 12.0), (16.0, 14.0)], false);
        }
        "check-circle" => {
            ring(out, 12.0, 12.0, 9.0);
            poly(out, &[(8.0, 12.5), (11.0, 15.5), (16.5, 9.0)], false);
        }
        "alert-circle" => {
            ring(out, 12.0, 12.0, 9.0);
            line(out, 12.0, 7.5, 12.0, 13.0);
            dot(out, 12.0, 16.3, 1.1);
        }
        "shield-check" => {
            poly(out, &[(12.0, 3.0), (20.0, 6.0), (20.0, 12.0), (16.0, 18.0), (12.0, 21.0), (8.0, 18.0), (4.0, 12.0), (4.0, 6.0)], true);
            poly(out, &[(8.5, 12.0), (11.0, 14.5), (15.5, 9.5)], false);
        }
        "send" => {
            poly(out, &[(21.0, 3.0), (10.0, 14.0)], false);
            poly(out, &[(21.0, 3.0), (14.5, 21.0), (10.0, 14.0), (3.0, 9.5)], true);
        }
        "paperclip" => {
            poly(out, &[(20.0, 11.0), (11.0, 20.0), (7.0, 20.0), (4.0, 17.0), (4.0, 13.0), (14.0, 3.0), (18.0, 3.0), (21.0, 6.0), (21.0, 10.0), (12.0, 19.0)], false);
        }
        "smile" => {
            ring(out, 12.0, 12.0, 9.0);
            dot(out, 9.0, 10.0, 1.0);
            dot(out, 15.0, 10.0, 1.0);
            poly(out, &[(8.5, 14.5), (12.0, 17.0), (15.5, 14.5)], false);
        }
        "target" => {
            ring(out, 12.0, 12.0, 9.0);
            ring(out, 12.0, 12.0, 5.0);
            dot(out, 12.0, 12.0, 1.5);
        }
        _ => {
            ring(out, 12.0, 12.0, 6.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_emit_commands_and_unknown_names_do_not_panic() {
        let mut out = Vec::new();
        draw_icon(&mut out, "check", Rect::new(0.0, 0.0, 24.0, 24.0), Color::BLACK);
        assert!(!out.is_empty());
        let mut out2 = Vec::new();
        draw_icon(&mut out2, "definitely-not-an-icon", Rect::new(0.0, 0.0, 24.0, 24.0), Color::BLACK);
        assert!(!out2.is_empty());
        let mut out3 = Vec::new();
        draw_icon(&mut out3, "star", Rect::new(0.0, 0.0, 0.0, 0.0), Color::BLACK);
        assert!(out3.is_empty(), "zero-size icons draw nothing");
    }

    #[test]
    fn translate_moves_every_command_kind() {
        let cmds = vec![
            RenderCommand::fill(Rect::new(1.0, 2.0, 3.0, 4.0), Color::BLACK, 0.0),
            RenderCommand::text(1.0, 2.0, "a", 12.0, Weight::Regular, Color::BLACK, 16.0),
            RenderCommand::Circle { cx: 1.0, cy: 2.0, r: 3.0, color: Color::BLACK, border: None },
            RenderCommand::Line { x1: 1.0, y1: 2.0, x2: 3.0, y2: 4.0, color: Color::BLACK, width: 1.0 },
            RenderCommand::Polyline { points: vec![(1.0, 2.0)], color: Color::BLACK, width: 1.0 },
            RenderCommand::Arc { cx: 1.0, cy: 2.0, r: 3.0, start_deg: 0.0, sweep_deg: 90.0, color: Color::BLACK, width: 1.0 },
            RenderCommand::PushClip(Rect::new(1.0, 2.0, 3.0, 4.0)),
            RenderCommand::PopClip,
            RenderCommand::gradient(Rect::new(1.0, 2.0, 3.0, 4.0), 0.0, crate::render_cmd::Gradient::linear(0.0, Color::BLACK, Color::WHITE)),
            RenderCommand::shadows(Rect::new(1.0, 2.0, 3.0, 4.0), 0.0, vec![BoxShadow::new(0.0, 1.0, 2.0, 0.0, Color::BLACK)]),
            RenderCommand::path(crate::render_cmd::PathData::new().move_to(1.0, 2.0).line_to(3.0, 4.0), None, None),
            RenderCommand::image(Rect::new(1.0, 2.0, 3.0, 4.0), crate::render_cmd::ImageData::solid(1, 1, Color::BLACK), crate::render_cmd::ImageFit::Cover, 0.0),
            RenderCommand::BackdropBlur { rect: Rect::new(1.0, 2.0, 3.0, 4.0), radius: 0.0, blur: 4.0, tint: Color::TRANSPARENT },
            RenderCommand::PushClipRounded { rect: Rect::new(1.0, 2.0, 3.0, 4.0), radius: 2.0 },
            RenderCommand::PushOpacity { opacity: 0.5, bounds: Rect::new(1.0, 2.0, 3.0, 4.0) },
            RenderCommand::PopOpacity,
            RenderCommand::PushTransform(Transform::identity()),
            RenderCommand::PopTransform,
            RenderCommand::PushBlur { radius: 2.0, bounds: Rect::new(1.0, 2.0, 3.0, 4.0) },
            RenderCommand::PopBlur,
        ];
        for c in cmds {
            let t = translate_cmd(c, 10.0, 20.0);
            match t {
                RenderCommand::Rect { rect, .. } => assert_eq!(rect, Rect::new(11.0, 22.0, 3.0, 4.0)),
                RenderCommand::Gradient { rect, .. } => assert_eq!(rect, Rect::new(11.0, 22.0, 3.0, 4.0)),
                RenderCommand::Shadows { rect, .. } => assert_eq!(rect, Rect::new(11.0, 22.0, 3.0, 4.0)),
                RenderCommand::Text { x, y, .. } => assert_eq!((x, y), (11.0, 22.0)),
                RenderCommand::Circle { cx, cy, .. } => assert_eq!((cx, cy), (11.0, 22.0)),
                RenderCommand::Line { x1, y1, .. } => assert_eq!((x1, y1), (11.0, 22.0)),
                RenderCommand::Polyline { points, .. } => assert_eq!(points[0], (11.0, 22.0)),
                RenderCommand::Arc { cx, cy, .. } => assert_eq!((cx, cy), (11.0, 22.0)),
                RenderCommand::Path { path, .. } => assert_eq!(path.segs[0], crate::render_cmd::PathSeg::MoveTo(11.0, 22.0)),
                RenderCommand::Image { rect, .. } => assert_eq!(rect, Rect::new(11.0, 22.0, 3.0, 4.0)),
                RenderCommand::BackdropBlur { rect, .. } => assert_eq!(rect, Rect::new(11.0, 22.0, 3.0, 4.0)),
                RenderCommand::PushClip(r) => assert_eq!(r, Rect::new(11.0, 22.0, 3.0, 4.0)),
                RenderCommand::PushClipRounded { rect, .. } => assert_eq!(rect, Rect::new(11.0, 22.0, 3.0, 4.0)),
                RenderCommand::PushTransform(t) => assert_eq!(t.apply(0.0, 0.0), (10.0, 20.0)),
                RenderCommand::PushOpacity { bounds, .. } => assert_eq!(bounds, Rect::new(11.0, 22.0, 3.0, 4.0)),
                RenderCommand::PushBlur { bounds, .. } => assert_eq!(bounds, Rect::new(11.0, 22.0, 3.0, 4.0)),
                RenderCommand::PopOpacity | RenderCommand::PopBlur => {}
                RenderCommand::PopClip | RenderCommand::PopTransform => {}
            }
        }
    }
}
