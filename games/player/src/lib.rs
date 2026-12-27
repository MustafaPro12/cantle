//! Cantle Games player core.
//!
//! The static page in `games/` plays the Cantle 2D game examples in the
//! browser. It does not re-implement any game in JavaScript: the six Cantle
//! sources, the game toolkit and the random package are bundled into this
//! crate with `include_str!`, merged into one Cantle module and run by the
//! tree-walking interpreter compiled to WebAssembly. Every frame the page asks
//! [`Player::frame`] to run one Cantle frame function, which prints the canvas
//! command list for that frame; the page draws those commands on a 2D canvas.
//!
//! * [`GAMES`] lists the six games with their page metadata.
//! * [`bundle_source`] builds the single Cantle module from the repository
//!   sources (it strips the package `use` lines and each game's `main`, because
//!   everything now lives in one module).
//! * [`Player`] loads that module once and then swaps the game state variable
//!   and runs frames through [`Interpreter::eval_repl`], so the game state
//!   stays alive in the interpreter between frames.
//!
//! On `wasm32-unknown-unknown` the crate additionally exports the small C ABI
//! the page talks to (`game_alloc`, `game_load`, `game_frame`, ...) and
//! provides the two host hooks the interpreter needs: `cantle_host_write`
//! (captured `print` output) and the imported `cantle_host_now_ms` clock.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use cantle_interp::{Interpreter, LoadFailure, ModuleEnv, ModuleHost, RunError, Value};
use cantle_parser::parse_fragment;

/// The display name used in diagnostics.
pub const FILE: &str = "<cantle-games>";

/// One playable game: its page id, title, controls hint and the prefix of the
/// Cantle entry points (`<prefix>_web_new`, `<prefix>_web_frame`).
pub struct GameInfo {
    pub id: &'static str,
    pub name: &'static str,
    /// One-line description shown on the game's card.
    pub desc: &'static str,
    /// Controls shown under the canvas while the game is running.
    pub hint: &'static str,
    pub prefix: &'static str,
    /// Canvas size in Cantle cells (80x24 for every game).
    pub width: i64,
    pub height: i64,
}

/// The games in the order the page lists them.
pub const GAMES: &[GameInfo] = &[
    GameInfo { id: "snake", name: "SNAKE", desc: "Eat the apples, grow longer and never bite your own tail.", hint: "Arrows or WASD turn, P pause, R restart, Q back to the list", prefix: "snake", width: 80, height: 24 },
    GameInfo { id: "breakout", name: "BREAKOUT", desc: "Clear six rows of bricks with a bouncing ball and a sliding paddle.", hint: "Left/Right move, Space launches, P pause, R reset, Q back", prefix: "brk", width: 80, height: 24 },
    GameInfo { id: "pong", name: "PONG", desc: "First to seven points against a computer paddle that reads your shots.", hint: "Up/Down move, Space serves, P pause, Q back", prefix: "pong", width: 80, height: 24 },
    GameInfo { id: "platformer", name: "PLATFORMER", desc: "Run, jump and collect the coins across two tile-map levels.", hint: "Arrows or AD move, Space jumps, P pause, R restart, Q back", prefix: "plat", width: 80, height: 24 },
    GameInfo { id: "tetris", name: "TETRIS", desc: "A ten by twenty well, seven pieces, a ghost preview and a bag randomiser.", hint: "Left/Right move, Up rotates, Down soft drops, Space hard drops, P pause, R restart, Q back", prefix: "tet", width: 80, height: 24 },
    GameInfo { id: "shooter", name: "STAR PATROL", desc: "Hold the line against raiders from the right; eight kills start the next wave.", hint: "Arrows or WS move, hold Space to fire, P pause, R restart, Q back", prefix: "shot", width: 80, height: 24 },
];

/// The Cantle sources bundled into the player, in dependency order.
const SOURCES: &[(&str, &str)] = &[
    ("random", include_str!("../../../packages/random/src/random.cnt")),
    ("game", include_str!("../../../packages/game/src/game.cnt")),
    ("snake", include_str!("../../../examples/games/src/snake.cnt")),
    ("breakout", include_str!("../../../examples/games/src/breakout.cnt")),
    ("pong", include_str!("../../../examples/games/src/pong.cnt")),
    ("platformer", include_str!("../../../examples/games/src/platformer.cnt")),
    ("tetris", include_str!("../../../examples/games/src/tetris.cnt")),
    ("shooter", include_str!("../../../examples/games/src/shooter.cnt")),
];

/// True for the import lines that must go when the files are merged into one
/// module: the package imports (every item is local now), the game imports of
/// the toolkit and each game's command-line `main`.
fn is_stripped(line: &str) -> bool {
    let t = line.trim_start();
    if t.starts_with("fn main(") || t.starts_with("pub fn main(") {
        return true;
    }
    let imports = ["use game", "use random", "pub use random", "use snake", "use breakout", "use pong", "use platformer", "use tetris", "use shooter", "use menu"];
    imports.iter().any(|p| t.starts_with(p))
}

/// Merges the bundled Cantle files into one module: the `use std.*` lines of
/// every file are collected (without duplicates) at the top, package and game
/// imports plus `fn main` are dropped, and the rest is concatenated in order.
pub fn bundle_source() -> String {
    let mut imports: Vec<String> = Vec::new();
    let mut body = String::new();
    for (_, src) in SOURCES {
        for line in src.lines() {
            let t = line.trim();
            if t.starts_with("use std.") {
                if !imports.iter().any(|u| u == t) {
                    imports.push(t.to_string());
                }
                continue;
            }
            if is_stripped(line) {
                continue;
            }
            body.push_str(line);
            body.push('\n');
        }
        body.push('\n');
    }
    let mut out = String::new();
    for u in &imports {
        out.push_str(u);
        out.push('\n');
    }
    out.push('\n');
    out.push_str(&body);
    out
}

/// Keeps only the characters a key list can contain (`a-z`, `0-9`, `+`), so a
/// key string can be pasted into a Cantle string literal safely.
pub fn sanitize_keys(keys: &str) -> String {
    keys.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '+')
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Metadata of the games as JSON, for the page's game picker.
pub fn games_json() -> String {
    let mut out = String::from("[");
    for (i, g) in GAMES.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&format!(
            "{{\"id\":\"{}\",\"name\":\"{}\",\"desc\":\"{}\",\"hint\":\"{}\",\"width\":{},\"height\":{}}}",
            g.id, g.name, g.desc, g.hint, g.width, g.height
        ));
    }
    out.push(']');
    out
}

/// A loaded player: one interpreter that holds the game state between frames.
///
/// Every call evaluates a statement fragment (`var __g = ...`,
/// `<prefix>_web_frame(__g, keys, dt)`) in the REPL scope of the interpreter,
/// which is what keeps `__g` alive between frames. The interpreter reads
/// function names out of the source text by span, so a fragment is evaluated
/// against the *whole* module text with the fragment appended: `bundle` is
/// that text and `blank` is the same text with every character turned into a
/// space (newlines kept), so the fragment parser sees only the new statement
/// while every span still points at the right offset in `bundle`.
pub struct Player {
    host: Rc<RefCell<ModuleHost>>,
    interp: Interpreter,
    bundle: String,
    blank: String,
    prefix: &'static str,
    has_state: bool,
}

impl Player {
    /// Loads the bundled module. The parse and module check happen once.
    pub fn new() -> Result<Player, String> {
        let mut bundle = bundle_source();
        if !bundle.ends_with('\n') {
            bundle.push('\n');
        }
        // Same byte length as `bundle` (spans are byte offsets, and the
        // sources contain multi-byte box-drawing and symbol characters).
        let blank: String = bundle
            .bytes()
            .map(|b| if b == b'\n' { '\n' } else { ' ' })
            .collect();
        let loaded = ModuleHost::load_eval(FILE, Path::new("."), bundle.clone(), ModuleEnv::empty()).map_err(|f| match f {
            LoadFailure::Parse { diagnostics, .. } => diagnostics
                .iter()
                .filter(|d| d.is_error())
                .map(|d| format!("{}: {}", d.code, d.message))
                .collect::<Vec<_>>()
                .join("\n"),
            LoadFailure::Module(e) => e.render(),
        })?;
        let interp = Interpreter::with_host(loaded.host.clone(), loaded.entry, Vec::new()).with_io_prelude();
        Ok(Player { host: loaded.host, interp, bundle, blank, prefix: "", has_state: false })
    }

    /// The number of modules in the loaded host (one: the merged bundle).
    pub fn module_count(&self) -> usize {
        self.host.borrow().modules.len()
    }

    /// Starts game `id` with `seed`: evaluates `<prefix>_web_new(seed)` and
    /// keeps the result in the interpreter's `__g` variable.
    pub fn load(&mut self, id: &str, seed: i64) -> Result<(), String> {
        let info = GAMES.iter().find(|g| g.id == id).ok_or_else(|| format!("unknown game: {id}"))?;
        let src = if self.has_state {
            format!("__g = {}_web_new({seed})", info.prefix)
        } else {
            format!("var __g = {}_web_new({seed})", info.prefix)
        };
        self.eval(&src)?;
        self.prefix = info.prefix;
        self.has_state = true;
        Ok(())
    }

    /// Runs one frame of the current game: `<prefix>_web_frame(__g, keys, dt)`.
    /// The frame prints its canvas commands, which the wasm host captures.
    pub fn frame(&mut self, keys: &str, dt_ms: i64) -> Result<(), String> {
        if self.prefix.is_empty() {
            return Err("no game loaded".to_string());
        }
        let dt = dt_ms.clamp(0, 250);
        let src = format!("{}_web_frame(__g, \"{}\", {dt})", self.prefix, sanitize_keys(keys));
        self.eval(&src).map(|_| ())
    }

    /// Evaluates a Cantle statement fragment against the live game state.
    pub fn eval(&mut self, src: &str) -> Result<Option<Value>, String> {
        let mut full = String::with_capacity(self.bundle.len() + src.len() + 1);
        full.push_str(&self.bundle);
        full.push_str(src);
        let mut padded = String::with_capacity(full.len());
        padded.push_str(&self.blank);
        padded.push_str(src);
        let frag = parse_fragment(&padded, FILE);
        if frag.has_errors() {
            let msgs: Vec<String> = frag
                .diagnostics
                .iter()
                .filter(|d| d.is_error())
                .map(|d| format!("{}: {}", d.code, d.message))
                .collect();
            return Err(msgs.join("\n"));
        }
        match self.interp.eval_repl(&frag.tree, &full) {
            Ok(v) => Ok(v),
            Err(RunError::Runtime(e)) => Err(self.interp.render_error(&e)),
            Err(RunError::Exit(code)) => Err(format!("the game stopped with exit code {code}")),
        }
    }
}

// ---------------------------------------------------------------------------
// WebAssembly host: output capture and the C ABI used by games/index.html
// ---------------------------------------------------------------------------
#[cfg(target_arch = "wasm32")]
mod host {
    use std::cell::{Cell, RefCell};

    thread_local! {
        /// Output of the frame that is running (`std.io.print`).
        static OUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
        /// The buffer the page reads: a frame's canvas commands or an error.
        static RESULT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
        /// 0 when the last call succeeded, 1 when it returned an error.
        static STATUS: Cell<u32> = const { Cell::new(0) };
        static PLAYER: RefCell<Option<super::Player>> = const { RefCell::new(None) };
    }

    fn set_result(bytes: &[u8]) -> usize {
        RESULT.with(|r| {
            let mut r = r.borrow_mut();
            r.clear();
            r.extend_from_slice(bytes);
            r.len()
        })
    }

    fn set_status(code: u32) {
        STATUS.with(|s| s.set(code));
    }

    /// Called by the interpreter for every `std.io.print` / `println` on wasm.
    #[no_mangle]
    pub extern "C" fn cantle_host_write(ptr: *const u8, len: usize, stream: u32) {
        if ptr.is_null() || len == 0 || stream == 1 {
            return;
        }
        let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
        OUT.with(|b| b.borrow_mut().extend_from_slice(bytes));
    }

    /// Allocates `len` bytes for the page to copy a string into.
    #[no_mangle]
    pub extern "C" fn game_alloc(len: usize) -> *mut u8 {
        let mut buf = Vec::<u8>::with_capacity(len.max(1));
        let ptr = buf.as_mut_ptr();
        std::mem::forget(buf);
        ptr
    }

    /// Frees a buffer returned by [`game_alloc`].
    ///
    /// # Safety
    /// `ptr` must come from [`game_alloc`] with the same `len`.
    #[no_mangle]
    pub unsafe extern "C" fn game_free(ptr: *mut u8, len: usize) {
        if !ptr.is_null() {
            drop(Vec::from_raw_parts(ptr, 0, len.max(1)));
        }
    }

    fn read_str<'a>(ptr: *const u8, len: usize) -> &'a str {
        if ptr.is_null() || len == 0 {
            return "";
        }
        let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
        std::str::from_utf8(bytes).unwrap_or("")
    }

    /// The game list as JSON. Returns its length; the text stays readable
    /// through [`game_result_ptr`].
    #[no_mangle]
    pub extern "C" fn game_list() -> usize {
        set_status(0);
        set_result(super::games_json().as_bytes())
    }

    /// Creates the player (the first call parses the bundled Cantle module) and
    /// starts game `id` with `seed`. Returns the length of the error text, or 0
    /// on success; [`game_status`] is 1 when there was an error.
    #[no_mangle]
    pub extern "C" fn game_load(id_ptr: *const u8, id_len: usize, seed: i32) -> usize {
        let id = read_str(id_ptr, id_len).to_string();
        let outcome = PLAYER.with(|p| {
            let mut p = p.borrow_mut();
            if p.is_none() {
                match super::Player::new() {
                    Ok(player) => *p = Some(player),
                    Err(e) => return Err(e),
                }
            }
            match p.as_mut() {
                Some(player) => player.load(&id, seed as i64),
                None => Err("the player could not be created".to_string()),
            }
        });
        match outcome {
            Ok(()) => {
                set_status(0);
                set_result(&[]);
                0
            }
            Err(e) => {
                set_status(1);
                set_result(e.as_bytes())
            }
        }
    }

    /// Runs one frame of the loaded game with `keys` (for example
    /// `left+space`) and `dt_ms` milliseconds. Returns the length of the canvas
    /// command list (or of the error text when [`game_status`] is 1).
    #[no_mangle]
    pub extern "C" fn game_frame(keys_ptr: *const u8, keys_len: usize, dt_ms: i32) -> usize {
        let keys = read_str(keys_ptr, keys_len).to_string();
        OUT.with(|b| b.borrow_mut().clear());
        let outcome = PLAYER.with(|p| match p.borrow_mut().as_mut() {
            Some(player) => player.frame(&keys, dt_ms as i64),
            None => Err("no game loaded".to_string()),
        });
        match outcome {
            Ok(()) => {
                let text = OUT.with(|b| b.borrow().clone());
                set_status(0);
                set_result(&text)
            }
            Err(e) => {
                set_status(1);
                set_result(e.as_bytes())
            }
        }
    }

    /// Pointer to the text produced by the last [`game_list`], [`game_load`]
    /// or [`game_frame`].
    #[no_mangle]
    pub extern "C" fn game_result_ptr() -> *const u8 {
        RESULT.with(|r| r.borrow().as_ptr())
    }

    /// 0 when the last call succeeded, 1 when it returned an error.
    #[no_mangle]
    pub extern "C" fn game_status() -> u32 {
        STATUS.with(|s| s.get())
    }
}
