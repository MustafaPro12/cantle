//! Native tests for the games player core: the bundle must merge cleanly, the
//! interpreter must keep the game state alive between frames, and every game
//! must run frames without a runtime error. The wasm build exposes the same
//! `Player` to the page through a thin C ABI.

use cantle_games::{bundle_source, games_json, sanitize_keys, Player, GAMES};
use cantle_interp::show;

fn eval_text(p: &mut Player, src: &str) -> String {
    match p.eval(src) {
        Ok(Some(v)) => show(&v),
        Ok(None) => "unit".to_string(),
        Err(e) => panic!("eval `{src}` failed: {e}"),
    }
}

#[test]
fn the_bundle_merges_every_source_into_one_module() {
    let src = bundle_source();
    assert!(src.contains("pub fn snake_web_frame"), "snake should be bundled");
    assert!(src.contains("pub fn shot_web_frame"), "the shooter should be bundled");
    assert!(src.contains("pub fn tet_web_new"), "tetris should be bundled");
    assert!(!src.contains("fn main("), "each game's main is dropped");
    assert!(!src.contains("use game."), "package imports are dropped");
    assert!(!src.contains("use random."), "package imports are dropped");
    assert_eq!(src.matches("use std.io.println").count(), 1, "std imports are hoisted once");
    assert_eq!(src.matches("use std.time.now_ns").count(), 1, "std imports are hoisted once");
}

#[test]
fn the_game_list_has_six_games_with_metadata() {
    let json = games_json();
    for g in GAMES {
        assert!(json.contains(&format!("\"id\":\"{}\"", g.id)), "{} should be listed", g.id);
        assert!(json.contains(&format!("\"name\":\"{}\"", g.name)));
        assert_eq!(g.width, 80);
        assert_eq!(g.height, 24);
    }
    assert_eq!(GAMES.len(), 6);
    assert_eq!(json.matches("\"id\":").count(), 6);
}

#[test]
fn key_lists_are_sanitized_before_they_reach_cantle() {
    assert_eq!(sanitize_keys("left+space"), "left+space");
    assert_eq!(sanitize_keys("left\"); x = 1"), "leftx1");
    assert_eq!(sanitize_keys("UP+DOWN"), "up+down");
}

#[test]
fn the_player_loads_the_bundle_once() {
    let p = Player::new().expect("the bundled module should load");
    assert_eq!(p.module_count(), 1);
}

#[test]
fn every_game_loads_and_runs_frames() {
    let mut p = Player::new().expect("the bundled module should load");
    for g in GAMES {
        p.load(g.id, 7).unwrap_or_else(|e| panic!("loading {} failed: {e}", g.id));
        for keys in ["", "right", "left+space", "up+down"] {
            p.frame(keys, 33).unwrap_or_else(|e| panic!("{} frame `{keys}` failed: {e}", g.id));
        }
        p.frame("space", 500).unwrap_or_else(|e| panic!("{} long frame failed: {e}", g.id));
    }
}

#[test]
fn snake_state_survives_between_frames() {
    let mut p = Player::new().unwrap();
    p.load("snake", 3).unwrap();
    assert_eq!(eval_text(&mut p, "__g.body.len()"), "3");
    let x0: i64 = eval_text(&mut p, "__g.body[0].x").parse().unwrap();
    for _ in 0..10 {
        p.frame("", 50).unwrap();
    }
    let x1: i64 = eval_text(&mut p, "__g.body[0].x").parse().unwrap();
    assert!(x1 > x0, "the snake should have moved right ({x0} -> {x1})");
}

#[test]
fn loading_a_second_game_replaces_the_state() {
    let mut p = Player::new().unwrap();
    p.load("tetris", 1).unwrap();
    assert_eq!(eval_text(&mut p, "__g.board.len()"), "200");
    p.load("pong", 1).unwrap();
    assert_eq!(eval_text(&mut p, "__g.serving"), "true");
    p.load("tetris", 2).unwrap();
    assert_eq!(eval_text(&mut p, "__g.alive"), "true");
    assert_eq!(eval_text(&mut p, "__g.level"), "1");
}

#[test]
fn a_broken_fragment_reports_an_error_instead_of_panicking() {
    let mut p = Player::new().unwrap();
    p.load("snake", 1).unwrap();
    assert!(p.eval("__g.body[999]").is_err(), "indexing past the end should be a runtime error");
    assert!(p.eval("let = = =").is_err(), "a syntax error should be reported");
    // The player still works after a failed fragment.
    p.frame("", 16).unwrap();
    assert!(p.frame("", 16).is_ok());
}

#[test]
fn unknown_games_are_rejected() {
    let mut p = Player::new().unwrap();
    assert!(p.load("chess", 1).is_err());
    assert!(p.frame("", 16).is_err(), "no game is loaded after a failed load");
}

#[test]
fn a_held_key_is_a_single_press_in_web_frames() {
    // The browser samples the keyboard once per animation frame, so the game
    // state carries the previous key mask: holding space in Tetris must drop
    // one piece, not one per frame.
    let mut p = Player::new().unwrap();
    p.load("tetris", 7).unwrap();
    for _ in 0..6 {
        p.frame("space", 16).unwrap();
    }
    assert_eq!(eval_text(&mut p, "__g.pieces"), "1");
    p.frame("", 16).unwrap();
    p.frame("space", 16).unwrap();
    assert_eq!(eval_text(&mut p, "__g.pieces"), "2");
    // The same mask keeps the platformer from bunny-hopping while space is held:
    // the held key does not launch the player again after it lands.
    p.load("platformer", 3).unwrap();
    for _ in 0..6 {
        p.frame("", 33).unwrap();
    }
    assert_eq!(eval_text(&mut p, "__g.on_floor"), "true", "the player should land first");
    p.frame("space", 33).unwrap();
    let mut last_vy = eval_text(&mut p, "__g.body.vy").parse::<f64>().unwrap();
    assert!(last_vy < -5.0, "the first press should jump");
    // While the key stays down the vertical speed only rises (gravity) until it
    // rests at zero on the floor; a second launch would drop it back to -15.
    for _ in 0..45 {
        p.frame("space", 33).unwrap();
        let vy = eval_text(&mut p, "__g.body.vy").parse::<f64>().unwrap();
        // Landing clamps vy to zero; only a new launch makes it negative again.
        assert!(vy >= last_vy - 1e-6 || vy >= 0.0, "holding jump should not re-launch the player (vy {last_vy} -> {vy})");
        last_vy = vy;
    }
    assert_eq!(eval_text(&mut p, "__g.on_floor"), "true", "the player should be back on the floor");
}
