# Cantle example games

Six complete, playable 2D games and a launcher, written with the `game` toolkit
([`packages/game`](../../packages/game), guide in [`docs/GAMES.md`](../../docs/GAMES.md)).
Each game is one Cantle file: a state struct, a fixed-timestep step function, a draw
function, a `main` that runs it in the terminal, and a web entry point that lets the
browser player ([`games/`](../../games)) run the very same code in a tab.

![The browser player running Tetris](../../games/verify/tetris.png)

## Run them

From this folder (`examples/games/`, whose `Cantle.toml` pulls in the `game` and `random`
packages):

```sh
cantle run src/menu.cnt            # launcher: pick a game with the arrows and Enter
cantle run src/snake.cnt           # or start one directly
cantle run src/snake.cnt -- --help # title, controls and every option
```

In the terminal the game takes over the alternate screen, reads keys without waiting for
Enter, and restores your terminal on exit. `Q` quits, `P` pauses, `R` restarts.

The same files also run headless — plain-text frames (`--backend ascii`) or canvas
commands (`--backend web`) — with scripted keys, which is how the tests and the
performance numbers below were produced:

```sh
cantle run src/tetris.cnt -- --backend ascii --keys "space:3,left:10,space:4" --frames 60 --seed 3
cantle run src/shooter.cnt -- --backend ascii --keys "right" --frames 300 --quiet --summary --seed 3
# summary: game=shooter frames=300 ms_per_frame=8.16 fps=123 bytes=0 cells=0
```

| Game | File | Goal | Controls | Score |
| --- | --- | --- | --- | --- |
| **Snake** | `src/snake.cnt` | Eat apples, grow longer, avoid the walls and your own tail | Arrows / WASD steer | +10 per apple, faster every few apples |
| **Breakout** | `src/breakout.cnt` | Clear six rows (60 bricks) with a bouncing ball and a sliding paddle | Left / Right or A/D, Space launches | Points per brick, power-ups fall from broken bricks, three lives |
| **Pong** | `src/pong.cnt` | First to seven points against a computer paddle | Up / Down or W/S, Space serves | Rally counter, match to 7 |
| **Platformer** | `src/platformer.cnt` | Collect the coins, dodge spikes and patrolling enemies, reach the star — two levels | Left / Right or A/D, Space or W jumps | Coins, level clear, time |
| **Tetris** | `src/tetris.cnt` | A 10 × 20 well, seven tetrominoes, a ghost piece, a bag randomiser | Left / Right, Up or X rotates, Down soft drops, Space hard drops | 100 / 300 / 500 / 800 × level, level up every 10 lines |
| **Star Patrol** | `src/shooter.cnt` | A side-scrolling space shooter: raiders come from the right, eight kills start the next wave | Up / Down or W/S, hold Space to fire | +10 per kill, three lives, waves get faster |
| **Launcher** | `src/menu.cnt` | Lists the six games with a one-line description and a scripted demo of each | Up / Down or W/S, Enter or 1–6 plays, Q quits | — |

Every game is 80 × 24 logical cells. Best scores are saved as a small TSV file under
`.cantle_game_scores/<game>.tsv` in the working directory (`--scores FILE` to choose
another path).

## How a game is put together

All six follow the same shape, which is the recommended way to write a Cantle game:

1. **State** — one struct (`SnakeState`, `BrkState`, `PongState`, `PlatState`,
   `TetState`, `ShotState`) holding everything that changes: positions, velocities,
   timers, score, random generator, the previous frame's key mask (`keys_prev`).
2. **Reset** — `<p>_reset(inout s)` puts a state back to the start of a run; `<p>_new(seed)`
   builds a fresh state.
3. **Step** — `<p>_step(inout s, input: Input, dt: Int) -> Bool` advances the game by one
   fixed step (33 ms, 30 steps per second) and returns `false` when the player quits.
   It reads `input.is_down`, `input.is_pressed` (one-shot edges) and `input.axis_x()`.
4. **Draw** — `<p>_draw(s, inout c: Canvas)` draws the frame on any canvas; the same call
   works for the terminal cell canvas and the web command canvas.
5. **Terminal entry** — `fn main()` calls `<p>_run(Options::parse(std.env.args()))`, which
   wraps `run_game` (the toolkit's fixed-timestep loop, terminal backend, scripted keys,
   help and summary).
6. **Web entry** — `<p>_web_new(seed)` and `<p>_web_frame(inout s, keys, dt_ms)` for the
   browser player. The frame function accumulates time, runs at most four fixed steps,
   clears the input edges after each step, draws and prints the canvas commands:

   ```cantle
   pub fn snake_web_frame(inout s: SnakeState, keys: String, dt_ms: Int) {
       // `keys_prev` carries the previous frame's mask so a held key is a press
       // edge only once, exactly like the terminal backend.
       var input = Input::with_prev(s.keys_prev, key_mask(keys))
       s.keys_prev = input.held
       s.acc_ms = s.acc_ms + dt_ms
       if s.acc_ms < SNAKE_STEP {
           snake_step(s, input, 0)
       } else {
           var steps = 0
           while s.acc_ms >= SNAKE_STEP && steps < 4 {
               s.acc_ms = s.acc_ms - SNAKE_STEP
               snake_step(s, input, SNAKE_STEP)
               input.clear_edges()
               steps = steps + 1
           }
       }
       var c = Canvas::web(SNAKE_W, SNAKE_H, Color::hex(SNAKE_BG))
       c.clear()
       snake_backdrop(c)
       c.freeze()
       snake_draw(s, c)
       std.io.print(c.encode())
   }
   ```

   The backdrop is drawn once into the canvas layer (`freeze`), and `clear` restores it
   on every later frame, so the frame output only carries what actually changes.

   `Input::with_prev` is the important line: the browser sends the keys that are held
   right now, with no history, so without it every held key would look freshly pressed on
   every frame (Tetris would hard-drop a piece per frame, the platformer would bunny-hop).

## Tests

`cantle test` in this folder runs 74 behaviour tests in `tests/*_test.cnt`:

| File | Tests | What it covers |
| --- | ---: | --- |
| `tests/snake_test.cnt` | 11 | Growth, self and wall collision, direction queue, pause, reset, web entry |
| `tests/breakout_test.cnt` | 11 | Paddle clamping, ball bounce angles, brick hits, lives, win condition, power-ups |
| `tests/pong_test.cnt` | 10 | Paddle movement, AI tracking, scoring to 7, serve, rally, web entry |
| `tests/platformer_test.cnt` | 9 | Tile collision, jumping, coyote time and jump buffer, coins, spikes, goal, two levels |
| `tests/tetris_test.cnt` | 14 | Piece rotation, wall kicks, line clears and scoring, levels, bag randomiser, game over, web entry |
| `tests/shooter_test.cnt` | 11 | Movement, fire cooldown, bullet and enemy collisions, waves, lives, game over |
| `tests/menu_test.cnt` | 8 | Selection wrapping, number keys, enter, quit, scripted demo playback |

The tests drive the same `<p>_new` / `<p>_step` functions the games use, so they check
real behaviour rather than a copy of it. The web entry points are covered natively by the
player crate's `a_held_key_is_a_single_press_in_web_frames` test and in a real browser by
`games/verify/verify.mjs`.

## Measured terminal speed

The `game` toolkit's ascii backend with `--quiet --summary`, 300 frames, scripted key
held down (`--keys "right"`), seed 3, median of three runs on the sandbox (aarch64 Linux,
release build). `ms_per_frame` is update plus render work only; the sleep that paces the
loop to 30 fps is excluded.

| Game | ms / frame | Frames per second the loop could sustain |
| --- | ---: | ---: |
| Snake | 2.82 | 354 |
| Breakout | 3.07 | 326 |
| Pong | 3.34 | 299 |
| Platformer | 4.94 | 202 |
| Tetris | 3.96 | 253 |
| Star Patrol | 8.16 | 123 |

With no keys held the same run measures 2.32 / 2.98 / 3.01 / 3.90 / 3.42 / 6.40 ms per
frame. Every game therefore fits comfortably inside a 30 fps (33 ms) step, with room to
run at 60 fps in a terminal that can repaint that fast.
