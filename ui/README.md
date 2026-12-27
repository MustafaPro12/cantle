# Cantle UI

Cantle UI is a retained-mode Rust UI toolkit: a declarative widget tree, signal-based state, a flexbox-like layout engine, input dispatch, themes, accessibility metadata and one shared display list. A CPU renderer turns that list into pixels in a native window or a browser canvas, or into PNG images, SVG and self-contained HTML.

It is built to stay fast when a screen is full of heavy visuals. Gradients, layered shadows, glow, frosted glass, transforms, blur layers and anti-aliased vector paths are plain render commands — no shaders, no GPU — and the engine repaints incrementally: one signal write damages about 0.1 % of a 10,000-node dashboard and costs a fraction of a millisecond to build and rasterise.

The tree uses an arena and generational IDs rather than a tracing garbage collector. Font rasterisation and PNG encoding use the pure-Rust `fontdue` and `png` crates. The same engine runs in two places besides the snapshot renderers: a native desktop window (`cantle-ui-window`, winit + softbuffer) and a browser build (`cantle-ui-web`, WebAssembly + canvas 2D) with a live demo of the interactive screens. Interfaces can also be written in the Cantle language itself with `std.ui` and drawn through the `cantle-ui-lang` bridge — see [Writing UIs in Cantle](#writing-uis-in-cantle).

![Paint effects screen](screenshots/effects-light.png)

## Get started

Install Rust and Cargo (see the [Cargo guide](https://doc.rust-lang.org/cargo/getting-started/)). The manifests declare Rust 1.80 or newer; this workspace was verified with Rust 1.97.1.

From this directory:

```sh
cargo build --release
cargo test --workspace
cargo run --release -p cantle-ui-demo -- --screenshots   # 21 PNGs
cargo run --release -p cantle-ui-demo -- --frames        # 24 animation frames
cargo run --release -p cantle-ui-demo -- --web           # web viewer + player
cargo run --release -p cantle-ui-demo -- --bench         # benchmarks
cargo run --release -p cantle-ui-demo -- --all           # everything above
cargo run --release -p cantle-ui-demo -- --list-live     # interactive screens
cargo run --release -p cantle-ui-demo -- --app dashboard # open one in a real window
```

Open `web-demo/index.html` in a browser to browse every screen in both themes and to play the animation sequence. For example, serve it locally:

```sh
cd web-demo
python3 -m http.server 8000
# Open http://localhost:8000/
```

`--web` copies the PNGs, so generate screenshots first (`--all` does the right order). The demo also supports `--list` and `--screenshots [filter]`.

## Run it in a window and in a browser

### A native window

```rust
use cantle_ui::prelude::*;
use cantle_ui_window::WindowApp;

fn main() -> Result<(), cantle_ui_window::WindowError> {
    WindowApp::new("My app", 960, 640, Theme::dark(), |theme| {
        column().fill_width().fill_height().padding(24.0)
            .style(Style::new().background(theme.bg))
            .child(text("Hello from a real window").color(theme.text))
    })
    .run()
}
```

`WindowApp::new(title, width, height, theme, build)` mounts the element tree into a real `winit` window and presents it through `softbuffer`; `WindowApp::with_screen` takes a custom `Screen` for host-owned state, which is how the demo runs its animated screens. `run()` blocks until the window closes and returns a `WindowError` when the platform has no display server. Input comes from winit (pointer, wheel, keys, text, modifiers, focus loss), animations are ticked from the event loop, and a frame is produced only when the engine reports a change: `Surface::render_damaged` repaints the damaged tiles and only those tiles are copied into the window buffer. A static screen sleeps in `ControlFlow::Wait` until the next input; an animating screen is woken with `ControlFlow::WaitUntil` once per display refresh.

The demo opens any interactive screen from the same definitions the wasm build uses:

```sh
cargo run --release -p cantle-ui-demo -- --list-live
cargo run --release -p cantle-ui-demo -- --app dashboard
cargo run --release -p cantle-ui-demo -- --app aurora --light
```

`CANTLE_UI_TRACE=1` echoes every platform event and the engine events it produced; `CANTLE_UI_STATS=1` prints frames per second, raster time and blit time once a second. Both are silent unless set.

Status: `cargo build --release -p cantle-ui-window` builds with zero warnings and 33 unit tests + 2 doc tests cover the platform-independent parts (input mapping, pixel packing, damage-only blits, frame pacing). The window loop itself was exercised on Linux under Xvfb with synthetic X11 input — clicks, typing into the sign-in form, Tab/Enter/Space, wheel scrolling, a resize to 900 × 620, and the animated Aurora screen at 60 fps (~14.9 ms raster, ~1.27 ms blit per frame on the 2-vCPU software-rasteriser test machine). Screenshots of the real window are in `docs/native/`:

| | |
|---|---|
| ![Dashboard in a native window](docs/native/window-dashboard.png) | ![Counter after clicks](docs/native/window-counter-clicks.png) |
| ![Aurora animating](docs/native/window-aurora.png) | ![Virtual list scrolled](docs/native/window-virtual-scrolled.png) |

Without a display server (no `DISPLAY` and no `WAYLAND_DISPLAY`, for example over plain SSH or in CI) `run()` returns an error instead of opening anything: `cannot start the window event loop: os error at .../winit-0.30.13/src/platform_impl/linux/mod.rs:765: neither WAYLAND_DISPLAY nor WAYLAND_SOCKET nor DISPLAY is set.` The demo prints it and exits with status 1.

### The live web demo

`web-live/` is a static page that runs the same interactive screens in a browser: `cantle-ui-web` is the engine and software rasteriser compiled to WebAssembly, and `app.js` copies only the damaged rectangles of the canvas with `putImageData`. Open it through any static server:

```sh
cd web-live
python3 -m http.server 8080
# open http://localhost:8080/   (deep link: #aurora, #kitchen-sink, #virtual, ...)
```

The page has tabs for the counter, tasks, dashboard, the animated Aurora screen, effects, kitchen sink, virtual list, analytics, sign-in and overlays; a light/dark theme toggle (`cantle_ui_set_theme` rebuilds the tree in the other theme); a "show damage" overlay that strokes the dirty rectangles of each frame; and a stats strip with nodes, backing-store size and DPR, damaged area, frame time and frames per second (a static screen reports `idle`, an animated one `~60 fps`). Screenshots taken with headless Chromium are in `web-live/verify/`:

| | |
|---|---|
| ![Counter in the browser](web-live/verify/verify-counter.png) | ![Aurora with damage rectangles](web-live/verify/verify-aurora-damage.png) |
| ![Virtual list, light theme](web-live/verify/verify-virtual-light.png) | |

The wasm module is rebuilt with:

```sh
cd ui
rustup target add wasm32-unknown-unknown
CARGO_PROFILE_RELEASE_OPT_LEVEL=z CARGO_PROFILE_RELEASE_LTO=fat \
CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 CARGO_PROFILE_RELEASE_PANIC=abort \
CARGO_PROFILE_RELEASE_STRIP=symbols \
  cargo build --release --target wasm32-unknown-unknown -p cantle-ui-web
wasm-opt -Oz --strip-debug --strip-producers \
  target/wasm32-unknown-unknown/release/cantle_ui_web.wasm -o web-live/cantle_ui_web.wasm
```

`wasm-opt` (Binaryen) is optional and not needed to build; the checked-in module is 1,996,129 bytes after it. The page needs a static server because browsers will not fetch a `.wasm` file from `file://`.

To run **Cantle programs** (not just the UI) in a browser, see the [Cantle Playground](../playground/README.md): a static page that runs the interpreter compiled to WebAssembly in a worker, with an editor, examples and share links.

The backend internals — event mapping, frame scheduling, the damage/blit path and the canvas loop — are described in [Architecture](docs/ARCHITECTURE.md#native-window-backend-cantle-ui-window).

## Writing UIs in Cantle

The `cantle-ui-lang` crate connects the Cantle language to this toolkit. A Cantle program imports `std.ui`, describes its interface with `ui.*` calls and is run with the `cantle ui` command of the Cantle CLI:

```cantle
use std.ui

fn main() {
    let app = ui.app(480.0, 320.0)
    let count = ui.signal(app, 0)
    ui.mount(app, ui.column()
        .fill()
        .padding(24.0)
        .gap(12.0)
        .child(ui.title("Counter"))
        .child(ui.bound(app, count, "Count: \{v\}").font_size(40.0).bold())
        .child(ui.button("+1").id("inc").on_click(app, || { ui.add(app, count, 1) })))
    ui.run(app)
}
```

```sh
cantle ui run counter.cnt --screenshot counter.png            # PNG, no display needed
cantle ui run counter.cnt --screenshot dark.png --theme dark  # light / dark / from_seed:#hex
cantle ui run counter.cnt --app                               # a real native window
cantle ui render counter.cnt -o counter.png --svg counter.svg --html counter.html
```

`cantle-ui-lang` turns the interpreter's scene graph into `cantle-ui` elements, keeps signal adapters in sync, forwards clicks, typing, toggles and slider drags back into Cantle callbacks, and renders through the same rasterizer, SVG and HTML exporters and window backend as the rest of the toolkit. The complete guide — widgets, chain methods, signals, themes, callbacks, the render-closure pattern and headless testing — is in [docs/UI-LANGUAGE.md](../docs/UI-LANGUAGE.md), with runnable examples and screenshots in [examples/ui](../examples/ui).

![Dashboard example rendered from Cantle code](../examples/ui/screenshots/dashboard-light.png)

## A first UI

Add `cantle-ui` as a path dependency to a Rust package and use its prelude. This example writes a PNG without opening a window:

```rust
use cantle_ui::prelude::*;

fn main() -> std::io::Result<()> {
    let count = signal(0_i32);
    let label = reactive(&count, |n| format!("Count: {n}"));
    let increment = count.clone();

    let view = column()
        .gap(8.0)
        .padding(16.0)
        .child(text(label).text_style(TextStyle::Heading))
        .child(button("+1").on_click(move || increment.update(|n| *n += 1)));

    let mut ui = Ui::new(Theme::light(), 400.0, 300.0);
    ui.set_measure(std::rc::Rc::new(FontdueMeasure::new()));
    ui.mount(view);
    let commands = ui.frame();
    save_frame(&commands, 400.0, 300.0, 1.0, "counter.png")?;
    Ok(())
}
```

Call `ui.dispatch(event)` for synthetic pointer, keyboard, text, scroll or resize input; it routes the event, paints the resulting frame and returns the display list. Use `ui.update(new_view)` to reconcile a changed element tree.

### Effects and motion in one screen

```rust
use cantle_ui::prelude::*;

let view = column()
    .padding(24.0)
    .gap(12.0)
    .child(
        card()
            .padding(18.0)
            .style(Style::new()
                .gradient_linear(120.0, Color::rgb(79, 70, 229), Color::rgb(6, 182, 212))
                .radius(18.0)
                .shadows(vec![BoxShadow::new(0.0, 12.0, 32.0, -8.0, Color::rgba(0, 0, 0, 60))])
                .transition(Transition::new(220.0).easing(Easing::EaseOut)))
            .child(text("Glass").color(Color::WHITE)),
    )
    .child(
        row().padding(14.0).style(Style::new().glass(18.0, Color::rgba(255, 255, 255, 60)))
            .child(text("Frosted panel")),
    );

let progress = signal(0.0_f32);
let mut ui = Ui::new(Theme::dark(), 640.0, 420.0);
ui.mount(view);
// Drives `progress` from 0 to 1 over 900 ms; call ui.tick(dt) from the host
// loop. For custom work use ui.animate(duration, delay, easing, |t| ..),
// whose callback returns true to keep running.
ui.tween(progress.clone(), 0.0, 1.0, 900.0, Easing::EaseInOut);
```

## What's included

### Paint effects (CPU raster, SVG and HTML)

Every effect is a `RenderCommand` and every backend understands all of them:

- **Gradients** — linear (any angle), radial (centre + radius) and conic, with arbitrary colour stops.
- **Layered box shadows** — any number of outer or inset shadows per node, plus `Theme::elevation(Elevation::Xs..Xl)` presets and `Theme::glow(color, blur)`.
- **Frosted glass** — `Style::glass(blur, tint)` / `backdrop_blur(radius)` + `backdrop_tint(color)`: blurs only what was painted behind the node, then lays the tinted fill on top.
- **Group effects** — `blur(radius)` blurs a whole subtree as one layer; `opacity` composites the subtree into a layer before blending; `transform` (translate / rotate / scale, with `transform_origin`) moves paint **and** hit testing.
- **Rounded clips** — `clip_radius` clips children to the node's rounded box.
- **Vectors** — `PathData` (SVG path syntax), `Stroke` with line caps/joins, dashes and anti-aliased rasterisation, arcs for rings and gauges, polylines for sparklines and charts.
- **Images** — RGBA bitmaps with fit modes.

### Animation

- `Easing` — linear, ease-in, ease-out, ease-in-out, cubic-bezier, spring (stiffness / damping / mass), bounce and elastic. Springs report `is_monotonic()` so reduced-motion and layout code can reason about them.
- `Transition` — attach `transition: Transition::new(220.0).easing(...).delay(...)` to a `Style`; when a node's style changes, the engine animates colour, radius, opacity, shadow, transform and other animatable properties from the old value to the new one.
- `Animated<T>` — a host-owned value that eases toward a target (`to(target, ms)`), usable outside the engine (frame scenes, tests, custom drivers).
- `Keyframes<T>` — multi-stop timelines with per-keyframe easing; `Stagger` computes per-index delays for lists.
- `Ui::tick(dt_ms)` advances the clock, drivers, transitions and `Animated` values in the tree; `Ui::animate(duration, delay, easing, callback)` registers a driver whose callback returns `true` to keep running; `Ui::tween(signal, from, to, duration, easing)` drives a signal; `Ui::is_animating()` and `Ui::transition_count()` report work in flight; `Ui::set_reduced_motion(true)` snaps every animation to its end state and makes new ones instant.

### Components

Thirteen new interactive widgets join the existing set (text, buttons, inputs, checkbox, radio, switch, slider, dropdown, tabs, list, table, dialogs, sheets, menus, tooltips, toasts, progress, spinner, canvas):

| Widget | Builder | Interaction |
|---|---|---|
| Segmented control | `segmented(options, &signal)` | click, ←/→, Home/End |
| Star rating | `rating(&signal, max)` | click a star, ←/→, Home/End |
| Number input | `number_input(&signal, min, max, step)` | −/+ buttons, ↑/↓, Home/End |
| Collapsible section | `collapsible(title, &open)` | header click, Enter/Space; closed bodies neither paint nor hit-test |
| Alert | `alert(title).hint(..).tone(..).dismissible(true)` | dismiss button, Enter/Space on the focused banner; a dismissed alert collapses out of layout, paint, focus order and the accessibility tree |
| Chip | `chip(label).selected_signal(..).dismissible(true)` | click toggles, remove zone, Enter/Space |
| Pagination | `pagination(&page, pages)` | arrows, page buttons, ←/→, Home/End |
| Breadcrumb | `breadcrumb(items)` | click an ancestor |
| Colour picker | `color_picker(&signal)` | drag the saturation/value field, hue strip and alpha strip, hex readout |
| Stepper | `stepper(steps, &active)` | click a step, ←/→, Home/End |
| Virtual list | `virtual_list(count, row_height, label)` | click, ↑/↓, Home/End; only the visible window is painted |
| Circular progress | `circular_progress(value)` | ring with optional centre label |
| Sparkline | `sparkline(values)` | area/line chart |

Every one of them paints through the shared theme tokens, reports an accessible role, name and value, and is keyboard reachable.

### Theming and customisation

- `Theme::light()`, `Theme::dark()`, `Theme::by_mode(mode)`, `Theme::flipped()`.
- `Theme::from_seed(color)` / `from_seed_mode(color, mode)` derive a full `Palette` — primary, secondary, success, warning, danger and neutral `Ramp`s with eleven shades each (`Ramp::STEPS`, `ramp.shade(500)`) — from one seed colour.
- `Density` (compact / comfortable / spacious) and `motion_scale` are theme-level knobs: `with_density`, `with_motion_scale`.
- Per-component style overrides: `with_component("button", Style::new().radius(10.0))`; `theme.component(name)` is merged over a node's own style at paint time.
- `Elevation` presets, `glow`, `space(base)` spacing scale.
- `Style::parse("bg: linear(120, #4f46e5, #06b6d4); radius: 16; shadow: 0 12 32 -8 #00000055; transition: 220 ease-out;")` accepts a compact CSS-like syntax; `parse_with_theme` also resolves theme tokens (`accent`, `surface`, `text-muted`, `danger-soft`, ...). Rust builders remain the primary API.

### Performance architecture

- **Damage tracking** — every frame reports `ui.last_damage()`: the coalesced rectangles that actually changed (at most 16; more collapses to the full window).
- **Incremental paint** — `frame_into(&mut Vec<RenderCommand>)` returns `false` when nothing is dirty (an idle frame costs ~70 µs and zero allocations) and otherwise rewrites only what changed.
- **Paint cache** — subtrees that emit at least 12 commands and contain no dynamic child are stored as display-list slices and replayed in one `extend_from_slice`. In the benchmark 10,011 of 10,017 nodes come from the cache on a reactive frame. `invalidate_paint()` forces a repaint for canvas closures that read state the engine cannot track.
- **Tiled `Surface`** — a persistent 64-px tiled framebuffer; `render_damaged(commands, damage)` re-rasterises only the tiles the damage touches (2 of 345 in the benchmark, 0.6 ms) and `blit` copies the changed tiles to the window buffer.
- **Text layout cache** — `FontdueMeasure` caches shaped text layouts and glyph runs, so repeated strings cost a lookup.
- **Command merging** — `merge_commands` drops fully transparent fills and joins adjacent compatible rectangles in place, zero-clone.
- **Gradient sampling LUT** — linear and radial gradients sample their colour stops into a 256-entry table once per rectangle and interpolate per pixel with one clamped lookup, instead of searching stops for every pixel. On the Aurora screen this took a native frame from 16.4 ms to 14.9 ms and a wasm frame from 40.75 ms to 32.96 ms.
- **Virtualisation** — `virtual_list(100_000, 44.0, ..)` keeps 38 nodes and paints 95 commands; scrolling one row plus a full `frame_into` takes 0.018 ms.

## Workspace

```text
crates/
  cantle-ui-core/     Arena, signals, widgets, layout, events, accessibility,
                      animation, theme ramps, CSS-like parser, incremental paint
  cantle-ui-render/   CPU rasterizer, tiled Surface, blur, PNG, SVG, HTML, fonts
  cantle-ui/          Public facade and prelude
  cantle-ui-window/   Native desktop window: winit event loop, softbuffer blit,
                      input mapping, frame pacing (native targets only)
  cantle-ui-web/      WebAssembly + canvas backend: C ABI over WebApp, 26 exports
  cantle-ui-lang/     Bridge from the Cantle language (`std.ui`) to cantle-ui:
                      scene -> elements, signal adapters, PNG/SVG/HTML, window
  cantle-ui-demo/     Demo screens, live screens, frames, screenshot/web generators,
                      benchmark, --app native window mode
screenshots/          21 generated light, dark and HiDPI PNGs
web-demo/             Viewer, animation player, 24 frames, per-screen PNG/SVG/HTML
web-live/             Live WASM demo (index.html, app.js, cantle_ui_web.wasm, verify/)
docs/ARCHITECTURE.md  Engine internals, backends and tradeoffs
docs/native/          Screenshots of the real native window
```

A single tree produces the three snapshot formats:

```text
Element builders + signals
          |
          v
 Arena<Node> + layout + events + animation clock
          |
          v
  Vec<RenderCommand> --------> accessibility tree
      |       |       |                |
      v       v       v                v
     PNG     SVG     HTML <------ semantic HTML
```

## Screenshots

Twenty-one screens: eleven light captures (counter, task board, dashboard, sign in, widget gallery, overlays, paint effects, analytics, kitchen sink, virtual list, plus `dashboard@2x`) and ten dark twins. Most are 1200 × 800; the widget gallery is 1200 × 2420; `dashboard@2x.png` is 2400 × 1600.

| | |
|---|---|
| ![Kitchen sink](screenshots/kitchen-sink-light.png) | ![Analytics](screenshots/analytics-dark.png) |
| ![Virtual list](screenshots/virtual-light.png) | ![Effects, dark](screenshots/effects-dark.png) |

The new screens are:

- **effects** — gradients, elevation shadows, transforms, vector paths, frosted glass, glow buttons and an opacity stack, all as plain commands.
- **analytics** — range segmented control, funnel stepper, filter chips, dismissible alerts, star rating, pagination and sparklines driven by signals.
- **kitchen-sink** — all thirteen new components on one page, every one interactive.
- **virtual** — 100,000-row event list with selection readout and keyboard navigation.

The `web-demo/` viewer shows every screen in both themes with PNG/SVG/HTML links, and includes an **animation player**: 24 pre-rendered frames of the Cantle Motion scene (progress bar, three easing rings, staggered bars, counting number), play/pause, a frame slider, a frame counter and millisecond readout. It honours `prefers-reduced-motion` by starting paused with a badge.

## Benchmark

Run `cargo run --release -p cantle-ui-demo -- --bench`. The figures below are from a 2-vCPU aarch64 Neoverse-N1 Linux sandbox with Rust 1.97.1, 200 iterations and the 10,017-node card grid (1440 × 900, 9,247 render commands, one dirty root per update). "Before" is the engine before this work, measured on the same machine.

| Operation | Before | Now |
|---|---:|---:|
| Build element tree, mount, first layout | 81.58 ms | 80.72 ms |
| First command-list paint (all nodes) | 1.82 ms | 6.03 ms |
| Steady command-list build, avg / p95 | 0.961 / 1.001 ms | 0.547 / 0.560 ms |
| One signal update + partial layout + build, avg / p95 | 1.175 / 1.109 ms | 0.723 / 0.585 ms |
| CPU rasterisation, one 1440 × 900 frame | 58.68 ms | 65.28 ms |
| Steady frame allocations | 3 | 3 |
| Update frame allocations | 1,237.5 | 1,152.0 |

New incremental pipeline, same tree:

| Metric | Value |
|---|---:|
| `frame_into` (partial layout + cached paint) | 0.621 ms |
| Idle `frame_into` (nothing dirty) | 69.9 µs, 0 allocations |
| Damage per reactive frame | 1,244 px² in 1 rect (0.10 % of the window) |
| Nodes served from the paint cache | 10,011 of 10,017 |
| `Surface` full raster / damaged raster avg | 62.93 ms / 0.598 ms (2 of 345 tiles) |
| `Surface` blit to the window buffer | 1.457 ms |
| Virtual list (100,000 rows): nodes / commands / scroll + frame | 38 / 95 / 0.018 ms |
| SVG export / HTML export of the full frame | 13.13 ms (1,477 KB) / 19.44 ms (3,927 KB) |

What the numbers mean:

- **Steady and reactive builds are ~1.4–1.6× faster** and the p95 is much tighter (0.585 ms vs 1.109 ms) because clean subtrees are replayed from the paint cache and the record buffer is reused.
- **The first paint is slower (6.03 ms vs 1.82 ms)** because it runs the full effect pipeline for the first time and fills the paint cache (it clones each cached subtree once). It is a one-off cost on the first frame after mount.
- **The full CPU raster is ~11 % slower (65.28 ms vs 58.68 ms)** because the command stream now goes through the layer/state-stack pipeline (gradient, shadow, blur and clip bounds) even when a frame has no effects. The incremental `Surface` path replaces it for interactive frames: 0.6 ms per damaged frame instead of 65 ms.
- **Allocation counts** include a per-thread counting allocator. Build allocations (426,584, 42.6 per node) include the one-time parsing of the embedded Roboto fonts; when the demo runs benchmarks after rendering screenshots in the same process the same build shows 154,177 allocations. Steady frames allocate 3 buffers; update frames allocate 1,152 (text payloads for the changed card plus damage vectors).
- Command-only timings exclude pixel rendering and presentation and are not displayed FPS. Results vary by machine and workload.

## Current boundaries

- **Runtimes.** `cantle-ui-core` and `cantle-ui-render` still contain no OS windowing or GPU dependencies; the two hosts live beside them. `cantle-ui-window` opens one window per process, renders on the CPU on the event-loop thread and has no IME, dead-key composition, clipboard, drag-and-drop or native menu bar; the scale factor is read at start and on scale-factor changes. `cantle-ui-web` renders on the CPU into an RGBA buffer and blits with `putImageData`; there is no WebGL/WebGPU path, and it needs a static HTTP server (a `file://` page cannot fetch wasm). The HTML export is a snapshot, not an interactive runtime.
- **The paint cache is conservative.** A cached subtree must be static (no dynamic child) and emit at least 12 commands. A canvas closure that reads state the engine cannot track (a plain `Cell`, a file, the clock) will not repaint when that state changes unless the host calls `ui.invalidate_paint()`. Re-caching after a descendant change re-uses cached grandchildren, so a card whose child is cached repaints its own commands until the next full invalidation.
- **Virtual list needs a bounded height.** `virtual_list` fills the height it is given; inside an unbounded column give it `.height(..)` or wrap it in a scroll container with a fixed size, otherwise it measures its full content height.
- **Fonts.** The embedded Roboto fonts cover Latin, Greek and Cyrillic but not CJK, emoji, or symbols such as "→"; text is measured with a simple advance model (no shaping, BiDi or fallback). Text editing is append/backspace-oriented.
- **CSS-like parser is a subset**: background/gradient, foreground, border, radius, clip-radius, shadow, padding, font-size, font-weight, opacity, transform, transform-origin, blur, backdrop-blur, backdrop-tint and transition. It has no selectors, inheritance or stylesheet model.
- **Command merging removes nothing in the card benchmark** (0 of 9,247): every card has a radius or border, which the merger treats as incompatible. It helps flat, radius-less lists.
- **The effects screen's glow buttons are interactive for hover/press feedback but have no action**; the analytics and kitchen-sink screens demonstrate controls, not a real reporting backend. The login screen only validates locally.
- **Accessibility** is metadata (roles, names, values, focus, checked, disabled) plus hidden ARIA in the HTML export; there is no native UIA/NSAccessibility/AT-SPI bridge.
- **The Cantle language bridge (`std.ui`)** covers the common widget set (layout containers, text, buttons, inputs, checkbox, switch, slider, dropdown, tabs, segmented control, progress, badge, alert, avatar, icon, spinner, sparkline, image placeholder) and the theme tokens. It does not expose the newer engine-only widgets (rating, number input, colour picker, stepper, pagination, breadcrumb, virtual list, canvas), has no bitmap image decoding, and its SVG/HTML output is a static snapshot. A native window needs a display server; headless machines use `--screenshot`.
- No `@noalloc`, hot reload, live inspector or GPU renderer yet.

See [Architecture](docs/ARCHITECTURE.md) for ownership, the animation clock, damage tracking, the paint cache, the tiled surface, layout, event routing and renderer behaviour.

## Tests

`cargo test --workspace` runs 257 tests with zero warnings:

| Crate | Tests |
|---|---:|
| `cantle-ui-core` | 64 unit, 23 engine, 29 extras (effects, animation, damage, cache, merging, 13 components, self-dismissing alerts, compact nodes) + 4 doc |
| `cantle-ui-render` | 31 unit (raster, blur regression, SVG, HTML, fonts) + 1 doc |
| `cantle-ui-window` | 33 unit (key/button/wheel mapping, modifiers, pixel packing, damage-only blits, pacing and idle policy, `UiScreen`) + 2 doc |
| `cantle-ui-web` | 10 integration tests driving `WebApp` like the page does (screens JSON, handles, pointer, keys, text, scroll, theme, resize, dirty rects, frame on demand) |
| `cantle-ui-demo` | 1 unit (web index) + 6 live-screen tests + 42 screen tests (all 21 screens × PNG/SVG/HTML, interactions, animation sequence, frame export, fuzz, benchmark smoke) |
| `cantle-ui` | 1 doc |
| `cantle-ui-lang` | 3 unit (colour resolution, theme specs) + 6 integration (Cantle program → elements → PNG/SVG/HTML, clicks, signals, checkbox/text input round trip, select/submit helpers, adapters) + 1 doc |
