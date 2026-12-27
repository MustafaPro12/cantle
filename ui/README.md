# Cantle UI

Cantle UI is a small, headless Rust UI toolkit and an experimental foundation for Cantle's future interface layer. It provides a declarative widget tree, signal-based state, a layout engine, input dispatch, themes, accessibility metadata, and a shared display list. A CPU renderer turns that list into PNG images; SVG and HTML renderers produce web-friendly snapshots.

The tree uses an arena and generational IDs rather than a tracing garbage collector. The API and renderer are implemented here; font rasterization and PNG encoding use the pure-Rust `fontdue` and `png` crates. This is a Rust prototype, not yet a Cantle language binding or a production desktop framework.

![A light dashboard built with Cantle UI](screenshots/dashboard-light.png)

## Get started

Install Rust and Cargo (see the [Cargo guide](https://doc.rust-lang.org/cargo/getting-started/)). The manifests declare Rust 1.80 or newer; the build in this workspace was verified with Rust 1.97.1.

From this directory:

```sh
cargo build --release
cargo test
cargo run --release -p cantle-ui-demo -- --screenshots
cargo run --release -p cantle-ui-demo -- --web
cargo run --release -p cantle-ui-demo -- --bench
```

Open `web-demo/index.html` in a browser to see the interactive JavaScript counter and screen snapshots. For example, serve it locally:

```sh
cd web-demo
python3 -m http.server 8000
# Open http://localhost:8000/
```

The demo supports `--list`, `--screenshots [filter]`, `--web`, `--bench`, and `--all`. `--web` copies existing PNGs, so generate screenshots first. The index counter is plain JavaScript/DOM, not the Rust runtime compiled to WebAssembly; the other screens are static snapshots.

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

Call `ui.dispatch(event)` for synthetic pointer, keyboard, text, scroll or resize input; the returned display list represents the resulting frame. Use `ui.update(new_view)` to reconcile a changed element tree. Signals automatically notify their explicitly connected bindings; they do not automatically rebuild arbitrary Rust closures into new widget trees.

## What's included

The widgets cover text and rich text; buttons and icon buttons; text inputs and areas; checkbox, radio, switch, slider and dropdown controls; virtualized list painting, table and tabs; dialogs, sheets, menus, tooltips and toasts; progress, spinner, image placeholder and icons; and custom canvas drawing. Layout primitives include column, row, stack, grid, card, spacer, divider and scroll. There is no native `Window` widget yet.

Styles are typed Rust values rather than CSS strings. `Theme::light()` and `Theme::dark()` provide color, typography, spacing and radius tokens; `Style` can override background, border, radius, shadow, typography and opacity. Layout supports padding, margins, gap, intrinsic sizing, fixed and percentage sizes, minimum/maximum sizes, flex growth and shrink, alignment, grid, stacks and absolute positioning. Percentages use `0.0..=100.0`. The mounted root always fills the supplied viewport; wrap a fixed-size panel in a root container.

## Workspace

```text
crates/
  cantle-ui-core/     Arena, signals, widgets, layout, events, accessibility
  cantle-ui-render/   Software rasterizer, PNG, SVG, HTML, embedded Roboto fonts
  cantle-ui/          Public facade and prelude
  cantle-ui-demo/     Demo screens, screenshot/web generators, benchmark
screenshots/          13 generated light, dark and HiDPI PNGs
web-demo/             Interactive counter and snapshot viewer
  screens/            PNG, SVG and self-contained HTML for each screen
docs/ARCHITECTURE.md  Engine details and current tradeoffs
```

A single tree produces the three snapshot formats:

```text
Element builders + signals
          |
          v
 Arena<Node> + layout + events
          |
          v
  Vec<RenderCommand> --------> accessibility tree
      |       |       |                |
      v       v       v                v
     PNG     SVG     HTML <------ semantic HTML
```

The PNG renderer runs entirely on the CPU and supports a device scale factor. The HTML renderer embeds the SVG, Roboto fonts and a hidden semantic tree. It is a static representation, not an interactive application or a screen-reader bridge to a native window.

## Screenshots

Six screens are available in both light and dark themes: counter, task board, dashboard, login, widget gallery, and overlays. Most are 1200 × 800 pixels; the full gallery is 1200 × 2420. `dashboard@2x.png` is 2400 × 1600. See the [`screenshots/`](screenshots/) directory or use the generated web viewer.

![Widget gallery in dark mode](screenshots/gallery-dark.png)

## Benchmark

Run `cargo run --release -p cantle-ui-demo -- --bench`. An example run on a 2-vCPU aarch64 Neoverse-N1 Linux sandbox with Rust 1.97.1, 200 iterations, and a 10,017-node tree reported:

| Operation | Measurement |
|---|---:|
| Build element tree, mount and first full layout | 79.00 ms |
| First command-list paint | 1.93 ms |
| Steady command-list build, average / p95 | 0.988 / 1.281 ms |
| One signal update, partial layout and command-list build, average / p95 | 1.618 / 1.897 ms |
| CPU rasterization, one 1440 × 900 frame | 57.48 ms |
| Steady command-list allocations | 3 per frame |
| Reactive-update allocations | 1,237.5 per frame |

The steady/update figures measure command generation and **exclude rasterization and display presentation**; they are not end-to-end FPS. The CPU-raster result is a single sample. The benchmark is illustrative, varies by workload and machine, and does not establish 60/120 FPS or zero allocations. Allocation counts use a per-thread counting allocator. The tree has 9,247 render commands and the tested update marks one dirty root.

## Current boundaries

- No native window, GPU renderer, OS event loop, IME, clipboard, drag-and-drop, or OS accessibility bridge. The API currently accepts synthetic events.
- The embedded Roboto fonts do not cover CJK or emoji; complex shaping, bidirectional text, font fallback and full international text support are not implemented. Text editing is append/backspace-oriented and lacks cursor selection and IME.
- `Image` is a labeled placeholder, not an image decoder. Spinners are static; gradients and rounded clipping are not implemented.
- HTML/SVG outputs are snapshots. The web viewer's counter is a separate JavaScript example. The login screen only demonstrates local validation; it does not authenticate.
- The task demo stores added titles but does not add visible rows, filter the list, or update every KPI; those are examples rather than a complete task app.
- Cantle bindings, `@noalloc`, `@hot`, live inspection, platform and GPU backends are future work. The benchmark shows heap allocations today; temporary regions and full no-allocation frame paths are not implemented.

See [Architecture](docs/ARCHITECTURE.md) for ownership, dirty tracking, layout, event routing, renderer behavior and future integration notes.
