//! E2E テスト: オリジナルのゲームを打ち込み、キーで操作して、画面と動作を確かめる。
//!
//! プログラムは貼り付けの経路で読み込み、コマンドは物理キーで打つ。期待値はゲームの
//! 仕様と元のファームウェアのソースから決める (ichigocrate の今の出力は写さない)。

#[path = "../common/mod.rs"]
mod common;
mod coverage;
mod driver;
pub mod editor_flow;
mod lamps;
mod maze;
mod memory;
pub mod selftest;
mod star_catch;
mod tug;

/// 操作用の道具 ([`driver::Game`]) 自身のテスト。
mod driver_tests {
    use crate::driver::{Game, Key};

    #[test]
    fn paste_and_run_prints() {
        let mut g = Game::load("10 ?\"HI\"");
        g.type_line("RUN");
        assert!(g.screen().contains("HI"), "{}", g.screen());
    }

    /// `.bas` の半角カナは IchigoCrate のカナの文字コードで画面に出る。
    #[test]
    fn paste_converts_halfwidth_kana() {
        let mut g = Game::load("10 ?\"ｱ\"");
        g.type_line("RUN");
        assert!(g.find(0xB1).is_some(), "{}", g.screen());
    }

    /// 1024 バイトを超えるプログラムは、黙って一部だけ読み込まずに失敗する。
    #[test]
    #[should_panic(expected = "貼り付け: エラー")]
    fn paste_rejects_program_error() {
        use std::fmt::Write;
        let mut big = String::new();
        for n in 1..=200 {
            let _ = writeln!(big, "{n} ?\"0123456789\"");
        }
        Game::load(&big);
    }

    /// 押し続けている間 BTN() は 1 を返し、INKEY() には 1 文字だけ届く。
    #[test]
    fn hold_sets_btn_and_types_once() {
        let mut g = Game::load("10 K=INKEY():IF K C=C+1\n20 B=B+BTN(32)\n30 WAIT 1:GOTO 10");
        g.type_line("RUN");
        g.hold(Key::Space, 10);
        g.frames(2);
        assert_eq!(g.var(b'C'), 1);
        assert!(g.var(b'B') >= 9, "B={}", g.var(b'B'));
    }

    #[test]
    #[should_panic(expected = "フレーム以内に条件を満たさない。画面")]
    fn run_until_timeout_dumps_screen() {
        let mut g = Game::load("10 GOTO 10");
        g.type_line("RUN");
        g.run_until(5, |_| false);
    }

    /// 物理キーで打つと、キー配列と CAPS (既定 ON) を通って画面に出る。
    #[test]
    fn type_text_uses_keymap() {
        let mut g = Game::new();
        g.type_line("?\"A+b\"");
        assert!(g.screen().contains("A+b"), "{}", g.screen());
    }
}
