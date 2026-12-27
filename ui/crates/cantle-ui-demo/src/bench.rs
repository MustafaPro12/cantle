//! Benchmark: a ~10,000-node tree built from cards, measured end to end.
//!
//! What is measured:
//! 1. Build + mount + first full layout of the tree (one-time cost).
//! 2. First frame paint (all nodes → render commands).
//! 3. Steady-state frames: no dirty nodes, full repaint to commands.
//! 4. Reactive update frames: one signal write, partial relayout of the dirty
//!    path only, then repaint.
//! 5. Software rasterisation of the 10k-node frame to an RGBA canvas.
//!
//! A counting global allocator reports how many heap allocations a steady
//! frame performs today (the `@noalloc` goal is zero).

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::time::Instant;

use cantle_ui::prelude::*;

use crate::screens::build_ui;

// ---------------------------------------------------------------------------
// Counting allocator
// ---------------------------------------------------------------------------

pub struct CountingAlloc;

thread_local! {
    /// Per-thread allocation counter. `const`-initialised (no lazy init, no
    /// destructor) so that touching it from inside the allocator never
    /// allocates itself. Per-thread rather than global so that a benchmark
    /// running next to other threads — e.g. parallel `cargo test` cases —
    /// still measures only its own allocations.
    static ALLOCS: Cell<usize> = const { Cell::new(0) };
}

#[inline]
fn bump() {
    // `try_with` keeps the allocator panic-free while a thread shuts down.
    let _ = ALLOCS.try_with(|c| c.set(c.get() + 1));
}

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        bump();
        System.alloc(layout)
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        System.dealloc(ptr, layout)
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        bump();
        System.alloc_zeroed(layout)
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        bump();
        System.realloc(ptr, layout, new_size)
    }
}

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

/// Heap allocations (and reallocations) made by the calling thread so far.
pub fn alloc_count() -> usize {
    ALLOCS.try_with(|c| c.get()).unwrap_or(0)
}

// ---------------------------------------------------------------------------
// The benchmark tree
// ---------------------------------------------------------------------------

/// Nodes per card: column, row, avatar, column, 2 text, row, 2 badge, row,
/// 2 button, spacer = 13.
pub const NODES_PER_CARD: usize = 13;
/// Grid columns in the benchmark.
pub const GRID_COLS: usize = 8;
/// Default card count: 770 cards → approximately 10,000 nodes.
pub const DEFAULT_CARDS: usize = 770;

fn bench_card(i: usize, theme: &Theme) -> Element {
    let tone = match i % 4 {
        0 => Tone::Success,
        1 => Tone::Accent,
        2 => Tone::Warning,
        _ => Tone::Neutral,
    };
    let avatar_tone = if i % 2 == 0 { Tone::Accent } else { Tone::Success };
    column()
        .gap(6.0)
        .padding(10.0)
        .style(Style::new().background(theme.surface).border(1.0, theme.border).radius(theme.radius_md))
        .child(
            row()
                .gap(8.0)
                .align_items(Align::Center)
                .child(avatar(format!("{:02}", i % 90 + 10), 28.0).tone(avatar_tone))
                .child(
                    column()
                        .gap(1.0)
                        .child(text(format!("Card {i:04}")).text_style(TextStyle::Label).color(theme.text))
                        .child(text(format!("Team {}", i % 12)).text_style(TextStyle::Caption).color(theme.text_muted)),
                ),
        )
        .child(row().gap(6.0).child(badge("Active").tone(tone)).child(badge(format!("P{}", i % 4)).tone(Tone::Neutral)))
        .child(
            row()
                .gap(6.0)
                .align_items(Align::Center)
                .child(button("Open").button_size(ButtonSize::Small))
                .child(button("Edit").variant(ButtonVariant::Ghost).button_size(ButtonSize::Small))
                .child(spacer()),
        )
}

/// Build the benchmark tree: a header row with one reactive text bound to
/// `counter`, plus `cards` cards laid out in an 8-column grid.
pub fn bench_tree(cards: usize, theme: &Theme, counter: &Signal<i32>) -> Element {
    let mut items = Vec::with_capacity(cards);
    for i in 0..cards {
        items.push(bench_card(i, theme));
    }
    let bump = {
        let c = counter.clone();
        move || c.update(|n| *n += 1)
    };
    column()
        .fill_width()
        .fill_height()
        .padding(24.0)
        .gap(14.0)
        .style(Style::new().background(theme.bg))
        .child(
            row()
                .fill_width()
                .align_items(Align::Center)
                .gap(10.0)
                .child(text("Cantle UI benchmark").text_style(TextStyle::Heading).color(theme.text))
                .child(text(reactive(counter, |n| format!("frame {n}"))).text_style(TextStyle::Label).color(theme.accent))
                .child(spacer())
                .child(button("Bump").variant(ButtonVariant::Primary).button_size(ButtonSize::Small).icon("plus").on_click(bump)),
        )
        .child(grid(GRID_COLS, 10.0).fill_width().children(items))
}

// ---------------------------------------------------------------------------
// Statistics
// ---------------------------------------------------------------------------

fn pct(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() - 1) as f64 * p).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

fn summarize(mut samples: Vec<f64>) -> (f64, f64, f64, f64) {
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let avg = samples.iter().sum::<f64>() / samples.len().max(1) as f64;
    (avg, samples[0], pct(&samples, 0.95), samples[samples.len() - 1])
}

/// All benchmark numbers, in milliseconds unless stated otherwise.
#[derive(Debug, Clone)]
pub struct BenchReport {
    pub nodes: usize,
    pub build_allocs: usize,
    pub build_allocs_per_node: f64,
    pub mount_ms: f64,
    pub first_frame_ms: f64,
    pub steady_avg_ms: f64,
    pub steady_min_ms: f64,
    pub steady_p95_ms: f64,
    pub steady_max_ms: f64,
    pub steady_allocs_per_frame: f64,
    pub steady_commands: usize,
    pub update_avg_ms: f64,
    pub update_min_ms: f64,
    pub update_p95_ms: f64,
    pub update_max_ms: f64,
    pub dirty_roots: usize,
    pub update_allocs_per_frame: f64,
    pub raster_ms: f64,
    pub canvas_pixels: usize,
}

/// Run the benchmark and print a table to stdout.
pub fn run() -> BenchReport {
    run_with(DEFAULT_CARDS, 200)
}

/// Run the benchmark with an explicit card count and iteration count.
pub fn run_with(cards: usize, iters: usize) -> BenchReport {
    assert!(iters > 0, "benchmark iteration count must be positive");
    let theme = Theme::light();
    let counter = signal(0i32);

    // 1. Build the element tree, mount it, and perform the first full layout.
    let a0 = alloc_count();
    let t0 = Instant::now();
    let tree = bench_tree(cards, &theme, &counter);
    let mut ui = build_ui(theme.clone(), 1440.0, 900.0, tree);
    let mount_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let build_allocs = alloc_count() - a0;
    let nodes = ui.node_count();

    // 2. First frame (paint only: layout is already done by mount).
    let t0 = Instant::now();
    let cmds = ui.frame();
    let first_frame_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let commands = cmds.len();

    // 3. Steady-state frames: nothing dirty, full repaint.
    let mut steady = Vec::with_capacity(iters);
    let a0 = alloc_count();
    for _ in 0..iters {
        let t = Instant::now();
        let _ = ui.frame();
        steady.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    let steady_allocs_per_frame = (alloc_count() - a0) as f64 / iters as f64;
    let (s_avg, s_min, s_p95, s_max) = summarize(steady);

    // 4. Reactive update: one signal write → partial relayout → repaint.
    let mut updates = Vec::with_capacity(iters);
    let a0 = alloc_count();
    for _ in 0..iters {
        let t = Instant::now();
        counter.update(|n| *n += 1);
        let _ = ui.frame();
        updates.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    let update_allocs_per_frame = (alloc_count() - a0) as f64 / iters as f64;
    let dirty_roots = ui.stats.dirty_roots;
    let (u_avg, u_min, u_p95, u_max) = summarize(updates);

    // 5. Software rasterisation of the full frame.
    let cmds = ui.frame();
    let t0 = Instant::now();
    let canvas = cantle_ui::render(&cmds, 1440.0, 900.0, 1.0);
    let raster_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let report = BenchReport {
        nodes,
        build_allocs,
        build_allocs_per_node: build_allocs as f64 / nodes.max(1) as f64,
        mount_ms,
        first_frame_ms,
        steady_avg_ms: s_avg,
        steady_min_ms: s_min,
        steady_p95_ms: s_p95,
        steady_max_ms: s_max,
        steady_allocs_per_frame,
        steady_commands: commands,
        update_avg_ms: u_avg,
        update_min_ms: u_min,
        update_p95_ms: u_p95,
        update_max_ms: u_max,
        dirty_roots,
        update_allocs_per_frame,
        raster_ms,
        canvas_pixels: canvas.width * canvas.height,
    };
    print_report(&report, iters);
    report
}

fn print_report(r: &BenchReport, iters: usize) {
    let fps = |ms: f64| if ms > 0.0 { 1000.0 / ms } else { f64::INFINITY };
    println!("Cantle UI benchmark — {} nodes, 1440 × 900, {} iterations", r.nodes, iters);
    println!("{:-<74}", "");
    println!("{:<44}{:>14}{:>16}", "metric", "value", "reference");
    println!("{:-<74}", "");
    println!("{:<44}{:>11.2} ms{:>16}", "build + mount + first layout", r.mount_ms, "< 100 ms");
    println!("{:<44}{:>11.2} ms{:>16}", "first frame paint (all nodes)", r.first_frame_ms, "< 16.6 ms");
    println!("{:<44}{:>11.3} ms{:>16}", "steady command-build avg (no raster)", r.steady_avg_ms, format!("{:.0}/s", fps(r.steady_avg_ms)));
    println!("{:<44}{:>11.3} ms{:>16}", "steady frame min", r.steady_min_ms, "");
    println!("{:<44}{:>11.3} ms{:>16}", "steady frame p95", r.steady_p95_ms, "");
    println!("{:<44}{:>11.3} ms{:>16}", "steady frame max", r.steady_max_ms, "");
    println!("{:<44}{:>11.3} ms{:>16}", "reactive update + command build avg (no raster)", r.update_avg_ms, format!("{:.0}/s", fps(r.update_avg_ms)));
    println!("{:<44}{:>11.3} ms{:>16}", "reactive update min", r.update_min_ms, "");
    println!("{:<44}{:>11.3} ms{:>16}", "reactive update p95", r.update_p95_ms, "");
    println!("{:<44}{:>11.3} ms{:>16}", "reactive update max", r.update_max_ms, "");
    println!("{:<44}{:>11.2} ms{:>16}", "software raster 1440×900 (all nodes)", r.raster_ms, "");
    println!("{:-<74}", "");
    println!("nodes in tree                     {}", r.nodes);
    println!("render commands per frame         {}", r.steady_commands);
    println!("dirty roots per update            {}", r.dirty_roots);
    println!("build + mount + layout allocations {} ({:.1} per node)", r.build_allocs, r.build_allocs_per_node);
    println!("allocations per steady frame      {:.1}", r.steady_allocs_per_frame);
    println!("allocations per update frame      {:.1}", r.update_allocs_per_frame);
    println!("canvas pixels rasterised          {}", r.canvas_pixels);
}
