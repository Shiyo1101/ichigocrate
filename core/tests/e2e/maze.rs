//! ドットめいろ (1 人用・パズル)。
//!
//! 仕様:
//! - `CLP` のあと、自分の駒の文字 240 (PCG `#780`) に `POKE` でパターンを書き、`COPY` で文字 241 (`#788`) へ写す。
//!   `PEEK(#783)` で書いた値を読み戻す。
//! - 壁は `DRAW` で偶数のドット座標に引く (外枠と、x=10 の y 0〜16、x=20 の y 6〜22)。
//!   文字のマス (X,Y) の左上のドットは (2X,2Y) なので、行き先の `POINT(2U,2V)` が 1 なら壁で動かない。
//!   `POINT` はドット用の文字 (128〜143) 以外で 0 でない文字のマスを全点灯として扱う (本家 screen_pset)。
//!   そのため、駒を消すときは空白ではなく `CHR$(0)` を書く (空白で消すとそこが壁になる)。
//!   ゴールの `G` のマスも壁と判定されるので、壁より先にゴールかどうかを調べる。
//! - 駒は (2,2) から始まり、`BTN(-1)` のビット (0:← 1:→ 2:↑ 3:↓) で 1 マス動く (1 歩ごとに WAIT 4)。
//! - ゴール `G` は (13,10)。着いたら駒を文字 241 で描き、13 行目に `GOAL`、`CLP` でフォントを戻して終わる。

use ichigocrate_core::font::CHAR_PATTERN_JP;
use ichigocrate_core::render::IMG_W;

use crate::driver::{Game, Key};

const SRC: &str = include_str!("programs/maze.bas");
const PLAYER: u8 = 240;
const PLAYER_COPY: u8 = 241;
/// 駒のパターン (プログラムの POKE と同じ)。
const PATTERN: [u8; 8] = [60, 126, 219, 255, 255, 219, 102, 60];
const START: (usize, usize) = (2, 2);
const GOAL: (usize, usize) = (13, 10);
/// 1 歩ぶん: 1 フレーム押して、WAIT 4 が明けるまで待つ。
const STEP_WAIT_FRAMES: u32 = 5;

fn start() -> Game {
    let mut g = Game::load(SRC);
    g.type_line("RUN");
    g.run_until(60, |g| g.find(PLAYER) == Some(START));
    g
}

fn step(g: &mut Game, key: Key, times: usize) {
    for _ in 0..times {
        g.hold(key, 1);
        g.frames(STEP_WAIT_FRAMES);
    }
}

/// マス (x, y) の 8x8 ドット (行ごとに上位ビットが左)。
fn cell_pattern(g: &Game, x: usize, y: usize) -> [u8; 8] {
    let px = g.pixels();
    let mut rows = [0u8; 8];
    for (dy, row) in rows.iter_mut().enumerate() {
        for dx in 0..8 {
            *row |= px[(y * 8 + dy) * IMG_W + x * 8 + dx] << (7 - dx);
        }
    }
    rows
}

#[test]
fn player_glyph_is_custom_pattern() {
    let g = start();
    assert_eq!(cell_pattern(&g, START.0, START.1), PATTERN);
    assert!(!g.screen().contains("PCG NG"), "PEEK で読み戻した値が合う");
}

#[test]
fn wall_blocks_movement() {
    let mut g = start();
    step(&mut g, Key::Left, 1);
    assert_eq!(g.find(PLAYER), Some((1, 2)));
    // 左は外枠 (x=0 のドット) なので動かない。
    step(&mut g, Key::Left, 2);
    assert_eq!(g.find(PLAYER), Some((1, 2)));
    // 右へ戻って x=5 の壁 (y 0〜8) の手前で止まる。
    step(&mut g, Key::Right, 5);
    assert_eq!(g.find(PLAYER), Some((4, 2)));
}

#[test]
fn known_path_reaches_goal() {
    let mut g = start();
    step(&mut g, Key::Down, 7);
    step(&mut g, Key::Right, 6);
    step(&mut g, Key::Up, 7);
    step(&mut g, Key::Right, 5);
    step(&mut g, Key::Down, 8);
    g.run_until(30, |g| g.row(13).contains("GOAL"));
    assert_eq!(g.cell(GOAL.0, GOAL.1), PLAYER_COPY);
}

/// ゴール後の CLP で、PCG の文字がフォントの形に戻る。
#[test]
fn clp_restores_font() {
    let mut g = start();
    step(&mut g, Key::Down, 7);
    step(&mut g, Key::Right, 6);
    step(&mut g, Key::Up, 7);
    step(&mut g, Key::Right, 5);
    step(&mut g, Key::Down, 8);
    g.run_until(30, |g| !g.is_running());
    let c = PLAYER_COPY as usize;
    let font: [u8; 8] = CHAR_PATTERN_JP[c * 8..c * 8 + 8].try_into().unwrap();
    assert_eq!(cell_pattern(&g, GOAL.0, GOAL.1), font);
}
