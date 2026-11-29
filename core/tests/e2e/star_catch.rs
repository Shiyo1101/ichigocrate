//! ほしキャッチ (1 人用・アクション)。
//!
//! 仕様:
//! - 床は 22 行目の全 32 マスで `CHR$(1)` (■)。
//! - かごは 21 行目の 3 マス `[_]`。左端 X は 0〜29、最初は 14。
//!   1 ループ (WAIT 2 = 2 フレーム) ごとに BTN(28) で左、BTN(29) で右へ 1 マス動く。
//! - 星 `*` は 1 行目のランダムな列 (変数 A) に出て、4 ループごとに 1 行落ちる。
//!   21 行目に着いたとき、VPEEK でそのマスにかごがあれば S+1 と BEEP。
//!   なければ M+1 と LED 1 (次の星が 3 行目まで落ちたら LED 0)。
//! - M=3 で SCROLL を 3 回してから 10 行目に `GAME OVER`。R キーで最初から。
//! - 0 行目に `S=<数> M=<数>`。

use ichigocrate_core::render::IMG_W;

use crate::driver::{Game, Key};

const SRC: &str = include_str!("programs/star_catch.bas");
const BASKET_ROW: usize = 21;
const FLOOR_ROW: usize = 22;
const BASKET_LEFT: u8 = b'[';
const STAR: u8 = b'*';
/// 床の文字 (CHR$(1))。
const FLOOR: u8 = 1;
/// 1 ループのフレーム数 (WAIT 2)。かごはこの間に 1 マス動く。
const LOOP_FRAMES: u32 = 2;
/// 星が 1 本落ちきるまでの上限 (20 行 × 4 ループ × 2 フレーム に余裕を足す)。
const FALL_FRAMES: u32 = 400;

fn start() -> Game {
    let mut g = Game::load(SRC);
    g.type_line("RUN");
    g.run_until(120, |g| {
        g.cell(31, FLOOR_ROW) == FLOOR && basket_x(g).is_some()
    });
    g
}

fn basket_x(g: &Game) -> Option<usize> {
    (0..32).find(|&x| g.cell(x, BASKET_ROW) == BASKET_LEFT)
}

/// かごを左端 `target` まで 1 ループずつ動かす。
fn move_basket_to(g: &mut Game, target: usize) {
    for _ in 0..64 {
        let x = basket_x(g).expect("かごがある");
        if x == target {
            return;
        }
        let key = if x < target { Key::Right } else { Key::Left };
        g.hold(key, LOOP_FRAMES);
    }
    panic!("かごが {target} へ動かない。画面:\n{}", g.screen());
}

/// 今の星の列 (変数 A) に対して、かごを受けられる位置か外れる位置へ動かす。
fn place_basket(g: &mut Game, catch: bool) {
    let a = g.var(b'A') as usize;
    let target = match (catch, a) {
        (true, _) => a.saturating_sub(1).min(29),
        (false, a) if a < 16 => 29,
        (false, _) => 0,
    };
    move_basket_to(g, target);
}

#[test]
fn floor_is_chr1_and_drawn() {
    let g = start();
    for x in 0..32 {
        assert_eq!(g.cell(x, FLOOR_ROW), FLOOR, "床 ({x},{FLOOR_ROW})");
    }
    // CHR$(1) のフォントは全ドット点灯 (■)。床のマスは 8x8 すべて 1。
    let px = g.pixels();
    for dy in 0..8 {
        for dx in 0..8 {
            let i = (FLOOR_ROW * 8 + dy) * IMG_W + 5 * 8 + dx;
            assert_eq!(px[i], 1, "床のドット ({dx},{dy})");
        }
    }
}

#[test]
fn basket_moves_with_arrows() {
    let mut g = start();
    assert_eq!(basket_x(&g), Some(14));
    g.hold(Key::Right, LOOP_FRAMES * 3);
    assert_eq!(basket_x(&g), Some(17));
    g.hold(Key::Right, LOOP_FRAMES * 20);
    assert_eq!(basket_x(&g), Some(29), "右端で止まる");
    g.hold(Key::Left, LOOP_FRAMES * 40);
    assert_eq!(basket_x(&g), Some(0), "左端で止まる");
}

#[test]
fn catch_scores_and_beeps() {
    let mut g = start();
    place_basket(&mut g, true);
    g.run_until(FALL_FRAMES, |g| g.var(b'S') == 1);
    assert!(g.sound_on(), "受けたら BEEP が鳴る");
    assert_eq!(g.var(b'M'), 0);
    g.frames(LOOP_FRAMES);
    assert!(g.row(0).starts_with("S=1 M=0"), "{}", g.row(0));
}

#[test]
fn miss_counts_and_lights_led() {
    let mut g = start();
    place_basket(&mut g, false);
    g.run_until(FALL_FRAMES, |g| g.var(b'M') == 1);
    assert!(g.led(), "取りこぼしたら LED が点く");
    assert_eq!(g.var(b'S'), 0);
    // 次の星が 3 行目まで落ちたら消える。
    g.run_until(FALL_FRAMES, |g| !g.led());
    assert!(g.find(STAR).is_some_and(|(_, y)| y == 3), "{}", g.screen());
}

#[test]
fn three_misses_game_over_and_restart() {
    let mut g = start();
    for m in 1..=3 {
        place_basket(&mut g, false);
        g.run_until(FALL_FRAMES, |g| g.var(b'M') == m);
    }
    g.run_until(120, |g| g.row(10).contains("GAME OVER"));
    g.frames(10);
    assert!(g.row(10).contains("GAME OVER"), "R を押すまで待つ");
    g.press(Key::Char(b'R'));
    g.run_until(120, |g| {
        g.var(b'S') == 0 && g.var(b'M') == 0 && g.cell(0, FLOOR_ROW) == FLOOR
    });
    assert!(!g.row(10).contains("GAME OVER"), "{}", g.screen());
    assert_eq!(basket_x(&g), Some(14));
}
