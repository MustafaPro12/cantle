//! Native desktop window backend for Cantle UI.
//!
//! ```no_run
//! use cantle_ui::prelude::*;
//! use cantle_ui_window::WindowApp;
//!
//! let app = WindowApp::new("My app", 960, 640, Theme::dark(), |theme| {
//!     column().fill_width().fill_height().padding(24.0)
//!         .style(Style::new().background(theme.bg))
//!         .child(text("Hello from a real window").color(theme.text))
//! });
//! app.run().expect("window");
//! ```
//!
//! The backend is deliberately thin. Everything that can be tested without a
//! display server lives in its own module:
//!
//! * [`input`] — `winit` events → [`cantle_ui_core::Event`] (modifiers, text
//!   input, wheel sign convention, named keys);
//! * [`blit`] — RGBA canvas → `softbuffer`'s `0x00RRGGBB` words, restricted
//!   to the damaged rectangles;
//! * [`pacing`] — when to draw: input now, animation on the refresh deadline,
//!   idle otherwise.
//!
//! The event loop itself (`winit` 0.30 `ApplicationHandler`) owns one
//! [`Running`] window: a `winit` window, a `softbuffer` surface, the engine's
//! [`Ui`] and a persistent [`cantle_ui_render::Surface`]. A frame is produced
//! only when `Ui::frame_into` reports a change; `Surface::render_damaged`
//! then repaints the damaged tiles and [`blit::blit_rects`] copies exactly
//! those tiles to the window.

pub mod blit;
#[cfg(not(target_os = "android"))]
pub mod input;
pub mod pacing;

use std::fmt;
#[cfg(not(target_os = "android"))]
use std::num::NonZeroU32;
use std::rc::Rc;
#[cfg(not(target_os = "android"))]
use std::sync::Arc;
#[cfg(not(target_os = "android"))]
use std::time::{Duration, Instant};

use cantle_ui_core::{Element, Theme, Ui};
#[cfg(not(target_os = "android"))]
use cantle_ui_core::{clock, Rect, RenderCommand};
use cantle_ui_render::FontdueMeasure;
#[cfg(not(target_os = "android"))]
use cantle_ui_render::Surface as RenderSurface;
#[cfg(not(target_os = "android"))]
use winit::application::ApplicationHandler;
#[cfg(not(target_os = "android"))]
use winit::dpi::{LogicalSize, PhysicalSize};
#[cfg(not(target_os = "android"))]
use winit::event::WindowEvent;
#[cfg(not(target_os = "android"))]
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
#[cfg(not(target_os = "android"))]
use winit::window::{Window, WindowId};

#[cfg(not(target_os = "android"))]
pub use input::{button_input, key_inputs, named_key, scroll_input, InputState, Modifiers, RawInput, LINE_PX};
pub use pacing::{NextWake, Pacing, DEFAULT_REFRESH_HZ, MAX_DT_MS};

/// Something the window loop can present.
///
/// [`UiScreen`] is the default implementation: a `Ui` tree mounted from a
/// build function. A host with its own state (the demo's animated screens,
/// for instance) implements this trait and passes the screen to
/// [`WindowApp::with_screen`].
pub trait Screen {
    /// The mounted engine.
    fn ui(&self) -> &Ui;
    /// Mutable access to the engine.
    fn ui_mut(&mut self) -> &mut Ui;
    /// Advance animations by `dt_ms` milliseconds; returns true when a frame
    /// should be produced even if the engine reports no damage on its own.
    fn tick(&mut self, dt_ms: f32) -> bool;
    /// Resize the logical viewport.
    fn resize(&mut self, width: f32, height: f32);
}

/// A plain screen: `build(theme)` mounted into a fresh [`Ui`].
pub struct UiScreen {
    ui: Ui,
}

impl UiScreen {
    /// Mount `build(theme)` into a `width × height` logical viewport.
    pub fn new(theme: Theme, width: f32, height: f32, build: impl Fn(Theme) -> Element) -> UiScreen {
        let mut ui = Ui::new(theme.clone(), width, height);
        ui.set_measure(Rc::new(FontdueMeasure::new()));
        ui.mount(build(theme));
        UiScreen { ui }
    }
}

impl Screen for UiScreen {
    fn ui(&self) -> &Ui {
        &self.ui
    }
    fn ui_mut(&mut self) -> &mut Ui {
        &mut self.ui
    }
    fn tick(&mut self, dt_ms: f32) -> bool {
        self.ui.tick(dt_ms)
    }
    fn resize(&mut self, width: f32, height: f32) {
        self.ui.resize(width.max(1.0), height.max(1.0));
    }
}

/// Why the window could not be opened.
#[derive(Debug)]
pub enum WindowError {
    /// No display server / event loop (for example an SSH session without
    /// `DISPLAY` or `WAYLAND_DISPLAY`).
    EventLoop(String),
    /// The window could not be created.
    Window(String),
    /// The presentation surface could not be created.
    Surface(String),
}

impl fmt::Display for WindowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WindowError::EventLoop(m) => write!(f, "cannot start the window event loop: {m}"),
            WindowError::Window(m) => write!(f, "cannot create the window: {m}"),
            WindowError::Surface(m) => write!(f, "cannot create the presentation surface: {m}"),
        }
    }
}

impl std::error::Error for WindowError {}

type ScreenFactory = Box<dyn FnOnce(Theme, f32, f32) -> Box<dyn Screen>>;

/// A native window running a Cantle UI screen.
///
/// ```no_run
/// # use cantle_ui::prelude::*;
/// # use cantle_ui_window::WindowApp;
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// WindowApp::new("Cantle", 1200, 800, Theme::dark(), |t| {
///     text("Hello").color(t.text)
/// })
/// .run()?;
/// # Ok(()) }
/// ```
pub struct WindowApp {
    title: String,
    width: u32,
    height: u32,
    theme: Theme,
    make: Option<ScreenFactory>,
}

impl WindowApp {
    /// Create a window that shows `build(theme)` at `width × height` logical
    /// pixels. The screen is mounted when the window is created, so the build
    /// function runs inside the event loop.
    pub fn new(
        title: impl Into<String>,
        width: u32,
        height: u32,
        theme: Theme,
        build: impl Fn(Theme) -> Element + 'static,
    ) -> WindowApp {
        WindowApp {
            title: title.into(),
            width: width.max(1),
            height: height.max(1),
            theme,
            make: Some(Box::new(move |theme, w, h| Box::new(UiScreen::new(theme, w, h, &build)) as Box<dyn Screen>)),
        }
    }

    /// Create a window around a custom [`Screen`]. `width` and `height` are
    /// the initial logical size; the screen's own layout decides how it uses
    /// them (it is created with the same values).
    pub fn with_screen(
        title: impl Into<String>,
        width: u32,
        height: u32,
        theme: Theme,
        screen: impl FnOnce(Theme, f32, f32) -> Box<dyn Screen> + 'static,
    ) -> WindowApp {
        WindowApp { title: title.into(), width: width.max(1), height: height.max(1), theme, make: Some(Box::new(screen)) }
    }

    /// Window title.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// Initial logical size.
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Open the window and run until it is closed.
    ///
    /// Returns an error when the platform cannot provide an event loop or a
    /// window (a headless machine, a missing display server).
#[cfg(not(target_os = "android"))]
    pub fn run(self) -> Result<(), WindowError> {
        let event_loop = EventLoop::new().map_err(|e| WindowError::EventLoop(e.to_string()))?;
        event_loop.set_control_flow(ControlFlow::Wait);
        // `CANTLE_UI_TRACE=1` echoes every platform event and the engine events
        // it produced to stderr. It is a diagnostic for input problems on a
        // real display server; nothing is printed unless the variable is set.
        let trace = std::env::var_os("CANTLE_UI_TRACE").is_some_and(|v| !v.is_empty() && v != "0");
        let mut app = App { config: Some(self), running: None, error: None, trace };
        let result = event_loop.run_app(&mut app);
        if let Some(err) = app.error {
            return Err(err);
        }
        result.map_err(|e| WindowError::EventLoop(e.to_string()))
    }

    /// Android/Termux has no desktop window server (`winit` and `softbuffer`
    /// are not linked there). The engine still renders to images, so the
    /// caller gets a pointer to the headless renderers instead of a crash.
    #[cfg(target_os = "android")]
    pub fn run(self) -> Result<(), WindowError> {
        let _ = (&self.make, &self.theme);
        Err(WindowError::EventLoop(
            "native windows are not available on Android/Termux; render the interface headlessly with `cantle ui render <file> --screenshot out.png` (or --svg / --html) instead".to_string(),
        ))
    }
}

#[cfg(not(target_os = "android"))]
/// One live window: platform window, presentation surface, engine and pixel
/// buffer.
struct Running {
    window: Arc<Window>,
    soft: softbuffer::Surface<Arc<Window>, Arc<Window>>,
    screen: Box<dyn Screen>,
    surface: RenderSurface,
    cmds: Vec<RenderCommand>,
    input: InputState,
    pacing: Pacing,
    /// Device pixels per logical pixel.
    scale: f32,
    /// Window size in physical pixels.
    buffer_size: (u32, u32),
    /// Repaint everything on the next frame (first frame, resize, scale).
    force_full: bool,
    /// Frame timing report (`CANTLE_UI_STATS=1`), `None` when disabled.
    stats: Option<Stats>,
    error: Option<WindowError>,
}

#[cfg(not(target_os = "android"))]
/// Rolling one-second frame report printed to stderr when `CANTLE_UI_STATS`
/// is set. It measures what the backend controls: frames presented per second,
/// the time spent producing a frame (engine + rasteriser) and the time spent
/// copying damaged tiles into the presentation buffer.
struct Stats {
    since: f64,
    frames: u32,
    raster_ms: f64,
    blit_ms: f64,
}

#[cfg(not(target_os = "android"))]
impl Stats {
    fn enabled() -> bool {
        std::env::var_os("CANTLE_UI_STATS").is_some_and(|v| !v.is_empty() && v != "0")
    }

    fn new(now: f64) -> Stats {
        Stats { since: now, frames: 0, raster_ms: 0.0, blit_ms: 0.0 }
    }

    /// Record one presented frame; prints and resets every second.
    fn frame(&mut self, now: f64, raster_ms: f64, blit_ms: f64) {
        self.frames += 1;
        self.raster_ms += raster_ms;
        self.blit_ms += blit_ms;
        let elapsed = now - self.since;
        if elapsed < 1000.0 {
            return;
        }
        let n = self.frames.max(1) as f64;
        eprintln!(
            "[cantle-ui-window] {:.0} fps · raster {:.2} ms · blit {:.2} ms · {} frames in {:.0} ms",
            n * 1000.0 / elapsed,
            self.raster_ms / n,
            self.blit_ms / n,
            self.frames,
            elapsed
        );
        *self = Stats { since: now, frames: 0, raster_ms: 0.0, blit_ms: 0.0 };
    }
}

#[cfg(not(target_os = "android"))]
impl Running {
    fn new(config: WindowApp, event_loop: &ActiveEventLoop) -> Result<Running, WindowError> {
        let attrs = Window::default_attributes()
            .with_title(config.title.clone())
            .with_inner_size(LogicalSize::new(config.width as f64, config.height as f64))
            .with_min_inner_size(LogicalSize::new(360.0, 240.0));
        let window = Arc::new(event_loop.create_window(attrs).map_err(|e| WindowError::Window(e.to_string()))?);
        let scale = window.scale_factor() as f32;
        let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
        let size = window.inner_size();
        let pw = size.width.max(1);
        let ph = size.height.max(1);
        let lw = (pw as f32 / scale).max(1.0);
        let lh = (ph as f32 / scale).max(1.0);
        let make = config.make.expect("screen factory");
        let screen = make(config.theme.clone(), lw, lh);
        let context = softbuffer::Context::new(window.clone()).map_err(|e| WindowError::Surface(e.to_string()))?;
        let mut soft = softbuffer::Surface::new(&context, window.clone()).map_err(|e| WindowError::Surface(e.to_string()))?;
        if let (Some(w), Some(h)) = (NonZeroU32::new(pw), NonZeroU32::new(ph)) {
            soft.resize(w, h).map_err(|e| WindowError::Surface(e.to_string()))?;
        }
        let refresh_hz = window
            .current_monitor()
            .and_then(|m| m.refresh_rate_millihertz())
            .map(|mhz| mhz as f64 / 1000.0)
            .unwrap_or(DEFAULT_REFRESH_HZ);
        let run = Running {
            window,
            soft,
            screen,
            surface: RenderSurface::new(lw, lh, scale),
            cmds: Vec::new(),
            input: InputState::new(),
            pacing: Pacing::new(refresh_hz),
            scale,
            buffer_size: (pw, ph),
            force_full: true,
            stats: if Stats::enabled() { Some(Stats::new(clock::now_ms())) } else { None },
            error: None,
        };
        run.window.request_redraw();
        Ok(run)
    }

    /// Dispatch one raw input to the engine and ask for a redraw.
    fn push_input(&mut self, raw: RawInput) {
        let events = self.input.translate(raw);
        if events.is_empty() {
            return;
        }
        let ui = self.screen.ui_mut();
        for ev in events {
            ui.handle_event(ev);
        }
        self.pacing.note_input();
        self.window.request_redraw();
    }

    /// Logical pointer position in engine coordinates.
    fn pointer(&self) -> (f32, f32) {
        self.input.pointer()
    }

    /// Apply a new physical size / scale factor to the engine and surfaces.
    fn resize(&mut self, size: PhysicalSize<u32>, scale_factor: f32) {
        let scale = if scale_factor.is_finite() && scale_factor > 0.0 { scale_factor } else { 1.0 };
        let pw = size.width.max(1);
        let ph = size.height.max(1);
        if pw == self.buffer_size.0 && ph == self.buffer_size.1 && (scale - self.scale).abs() < 1e-6 {
            return;
        }
        let lw = (pw as f32 / scale).max(1.0);
        let lh = (ph as f32 / scale).max(1.0);
        self.scale = scale;
        self.buffer_size = (pw, ph);
        self.screen.resize(lw, lh);
        self.surface = RenderSurface::new(lw, lh, scale);
        if let (Some(w), Some(h)) = (NonZeroU32::new(pw), NonZeroU32::new(ph)) {
            if let Err(e) = self.soft.resize(w, h) {
                self.error = Some(WindowError::Surface(e.to_string()));
            }
        }
        // The new surface starts blank: repaint and present every pixel.
        self.screen.ui_mut().invalidate_paint();
        self.force_full = true;
        self.window.request_redraw();
    }

    /// Produce, rasterise and present a frame if anything changed.
    fn draw(&mut self) {
        if self.buffer_size.0 == 0 || self.buffer_size.1 == 0 {
            return;
        }
        let now = clock::now_ms();
        let dt = self.pacing.begin_frame(now);
        if dt > 0.0 {
            self.screen.tick(dt);
        }
        let raster_start = clock::now_ms();
        if !self.screen.ui_mut().frame_into(&mut self.cmds) {
            // Idle: the previous frame is still on screen.
            self.pacing.note_idle();
            return;
        }
        let rects: Vec<[i32; 4]> = if self.force_full {
            self.surface.render_full(&self.cmds);
            self.force_full = false;
            let (cw, ch) = (self.surface.canvas.width as i32, self.surface.canvas.height as i32);
            vec![[0, 0, cw, ch]]
        } else {
            let damage: Vec<Rect> = self.screen.ui().last_damage().to_vec();
            self.surface.render_damaged(&self.cmds, &damage);
            self.surface.damage_rects().to_vec()
        };
        if rects.is_empty() {
            return;
        }
        let blit_start = clock::now_ms();
        let Ok(mut buffer) = self.soft.buffer_mut() else {
            return;
        };
        let canvas = &self.surface.canvas;
        blit::blit_rects(
            &canvas.pixels,
            canvas.width,
            canvas.height,
            &rects,
            &mut buffer,
            self.buffer_size.0 as usize,
            self.buffer_size.1 as usize,
        );
        if buffer.present().is_err() {
            return;
        }
        self.pacing.frame_drawn();
        if let Some(stats) = self.stats.as_mut() {
            let end = clock::now_ms();
            stats.frame(end, blit_start - raster_start, end - blit_start);
        }
    }
}

#[cfg(not(target_os = "android"))]
struct App {
    config: Option<WindowApp>,
    running: Option<Running>,
    error: Option<WindowError>,
    /// Echo platform and engine events to stderr (`CANTLE_UI_TRACE=1`).
    trace: bool,
}

#[cfg(not(target_os = "android"))]
impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.running.is_some() {
            return;
        }
        let Some(config) = self.config.take() else { return };
        match Running::new(config, event_loop) {
            Ok(run) => self.running = Some(run),
            Err(err) => {
                self.error = Some(err);
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        if self.trace {
            eprintln!("[cantle-ui-window] platform: {event:?}");
        }
        let Some(run) = self.running.as_mut() else { return };
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::RedrawRequested => run.draw(),
            WindowEvent::Resized(size) => {
                let scale = run.window.scale_factor() as f32;
                run.resize(size, scale);
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                let size = run.window.inner_size();
                run.resize(size, scale_factor as f32);
            }
            WindowEvent::CursorMoved { position, .. } => {
                let (x, y) = (position.x as f32 / run.scale, position.y as f32 / run.scale);
                run.push_input(RawInput::PointerMove { x, y });
            }
            WindowEvent::CursorLeft { .. } => run.push_input(RawInput::PointerLeave),
            WindowEvent::MouseInput { state, button, .. } => {
                let (x, y) = run.pointer();
                if let Some(raw) = button_input(button, state, x, y) {
                    run.push_input(raw);
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (x, y) = run.pointer();
                if let Some(raw) = scroll_input(delta, x, y) {
                    run.push_input(raw);
                }
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                let state = modifiers.state();
                run.push_input(RawInput::Modifiers { shift: state.shift_key(), ctrl: state.control_key() });
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let (shift, ctrl) = run.input.modifiers();
                let mods = Modifiers { shift, ctrl, alt: false };
                for raw in key_inputs(&event.logical_key, event.text.as_deref(), event.state, mods) {
                    if self.trace {
                        eprintln!("[cantle-ui-window] input: {raw:?}");
                    }
                    run.push_input(raw);
                }
            }
            WindowEvent::Focused(false) => run.push_input(RawInput::PointerLeave),
            _ => {}
        }
        if let Some(err) = run.error.take() {
            self.error = Some(err);
            event_loop.exit();
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(run) = self.running.as_mut() else { return };
        let now = clock::now_ms();
        let animating = run.screen.ui().is_animating();
        let control = match run.pacing.next_wake(now, animating) {
            NextWake::Now => {
                run.window.request_redraw();
                ControlFlow::Wait
            }
            NextWake::At(t) if t <= now => {
                run.window.request_redraw();
                ControlFlow::Wait
            }
            NextWake::At(t) => ControlFlow::WaitUntil(Instant::now() + Duration::from_secs_f64(((t - now) / 1000.0).max(0.0))),
            NextWake::Idle => ControlFlow::Wait,
        };
        event_loop.set_control_flow(control);
    }
}

#[cfg(all(test, not(target_os = "android")))]
mod tests {
    use super::*;
    use cantle_ui_core::{EventKind, Key, MouseButton};

    #[test]
    fn ui_screen_mounts_and_reports_idle() {
        let theme = Theme::dark();
        let mut screen = UiScreen::new(theme.clone(), 400.0, 300.0, |t| {
            cantle_ui_core::column().padding(16.0).child(cantle_ui_core::text("hello").color(t.text))
        });
        assert!(screen.ui().node_count() > 0);
        let mut cmds = Vec::new();
        assert!(screen.ui_mut().frame_into(&mut cmds), "first frame always has content");
        assert!(!screen.ui_mut().frame_into(&mut cmds), "nothing changed: idle");
        assert!(!screen.ui().is_animating());
        assert!(!screen.tick(16.0));
    }

    #[test]
    fn ui_screen_resizes_and_handles_input() {
        let theme = Theme::dark();
        let mut screen = UiScreen::new(theme.clone(), 400.0, 300.0, |t| {
            cantle_ui_core::column().fill_width().fill_height().padding(16.0).child(cantle_ui_core::text("hello").color(t.text))
        });
        let mut cmds = Vec::new();
        screen.ui_mut().frame_into(&mut cmds);
        screen.resize(640.0, 480.0);
        assert!(screen.ui_mut().frame_into(&mut cmds), "resize damages the tree");
        screen.ui_mut().handle_event(cantle_ui_core::Event::pointer_move(10.0, 10.0));
        screen.ui_mut().handle_event(cantle_ui_core::Event::new(EventKind::PointerDown { x: 10.0, y: 10.0, button: MouseButton::Left }));
    }

    #[test]
    fn window_app_exposes_title_and_size() {
        let app = WindowApp::new("Cantle test", 800, 600, Theme::dark(), |t| cantle_ui_core::text("x").color(t.text));
        assert_eq!(app.title(), "Cantle test");
        assert_eq!(app.size(), (800, 600));
    }

    #[test]
    fn with_screen_accepts_a_custom_screen() {
        let app = WindowApp::with_screen("custom", 320, 240, Theme::light(), |theme, w, h| {
            Box::new(UiScreen::new(theme, w, h, |t| cantle_ui_core::text("custom").color(t.text)))
        });
        assert_eq!(app.title(), "custom");
        let make = app.make.unwrap();
        let screen = make(Theme::light(), 320.0, 240.0);
        assert!(screen.ui().node_count() > 0);
    }

    #[test]
    fn named_key_helpers_are_reexported() {
        assert_eq!(named_key(&winit::keyboard::Key::Named(winit::keyboard::NamedKey::Escape)), Some(Key::Escape));
    }
}
