//! # cantle-ui-core
//!
//! The engine at the heart of Cantle UI: a GC-free, arena-backed retained
//! widget tree with generational ids, fine-grained reactive signals, a
//! two-phase layout engine, an event dispatcher and a paint pass that emits a
//! backend-agnostic list of [`RenderCommand`]s.
//!
//! Nothing in this crate touches the operating system, the GPU or the heap in
//! steady state beyond what the tree itself owns: every widget is a plain
//! value stored in one contiguous [`Arena`], and every frame reuses the same
//! memory.
//!
//! ```no_run
//! use cantle_ui_core::*;
//!
//! let count = signal(0i32);
//! let label = reactive(&count, |n| format!("Count: {n}"));
//! let inc = count.clone();
//! let tree = column()
//!     .gap(8.0)
//!     .padding(16.0)
//!     .child(text(label))
//!     .child(button("+1").on_click(move || inc.update(|n| *n += 1)));
//!
//! let mut ui = Ui::new(Theme::light(), 400.0, 300.0);
//! ui.mount(tree);
//! let _cmds = ui.frame();
//! ```

pub mod a11y;
pub mod animation;
pub mod app;
pub mod arena;
pub mod clock;
pub mod components;
pub mod css;
pub mod event;
pub mod layout;
pub mod layout_engine;
pub mod node;
pub mod paint;
pub mod paint_extras;
pub mod render_cmd;
pub mod signal;
pub mod text;
pub mod theme;
pub mod widget;

pub use a11y::{A11y, A11yNode, Role};
pub use animation::{
    cubic_bezier, Animated, Animatable, Easing, Keyframe, Keyframes, Stagger, Transition,
};
pub use app::{DiffStats, DirtySet, FrameStats, Ui};
pub use arena::{Arena, Id};
pub use components::*;
pub use event::{Event, EventKind, Key, MouseButton};
pub use layout::{Align, Direction, EdgeInsets, Justify, LayoutStyle, Position, Rect, Size};
pub use render_cmd::{
    BoxShadow, DrawCtx, Gradient, GradientKind, GradientStop, ImageData, ImageFit, LineCap, LineJoin,
    Paint, PathData, PathSeg, RenderCommand, Stroke, TextAlign, Transform,
};
pub use signal::{
    batch, computed, effect, in_batch, signal, Computed, Effect, Signal, Subscription, Track,
};
pub use text::{HeuristicMeasure, TextMeasure};
pub use theme::{
    Border, Color, Density, Elevation, Palette, Ramp, Shadow, Style, TextStyle, Theme, ThemeMode,
    Weight,
};
pub use widget::*;
