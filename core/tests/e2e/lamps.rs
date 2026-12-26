//! ランプばん (端子につないだランプとスイッチで遊ぶ)。
//!
//! 仕様:
//! - つなぐもの: OUT1〜4 にランプ、IN1〜4 に、押すと GND につながるスイッチ (押すと 0)。
//! - ランプが 1 つだけ光る。同じ番号のスイッチを押すと消えて SCORE が 1 増える。
//! - 違うスイッチを押すか、90 フレーム (1.5 秒) 押さないと MISS が 1 増え、次のランプが光る
//!   まで基板の LED が光る。
//! - 次のランプは、スイッチを全部離すまで光らない。
//! - MISS が 3 になると `GAME OVER` を出して終わり、`CLO` で全部のランプを消す。

use crate::driver::{Game, Key};

const SRC: &str = include_str!("programs/lamps.bas");
const SWITCHES: std::ops::RangeInclusive<usize> = 1..=4;
/// 押すまでの制限時間 (フレーム)。
const TIME_LIMIT_FRAMES: u32 = 90;

/// 光っているランプの番号。
fn lit(g: &Game) -> Vec<usize> {
    SWITCHES.filter(|&n| g.output(n) == Some(true)).collect()
}
/// ランプが光るまで待ち、その番号を返す。
fn wait_lamp(g: &mut Game) -> usize {
    g.run_until(60, |g| !lit(g).is_empty());
    let lamps = lit(g);
    assert_eq!(lamps.len(), 1, "光るのは 1 つだけ: {lamps:?}");
    lamps[0]
}
fn set_switch(g: &mut Game, n: usize, is_pressed: bool) {
    let level = is_pressed.then_some(false);
    g.session().machine.pins.set_input(n, level);
}
fn press_switch(g: &mut Game, n: usize) {
    set_switch(g, n, true);
    g.frames(3);
    set_switch(g, n, false);
}
fn start() -> Game {
    let mut g = Game::load(SRC);
    g.type_line("RUN");
    g
}
fn wait_status(g: &mut Game, expected: &str) {
    g.run_until(TIME_LIMIT_FRAMES + 60, |g| g.row(0) == expected);
}

#[test]
fn matching_switch_scores() {
    let mut g = start();
    for score in 1..=5 {
        let lamp = wait_lamp(&mut g);
        press_switch(&mut g, lamp);
        assert!(lit(&g).is_empty(), "押すと消える");
        assert!(!g.led());
        wait_status(&mut g, &format!("SCORE {score} MISS 0"));
    }
}

#[test]
fn wrong_switch_misses_and_lights_led() {
    let mut g = start();
    let lamp = wait_lamp(&mut g);
    press_switch(&mut g, lamp % 4 + 1);
    assert!(g.led(), "まちがえると基板の LED が光る");
    wait_status(&mut g, "SCORE 0 MISS 1");
    wait_lamp(&mut g);
    assert!(!g.led(), "次のランプが光ると LED は消える");
}

#[test]
fn held_switch_does_not_start_next_round() {
    let mut g = start();
    let lamp = wait_lamp(&mut g);
    set_switch(&mut g, lamp, true);
    wait_status(&mut g, "SCORE 1 MISS 0");
    g.frames(TIME_LIMIT_FRAMES);
    assert!(lit(&g).is_empty(), "離すまで次は光らない");
    set_switch(&mut g, lamp, false);
    wait_lamp(&mut g);
}

#[test]
fn three_timeouts_end_the_game() {
    let mut g = start();
    for miss in 1..=3 {
        wait_lamp(&mut g);
        let used = g.run_until(TIME_LIMIT_FRAMES + 10, |g| lit(g).is_empty());
        assert!(used + 5 >= TIME_LIMIT_FRAMES, "{used} フレームで消えた");
        wait_status(&mut g, &format!("SCORE 0 MISS {miss}"));
    }
    g.run_until(30, |g| !g.is_running());
    assert_eq!(g.row(11).trim(), "GAME OVER");
    assert_eq!(g.last_error(), None);
    assert!(lit(&g).is_empty());
    assert!(!g.led(), "CLO で LED も消える");
}

/// 本家も、プログラムを止めただけでは端子を戻さない (`basic.h` の停止処理)。
#[test]
fn break_leaves_lamp_on_until_clo() {
    let mut g = start();
    let lamp = wait_lamp(&mut g);
    g.press(Key::Esc);
    g.run_until(30, |g| !g.is_running());
    assert_eq!(lit(&g), [lamp]);
    g.type_line("CLO");
    assert!(lit(&g).is_empty());
}
