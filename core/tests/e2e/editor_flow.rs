//! へんしゅう (REPL の操作シナリオ)。`.bas` は使わず、物理キーで打って操作する。
//!
//! ここで打つコマンドは [`typed`] にまとめ、キーワードの網羅チェックで数える。

use ichigocrate_core::BasicError;

use crate::driver::{Game, Key};

/// プログラムの一生: 打つ → RENUM → SAVE → NEW → FILES → LOAD → LRUN。
const PROGRAM: [&str; 2] = ["5 ?\"HELLO\"", "7 END"];
const LIFECYCLE: [&str; 10] = [
    "RENUM", "LIST", "SAVE 1", "NEW", "LIST", "FILES", "LOAD 1", "LIST", "?FILE()", "LRUN 1",
];
const STOP_PROGRAM: [&str; 2] = ["10 A=A+1:STOP", "20 ?\"AFTER\""];
const LOOP_PROGRAM: &str = "10 A=A+1:WAIT 1:GOTO 10";
const INFO: [&str; 3] = ["NEW", "?VER()", "?FREE()"];
const SYSTEM: [&str; 9] = [
    "HELP", "OK 2", "?5", "OK 1", "A=5", "RESET", "KBD 0", "?VER(2)", "KBD 1",
];
const LINE_DELETE: &str = "?\"ABC\";CHR$(24)";
/// core/README の「未実装」にある命令と、液晶の切り替え (SWITCH)。どれも Syntax error になる。
const UNIMPLEMENTED: [&str; 16] = [
    "OUT 1,1",
    "CLO",
    "PWM 2,100",
    "DAC 1",
    "UART 1",
    "BPS 9600",
    "SLEEP",
    "IOT.OUT 1",
    "WS.LED 1",
    "?IN(1)",
    "?ANA(2)",
    "?USR(#700)",
    "?I2CR(#50,#800,1,#800,1)",
    "?I2CW(#50,#800,1,#800,1)",
    "?IOT.IN()",
    "SWITCH 1",
];
/// VER() の値: core の IJB_VER (143) * 100 + IJB_BUILD (28)。
const VER: i32 = 143 * 100 + 28;
/// NEW 直後の FREE(): プログラム領域 1026 バイトから終端の 2 バイトを引いた残り。
const FREE_AFTER_NEW: i32 = 1024;

/// このシナリオで打つコマンドすべて (網羅チェック用)。
pub fn typed() -> Vec<&'static str> {
    let mut v = Vec::new();
    v.extend(PROGRAM);
    v.extend(LIFECYCLE);
    v.extend(STOP_PROGRAM);
    v.push(LOOP_PROGRAM);
    v.extend(["RUN", "CONT"]);
    v.extend(INFO);
    v.extend(SYSTEM);
    v.push(LINE_DELETE);
    v.extend(UNIMPLEMENTED);
    v
}

fn type_lines(g: &mut Game, lines: &[&str]) {
    for l in lines {
        g.type_line(l);
    }
}

fn rows(g: &Game) -> Vec<String> {
    let (_, n) = g.screen_size();
    (0..n).map(|y| g.row(y)).collect()
}

#[test]
fn edit_keys() {
    let mut g = Game::new();
    let y = g.cursor().1;
    g.type_text("ABC");
    assert_eq!(g.cursor(), (3, y));
    g.press(Key::Home);
    assert_eq!(g.cursor(), (0, y), "Home で行頭");
    g.press(Key::End);
    assert_eq!(g.cursor(), (3, y), "End で行末");
    g.press(Key::Home);
    g.press(Key::ShiftSpace);
    assert_eq!(g.row(y as usize), " ABC", "Shift+Space は空白を入れる");
    assert_eq!(g.cursor(), (0, y), "カーソルは動かない");
    g.press(Key::Delete);
    assert_eq!(g.row(y as usize), "ABC", "Delete はカーソル位置を詰める");
    g.press(Key::End);
    g.press(Key::Backspace);
    assert_eq!(g.row(y as usize), "AB", "Backspace は 1 文字戻って詰める");
    g.press(Key::PageDown);
    assert_eq!(g.cursor(), (0, 23));
    g.press(Key::PageUp);
    assert_eq!(g.cursor(), (0, 0));
}

/// 行削除 (0x18) のキーは無いので、PRINT で送って確かめる。
#[test]
fn line_delete_via_print() {
    let mut g = Game::new();
    g.type_line("CLS");
    let y = g.cursor().1 as usize;
    g.type_line(LINE_DELETE);
    assert_eq!(g.row(y + 1), "", "ABC を書いた行が消える\n{}", g.screen());
    assert_eq!(g.row(y + 2), "OK");
}

#[test]
fn program_lifecycle() {
    let mut g = Game::new();
    type_lines(&mut g, &PROGRAM);
    g.type_line("CLS");
    type_lines(&mut g, &LIFECYCLE[..2]); // RENUM, LIST
    let listed = rows(&g);
    assert!(
        listed.iter().any(|r| r == "10 ?\"HELLO\""),
        "{}",
        g.screen()
    );
    assert!(listed.iter().any(|r| r == "20 END"), "{}", g.screen());

    g.type_line("CLS");
    type_lines(&mut g, &LIFECYCLE[2..5]); // SAVE 1, NEW, LIST
    assert!(
        !g.screen().contains("HELLO"),
        "NEW で消える\n{}",
        g.screen()
    );

    g.type_line("CLS");
    g.type_line(LIFECYCLE[5]); // FILES
    assert!(
        rows(&g).iter().any(|r| r == "1 ?\"HELLO\""),
        "FILES にスロット 1 と先頭行の中身 (行番号を除く) が出る\n{}",
        g.screen()
    );

    g.type_line("CLS");
    type_lines(&mut g, &LIFECYCLE[6..8]); // LOAD 1, LIST
    assert!(rows(&g).iter().any(|r| r == "20 END"), "{}", g.screen());

    g.type_line("CLS");
    g.type_line(LIFECYCLE[8]); // ?FILE()
    let r = rows(&g);
    let at = r.iter().position(|x| x == "?FILE()").expect("打った行");
    assert_eq!(
        r[at + 1],
        "1",
        "FILE() は最後に使ったスロット\n{}",
        g.screen()
    );

    g.type_line("CLS");
    g.type_line(LIFECYCLE[9]); // LRUN 1
    g.run_until(30, |g| !g.is_running());
    assert!(rows(&g).iter().any(|r| r == "HELLO"), "{}", g.screen());
}

/// STOP でプログラムが止まり、後ろの行は実行しない (core/README の「END / STOP」)。
/// STOP のあとの CONT は、本家ファームウェアに STOP の実装が無く (Syntax error)、
/// 正しい動きを決められないので確かめない。
#[test]
fn stop_ends_program() {
    let mut g = Game::new();
    type_lines(&mut g, &STOP_PROGRAM);
    g.type_line("CLS");
    g.type_line("RUN");
    g.run_until(30, |g| !g.is_running());
    assert_eq!(g.var(b'A'), 1, "STOP で止まる");
    assert!(!rows(&g).iter().any(|r| r == "AFTER"), "{}", g.screen());
}

/// 実機の CONT は、止まった位置を含む行の先頭から再開する (basic.h の command_cont が
/// list_findGoto で行の先頭へ戻す)。ESC で止めたループは、CONT で続きから回る。
#[test]
fn escape_then_cont_resumes_loop() {
    let mut g = Game::new();
    g.type_line(LOOP_PROGRAM);
    g.type_line("RUN");
    g.frames(10);
    g.press(Key::Esc);
    g.frames(1);
    assert!(!g.is_running());
    assert_eq!(g.last_error(), Some(BasicError::Break));
    let stopped_at = g.var(b'A');
    g.type_line("CONT");
    assert!(g.is_running(), "CONT で動き出す");
    g.frames(10);
    assert!(
        g.var(b'A') > stopped_at,
        "A={} (止めたとき {stopped_at})",
        g.var(b'A')
    );
}

#[test]
fn info_functions() {
    let mut g = Game::new();
    g.type_line("CLS");
    type_lines(&mut g, &INFO);
    let r = rows(&g);
    assert!(r.contains(&VER.to_string()), "{}", g.screen());
    assert!(r.contains(&FREE_AFTER_NEW.to_string()), "{}", g.screen());
}

#[test]
fn unimplemented_are_syntax_error() {
    for cmd in UNIMPLEMENTED {
        let mut g = Game::new();
        g.type_line(cmd);
        assert_eq!(
            g.last_error(),
            Some(BasicError::SyntaxError),
            "{cmd}\n{}",
            g.screen()
        );
    }
}

/// HELP は本家と同じメモリの割り当て表を出す (basic.h command_help)。
#[test]
fn help_prints_memory_map() {
    let mut g = Game::new();
    g.type_line("CLS");
    g.type_line(SYSTEM[0]);
    let r = rows(&g);
    for line in [
        "#000 CHAR",
        "#700 PCG",
        "#800 VAR",
        "#900 VRAM",
        "#C00 LIST",
    ] {
        assert!(r.iter().any(|x| x == line), "{line}\n{}", g.screen());
    }
}

/// `OK 2` のあいだは即時実行のあとに OK を出さない。`OK 1` で戻る。
#[test]
fn ok_command_toggles_prompt() {
    let mut g = Game::new();
    g.type_line(SYSTEM[1]); // OK 2
    g.type_line("CLS");
    g.type_line(SYSTEM[2]); // ?5
    assert_eq!(rows(&g)[..2], ["?5", "5"], "{}", g.screen());
    assert!(!rows(&g).iter().any(|r| r == "OK"), "{}", g.screen());
    g.type_line(SYSTEM[3]); // OK 1
    g.type_line("?6");
    assert!(rows(&g).iter().any(|r| r == "OK"), "{}", g.screen());
}

/// RESET は電源を入れ直したのと同じ: 変数もプログラムも消え、起動の表示が出る。
#[test]
fn reset_restarts_machine() {
    let mut g = Game::new();
    g.type_line("10 ?1");
    type_lines(&mut g, &SYSTEM[4..6]); // A=5, RESET
    assert_eq!(g.var(b'A'), 0);
    assert!(g.screen().contains("IchigoCrate BASIC"), "{}", g.screen());
    g.type_line("LIST");
    assert!(!rows(&g).iter().any(|r| r == "10 ?1"), "{}", g.screen());
}

/// KBD 0 で US 配列、KBD 1 で JP 配列。VER(2) で今の配列が分かる。
/// 配列が変わっても、打った文字はその配列のキーで入る (道具は毎回いまの配列から引く)。
#[test]
fn kbd_switches_layout() {
    let mut g = Game::new();
    g.type_line("CLS");
    g.type_line(SYSTEM[6]); // KBD 0
    g.type_line(SYSTEM[7]); // ?VER(2)
    assert!(rows(&g).iter().any(|r| r == "0"), "{}", g.screen());
    g.type_line(SYSTEM[8]); // KBD 1
    g.type_line("CLS");
    g.type_line(SYSTEM[7]);
    assert!(rows(&g).iter().any(|r| r == "1"), "{}", g.screen());
}
