//! つなひき (2 人用・連打)。
//!
//! 仕様:
//! - タイトルは `VIDEO 3` (16x12 に拡大) で `ﾂﾅﾋｷ` と `SPACE`。Space で `VIDEO 1` に戻して開始し、`CLT`。
//! - 11 行目が綱 (5〜25 列)。印 `*` の X は最初 15。
//! - 毎ループ `K=INKEY()` を 1 回だけ読む。A で X-1、L で X+1。綱は GOSUB で描き直す。
//! - X≤5 で `1P WIN`、X≥25 で `2P WIN`。
//! - `TICK()` が 600 (10 秒) に達したら時間切れ。X=15 なら `DRAW`、そうでなければ寄っている側の勝ち。
//! - 決着したら `TEMPO` と `PLAY` でファンファーレを鳴らし、5 行目に結果を出す。

use crate::driver::{Game, Key};

const SRC: &str = include_str!("programs/tug.bas");
const ROPE_ROW: usize = 11;
const RESULT_ROW: usize = 5;
const MARKER: u8 = b'*';
/// 時間切れまでのフレーム数 (TICK() は 1/60 秒ごとに 1 増える)。
const TIME_LIMIT_FRAMES: u32 = 600;

fn title() -> Game {
    let mut g = Game::load(SRC);
    g.type_line("RUN");
    g.run_until(30, |g| g.screen_size() == (16, 12));
    g
}

fn start() -> Game {
    let mut g = title();
    g.press(Key::Space);
    g.run_until(30, |g| g.screen_size() == (32, 24) && marker_x(g).is_some());
    g
}

fn marker_x(g: &Game) -> Option<usize> {
    (0..32).find(|&x| g.cell(x, ROPE_ROW) == MARKER)
}

/// 1 回押して、プログラムが読むまで 1 フレーム空ける。
fn tap(g: &mut Game, c: u8) {
    g.press(Key::Char(c));
    g.frames(1);
}

#[test]
fn title_is_big_video() {
    let mut g = title();
    assert_eq!(g.render_state().big, 1, "VIDEO 3 は 2 倍表示");
    assert!(g.row(7).contains("SPACE"), "{}", g.screen());
    g.press(Key::Space);
    g.run_until(30, |g| g.screen_size() == (32, 24));
    assert_eq!(g.render_state().big, 0);
}

#[test]
fn keys_pull_marker() {
    let mut g = start();
    assert_eq!(marker_x(&g), Some(15));
    for _ in 0..3 {
        tap(&mut g, b'A');
    }
    assert_eq!(marker_x(&g), Some(12));
    for _ in 0..2 {
        tap(&mut g, b'L');
    }
    assert_eq!(marker_x(&g), Some(14));
}

#[test]
fn mashing_a_wins_1p() {
    let mut g = start();
    for _ in 0..10 {
        tap(&mut g, b'A');
    }
    g.run_until(30, |g| g.row(RESULT_ROW).contains("1P WIN"));
    assert!(g.sound_on(), "勝ったらファンファーレが鳴る");
}

#[test]
fn timeout_judges_by_side() {
    let mut g = start();
    tap(&mut g, b'L');
    let used = g.run_until(TIME_LIMIT_FRAMES + 60, |g| {
        g.row(RESULT_ROW).contains("2P WIN")
    });
    assert!(
        used + 10 >= TIME_LIMIT_FRAMES,
        "10 秒たつまで決着しない ({used} フレームで決着)"
    );
}

#[test]
fn timeout_at_center_is_draw() {
    let mut g = start();
    g.run_until(TIME_LIMIT_FRAMES + 60, |g| {
        g.row(RESULT_ROW).contains("DRAW")
    });
}
