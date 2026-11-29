//! じこチェック (BASIC 自身が計算結果を確かめる)。
//!
//! 各項目は違っていたときだけ `NG <番号>` を出し、最後に `SELFTEST1 OK` / `SELFTEST2 OK` を出す。
//! 1024 バイトに収めるため 2 本に分ける。期待値の根拠 (本家 ichigojam-firm/IchigoJam_BASIC):
//!
//! | 番号 | 内容 | 根拠 |
//! | --- | --- | --- |
//! | 1-5 | `/` `%` `MOD` は 0 方向へ切り捨て、余りは割られる数の符号 (-7/2=-3, -7%3=-1) | ichigojam-stddef.h `calcDiv` / `calcMod` |
//! | 6-7 | 16 ビットで桁あふれ (32767+1=-32768, 300*300=24464) | basic.h `token_expression` (int16) |
//! | 8 | `*` は `+` より先 | basic.h の式の優先順位 |
//! | 9-11 | `~` はビット反転、`& \| ^`、`1<<15`=-32768 | basic.h TOKEN_NOT / TOKEN_SHIFT_L |
//! | 12 | `>>` は符号なし (-16>>2=16380) | basic.h TOKEN_SHIFT_R `(unsigned short)value >> value2` |
//! | 13 | `#FF` は 16 進、`` `101 `` は 2 進 | tokenizer の数値 |
//! | 14-15 | 比較は真で 1、偽で 0 (`= == != <> >< < <= > >=`) | basic.h の比較演算 |
//! | 16-17 | `AND OR NOT ! && \|\|` は論理演算 (結果は 1 / 0) | basic.h TOKEN_LAND / LOR / LNOT |
//! | 18 | `ABS` | basic.h TOKEN_ABS |
//! | 19-20 | `SIN(deg)` は `SIN_TABLE[deg]+1` (SIN(30)=128, SIN(90)=256)、`COS(d)`=`SIN(d+90)` | basic.h `sin360` |
//! | 21 | `LEN("ABC")`=3、`ASC` は `PEEK` の別名で文字列の先頭バイト | basic.h TOKEN_LEN / TOKEN_PEEK_1 |
//! | 22 | `#800` は配列 `[0]` の下位バイト | ram.h の配置 (#800 VAR) |
//! | 23-26 | `LET [1],1,2,3` で配列へ続けて代入 (変数は `LET A,5` の 1 つだけ。`LET A,1,2` は Syntax error)、配列、`CLV` / `CLEAR` で変数と配列が 0 | basic.h command_let / command_clv |
//! | 27 | `RND(10)` は 0〜9 | basic.h `IJB_random` |
//! | 28 | `SCR` / `VPEEK` は画面の文字、`POS(1)` / `POS(2)` はカーソルの列 / 行 | basic.h TOKEN_SCR / TOKEN_POS |
//! | 29 | `LINE()` は実行中の行番号 | basic.h TOKEN_LINE |
//! | 30 | `LEFT RIGHT UP DOWN SPACE` は 28〜32 | basic.h TOKEN_LEFT ほか |
//! | 31 | `BEEP` の直後の `SOUND()` は 1 (鳴っている) | basic.h TOKEN_SOUND |
//! | 32 | `@ラベル` へ `GSB` で飛び、`RTN` で戻る | basic.h command_gosub / list_findLabel |

use ichigocrate_core::BasicError;

use crate::driver::Game;

pub const SRC1: &str = include_str!("programs/selftest1.bas");
pub const SRC2: &str = include_str!("programs/selftest2.bas");

fn run(src: &str) -> Game {
    let mut g = Game::load(src);
    g.type_line("RUN");
    g.run_until(120, |g| !g.is_running());
    assert_eq!(g.last_error(), None, "{}", g.screen());
    g
}

#[test]
fn selftest1_all_ok() {
    let g = run(SRC1);
    let s = g.screen();
    assert!(!s.contains("NG"), "{s}");
    assert!(s.contains("SELFTEST1 OK"), "{s}");
}

#[test]
fn selftest2_all_ok() {
    let g = run(SRC2);
    let s = g.screen();
    assert!(!s.contains("NG"), "{s}");
    assert!(s.contains("SELFTEST2 OK"), "{s}");
}

/// HEX$ は大文字・先頭の 0 なし、BIN$ も先頭の 0 なし、DEC$(n,m) は m 桁に右寄せ (空白で埋める)。
#[test]
fn string_functions_print() {
    let g = run(SRC2);
    let (_, rows) = g.screen_size();
    assert!(
        (0..rows).any(|y| g.row(y) == "H:FF B:101 D:  7 C:A"),
        "{}",
        g.screen()
    );
}

#[test]
fn divide_by_zero_errors() {
    let mut g = Game::new();
    g.type_line("?1/0");
    assert_eq!(g.last_error(), Some(BasicError::DivideByZero));
    let mut g = Game::new();
    g.type_line("?1%0");
    assert_eq!(g.last_error(), Some(BasicError::DivideByZero));
}
