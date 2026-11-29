//! あんごうメモリー (1 人用・記憶)。
//!
//! 仕様:
//! - `SRND 7` のあと `INPUT "LEVEL",L` で最初の長さ L (1〜3) を受ける。範囲外は聞き直す。
//! - 矢印の記号 `CHR$(224+D)` (D=0..3 で ← → ↑ ↓) を L 個、配列 `[I]` に作り、5 行目の 10 列目から表示する。
//!   `WAIT 120` のあと、`STEP -1` のループで右から消す。
//! - `CLK` のあと矢印キー (28〜31) を受け付け、D=K-28 として順に照合する。正解は 10 行目に記号を書き足す。
//!   それ以外のキーは無視する。
//! - 全部正解なら S+1・L+1 で次の列 (5 行目を描き直す)。間違えたら 12 行目に `STR$` で `MISS`、
//!   13 行目に `SCORE` と `DEC$(S,3)` (3 桁右寄せ) を出して終わる。

use crate::driver::{Game, Key};

const SRC: &str = include_str!("programs/memory.bas");
const SHOW_ROW: usize = 5;
const SHOW_COL: usize = 10;
/// ← の記号。→ ↑ ↓ が 225〜227 と続く。
const ARROW_FIRST: u8 = 224;
/// 列が表示されてから消えるまで (WAIT 120) に余裕を足したもの。
const SHOW_FRAMES: u32 = 200;

fn is_arrow(c: u8) -> bool {
    (ARROW_FIRST..ARROW_FIRST + 4).contains(&c)
}

fn key_for(arrow: u8) -> Key {
    match arrow - ARROW_FIRST {
        0 => Key::Left,
        1 => Key::Right,
        2 => Key::Up,
        _ => Key::Down,
    }
}

fn start(level: &str) -> Game {
    let mut g = Game::load(SRC);
    g.type_line("RUN");
    g.run_until(30, |g| g.screen().contains("LEVEL"));
    assert!(g.session().is_awaiting_input(), "INPUT で待つ");
    g.type_line(level);
    g
}

/// 5 行目に `len` 個の記号が出るまで待ち、その列を返す。
fn shown_sequence(g: &mut Game, len: usize) -> Vec<u8> {
    g.run_until(SHOW_FRAMES, |g| {
        (0..len).all(|i| is_arrow(g.cell(SHOW_COL + i, SHOW_ROW)))
    });
    (0..len).map(|i| g.cell(SHOW_COL + i, SHOW_ROW)).collect()
}

fn wait_hidden(g: &mut Game) {
    g.run_until(SHOW_FRAMES, |g| !is_arrow(g.cell(SHOW_COL, SHOW_ROW)));
}

fn answer(g: &mut Game, seq: &[u8]) {
    for &a in seq {
        g.press(key_for(a));
        g.frames(1);
    }
}

#[test]
fn input_sets_length() {
    let mut g = start("3");
    let seq = shown_sequence(&mut g, 3);
    assert_eq!(seq.len(), 3);
    assert!(!is_arrow(g.cell(SHOW_COL + 3, SHOW_ROW)), "4 個目は無い");
}

#[test]
fn out_of_range_level_asks_again() {
    let mut g = start("9");
    g.frames(2);
    assert!(g.session().is_awaiting_input(), "範囲外は聞き直す");
    g.type_line("1");
    shown_sequence(&mut g, 1);
}

#[test]
fn correct_sequence_advances() {
    let mut g = start("3");
    let seq = shown_sequence(&mut g, 3);
    wait_hidden(&mut g);
    answer(&mut g, &seq);
    assert_eq!(g.var(b'S'), 1);
    let next = shown_sequence(&mut g, 4);
    assert_eq!(next.len(), 4);
}

#[test]
fn wrong_key_shows_score() {
    let mut g = start("3");
    let seq = shown_sequence(&mut g, 3);
    wait_hidden(&mut g);
    answer(&mut g, &seq);
    let next = shown_sequence(&mut g, 4);
    wait_hidden(&mut g);
    // 矢印以外は無視される。
    g.press(Key::Char(b'Z'));
    g.frames(1);
    let wrong = ARROW_FIRST + (next[0] - ARROW_FIRST + 1) % 4;
    g.press(key_for(wrong));
    g.run_until(30, |g| g.row(12).contains("MISS"));
    assert!(g.row(13).contains("SCORE  1"), "{}", g.screen());
}
