# Cantle UI architecture

Cantle UI is a headless Rust prototype: application code describes elements, the engine retains and lays out a tree, and renderers convert its display list to images or markup. It has no tracing garbage collector. It does not yet include a native window, GPU backend, Cantle compiler binding, or a full web runtime.

## From a view to a picture

1. Build an `Element` tree using functions such as `column`, `text` and `button`.
2. `Ui::mount` creates nodes in an arena, stores parent and child IDs, installs signal subscriptions and lays out the tree.
3. Input events and signal writes change state and mark affected nodes dirty. `Ui::update` explicitly reconciles a replacement element tree when the structure changes.
4. `Ui::frame` processes pending layout work and traverses the visible tree to produce `RenderCommand`s. The display list contains rectangles, text, circles, lines, polylines, arcs and rectangular clips.
5. `cantle-ui-render` consumes the same commands to produce an RGBA canvas and PNG, SVG, or a self-contained HTML snapshot. `Ui::a11y_tree` supplies semantic metadata for the HTML output and tests.

Logical dimensions are independent of the raster scale. `render(commands, 1200.0, 800.0, 2.0)` produces a 2400 × 1600 canvas. The root node fills the viewport supplied to `Ui::new` or the latest resize event.

## Ownership and lifetime

`Ui` owns an `Arena<Node>`. Each `Id<Node>` stores a slot index and generation; arena lookup validates both. Freeing a node invalidates its old ID and recycles the slot through a free list. Parent and child links are IDs, not references that keep nodes alive. An ID is meaningful only in its originating arena; it is not globally unique.

`free_subtree` recursively removes children and subscriptions, clears interaction references when needed, and releases slots. Reconciliation preserves IDs for compatible nodes where possible, replaces nodes whose widget kind changes, and matches keyed children during reordering. Explicit `ui.update(new_tree)` reports creation, removal, update, retention and replacement counts. A change to a node or child order schedules layout work for a future frame.

Signals are cloneable `Rc`-backed handles with `RefCell` storage, not arena-allocated signal slots. This is deterministic reference counting, not tracing GC. Subscriptions unsubscribe on drop and use weak references for their removal path. As with other reference-counted Rust code, user callbacks should avoid creating strong ownership cycles. The current UI and signal APIs are intended for single-threaded use.

## Reactivity and dirty tracking

A widget can track a `Signal<T>` or a derived `Computed<T>`. `reactive` binds a signal to a text value; `computed` and `effect` take explicit dependencies. A write notifies subscribers; widgets subscribe with a callback that adds their ID to a deduplicated dirty set. `batch` defers and coalesces notifications until its outermost call completes.

At the next frame the engine sorts pending IDs by depth, discards entries covered by dirty ancestors, and relayouts the remaining roots. A changed measured size can cause work to bubble to a parent. The processing loop is bounded to 64 rounds. Overlays receive their own layout pass when their open/visible signals change.

Dirty tracking limits **layout** work; it does not currently provide incremental display-list reuse. Every `frame()` traverses and paints the visible tree again. Static text payloads use shared `Arc<str>` storage to avoid cloning each label into a fresh string, and the previous command count supplies a capacity hint. The benchmark still records heap allocations; there is no `@noalloc` enforcement or frame-region allocator.

## Layout

The layout engine is a flexbox-like subset, not a complete browser layout implementation. It measures intrinsic sizes and arranges rows, columns, cards, grids, stacks, scrolling content and positioned children. Nodes support padding, margins, gap, pixel and percentage sizes, min/max constraints, grow/shrink, alignment and justification. Percentages use values from 0 to 100 and resolve against the parent content box when known.

A row measures intrinsic child widths, distributes available width by grow/shrink, then measures height at the assigned width so wrapped text gets a suitable cross-size. Percent-width row children are measured with the parent width; other row children are measured without a width constraint for intrinsic sizing. This prevents a nested fill-width child from claiming the whole row and unnecessarily shrinking a fixed-width sibling. A layout generation and available-size keyed cache avoid repeating some measurements within a pass.

`FontdueMeasure` measures with bundled Roboto fonts; the core's default `HeuristicMeasure` can be used without the renderer. The engines are deliberately separate so a host can supply a different `TextMeasure` implementation. The shipped font/raster path does not yet provide shaping, BiDi, CJK/emoji fallback or advanced text editing.

## Input, focus and semantics

`Event` carries pointer, keyboard, text, scroll and resize data. `Ui::dispatch` routes an event and returns a new display list. Hit testing traverses the tree from the frontmost child; dialogs and sheets are tested before normal content, with their scrim intercepting outside clicks. Controls manage pressed, hover and focus state, callbacks and relevant signals. Dropdown popups and slider dragging receive special routing. Tab and Shift+Tab move through focusable nodes; selected widgets support keyboard activation or arrow keys.

The semantic tree stores roles, labels, values, descriptions, focus, checked and disabled states. The HTML snapshot can serialize it as hidden ARIA markup. This is a useful testing/export layer, but there is no native UIA, NSAccessibility or AT-SPI bridge, and complete accessibility across all controls has not been established. A real platform host must provide windowing, native events, IME, clipboard and accessibility integration.

## Rendering and themes

`cantle-ui-core` defines typed styles, theme tokens, layout, widgets and the display-list model. `cantle-ui-render` supplies:

- A deterministic CPU rasterizer using embedded Roboto glyphs via `fontdue`, with RGBA PNG encoding via `png`.
- SVG snapshot generation from the display list.
- HTML snapshot generation with inline SVG, embedded fonts and optional semantic HTML.

Light and dark themes cover surfaces, text, borders, accent and status colors, typography, spacing and radii. The theme and style structs are normal typed Rust values. Canvas widgets record immediate-mode drawing commands within the retained tree.

An image widget currently draws a placeholder; it does not decode bitmaps. Spinners are static. Gradient rendering, rounded clipping, high-contrast/reduced-motion preferences and color-management facilities are not implemented. SVG/HTML output is a snapshot, not an event-connected application. The demo index has its own JavaScript counter.

## What the benchmark measures

The benchmark builds a grid of 770 cards plus a header (10,017 nodes), mounts it and lays it out in a 1440 × 900 viewport. It times the first command-list paint, 200 clean command-list builds, 200 one-signal updates followed by layout/paint, and one software rasterization. It counts heap allocations on the benchmark thread. The elapsed build figure includes building the element tree, mounting, font measurer setup and the initial layout.

An example release run on 2-vCPU aarch64 Neoverse-N1 Linux with Rust 1.97.1 measured 79.00 ms build/mount/layout, 0.988 ms average clean command generation (p95 1.281 ms), 1.618 ms average reactive update plus command generation (p95 1.897 ms), and 57.48 ms for one full software raster. It produced 9,247 commands, marked one dirty root, and counted 3 allocations per clean frame and 1,237.5 per update frame. Results vary by machine and workload. Command-only timings exclude pixel rendering and presentation; they must not be reported as displayed FPS.

## Tests and demos

`cargo test` exercises arena generation and reuse, signals, layout, reconciliation, synthetic events, focus, modal behavior, semantic data, rendering, demo interactions and deterministic event fuzzing. Demo tests render all registered screens at their target scale and verify PNG, SVG and HTML output. `cargo run --release -p cantle-ui-demo -- --screenshots` regenerates PNGs; `--web` creates the viewer and snapshots; `--bench` runs the benchmark.

The task-board sample does not yet materialize newly added titles as rows or filter its rows, and not every dashboard statistic is reactive. The login sample validates locally and is not an authentication system. Those limitations belong to the demos, not a network service.

## Path toward Cantle integration

The current implementation is a Rust workspace with a facade; no Cantle syntax or compiler integration is claimed. A possible bridge would map Cantle-owned component lifetimes and typed signal handles to the Rust engine, then expose builders, callbacks, events and display lists through a well-defined boundary. Native platform and GPU backends, international text shaping, live inspection, hot reload, a real interactive web runtime and allocation-free frame paths remain separate work. Their design and performance require implementation and testing rather than assuming equivalence with this prototype.
