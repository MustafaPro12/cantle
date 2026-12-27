# Cantle UI architecture

Cantle UI is a Rust UI engine: application code describes elements, the engine retains and lays out a tree, animates it, and renderers convert its display list to pixels or markup. It has no tracing garbage collector. Two runtimes put the same engine on screen: a native desktop window (`cantle-ui-window`, winit + softbuffer) and a browser build (`cantle-ui-web`, WebAssembly + canvas 2D). There is no GPU backend and no Cantle compiler binding yet.

The design goal is a toolkit that stays smooth on heavy screens: rich paint effects as plain commands, an explicit animation clock, damage-tracked incremental painting, cached static subtrees, and a tiled software framebuffer that only re-rasterises what changed.

## From a view to a picture

1. Build an `Element` tree using functions such as `column`, `text`, `button`, `segmented` or `alert`.
2. `Ui::mount` creates nodes in an arena, stores parent and child IDs, installs signal subscriptions and lays out the tree.
3. Input events and signal writes change state and mark affected nodes dirty. `Ui::update` explicitly reconciles a replacement element tree when the structure changes. `Ui::tick(dt)` advances animations.
4. `Ui::frame` (or `frame_into(&mut Vec<RenderCommand>)`) processes pending layout work, repaints what changed — replaying clean subtrees from the paint cache — and produces `RenderCommand`s: fills, text, circles, lines, polylines, arcs, paths, gradients, shadows, images, backdrop blurs and a stack of transform / opacity / blur / clip scopes.
5. `cantle-ui-render` consumes the same commands to produce an RGBA canvas or PNG, a tiled `Surface` that can be updated incrementally, an SVG document, or a self-contained HTML snapshot. `Ui::a11y_tree` supplies semantic metadata for the HTML output and tests.

Logical dimensions are independent of the raster scale. `render(commands, 1200.0, 800.0, 2.0)` produces a 2400 × 1600 canvas. The root node fills the viewport supplied to `Ui::new` or the latest resize event.

## Ownership and lifetime

`Ui` owns an `Arena<Node>`. Each `Id<Node>` stores a slot index and generation; arena lookup validates both. Freeing a node invalidates its old ID and recycles the slot through a free list. Parent and child links are IDs, not references that keep nodes alive. An ID is meaningful only in its originating arena; it is not globally unique.

`Node` is a compact struct (536 bytes): geometry, layout style, interaction state, accessibility snapshot, a boxed `Style` (the target style) and an optional boxed animated style used while a transition runs. `effective_style()` returns the animated style when present, otherwise the target style; paint and hit testing both go through it so a transform that is mid-animation also moves the hit area.

`free_subtree` recursively removes children and subscriptions, clears interaction references when needed, and releases slots. Reconciliation preserves IDs for compatible nodes where possible, replaces nodes whose widget kind changes, and matches keyed children during reordering. Explicit `ui.update(new_tree)` reports creation, removal, update, retention and replacement counts.

Signals are cloneable `Rc`-backed handles with `RefCell` storage, not arena-allocated signal slots. Subscriptions unsubscribe on drop and use weak references for their removal path. The current UI and signal APIs are intended for single-threaded use.

## Reactivity and dirty tracking

A widget can track a `Signal<T>` or a derived `Computed<T>`. `reactive` binds a signal to a text value; `computed` and `effect` take explicit dependencies. A write notifies subscribers; widgets subscribe with a callback that adds their ID to a deduplicated dirty set. `batch` defers and coalesces notifications until its outermost call completes.

At the next frame the engine sorts pending IDs by depth, discards entries covered by dirty ancestors, and relayouts the remaining roots. A changed measured size can cause work to bubble to a parent. The processing loop is bounded to 64 rounds. Overlays receive their own layout pass when their open/visible signals change.

Dirty tracking now limits both layout **and** painting; see the next section.

## Incremental rendering

### Damage tracking

Every node that repaints itself this frame contributes its `effect_bounds` — its rect expanded for outer shadows, blur, backdrop blur and its transform — to a damage list. Layout adds the old and new bounds of nodes that moved or resized, and removals add their last painted bounds. `coalesce_damage` unions overlapping or nearly overlapping rectangles (it merges when the union is at most 1.6× the area of the parts); if more than 16 rectangles remain (`MAX_DAMAGE_RECTS`) the frame falls back to one full-window rectangle. `ui.last_damage()` returns the result and `ui.stats` mirrors it (`damage_rects`, `damage_area`, `cached_nodes`, `merged_commands`, timings).

### frame_into and the idle early-out

`frame_into(&mut out)` collects every node with `dirty`, `paint_dirty` or an active animated style, plus nodes whose tracked signals fired this frame (a signal firing forces a repaint even when the box is unchanged). If the list is empty, the tree is laid out, nothing needs a full damage and `out` already holds a display list, the call returns `false` without touching `out`; a host can skip rasterisation entirely. The benchmark measures this idle path at ~70 µs and zero allocations.

### Paint cache

`paint_node` writes its commands straight into `out` and records, for every node, where its block starts and how long it is (`PaintRecord`). While painting children it first asks `paint_cached_subtree(child)`: if the child has an entry in `ui.paint_cache`, its commands are cloned into `out` with one `extend_from_slice` and the node is counted as a cache hit. `commit_paint_cache` runs once per frame over the records in reverse (parents before children): a record is eligible when it emitted at least `PAINT_CACHE_MIN` (12) commands, is not the mounted root, and had no cache hits (otherwise its entry would duplicate a cached child's commands). The top-most eligible subtree wins and any entries stored for its descendants are dropped, so each command is cloned at most once. Records carry `rec_count`, so skipping a cached subtree's descendants is O(1).

Cache invalidation happens before painting: for every dirty node the cache entry of the node and of each ancestor is removed, and the dirty flags are cleared so the freshly painted subtree can be stored again. Cached blocks are also cleared on mount, update and resize. A canvas closure that reads state the engine cannot track (a plain `Cell`, the clock, a file) is invisible to this scheme; call `ui.invalidate_paint()` to mark every node dirty and rebuild the cache.

Because a re-painted ancestor of a still-cached grandchild has cache hits, it is not re-stored in the same frame; the grandchild stays cached and the ancestor repaints its own commands until the next full invalidation. This trades a little steady-state work after an interaction for never cloning a subtree twice.

### Command merging

`merge_commands(out)` runs in place on the finished display list, without cloning: it drops fully transparent fills and merges a rectangle into the previous command when both are plain, fully opaque fills of the same colour with no radius, border or shadow and they share a horizontal or vertical edge. The benchmark card grid has a radius or border on every card, so it removes nothing there (0 of 9,247); flat lists benefit. The count is reported as `ui.stats.merged_commands`.

## Animation

The engine has an explicit clock (`ui.time_ms()`, advanced by `ui.tick(dt_ms)`); nothing animates unless the host ticks.

- **Drivers.** `ui.animate(duration, delay, easing, callback)` registers a time-based driver. On each tick the callback receives the eased progress in `0..=1` and returns `true` to keep running. A driver finishes when its callback returns `false` or its total time elapses. `ui.tween(signal, from, to, duration, easing)` is a driver that writes into a `Signal<f32>`.
- **Transitions.** A `Style` can carry a `Transition { duration_ms, delay_ms, easing }`. When a node's target style changes and the new style's transition is set, the engine stores the old style as `anim_style` and animates from it to the new one: each tick interpolates the animatable fields (`Style::interpolate` — background, foreground, border, radius, clip radius, opacity, transform, gradient stops, blur, backdrop blur and tint) and sets `paint_dirty`. Non-interpolable fields such as shadows and the gradient shape switch at the end. On completion `anim_style` is dropped and the target style shows. `theme.motion_scale` multiplies every duration; `ui.set_reduced_motion(true)` finishes all drivers and transitions immediately, makes later transitions snap, and is what a host should wire to the OS setting.
- **Animated<T>.** A plain host-owned value (`T: Animatable` — `f32`, `Color`, ...) with `to(target, ms)`, `snap()`, `tick(dt_ms)`, `is_animating()` and `progress()`. It is independent of the tree and is what the demo's frame scene uses for its rings, bars and counter.
- **Keyframes<T>** hold `(at, value)` stops with an easing per segment and `sample(t)` / `sample_at_ms(ms)`; **Stagger** (`Stagger::new(step_ms).base(..).max(..)`) turns a list index into a delay and a per-item progress so lists can animate in sequence.
- **Easing** covers linear, ease-in, ease-out, ease-in-out, cubic-bezier, spring (stiffness, damping, mass), bounce and elastic. `is_monotonic()` reports whether a curve never overshoots, which layout code can use to decide when a size may be snapped.

`Ui::is_animating()` is true while drivers or transitions are pending, and `ui.transition_count()` reports transitions in flight.

## Paint effects pipeline

`paint_node` wraps each node's paint in a balanced state stack:

1. **Transform** — `PushTransform` around `transform_origin`, if the style has one. Hit testing applies the inverse of every ancestor transform, so a rotated or scaled node is clickable where it is drawn.
2. **Opacity** — `PushOpacity { opacity, bounds }` when the effective opacity is below 1 (or the widget is disabled, which halves it). The layer's bounds are the conservative subtree box so the rasterizer can allocate the group.
3. **Blur** — `PushBlur { radius, bounds }` blurs the subtree as one layer.
4. **Background** — fill, gradient (linear, radial, conic), border, then shadows (outer and inset layers).
5. **Content** — the widget's own commands (text, icon, paths, arcs, polylines, images, ...).
6. **Clip** — `PushClipRounded { rect, radius }` for `clip_radius`, `PushClip` for scroll containers.
7. **Children** — from the paint cache or recursively; a closed `Collapsible` skips its children entirely.
8. **Pops** in reverse order.

**Backdrop blur** (`Style::glass(blur, tint)` / `backdrop_blur` + `backdrop_tint`) is emitted as a `BackdropBlur` command before the node's own fill. The rasterizer blurs a copy of the canvas *behind* the node's rounded bounds, blends that back, and then paints the tinted fill on top; nothing outside the node is blurred. SVG uses `<filter><feGaussianBlur>` on a clipped backdrop copy, HTML embeds the same SVG.

**Blur normalisation.** `box_blur_h` / `box_blur_v` implement a sliding-window box blur repeated three times (a Gaussian approximation). The window is seeded with the full edge-clamped span of `2r+1` samples (and the trailing edge with the last sample), so the running sum is always the true average of the window. An earlier version seeded only `r+1` samples, which darkened every blurred layer and made frosted glass translucent; the regression test in `crates/cantle-ui-render/src/raster_fx.rs` asserts that a flat opaque layer survives `blur_canvas` unchanged, that the inside of a backdrop-blurred card stays fully opaque, and that a flat colour is unchanged by the blur.

Vectors use `PathData` (SVG path syntax), `Stroke` with line caps, joins and dash patterns, and are rasterised with 4× supersampling and analytic coverage. `Arc` draws rings and gauges, `Polyline` draws sparklines and charts.

## Layout

The layout engine is a flexbox-like subset, not a complete browser layout implementation. It measures intrinsic sizes and arranges rows, columns, cards, grids, stacks, scrolling content and positioned children. Nodes support padding, margins, gap, pixel and percentage sizes, min/max constraints, grow/shrink, alignment and justification. Percentages use values from 0 to 100 and resolve against the parent content box when known.

A row measures intrinsic child widths, distributes available width by grow/shrink, then measures height at the assigned width so wrapped text gets a suitable cross-size. Percent-width row children are measured with the parent width; other row children are measured without a width constraint for intrinsic sizing. This prevents a nested fill-width child from claiming the whole row and unnecessarily shrinking a fixed-width sibling. A layout generation and available-size keyed cache avoid repeating some measurements within a pass.

Widget-specific layout:

- `Collapsible` is `COLLAPSIBLE_HEADER` (44 px) tall when closed and lays its children out to zero size so they neither paint nor hit-test.
- A dismissed `Alert` is treated like an absolutely positioned zero-size node (`is_absolute`), so it takes no space and no gap, paints nothing, is skipped by the semantic tree and leaves the focus order. Dismissing it is entirely in-tree: the `dismissed` signal is tracked like any other, so the host does nothing.
- `VirtualList` reports a content height of `count × row_height` and clamps its scroll offset to `content − viewport`; the viewport is whatever height the list is given, so it must be bounded (explicit height or a sized scroll parent).

`FontdueMeasure` measures with bundled Roboto fonts; the core's default `HeuristicMeasure` can be used without the renderer. The engines are deliberately separate so a host can supply a different `TextMeasure` implementation.

## Virtualisation

`virtual_list(count, row_height, label)` keeps one node with `VirtualListProps`; rows are painted as commands, not nodes. `virtual_range(count, row_h, scroll_y, viewport_h, overscan)` computes the visible index window (with an overscan margin), the painter clips to the viewport and emits only those rows, and hit testing converts the pointer position plus the scroll offset into a row index. Keyboard movement (`virtual_move`) changes the selection and scrolls the minimum distance needed to keep the selected row visible. A 100,000-row list is 38 nodes and 95 commands; scrolling one row and running a full `frame_into` takes 0.018 ms and allocates 165 buffers (the new command payloads).

## Input, focus and semantics

`Event` carries pointer, keyboard, text, scroll and resize data. `Ui::dispatch` routes an event, paints the resulting frame and returns its display list. Hit testing traverses the tree from the frontmost child, applies the inverse transform chain and clips scroll containers; dialogs and sheets are tested before normal content, with their scrim intercepting outside clicks. Controls manage pressed, hover and focus state, callbacks and relevant signals. Dropdown popups, colour-picker drags and slider dragging receive special routing.

Tab and Shift+Tab move through `ui.focus_order()`: focusable widgets, plus dismissible alerts and other composite controls that handle activation themselves. Enter and Space activate the focused control; arrows, Home and End move within segmented controls, ratings, number inputs, pagination, steppers, chips, collapsibles, tabs, sliders, lists and virtual lists.

The semantic tree stores roles, labels, values, descriptions, focus, checked and disabled states; a dismissed alert and a closed collapsible's body are absent from it. The HTML snapshot can serialize it as hidden ARIA markup. This is a testing/export layer, not a native UIA, NSAccessibility or AT-SPI bridge.

## Theming and the CSS-like parser

`cantle-ui-core` defines typed styles, theme tokens, layout, widgets and the display-list model. Light and dark themes cover surfaces, text, borders, accent and status colours, typography, spacing and radii.

- **Palette ramps.** `Palette` holds `Ramp`s (primary, secondary, success, warning, danger, neutral); each `Ramp` has eleven shades (`Ramp::STEPS`). `Theme::from_seed(color)` builds a palette from one seed via `Ramp::from_seed`; `from_seed_mode(color, mode)` picks light or dark neutrals.
- **Density and motion.** `Density::{Compact, Comfortable, Spacious}` scales control heights and spacing; `motion_scale` scales transition durations.
- **Component styles.** `theme.component(name)` returns a `Style` that is merged under a node's own style at paint time; `with_component(name, style)` sets one. `Theme::elevation(Elevation::Xs..Xl)`, `glow(color, blur)`, `card_shadows()` and `space(base)` provide consistent presets.
- **Style interpolation.** `Style::interpolate(a, b, t)` animates colours, radius, opacity, shadows, transform, gradients, padding and font size; `Style::merge` layers two styles; `visually_differs` decides whether a transition is needed.

`Style::parse` / `Style::parse_with_theme` accept a small CSS-like text syntax (`bg`, `gradient`, `fg`, `border`, `radius`, `clip-radius`, `shadow`, `padding`, `font-size`, `font-weight`, `opacity`, `transform`, `transform-origin`, `blur`, `backdrop-blur`, `backdrop-tint`, `transition`; colours as hex or, with a theme, tokens such as `accent`, `surface` or `text-muted`). It has no selectors, cascade or inheritance; Rust builders are the primary API.

## Rendering backends

`cantle-ui-render` supplies:

- **CPU rasterizer** (`raster.rs`) — a deterministic scanline rasteriser over a `Canvas` (RGBA8). It interprets the state stack: transforms are applied to command geometry, opacity and blur layers are rendered into temporary canvases and composited, rounded clips use analytic coverage, gradients and shadows are evaluated per pixel, backdrop blur samples the canvas behind the node. Commands whose bounds miss the damage region are skipped and counted in `RasterStats` (`commands_drawn`, `commands_skipped`, `pixels_redrawn`, `tiles_redrawn`, ...).
- **Tiled `Surface`** — a persistent framebuffer split into 64 px tiles (`TILE`). `render_full(commands)` rasterises everything; `render_damaged(commands, damage)` expands the damage rectangles to tile boundaries and runs the rasterizer with those tiles as its damage mask — commands that miss them are skipped, untouched tiles keep their pixels; `blit(dst, x, y)` copies the changed tiles into a window buffer; `into_canvas()` hands over the whole image. This is the path a native (winit + softbuffer) or WASM host would drive each frame.
- **Text layout cache** (`font.rs`) — `FontdueMeasure` keeps a cache of shaped `TextLayout`s (glyph runs, width, line height) keyed by text, size and weight, plus a per-face glyph cache, with the embedded Roboto faces parsed once per thread.
- **SVG** (`svg.rs`) — the same display list as an SVG document: gradients become `<linearGradient>` / `<radialGradient>`, shadows and blurs become filters, clips become `<clipPath>`, paths become `<path>`, images are embedded as data URIs.
- **HTML** (`html.rs`) — a self-contained page with the inline SVG, embedded fonts and optional hidden semantic HTML (`HtmlOptions`).

Canvas widgets record immediate-mode drawing commands within the retained tree; a canvas closure runs during paint, so its output is cached like any other static subtree until something invalidates it.

**Gradient sampling LUT.** `raster_fx.rs` evaluates a linear or radial gradient per pixel by computing `t` and interpolating the stops. Every `GradientRect` first fills a 256-entry `Color` table (`GRADIENT_LUT`) with the gradient sampled at `i / 255`, and each pixel does one clamped lookup and a linear blend instead of a stop search and two colour mixes; conic gradients stay analytic because their angle is not linear in the pixel coordinate. The table is built once per command and lives on the stack for the duration of the fill. On the Aurora screen this cut a native frame from 16.4 ms to 14.9 ms and a wasm frame from 40.75 ms to 32.96 ms.

## Native window backend (`cantle-ui-window`)

The crate depends on `cantle-ui-core`, `cantle-ui-render`, `winit` 0.30 and `softbuffer` 0.4, and nothing else. The event loop is thin on purpose: everything that can be tested without a display server lives in its own module (`input`, `blit`, `pacing`) and the loop only wires modules together.

### API

```rust
let app = WindowApp::new("My app", 960, 640, Theme::dark(), |theme| {
    column().fill_width().fill_height().padding(24.0)
        .style(Style::new().background(theme.bg))
        .child(text("Hello from a real window").color(theme.text))
});
app.run()?;   // Result<(), WindowError>, blocks until the window closes
```

`WindowApp::new` mounts the `build(theme)` element tree into a fresh `Ui` with `FontdueMeasure` (`UiScreen`). `WindowApp::with_screen(title, w, h, theme, |theme, w, h| Box<dyn Screen>)` accepts a host-owned screen for anything with its own state — the demo's animated screens implement `Screen { ui, ui_mut, tick(dt) -> bool, resize }`. `run()` creates the `EventLoop` and returns `WindowError::EventLoop | Window | Surface`; on a machine with no display server it returns the platform error verbatim (`neither WAYLAND_DISPLAY nor WAYLAND_SOCKET nor DISPLAY is set`), it never panics.

The screen is created inside `resumed`, so the build closure runs on the event-loop thread with the window's real logical size. The window has a 360 × 240 logical minimum.

### Event loop and input mapping

One `Running` struct owns the window (`Arc<winit::window::Window>`), the `softbuffer::Surface`, the `Box<dyn Screen>`, a persistent `cantle_ui_render::Surface`, the `Vec<RenderCommand>` buffer, the `InputState`, the `Pacing` timer, the scale factor, the physical buffer size, a `force_full` flag and optional frame statistics.

`input.rs` has two halves:

1. **Toolkit mapping** — `named_key(&winit::keyboard::Key) -> Option<Key>`, `key_inputs(&key, text, state, mods) -> Vec<RawInput>`, `button_input(button, state, x, y) -> Option<RawInput>` and `scroll_input(delta, x, y) -> Option<RawInput>` convert winit value types into a toolkit-neutral `RawInput` (`PointerMove`, `PointerDown`, `PointerUp`, `PointerLeave`, `Modifiers`, `KeyDown`, `KeyUp`, `Text`, `Scroll`). They are plain functions over plain data and are unit tested without a display.
2. **Engine translation** — `InputState::translate(RawInput) -> Vec<Event>` tracks the modifiers (so shift-click and ctrl-click reach the engine with `Event.shift` / `Event.ctrl`) and the last pointer position, and emits `cantle_ui_core::Event`s.

The mapping rules: character keys are delivered as `Text` on press and on auto-repeat (holding a key types `aaaa`), never on release, and never while Ctrl or Alt is held so shortcuts do not leak into text fields; named keys (Enter, Tab, Space, Escape, Backspace, Delete, arrows, Home, End) become `KeyDown`/`KeyUp`; back/forward thumb buttons are ignored; winit reports positive wheel values as scrolling *up* while the engine's `dy` is positive *downwards*, so the sign is flipped, line deltas are multiplied by `LINE_PX = 48` and pixel deltas pass through unscaled. Pointer positions are physical pixels divided by the scale factor, so the engine always works in logical pixels. Losing focus synthesises `PointerLeave` so hover states do not stick.

Every translated event goes to `ui.handle_event(ev)`, then `pacing.note_input()` and `window.request_redraw()`.

### Frame production

`RedrawRequested` runs `draw()`:

1. `pacing.begin_frame(now)` returns `dt`; if `dt > 0` the screen's `tick(dt)` advances drivers, transitions and any host animation.
2. `ui.frame_into(&mut cmds)` returns `false` when nothing is dirty. The loop records `pacing.note_idle()` and returns without touching the rasteriser or the presentation buffer: the previous frame is still on screen.
3. On a change, a full frame (`force_full`: first frame, resize, scale change) calls `surface.render_full(&cmds)` and blits the whole canvas; otherwise `surface.render_damaged(&cmds, ui.last_damage())` re-rasterises only the tiles the damage touches and `surface.damage_rects()` gives the device-pixel rectangles to copy.
4. `blit::blit_rects` converts those rectangles from the engine's straight-alpha RGBA canvas to softbuffer's `0x00RRGGBB` words straight into the mapped buffer (a translucent pixel is composited over black because the presentation buffer has no alpha; rectangles are clipped to both surfaces; nothing outside them is written).
5. `buffer.present()`, then `pacing.frame_drawn()`.

Resizes (`Resized`, `ScaleFactorChanged`) recompute the logical size (`physical / scale`), call `screen.resize(lw, lh)`, build a fresh `RenderSurface::new(lw, lh, scale)`, resize the softbuffer surface, call `ui.invalidate_paint()` (the paint cache is tied to the old layout) and set `force_full`, so the next frame repaints every pixel at the new size.

### Frame scheduling

`Pacing` answers one question: when should the loop wake up? `begin_frame` returns the elapsed milliseconds since the previous frame clamped to `0..=MAX_DT_MS` (250 ms; the first frame gets 0), so a hidden, suspended or stalled window resumes smoothly instead of fast-forwarding animations. `next_wake(now, animating)` returns:

* `NextWake::Now` when input arrived since the last frame — input always wins over an animation deadline;
* `NextWake::At(t)` when the screen is animating — `t` is the previous frame start plus the display interval (`1000 / refresh_hz`, taken from `window.current_monitor().refresh_rate_millihertz()` and falling back to 60 Hz), or `now` if that deadline has already passed;
* `NextWake::Idle` otherwise.

`about_to_wait` turns that into `ControlFlow::WaitUntil(Instant::now() + (t - now))` for `At`, and `ControlFlow::Wait` for `Now` and `Idle`. A static screen therefore sleeps until the next input event — zero frames per second — and an animating screen is woken once per display refresh rather than spinning. `ControlFlow::Wait` stays set at the event-loop level; the per-wake `WaitUntil` is what paces animation.

### Diagnostics

`CANTLE_UI_TRACE=1` echoes every platform event and every engine event it produced to stderr; `CANTLE_UI_STATS=1` prints one line per second: frames presented, average time producing a frame (engine + rasteriser) and average time copying damaged tiles into the buffer.

Measured under Xvfb (2 vCPU aarch64, software rasteriser, no GPU): the Aurora screen runs at 60 fps with ~14.9 ms raster and ~1.27 ms blit per frame; a static screen presents nothing until it is clicked. The window was exercised with synthetic X11 input: clicks, typing, Tab/Enter/Space, wheel scrolling, a resize to 900 × 620 and the sign-in screen's text field. Screenshots of the real window are in `docs/native/`.

### Limits

One window per process. There is no IME or dead-key composition (text arrives as `Text`), no clipboard, no drag-and-drop and no native menu bar. The CPU rasteriser runs on the event-loop thread, so a very large full-window repaint blocks input for its duration (damaged frames are sub-millisecond). The scale factor is read at start and on `ScaleFactorChanged`; there is no per-monitor scaling change without a resize event.

## Web backend (`cantle-ui-web`)

`cantle-ui-web` compiles to `wasm32-unknown-unknown` and exposes a C ABI; `web-live/app.js` drives it. All logic lives in a plain Rust `WebApp` struct (mounted `Ui`, persistent `Surface`, theme, size, DPR, dirty rectangles) that is unit tested natively; the `extern "C"` functions are thin wrappers over a handle table (`cantle_ui_app_new` returns a handle, `0` for an unknown screen id).

Exports: `cantle_ui_alloc` / `cantle_ui_free` (pass strings in), `cantle_ui_screens_ptr` / `cantle_ui_screens_len` (JSON metadata for every live screen: `id`, `title`, `blurb`, `width`, `height`, `animated`), `cantle_ui_app_new` / `cantle_ui_app_free`, `cantle_ui_tick(handle, dt_ms)`, `cantle_ui_frame(handle)`, `cantle_ui_pixels`, `cantle_ui_width`, `cantle_ui_height`, `cantle_ui_dirty_ptr`, `cantle_ui_dirty_len`, `cantle_ui_animating`, `cantle_ui_commands`, `cantle_ui_nodes`, `cantle_ui_dpr`, `cantle_ui_set_theme(handle, dark)`, `cantle_ui_resize(handle, w, h, dpr)`, `cantle_ui_pointer_move/down/up/leave`, `cantle_ui_scroll(handle, x, y, dx, dy)`, `cantle_ui_key(handle, code, down, shift, ctrl)` and `cantle_ui_text(ptr, len)`. The only import is `env.cantle_ui_now_ms`, the clock `cantle_ui_core::clock` reads inside wasm.

### Blit and damage

`cantle_ui_frame(handle)` runs the same pipeline as the native loop: `tick` is separate, `frame_into` is called, and on a change `Surface::render_damaged` repaints only the damaged tiles. It returns `1` when new pixels are ready; `cantle_ui_dirty_ptr/len` then describe `[x, y, w, h]` rectangles in device pixels.

On the JS side the canvas is a 2D context created with `{ alpha: false }`. The page wraps the wasm module's RGBA pixels in one `ImageData` view (`new Uint8ClampedArray(memory.buffer, ptr, w * h * 4)`) and, for each dirty rectangle, calls `ctx.putImageData(image, 0, 0, x, y, w, h)`. `putImageData` ignores transforms and the canvas clip and writes exactly the given rectangle, so the per-frame cost is proportional to the damage, not to the window. The view is rebuilt when the module's memory grows (wasm memory buffers are detached on growth) or when the canvas size changes. An optional "show damage" overlay strokes the same rectangles on a second transparent canvas.

### Frame loop

`requestAnimationFrame` runs only while the screen is animating or right after an input event: `cantle_ui_frame` returns `0` when nothing changed, and `cantle_ui_animating` tells the page whether to schedule another frame. A static screen is idle between inputs — the stats panel reports `idle · 0 frames`. While animating, `dt` is the time since the previous rAF callback clamped to `0..=250` ms and passed to `cantle_ui_tick`; `cantle_ui_frame` then produces and blits a frame. The page also tracks frames per second, average frame cost and the damaged area as a percentage of the canvas.

Input: pointer events are converted from CSS pixels to logical screen coordinates (`(clientX - rect.left) * (logicalWidth / rect.width)`) and sent as `cantle_ui_pointer_*`; the wheel scales `deltaY`/`deltaX` by 16 (lines) or 400 (pages) and passes pixels through; `keydown` maps the named keys in a small table (`Tab` 1, `Enter` 2, `Space` 3, `Escape` 4, `Backspace` 5, `Delete` 6, arrows 7–10, `Home` 11, `End` 12) to `cantle_ui_key` and sends printable characters and pasted text as UTF-8 through `cantle_ui_text`. `resize` and `devicePixelRatio` changes call `cantle_ui_resize(handle, w, h, dpr)`; the backing store follows the device pixel ratio and the canvas is stretched back to its CSS size. The screen id is kept in `location.hash`, so `#aurora` is a deep link; the theme toggle calls `cantle_ui_set_theme`, which rebuilds the mounted tree in the other theme.

The shipped module is 1,996,129 bytes after `wasm-opt` (`-Oz`, LTO, `panic=abort`, `strip=symbols`). The live demo lives in `web-live/` and was verified with headless Chromium: counter clicks, the tasks board, the dashboard, the animated Aurora screen with damage overlay, the kitchen-sink gallery and the virtual list in both themes (`web-live/verify/`).

## What the benchmark measures

The benchmark builds a grid of 770 cards plus a header (10,017 nodes, 9,247 commands), mounts it and lays it out in a 1440 × 900 viewport. It times the first command-list paint, 200 clean command-list builds, 200 one-signal updates followed by layout and paint, and one software rasterisation, then the incremental pipeline: `frame_into` on a reactive frame, an idle `frame_into`, damage area, cache hits, command merging, the tiled `Surface` (full, damaged, blit), a 100,000-row virtual list, and SVG/HTML export. It counts heap allocations on the benchmark thread.

Example release run (2-vCPU aarch64 Neoverse-N1, Rust 1.97.1), before → after this work:

| Metric | Before | After |
|---|---:|---:|
| Build + mount + first layout | 81.58 ms | 80.72 ms |
| First command-list paint | 1.82 ms | 6.03 ms |
| Steady build avg / p95 | 0.961 / 1.001 ms | 0.547 / 0.560 ms |
| Reactive update avg / p95 | 1.175 / 1.109 ms | 0.723 / 0.585 ms |
| Full CPU raster | 58.68 ms | 65.28 ms |
| Steady / update allocations | 3 / 1,237.5 | 3 / 1,152.0 |

New incremental metrics on the same tree: `frame_into` 0.621 ms; idle `frame_into` 69.9 µs with 0 allocations; damage 1,244 px² in 1 rect (0.10 % of the window); 10,011 of 10,017 nodes from the paint cache; `Surface` full 62.93 ms, damaged 0.598 ms (2 of 345 tiles), blit 1.457 ms; virtual list 38 nodes / 95 commands / 0.018 ms per scroll + frame; SVG 13.13 ms (1,477 KB), HTML 19.44 ms (3,927 KB).

The first paint and the full raster are slower than the baseline: the first paint fills the cache and walks the full effect pipeline once, and the rasterizer interprets the state stack (layer bounds, clips, effects) even when a frame has no effects. Both are one-off or per-full-frame costs; interactive frames use the incremental path. Build allocations (426,584) include one-time font parsing, which is why the same build reports 154,177 when it runs after the screenshots in the same process. Command-only timings exclude pixel rendering and presentation and must not be reported as displayed FPS.

## Tests and demos

`cargo test --workspace` runs 247 tests: arena generation and reuse, signals, layout, reconciliation, synthetic events, focus, modal behaviour, semantic data, the 13 extended components, the animation clock and transitions, damage tracking, the paint cache, command merging, rendering (raster, blur regression, linear/radial/conic gradients, SVG, HTML), the demo screens in both themes and at HiDPI, frame-sequence export, the web viewer, a benchmark smoke test and deterministic event fuzzing. The window crate adds 33 unit tests (key, button and wheel mapping, modifier state, the sign and line conventions, RGBA → `0x00RRGGBB` packing, rectangle clipping and damage-only blits, `dt` clamping, idle and refresh-deadline scheduling, input priority, `UiScreen` mount/resize/idle) plus two doc tests; the web crate adds 10 native tests that drive `WebApp` the way the page does (screens JSON, handles, pointer, keys, text, scroll, theme, resize, dirty rectangles, frame-on-demand).

`cargo run --release -p cantle-ui-demo -- --all` regenerates 21 screenshots, the 24-frame animation sequence (`frames.rs`: a `FrameScene` with eased rings, staggered bars and a counter driven by `ui.tick`), the `web-demo` viewer with its animation player, and the benchmark. `--app [screen] [--light|--dark]` opens one of the live screens in a real window (`--list-live` prints them: counter, tasks, dashboard, aurora, effects, kitchen-sink, virtual, analytics, login, overlays); `--list-live` and `--app` share the screen definitions with the wasm build.

## Path toward Cantle integration

The engine now runs in a native window and in the browser, and the Cantle interpreter runs in the browser too (see `playground/`). What is still missing between them is the language binding: a bridge that maps Cantle-owned component values and typed signal handles to the Rust engine and exposes builders, callbacks, events and display lists through a well-defined boundary. International text shaping, IME, live inspection, hot reload and GPU backends remain separate work; the engine's persistent `Surface`, `tick`, `frame_into`, `last_damage` and event API are the seams those backends plug into.
