# Cantle Game Pak — the browser player

Six small 2D games written in Cantle, playable in any modern browser from this folder.
Nothing is re-implemented in JavaScript: the six game sources, the `game` toolkit and the
`random` package are bundled into one Cantle module, compiled to WebAssembly, and run by
the Cantle interpreter one frame per animation frame. The page only sends the keyboard
state and paints the canvas commands the game prints.

![The game picker](verify/menu.png)

## Play it

Browsers refuse to fetch a `.wasm` file from `file://`, so serve this folder over HTTP:

```sh
cd games
python3 -m http.server 8766
# open http://127.0.0.1:8766/
```

Pick a game with the mouse or with keys `1`–`6`. Inside a game: arrow keys or `WASD` move,
`Space` is the action key, `P` pauses, `R` restarts, and `Q` or `Esc` returns to the list.
The line under the canvas always shows the controls of the current game.

| # | Game | Goal | Controls |
| --- | --- | --- | --- |
| 1 | **Snake** | Eat apples, grow longer, never bite your own tail | Arrows / WASD turn, `P`, `R`, `Q` |
| 2 | **Breakout** | Clear six rows of bricks, catch the falling power-ups | Left / Right move, `Space` launches |
| 3 | **Pong** | First to seven points against the computer paddle | Up / Down move, `Space` serves |
| 4 | **Platformer** | Collect the coins, avoid spikes and enemies, reach the star (two levels) | Arrows or `AD`, `Space` jumps |
| 5 | **Tetris** | A 10 × 20 well, seven pieces, a ghost piece and a bag randomiser | Left / Right, Up rotates, Down soft drops, `Space` hard drops |
| 6 | **Star Patrol** | Hold the line against raiders; eight kills start the next wave | Arrows or `WS`, hold `Space` to fire |

The same games run in a terminal with `cantle run examples/games/src/snake.cnt` (see
[`examples/games/README.md`](../examples/games/README.md)) and the launcher
`examples/games/src/menu.cnt` lists them all.

![Tetris in the browser](verify/tetris.png)

## What is in this folder

| Path | What it is |
| --- | --- |
| `index.html` | The whole player page: game picker, canvas, keyboard handling and the command painter. No dependencies, no build step. |
| `cantle_games.wasm` | The player module (about 1.26 MB): the interpreter plus the bundled Cantle sources. Rebuilt by `player/build.sh`. |
| `player/` | The Rust crate that produces the module and its native tests. |
| `verify/` | The headless-Chromium check (`verify.mjs`), its screenshots and `stats.json`. |

## How a frame works

```
requestAnimationFrame
        │  keys held + keys tapped since the last frame  →  "left+space"
        ▼
game_frame(keys, dt_ms)            wasm export
        │  <prefix>_web_frame(__g, keys, dt)
        │  the game steps its logic and prints canvas commands
        ▼
"C #0a0e1a"  "R 3 2 74 1 #223355"  "O 40 12 1 #ffd040"  "T 2 1 1 #ffffff SCORE 10" …
        │  one line per command, parsed and painted on a 960 × 576 canvas
        ▼
window.__cantle.stats  →  fps, frameMs (Cantle time per frame), frames
```

The game state lives in the interpreter between frames: `game_load` evaluates
`var __g = <prefix>_web_new(seed)` once, and every frame evaluates
`<prefix>_web_frame(__g, "keys", dt)` in the same session. `dt` is clamped to 0–250 ms,
and keys are reduced to `a-z`, `0-9` and `+` before they are pasted into the call.

A key that is held down is *down* on every frame but *pressed* only on the first one. The
page keeps a small latch so a tap shorter than a frame still reaches the game, and each
game's web entry point builds its input with `Input::with_prev(keys_prev, key_mask(keys))`
so a held key never repeats a press edge.

### Canvas commands

| Command | Meaning |
| --- | --- |
| `C #rrggbb` | Clear the canvas to a colour. |
| `R x y w h #rrggbb` | Filled rectangle, in cells (80 × 24 logical units). |
| `B x y w h #rrggbb` | Rectangle outline. |
| `O cx cy r #rrggbb` | Circle or ellipse (radii scale with the cell size). |
| `L x0 y0 x1 y1 #rrggbb` | Line. |
| `T x y scale #rrggbb text` | Text at a cell position; `scale` multiplies the character size. |
| `S x y scale palette art` | Sprite: rows of characters separated by `/`, each mapped to a colour by the palette string (`a`–`z` pairs with a hex colour). |

### The module interface

Exports used by the page: `memory`, `game_alloc(len)`, `game_free(ptr, len)`,
`game_list()`, `game_load(id_ptr, id_len, seed)`, `game_frame(keys_ptr, keys_len, dt_ms)`,
`game_result_ptr()`, `game_status()`, and `cantle_host_write(ptr, len, stream)` (the
interpreter's print hook, called back by the page). `game_list`, `game_load` and
`game_frame` return the length of a text result — game metadata as JSON, an empty string,
or the canvas commands for the frame — which stays readable through `game_result_ptr()`;
`game_status()` is 0 on success and 1 when the text is an error message.

Imports the module expects from `env`: `cantle_host_now_ms` (the wall clock),
`cantle_host_write` (forwarded to the export of the same name), and the two inert
`std.dom` hooks `cantle_host_web` and `cantle_host_web_take`.

## Rebuilding the module

```sh
cd games/player
cargo test --release            # 10 native tests: bundling, keys, game loading, frames
../player/build.sh              # from anywhere: games/player/build.sh
```

`build.sh` runs `cargo build --release --target wasm32-unknown-unknown --lib` with
`panic = "abort"` and `strip = "symbols"` set through the environment, then shrinks the
result with `wasm-opt -Oz` (Binaryen) and writes `games/cantle_games.wasm`. The module is
about 1.26 MB; without `wasm-opt` on `PATH` the script copies the plain cargo output.

The crate bundles its inputs with `include_str!`, so a rebuild always picks up the
current `packages/random/src/random.cnt`, `packages/game/src/game.cnt` and the six
`examples/games/src/<game>.cnt` files. The `.cargo/config.toml` asks the linker for an
8 MB shadow stack, because the tree-walking interpreter nests several Rust frames per
Cantle call and the tile-map and particle code goes deep.

## Adding a game to the player

1. Write `<prefix>_web_new(seed: Int) -> <State>` and
   `<prefix>_web_frame(inout s: <State>, keys: String, dt_ms: Int)` in the game's file, as
   the six existing games do: accumulate `dt_ms`, run fixed logic steps, draw on a web
   canvas and `print(c.encode())`.
2. Add a `GameInfo` row (id, name, description, controls hint, prefix, size) to `GAMES`
   and the file to `SOURCES` in `player/src/lib.rs`.
3. Rebuild with `player/build.sh` and run `node verify/verify.mjs` to confirm it loads
   and draws.

## Verification

```sh
node games/verify/verify.mjs        # from the repository root, about 35 seconds
```

The script needs Node 22+ and a Chromium binary (`/usr/bin/chromium`, or set `CHROME=`).
It serves this folder with `python3 -m http.server` (port 8770, or `CANTLE_VERIFY_PORT`),
starts headless Chromium on DevTools port 9222 (or `CANTLE_VERIFY_CDP`), opens the page,
picks every game with real mouse clicks and keyboard events, checks that the page reports
no errors and that every game draws frames, and writes:

- `verify/menu.png`, `verify/snake.png`, `verify/breakout.png`, `verify/pong.png`,
  `verify/platformer.png`, `verify/tetris.png`, `verify/shooter.png` — one screenshot per
  screen;
- `verify/stats.json` — the measured frame rate and Cantle time per frame for each game.

A recent run on the headless sandbox:

| Game | fps | Cantle ms / frame | Frames measured |
| --- | ---: | ---: | ---: |
| Snake | 60 | 2.39 | 136 |
| Breakout | 60 | 3.60 | 128 |
| Pong | 60 | 2.76 | 135 |
| Platformer | 120 | 4.71 | 180 |
| Tetris | 180 | 3.97 | 381 |
| Star Patrol | 170 | 5.28 | 484 |

Headless Chromium has no display refresh to wait for, so the frame rate is whatever the
compositor allows — numbers move from run to run (an earlier run measured 46–124 fps with
2.4–9.6 ms per frame). On a real screen the page is capped at the display's refresh rate;
what matters there is the Cantle time per frame, 2–6 ms in this table, well inside a
16.7 ms (60 Hz) frame.

## Limits

- **Interpreter, not native code.** Every frame is a tree-walking interpretation of
  Cantle source. It is fast enough for these games, but it is not a native GPU engine:
  there is no hardware-accelerated renderer, no shader pipeline and no 3D. The canvas is
  an 80 × 24 cell grid scaled to 960 × 576 pixels.
- **One canvas, no audio, no gamepads or touch.** Input is the keyboard; there is no
  sound, no vibration and no pointer input.
- **Best scores are not kept in the browser.** The terminal games save them to a TSV file
  under `.cantle_game_scores/`; the page has no storage and starts from zero each visit.
- **One game at a time, single-threaded.** The module runs on the browser's main thread;
  the games are light enough that this does not show, but a heavy game would block the
  page while its frame runs.
- **First load parses the bundle.** The first `game_load` parses and checks the merged
  Cantle module (a second or so); switching games afterwards only creates a new state.

The toolkit itself, the terminal backends and the game sources are documented in
[`docs/GAMES.md`](../docs/GAMES.md) and [`examples/games/README.md`](../examples/games/README.md).
