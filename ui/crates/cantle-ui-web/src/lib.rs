//! Web (WASM + canvas) backend for Cantle UI.
//!
//! The crate compiles to `wasm32-unknown-unknown` and exposes a small C ABI
//! that `ui/web-live/app.js` drives:
//!
//! * `cantle_ui_screens_ptr/len` — JSON metadata for every live screen.
//! * `cantle_ui_app_new/free` — create and destroy a mounted screen.
//! * `cantle_ui_pointer_*/scroll/key/text` — input, in logical pixels.
//! * `cantle_ui_tick` — advance animations by `dt` milliseconds.
//! * `cantle_ui_frame` — lay out, repaint and rasterise only the damaged
//!   tiles; returns 1 when new pixels are ready to blit.
//! * `cantle_ui_pixels/dirty_ptr/dirty_len` — the RGBA canvas and the list of
//!   damaged rectangles (`[x, y, w, h]` in device pixels) to copy with
//!   `ctx.putImageData(imageData, 0, 0, x, y, w, h)`.
//!
//! The host provides one import, `env.cantle_ui_now_ms` (see
//! `cantle_ui_core::clock`).
//!
//! Every piece of logic lives in [`WebApp`], which is plain Rust and tested
//! natively; the `extern "C"` functions are thin wrappers over a handle table.
use std::alloc::{alloc, dealloc, Layout};
use std::cell::RefCell;

use cantle_ui::prelude::*;
use cantle_ui_core::{Event, EventKind, Key, MouseButton};
use cantle_ui_demo::live::{find, LiveInstance, LIVE_SCREENS};

/// One mounted screen plus the surface it rasterises into.
pub struct WebApp {
    inst: LiveInstance,
    surface: Surface,
    cmds: Vec<RenderCommand>,
    dirty: Vec<u32>,
    dpr: f32,
    shift: bool,
    ctrl: bool,
    commands_drawn: u64,
    last_frame_ms: f64,
}

fn sanitize_dpr(dpr: f32) -> f32 {
    if dpr.is_finite() && dpr > 0.0 {
        dpr.clamp(0.5, 4.0)
    } else {
        1.0
    }
}

impl WebApp {
    /// Mount `screen_id` at `width × height` logical pixels. `dpr` is the
    /// device pixel ratio of the target canvas (the backing store is
    /// `width * dpr × height * dpr`). Returns `None` for an unknown id.
    pub fn new(screen_id: &str, theme: Theme, width: f32, height: f32, dpr: f32) -> Option<WebApp> {
        let screen = find(screen_id)?;
        let dpr = sanitize_dpr(dpr);
        let (w, h) = (width.max(1.0), height.max(1.0));
        let inst = LiveInstance::new(screen, theme, w, h);
        Some(WebApp {
            inst,
            surface: Surface::new(w, h, dpr),
            cmds: Vec::new(),
            dirty: Vec::new(),
            dpr,
            shift: false,
            ctrl: false,
            commands_drawn: 0,
            last_frame_ms: 0.0,
        })
    }

    /// The mounted instance (for stats, focus, tests).
    pub fn instance(&self) -> &LiveInstance {
        &self.inst
    }

    /// Mutable access to the mounted instance.
    pub fn instance_mut(&mut self) -> &mut LiveInstance {
        &mut self.inst
    }

    /// Device pixel ratio the surface was rasterised at.
    pub fn dpr(&self) -> f32 {
        self.dpr
    }

    /// Backing-store size in device pixels.
    pub fn pixel_size(&self) -> (u32, u32) {
        (self.surface.canvas.width as u32, self.surface.canvas.height as u32)
    }

    /// The RGBA pixels of the canvas (straight alpha, row-major).
    pub fn pixels(&self) -> &[u8] {
        &self.surface.canvas.pixels
    }

    /// Damaged rectangles of the last frame as `[x, y, w, h]` in device
    /// pixels. Only these rectangles changed since the previous blit.
    pub fn dirty(&self) -> &[u32] {
        &self.dirty
    }

    /// Render commands issued by the last frame.
    pub fn commands_drawn(&self) -> u64 {
        self.commands_drawn
    }

    /// Wall-clock milliseconds spent in the last [`WebApp::frame`].
    pub fn last_frame_ms(&self) -> f64 {
        self.last_frame_ms
    }

    /// True while the engine has active animations (keep ticking).
    pub fn is_animating(&self) -> bool {
        self.inst.is_animating()
    }

    /// Switch themes by rebuilding the screen.
    pub fn set_theme(&mut self, dark: bool) {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        self.inst.set_theme(theme);
        self.inst.ui_mut().invalidate_paint();
    }

    /// Resize the logical viewport and the backing store.
    pub fn resize(&mut self, width: f32, height: f32, dpr: f32) {
        let dpr = sanitize_dpr(dpr);
        let (w, h) = (width.max(1.0), height.max(1.0));
        self.dpr = dpr;
        self.inst.resize(w, h);
        self.surface = Surface::new(w, h, dpr);
        self.inst.ui_mut().invalidate_paint();
    }

    /// Advance animations by `dt_ms` milliseconds. Returns true when the
    /// engine wants a new frame.
    pub fn tick(&mut self, dt_ms: f32) -> bool {
        self.inst.tick(dt_ms.max(0.0))
    }

    /// Modifier state tracked from keyboard events; attached to pointer
    /// presses so shift-click and ctrl-click reach the engine.
    pub fn set_modifiers(&mut self, shift: bool, ctrl: bool) {
        self.shift = shift;
        self.ctrl = ctrl;
    }

    /// Pointer moved to logical `(x, y)`.
    pub fn pointer_move(&mut self, x: f32, y: f32) {
        self.inst.ui_mut().handle_event(Event::pointer_move(x, y).with_modifiers(self.shift, self.ctrl));
    }

    /// Pointer button pressed at logical `(x, y)`. `button`: 0 left, 1 right,
    /// 2 middle.
    pub fn pointer_down(&mut self, x: f32, y: f32, button: u32) {
        let button = match button {
            1 => MouseButton::Right,
            2 => MouseButton::Middle,
            _ => MouseButton::Left,
        };
        let e = Event::new(EventKind::PointerDown { x, y, button }).with_modifiers(self.shift, self.ctrl);
        self.inst.ui_mut().handle_event(e);
    }

    /// Pointer button released at logical `(x, y)`.
    pub fn pointer_up(&mut self, x: f32, y: f32, button: u32) {
        let button = match button {
            1 => MouseButton::Right,
            2 => MouseButton::Middle,
            _ => MouseButton::Left,
        };
        let e = Event::new(EventKind::PointerUp { x, y, button }).with_modifiers(self.shift, self.ctrl);
        self.inst.ui_mut().handle_event(e);
    }

    /// Pointer left the canvas.
    pub fn pointer_leave(&mut self) {
        self.inst.ui_mut().handle_event(Event::new(EventKind::PointerLeave));
    }

    /// Wheel scrolled at logical `(x, y)`. `dy` is positive downwards.
    pub fn scroll(&mut self, x: f32, y: f32, dx: f32, dy: f32) {
        self.inst.ui_mut().handle_event(Event::new(EventKind::Scroll { x, y, dx, dy }));
    }

    /// Named key pressed or released. `code`: 1 Tab, 2 Enter, 3 Space,
    /// 4 Escape, 5 Backspace, 6 Delete, 7 ArrowUp, 8 ArrowDown, 9 ArrowLeft,
    /// 10 ArrowRight, 11 Home, 12 End.
    pub fn key(&mut self, code: u32, down: bool, shift: bool, ctrl: bool) {
        self.shift = shift;
        self.ctrl = ctrl;
        let key = match code {
            1 => Key::Tab,
            2 => Key::Enter,
            3 => Key::Space,
            4 => Key::Escape,
            5 => Key::Backspace,
            6 => Key::Delete,
            7 => Key::ArrowUp,
            8 => Key::ArrowDown,
            9 => Key::ArrowLeft,
            10 => Key::ArrowRight,
            11 => Key::Home,
            12 => Key::End,
            _ => return,
        };
        let e = if down { Event::key_down(key) } else { Event::key_up(key) }.with_modifiers(shift, ctrl);
        self.inst.ui_mut().handle_event(e);
    }

    /// Text typed on the keyboard.
    pub fn text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        self.inst.ui_mut().handle_event(Event::text_input(text));
    }

    /// Produce a frame when anything changed.
    ///
    /// Returns true when the surface was rasterised (so the caller should
    /// blit [`WebApp::dirty`]); false when the engine is idle.
    pub fn frame(&mut self) -> bool {
        let t0 = cantle_ui_core::clock::now_ms();
        if !self.inst.frame_into(&mut self.cmds) {
            self.dirty.clear();
            return false;
        }
        let damage: Vec<Rect> = self.inst.ui().last_damage().to_vec();
        self.surface.render_damaged(&self.cmds, &damage);
        self.dirty.clear();
        for r in self.surface.damage_rects() {
            self.dirty.extend_from_slice(&[r[0] as u32, r[1] as u32, (r[2] - r[0]) as u32, (r[3] - r[1]) as u32]);
        }
        self.commands_drawn = self.surface.stats.commands_drawn as u64;
        self.last_frame_ms = cantle_ui_core::clock::now_ms() - t0;
        !self.dirty.is_empty()
    }
}

// ---------------------------------------------------------------------------
// Screen metadata
// ---------------------------------------------------------------------------

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// JSON array describing every live screen: `id`, `title`, `blurb`, `width`,
/// `height`, `animated`.
pub fn screens_json() -> String {
    let mut out = String::from("[");
    for (i, s) in LIVE_SCREENS.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&format!(
            "{{\"id\":\"{}\",\"title\":\"{}\",\"blurb\":\"{}\",\"width\":{},\"height\":{},\"animated\":{}}}",
            json_escape(s.id),
            json_escape(s.title),
            json_escape(s.blurb),
            s.width,
            s.height,
            if s.animated { "true" } else { "false" }
        ));
    }
    out.push(']');
    out
}

// ---------------------------------------------------------------------------
// C ABI
// ---------------------------------------------------------------------------

thread_local! {
    /// Handle table: index 0 is unused so that 0 means "no app".
    static APPS: RefCell<Vec<Option<WebApp>>> = const { RefCell::new(Vec::new()) };
    static SCREENS_JSON: RefCell<String> = const { RefCell::new(String::new()) };
}

fn with_app<R>(handle: u32, f: impl FnOnce(&mut WebApp) -> R) -> Option<R> {
    APPS.with(|apps| {
        let mut apps = apps.borrow_mut();
        apps.get_mut(handle as usize).and_then(|slot| slot.as_mut()).map(f)
    })
}

/// Allocate `len` bytes inside the wasm heap (for passing strings in).
#[no_mangle]
pub extern "C" fn cantle_ui_alloc(len: usize) -> *mut u8 {
    let len = len.max(1);
    match Layout::from_size_align(len, 1) {
        Ok(layout) => unsafe { alloc(layout) },
        Err(_) => std::ptr::null_mut(),
    }
}

/// Free memory returned by [`cantle_ui_alloc`].
///
/// # Safety
/// `ptr` must come from `cantle_ui_alloc(len)` and not be used afterwards.
#[no_mangle]
pub unsafe extern "C" fn cantle_ui_free(ptr: *mut u8, len: usize) {
    if ptr.is_null() {
        return;
    }
    if let Ok(layout) = Layout::from_size_align(len.max(1), 1) {
        dealloc(ptr, layout);
    }
}

/// Pointer to the UTF-8 JSON screen list. Valid until the next call.
#[no_mangle]
pub extern "C" fn cantle_ui_screens_ptr() -> *const u8 {
    SCREENS_JSON.with(|cell| {
        let mut s = cell.borrow_mut();
        if s.is_empty() {
            *s = screens_json();
        }
        s.as_ptr()
    })
}

/// Byte length of the JSON screen list.
#[no_mangle]
pub extern "C" fn cantle_ui_screens_len() -> usize {
    SCREENS_JSON.with(|cell| {
        let mut s = cell.borrow_mut();
        if s.is_empty() {
            *s = screens_json();
        }
        s.len()
    })
}

/// Create an app for the screen id at `(ptr, len)`. Returns a handle (> 0)
/// or 0 when the id is unknown.
///
/// # Safety
/// `ptr..ptr+len` must be a valid UTF-8 byte range in wasm memory.
#[no_mangle]
pub unsafe extern "C" fn cantle_ui_app_new(ptr: *const u8, len: usize, width: f32, height: f32, dpr: f32, dark: u32) -> u32 {
    let bytes = std::slice::from_raw_parts(ptr, len);
    let Ok(id) = std::str::from_utf8(bytes) else { return 0 };
    let theme = if dark != 0 { Theme::dark() } else { Theme::light() };
    let Some(app) = WebApp::new(id, theme, width, height, dpr) else { return 0 };
    APPS.with(|apps| {
        let mut apps = apps.borrow_mut();
        if apps.is_empty() {
            apps.push(None);
        }
        for (i, slot) in apps.iter_mut().enumerate().skip(1) {
            if slot.is_none() {
                *slot = Some(app);
                return i as u32;
            }
        }
        apps.push(Some(app));
        (apps.len() - 1) as u32
    })
}

/// Destroy an app.
#[no_mangle]
pub extern "C" fn cantle_ui_app_free(handle: u32) {
    APPS.with(|apps| {
        let mut apps = apps.borrow_mut();
        if let Some(slot) = apps.get_mut(handle as usize) {
            *slot = None;
        }
    });
}

/// Advance animations by `dt_ms`; returns 1 when the engine wants a frame.
#[no_mangle]
pub extern "C" fn cantle_ui_tick(handle: u32, dt_ms: f32) -> u32 {
    with_app(handle, |a| a.tick(dt_ms) as u32).unwrap_or(0)
}

/// Render a frame when anything changed; returns 1 when new pixels are ready.
#[no_mangle]
pub extern "C" fn cantle_ui_frame(handle: u32) -> u32 {
    with_app(handle, |a| a.frame() as u32).unwrap_or(0)
}

/// Pointer to the RGBA canvas pixels (`width * height * 4` bytes).
#[no_mangle]
pub extern "C" fn cantle_ui_pixels(handle: u32) -> *const u8 {
    with_app(handle, |a| a.pixels().as_ptr()).unwrap_or(std::ptr::null())
}

/// Canvas width in device pixels.
#[no_mangle]
pub extern "C" fn cantle_ui_width(handle: u32) -> u32 {
    with_app(handle, |a| a.pixel_size().0).unwrap_or(0)
}

/// Canvas height in device pixels.
#[no_mangle]
pub extern "C" fn cantle_ui_height(handle: u32) -> u32 {
    with_app(handle, |a| a.pixel_size().1).unwrap_or(0)
}

/// Pointer to the damaged rectangles `[x, y, w, h]` of the last frame.
#[no_mangle]
pub extern "C" fn cantle_ui_dirty_ptr(handle: u32) -> *const u32 {
    with_app(handle, |a| a.dirty().as_ptr()).unwrap_or(std::ptr::null())
}

/// Number of `u32` values in the dirty list (four per rectangle).
#[no_mangle]
pub extern "C" fn cantle_ui_dirty_len(handle: u32) -> u32 {
    with_app(handle, |a| a.dirty().len() as u32).unwrap_or(0)
}

/// True while the screen has active animations.
#[no_mangle]
pub extern "C" fn cantle_ui_animating(handle: u32) -> u32 {
    with_app(handle, |a| a.is_animating() as u32).unwrap_or(0)
}

/// Render commands issued by the last frame.
#[no_mangle]
pub extern "C" fn cantle_ui_commands(handle: u32) -> u32 {
    with_app(handle, |a| a.commands_drawn() as u32).unwrap_or(0)
}

/// Number of nodes in the mounted tree.
#[no_mangle]
pub extern "C" fn cantle_ui_nodes(handle: u32) -> u32 {
    with_app(handle, |a| a.instance().ui().node_count() as u32).unwrap_or(0)
}

/// Device pixel ratio of the backing store.
#[no_mangle]
pub extern "C" fn cantle_ui_dpr(handle: u32) -> f32 {
    with_app(handle, |a| a.dpr()).unwrap_or(0.0)
}

/// Rebuild the screen in the dark (`dark != 0`) or light theme.
#[no_mangle]
pub extern "C" fn cantle_ui_set_theme(handle: u32, dark: u32) {
    with_app(handle, |a| a.set_theme(dark != 0));
}

/// Resize the logical viewport and the backing store.
#[no_mangle]
pub extern "C" fn cantle_ui_resize(handle: u32, width: f32, height: f32, dpr: f32) {
    with_app(handle, |a| a.resize(width, height, dpr));
}

/// Pointer moved to logical `(x, y)`.
#[no_mangle]
pub extern "C" fn cantle_ui_pointer_move(handle: u32, x: f32, y: f32) {
    with_app(handle, |a| a.pointer_move(x, y));
}

/// Pointer button pressed. `button`: 0 left, 1 right, 2 middle.
#[no_mangle]
pub extern "C" fn cantle_ui_pointer_down(handle: u32, x: f32, y: f32, button: u32) {
    with_app(handle, |a| a.pointer_down(x, y, button));
}

/// Pointer button released.
#[no_mangle]
pub extern "C" fn cantle_ui_pointer_up(handle: u32, x: f32, y: f32, button: u32) {
    with_app(handle, |a| a.pointer_up(x, y, button));
}

/// Pointer left the canvas.
#[no_mangle]
pub extern "C" fn cantle_ui_pointer_leave(handle: u32) {
    with_app(handle, |a| a.pointer_leave());
}

/// Wheel scrolled at logical `(x, y)`; `dy` positive downwards.
#[no_mangle]
pub extern "C" fn cantle_ui_scroll(handle: u32, x: f32, y: f32, dx: f32, dy: f32) {
    with_app(handle, |a| a.scroll(x, y, dx, dy));
}

/// Named key pressed (`down != 0`) or released. See [`WebApp::key`] for codes.
#[no_mangle]
pub extern "C" fn cantle_ui_key(handle: u32, code: u32, down: u32, shift: u32, ctrl: u32) {
    with_app(handle, |a| a.key(code, down != 0, shift != 0, ctrl != 0));
}

/// Text typed on the keyboard.
///
/// # Safety
/// `ptr..ptr+len` must be a valid UTF-8 byte range in wasm memory.
#[no_mangle]
pub unsafe extern "C" fn cantle_ui_text(handle: u32, ptr: *const u8, len: usize) {
    let bytes = std::slice::from_raw_parts(ptr, len);
    if let Ok(text) = std::str::from_utf8(bytes) {
        with_app(handle, |a| a.text(text));
    }
}
