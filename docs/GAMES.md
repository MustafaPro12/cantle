# Games in Cantle

Cantle ships a 2D game toolkit, six playable example games and a browser player that runs
the very same game code in a tab. You write the game once — a state, a step function and a
draw function — and the toolkit runs it in the terminal (full-screen colours, raw keys), as
plain-text frames for tests and CI, or in the browser through a small WebAssembly player.

```cantle
use game.*

fn main() {
    let opts = Options::parse(std.env.args())
    if print_help(opts, "Paddle", "controls: left / right move, Q quit") { return }
    var x = 18
    var best = 0
    var canvas = Canvas::for_backend(backend_kind_of(opts.backend), 40, 16, Color::hex(0x0a0e1a))
    let update = |input: Input, dt: Int| {
        x = clamp_int(x + input.axis_x() * 2, 0, 36)
        if x > best { best = x }
        return !input.pressed(KEY_Q)
    }
    let render = || {
        canvas.clear()
        canvas.box(0, 15, 40, 1, Color::hex(0x223355), "-")
        canvas.box(x, 14, 4, 1, Color::gold(), "=")
        canvas.text(1, 0, "X {x} BEST {best}", Color::white())
        return canvas
    }
    let backend = run_game(opts, 40, 16, Color::hex(0x0a0e1a), update, render)
    report_summary(opts, backend, "game=paddle x={x}")
}
```

```sh
cantle run paddle.cnt                                   # play in the terminal
cantle run paddle.cnt -- --backend ascii --keys "right:20" --frames 20 --quiet --summary
# summary: game=paddle x=36 frames=20 ms_per_frame=1.44 fps=694 bytes=0 cells=0
```

The project's `Cantle.toml` lists the toolkit and the `random` package it builds on
(`cantle add game random`, or path dependencies such as
`game = { path = "../../packages/game" }` and `random = { path = "../../packages/random" }`).

![Star Patrol running in the browser player](../games/verify/shooter.png)

## What is in the box

| Where | What it is |
| --- | --- |
| `packages/game/` | The `game` package: canvas, backends, input, physics, tile maps, sprites, particles, scores, scenes, options and the fixed-timestep loop. 58 tests. |
| `examples/games/` | Six complete games — Snake, Breakout, Pong, Platformer, Tetris, Star Patrol — and a launcher menu, with 74 behaviour tests. See [`examples/games/README.md`](../examples/games/README.md). |
| `games/` | The static browser player: `index.html` + `cantle_games.wasm` (the interpreter plus the bundled sources), the `player/` crate that builds it, and the headless-Chromium check in `games/verify/`. See [`games/README.md`](../games/README.md). |
| `docs/GAMES.md` | This guide. |

The toolkit depends on `random` and re-exports it, so `use game.*` gives you `Rng` too.

## The shape of a game

Every example follows the same four parts. Keeping them separate is what makes a game
testable without a terminal and playable in two places at once.

```cantle
use game.*

// 1. State: everything that changes during a run.
pub struct PaddleState {
    pub x: Int,
    pub score: Int,
    pub rng: Rng,
}

// 2. Reset: a fresh state, or back to the start of a run.
pub fn paddle_new(seed: Int) -> PaddleState {
    return PaddleState { x: 18, score: 0, rng: Rng::from_seed(seed) }
}

// 3. Step: advance one fixed logic step and return false to quit.
pub fn paddle_step(inout s: PaddleState, input: Input, dt: Int) -> Bool {
    s.x = clamp_int(s.x + input.axis_x() * 2, 0, 36)
    if input.pressed(KEY_SPACE) { s.score = s.score + 10 }
    return !input.pressed(KEY_Q)
}

// 4. Draw: paint the frame on any canvas.
pub fn paddle_draw(s: PaddleState, inout c: Canvas) {
    c.box(s.x, 14, 4, 1, Color::gold(), "=")
    c.text(1, 0, "SCORE {s.score}", Color::white())
}

fn main() { paddle_run(Options::parse(std.env.args())) }
```

`paddle_run` is the handful of lines from the quick start at the top of this page: it
builds the canvas with `Canvas::for_backend`, passes `paddle_step` and `paddle_draw` to
`run_game`, and calls `report_summary` when the game ends. Keeping the rules in
`paddle_step`, which takes only a state and an `Input`, is what lets a test drive them
directly:

```cantle
use std.test.assert_eq

test "the paddle stops at the right wall" {
    var s = paddle_new(1)
    var input = Input::new()
    input.update(key_mask("right"))
    var i = 0
    while i < 40 {
        paddle_step(s, input, 33)
        i = i + 1
    }
    assert_eq(s.x, 36)
}
```

## Canvas: one set of drawing calls, three backends

Games draw in **logical units**: the examples use an 80 × 24 grid of cells (one character
each), which the terminal paints as characters and the browser paints as a 960 × 576
canvas (each cell is 12 × 24 pixels). Nothing in a game talks to a terminal or a browser
directly; it draws on a `Canvas`.

```cantle
var canvas = Canvas::for_backend(backend_kind_of(opts.backend), 80, 24, Color::hex(0x0a0e1a))
```

`for_backend` returns a **web canvas** (a list of drawing commands) for the web backend
and a **cell canvas** (a grid of glyphs with colours) for the terminal and ascii backends.
You can also build either yourself with `Canvas::web(w, h, bg)` and
`Canvas::cell(w, h, bg, plain)`; `plain` makes shapes write a visible glyph (`#`, `o`,
`·`) so plain-text frames stay readable.

| Call | What it draws |
| --- | --- |
| `rect(x, y, w, h, color)` | Filled rectangle of cells, background colour. |
| `box(x, y, w, h, color, glyph)` | Filled rectangle; plain-text frames write `glyph` into the cells. |
| `rect_f(x, y, w, h, color)` | Filled rectangle from float coordinates (rounded to cells). |
| `panel(x, y, w, h, fill, border, glyph)` | Filled rectangle with a border around it. |
| `frame_rect(x, y, w, h, color)` / `frame_rect_f(...)` | Rectangle outline only. |
| `pixel(x, y, color)` | One cell. |
| `points(xs, ys, colors)` | Many cells in one call (a starfield, a particle burst). `colors` is one colour for all or one per point. Much cheaper than repeated `pixel` calls on cell canvases. |
| `circle(cx, cy, r, color)` | Filled circle in float cell coordinates. |
| `line(x0, y0, x1, y1, color)` | A line between two float points. |
| `text(x, y, s, color)` | Text with the top-left corner at cell `(x, y)`. |
| `text_scaled(x, y, s, color, scale)` | Text with a size multiplier (1–3; web canvases scale the glyphs, cell canvases draw at 1). |
| `text_centered(y, s, color)` | Text centred horizontally on the canvas row `y`. |
| `sprite(x, y, art, palette)` / `draw_sprite(x, y, sp, palette)` | Character art (rows separated by newlines, spaces and `.` transparent) coloured through `palette`, for example `"a=#ff0000;b=#00ff00"`. |
| `draw_sprite_scaled(x, y, sp, palette, scale)` | A parsed sprite with a size multiplier (web canvases; cell canvases draw at 1). |
| `encode()` | The recorded web commands, one per line (web canvases). |
| `render_text()` | The frame as plain text, one line per row (cell canvases). |

Coordinates outside the canvas are clipped, so a game never has to bounds-check its own
drawing. `Color` is a 24-bit RGB value: `Color::hex(0xffd040)`, `Color::hex_str("#ffd040")`,
`Color::rgb(255, 208, 64)`, named colours (`Color::gold()`, `Color::sky()`, `Color::lime()`,
`Color::paper()`, …), plus `lerp(other, t)`, `darken(f)`, `lighten(f)` and
`hex_string()`.

### The frame cycle: `clear`, draw, present

At the start of every frame the game calls `canvas.clear()`, draws the frame, and the
backend presents the result. On a cell canvas `clear` blanks only the cells that were
drawn last frame and the terminal backend repaints only the cells that actually changed,
so a mostly static screen costs almost nothing to redraw.

A static background should not be redrawn every frame. Draw it once, call
`canvas.freeze()`, and `clear` will restore that frozen layer instead of blanking it:

```cantle
canvas.clear()
draw_backdrop(canvas)   // walls, HUD frame, level art
canvas.freeze()
// later frames
canvas.clear()          // background is back
draw_moving_things(canvas)
```

To change the frozen layer itself (erase a collected coin, a destroyed brick), use
`canvas.layer_box(x, y, w, h, color, glyph)`: it edits the layer, so the change survives
every `clear`. On a web canvas the frozen commands are simply replayed after the clear
command.

## Input

Keys are bits in an integer mask. `key_mask("left+space")` builds a mask from names,
`parse_keys` accepts the same syntax, and the constants `KEY_UP`, `KEY_DOWN`, `KEY_LEFT`,
`KEY_RIGHT`, `KEY_SPACE`, `KEY_ENTER`, `KEY_ESCAPE`, `KEY_W`, `KEY_A`, `KEY_S`, `KEY_D`,
`KEY_Q`, `KEY_P`, `KEY_R`, `KEY_Z`, `KEY_X`, `KEY_C`, `KEY_E`, `KEY_1` … `KEY_6` index
them. `key_name(index)` and `key_index(name)` convert between the two.

```cantle
pub fn step(inout s: GameState, input: Input, dt: Int) -> Bool {
    let dx = input.axis_x()          // -1, 0 or 1 from Left/Right and A/D
    let dy = input.axis_y()          // -1, 0 or 1 from Up/Down and W/S
    if input.is_down(KEY_SPACE) { s.charge = s.charge + dt }
    if input.is_pressed(KEY_SPACE) { jump(s) }       // true only on the frame it went down
    if input.is_released(KEY_SPACE) { release(s) }
    if input.pressed(KEY_P) { s.paused = !s.paused }
    return !input.pressed(KEY_Q)
}
```

| Method | Meaning |
| --- | --- |
| `down(key)` / `is_down(key)` | The key is held right now. |
| `pressed(key)` / `is_pressed(key)` | The key went down this frame (an edge). |
| `released(key)` / `is_released(key)` | The key was let go this frame. |
| `any_down()` / `any_pressed()` | Any key at all. |
| `axis_x()`, `axis_y()`, `dir_x()`, `dir_y()` | Integer or float direction from the arrows and WASD. |
| `update(mask)` | Start a new frame from a fresh mask (the terminal backend does this for you). |
| `with_prev(prev, mask)` | Build an input from the previous frame's mask and this frame's mask. Use it when frames are sampled one at a time, as in the browser player. |
| `clear_edges()` | Keep the held keys but forget the press/release edges (used between the fixed steps of one browser frame). |
| `reset()` | Release everything. |

Held versus pressed is the difference between "move while held" and "jump once". The
terminal backend updates the mask once per logic step, so the edges behave naturally. The
browser sends the keys that are held right now with no history, so a web frame builds its
input with `Input::with_prev(s.keys_prev, key_mask(keys))` and stores `s.keys_prev =
input.held`; without that a held key would look freshly pressed on every frame.

## Time: the loop, fixed steps, tweens

`run_game(opts, width, height, bg, update, render)` owns the loop. `update(input, dt_ms)`
is the step function described above; `render()` returns the canvas to present. In the
terminal the loop ticks the wall clock, asks a `FixedStep` how many logic steps are due,
runs them, renders once and sleeps until the next frame. With scripted keys (`--keys`) or
the ascii backend it runs one step per frame, with no sleeping, so runs are deterministic.

`Options::parse(std.env.args())` reads the shared options every example accepts:

| Option | Meaning |
| --- | --- |
| `--backend term\|ascii\|web` (or `-b`) | `term` (default): full-screen ANSI terminal. `ascii`: plain text frames printed to stdout. `web`: the canvas command stream, used by the browser player. |
| `--keys SCRIPT` | Scripted input: `"right:30,down:10,space"` holds right for 30 frames, down for 10 and space for 1. `right+space:20` holds both. |
| `--frames N` | Stop after N frames (0 = until the player quits). |
| `--fps N` | Logic steps per second, default 30, clamped to 1–120. |
| `--seed N` | Random seed; 0 picks one from the clock. |
| `--quiet` / `-q` | Ascii backend: print no frames. |
| `--summary` | Print one summary line at exit: `summary: <text> frames=N ms_per_frame=X fps=Y bytes=Z cells=C`. |
| `--snapshot FILE` | Ascii backend: write every frame to a file. |
| `--scores FILE` | Score table path (default `.cantle_game_scores/<game>.tsv`). |
| `-h`, `--help` | `print_help(opts, title, controls)` prints the title, controls and option list and returns true. |

`ms_per_frame` is measured work (update plus render, sleep excluded), so the summary's
`fps` is the rate the loop could sustain, not the rate it was paced to. `Backend` exposes
the same numbers as `avg_frame_ms()`, `fps_estimate()`, `frames`, `bytes_out`,
`cells_written` and `busy_ns`.

When you write your own loop (the browser player does), the toolkit still helps:
`Clock::tick()` returns the milliseconds since the last tick, clamped to 0–250 so a pause
does not cause a burst of catch-up steps; `FixedStep::new(fps)` has `step_ms`,
`advance(elapsed_ms)` (returns how many steps to run, at most `max_steps`),
`reset()` and `dt()` (the step in seconds).

For menus and effects, `Tween::new(from, to, duration_ms, kind)` with `update(dt_ms)`
gives a `value`, `progress()` and a `done` flag. The easing kinds are `EASE_LINEAR`,
`EASE_IN_QUAD`, `EASE_OUT_QUAD`, `EASE_IN_OUT_QUAD`, `EASE_IN_CUBIC`, `EASE_OUT_CUBIC`,
`EASE_IN_OUT_CUBIC`, `EASE_OUT_BACK`, `EASE_OUT_BOUNCE` and `EASE_OUT_ELASTIC`, usable
directly as `ease(kind, t)` or the named `ease_out_bounce(t)` functions.

## Math, collision and physics

Small helpers keep game code free of `std.math` imports: `clamp`, `clamp_int`, `lerp`,
`sign`, `move_toward(cur, target, delta)`, `wrap_int`, `wrap_f`, `snap`, `sin_f`, `cos_f`,
`atan2_f`, `sqrt_f`, `abs_f`, `pow_f`, `max_int`, `min_int`, `max_f`, `min_f`.

`Vec2` (`add`, `sub`, `scale`, `dot`, `length`, `distance`, `normalize`, `perp`,
`rotate`, `angle`, `lerp`, `clamp_length`, `from_angle`) and `IVec2` (integer cells)
cover most vector work. `Rect::new(x, y, w, h)` has `left/right/top/bottom`,
`center_x/center_y/center`, `contains(point)`, `intersects(other)` (touching counts),
`overlaps(other)` (touching does not), `intersection(other)`, `inflated(dx, dy)`,
`translated(dx, dy)` and `moved_to(x, y)`.

Collision tests work on rectangles and circles directly: `aabb(a, b)`,
`point_in_rect(p, r)`, `circle_circle(ax, ay, ar, bx, by, br)`,
`circle_rect(cx, cy, r, rect)` and `penetration(a, b)` (the overlap rectangle of two
boxes, or `None`).

For platformers, `Body` is an axis-aligned box with `x, y, w, h, vx, vy, ax, ay, gravity,
friction, bounce, max_speed`. `integrate(dt)` (or `integrate_ms(dt_ms)`) applies
acceleration, gravity, friction and the speed limit and moves the body; `bounce_x`,
`bounce_y`, `bounce_bounds(rect)` and `stop` do what their names say. Moving through a
tile map is a separate call so fast bodies cannot tunnel:

```cantle
var body = Body::new(6.0, 12.0, 2.0, 2.0)
body.gravity = 30.0
// every step:
body.vy = clamp(body.vy, -30.0, 30.0)
let res = move_with_tiles(body, s.map, body.vx * dt_f, body.vy * dt_f)
if res.on_floor { body.vy = 0.0; s.on_floor = true }
if res.hit_ceiling && body.vy < 0.0 { body.vy = 0.0 }
```

`move_with_tiles(body, map, dx, dy)` returns a `MoveResult { hit_x, hit_y, on_floor,
hit_ceiling }`; `body_on_floor(body, map)` is a quick "is there ground just below me"
check. The platformer example adds the usual comforts on top: coyote time (a few
milliseconds of grace after leaving a ledge) and jump buffering (a jump pressed just
before landing still fires).

## Sprites and tile maps

`Sprite::parse(art)` turns character art into rows (`w`, `h`, `at(cx, cy)`, `joined()`).
Draw it with `canvas.draw_sprite(x, y, sprite, "a=#ff8800;b=#ffffff")`; spaces and dots
are transparent, and characters missing from the palette draw white.

Levels are tile maps. A `TileSet` defines tile kinds once — `define(key, glyph, fg, bg,
flags)` returns the tile id; a `flags` string containing `"solid"` makes the tile block
movement and the whole string is kept as the tile's `tag` (`"coin"`, `"hazard"`, `"goal"`,
`"spawn"`, `"enemy"`, …) for your own logic:

```cantle
var ts = TileSet::new()
let wall = ts.define("#", "█", Color::hex(0x3b4a7a), Color::hex(0x1a2040), "solid")
let coin = ts.define("o", "●", Color::gold(), Color::hex(0x0a0e1a), "coin")
let map = TileMap::from_art(level_art, 1.0, ts)     // one character per cell
```

`TileMap` answers `in_bounds`, `at`, `is_solid` (cells outside the map are solid),
`is_open`, `tag_at`, `has_tag`, `rect_solid(rect)` (any solid cell overlapping a
rectangle in world units), `col_of(x)` / `row_of(y)`, `each_cell_in(rect, |cx, cy, tag|
…)` and the mutators `set`, `set_solid`, `clear_cell`. `compile_map(map)` pre-computes
the map into `TextOp` runs (consecutive tiles with the same colours become one string)
and `draw_ops(canvas, ops, cam_x, cam_y, view_w, view_h, map_bg)` draws them scrolled by
a camera cell offset and clipped to the view. `layer_box` erases a collected tile from
the frozen layer, so the level does not need to be redrawn every frame.

## Particles

`Particles::new(seed)` is a small emitter with its own random generator.
`burst(x, y, count, speed, life, color)` sprays in all directions, `burst_dir(x, y, count,
speed, life, color, dx, dy, spread)` in a cone around `(dx, dy)` with half-angle
`spread` in radians. `update(dt)` moves them and drops the dead ones; `draw(canvas)` and
`draw_at(canvas, ox, oy)` draw them, fading toward black as their life runs out;
`count()` and `clear()` complete the set.

## Scores

`ScoreEntry { name, score }` is one row. `save_scores(path, entries)` writes one
`name<TAB>score` line per entry (creating the directory), `load_scores(path)` reads it
back (a missing file is an empty table), `add_score(entries, name, score, limit)` inserts,
sorts high to low and trims, `best_score(entries)` is the top score, and
`format_scores(entries, limit)` returns `"1. NAME  1200"` lines. `default_score_path(game)`
is `.cantle_game_scores/<game>.tsv` (or `$CANTLE_GAME_SCORES` when that is set).

## Scenes

`SceneStack<T>` holds a stack of named scenes with their own data, for a menu → game →
game-over flow. `push(name, data)` pauses the scene below and makes the new one active,
`pop()` returns to the previous one, `replace(name, data)` and `reset(name, data)` swap
the top or the whole stack, and `depth()`, `top_name()`, `top_data()`, `contains(name)`,
`set_paused(bool)` and `is_paused()` inspect it. Only the top scene is meant to run; the
stack itself does not call anything.

## Scripted input and testing

`script_parse("right:30,down:10,space")` turns a key script into spans, and
`script_mask_at(script, frame)` gives the mask held on any frame. That is what `--keys`
uses, and it is also handy in tests. The example games keep their behaviour in plain
functions (`snake_new`, `snake_step`, `snake_draw`), so `cantle test` in
`examples/games/` checks real rules — collisions, scoring, level-ups, game over — by
building a state, feeding it `Input` values and looking at the result, with no terminal
involved. There are 74 such tests; `packages/game/tests/game_test.cnt` adds 58 for the
toolkit itself (key masks, colours, canvas rasterisation, collision, tile maps, bodies,
particles, scores, scenes, scripts, options and the ascii backend).

## Running in the browser

The browser player in [`games/`](../games/README.md) runs the games on the Cantle
interpreter compiled to WebAssembly. A game takes part by providing two functions:

```cantle
pub fn snake_web_new(seed: Int) -> SnakeState { return snake_new(seed) }

pub fn snake_web_frame(inout s: SnakeState, keys: String, dt_ms: Int) {
    var input = Input::with_prev(s.keys_prev, key_mask(keys))
    s.keys_prev = input.held
    s.acc_ms = s.acc_ms + dt_ms
    var steps = 0
    while s.acc_ms >= SNAKE_STEP && steps < 4 {
        s.acc_ms = s.acc_ms - SNAKE_STEP
        snake_step(s, input, SNAKE_STEP)
        input.clear_edges()
        steps = steps + 1
    }
    var c = Canvas::web(SNAKE_W, SNAKE_H, Color::hex(SNAKE_BG))
    c.clear()
    snake_backdrop(c)
    c.freeze()
    snake_draw(s, c)
    std.io.print(c.encode())
}
```

`keys` is the set of keys held this frame (`"left+space"`), `dt_ms` the time since the
last frame (the player clamps it to 0–250 ms). The frame function runs at most four fixed
steps, calls `input.clear_edges()` after each so a press edge is delivered once, draws and
prints the canvas commands. The page paints them on a 2D canvas. The command stream is
seven line types: `C #rrggbb` (clear), `R x y w h #rrggbb` (filled rectangle),
`B x y w h #rrggbb` (outline), `O cx cy r #rrggbb` (circle), `L x0 y0 x1 y1 #rrggbb`
(line), `T x y scale #rrggbb text` (text) and `S x y scale palette art` (sprite, rows
joined with `|`). `games/player/build.sh` rebuilds the module from the current sources and
`node games/verify/verify.mjs` checks the page in headless Chromium; both are described in
[`games/README.md`](../games/README.md).

## Performance

Measured with the release `cantle` on the sandbox (aarch64 Linux), ascii backend,
`--quiet --summary`, 300 frames, `--seed 3`. `ms_per_frame` is update plus render work
only. The first table holds a key (`--keys "right"`) for the whole run, median of three
runs; the second holds no keys.

| Game | ms / frame (key held) | fps the loop could sustain | ms / frame (no keys) |
| --- | ---: | ---: | ---: |
| Snake | 2.82 | 354 | 2.32 |
| Breakout | 3.07 | 326 | 2.98 |
| Pong | 3.34 | 299 | 3.01 |
| Platformer | 4.94 | 202 | 3.90 |
| Tetris | 3.96 | 253 | 3.42 |
| Star Patrol | 8.16 | 123 | 6.40 |

In the browser (headless Chromium, `games/verify/stats.json`), the same games measure
2.4–5.3 ms of Cantle time per frame; see the table and the notes on headless frame rates
in [`games/README.md`](../games/README.md#verification). Both are comfortably inside a
30 fps (33 ms) step and inside a 60 Hz (16.7 ms) frame for the heavier games.

## Limits

- **No native GPU engine, no 3D.** Everything is drawn through the toolkit's canvas: a
  cell grid in the terminal, a 2D canvas in the browser. There are no shaders, no
  hardware-accelerated renderer, no 3D meshes and no texture pipeline; the "sprites" are
  character art. A native GPU game engine and 3D are not part of this step.
- **Cantle is interpreted.** The games run on the tree-walking interpreter in the
  terminal and in the browser; there is no native code generation for the toolkit yet.
  The numbers above show the interpreter is fast enough for 2D games of this size.
- **The browser player has no audio, no gamepads, no touch input and no saved scores**,
  and its canvas is a fixed 80 × 24 cell grid scaled to 960 × 576 pixels.
- **Terminal input is keyboard only** and needs a real terminal for raw mode; without a
  tty the terminal backend falls back to reading one command per line.
- **Scores are plain TSV files** in `.cantle_game_scores/`; there is no online
  leaderboard.
