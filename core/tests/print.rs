//! PRINT 出力と数値/文字列フォーマット関数 (HEX$ / BIN$ / DEC$) のテスト。

mod common;

use common::vram_line;
use ichigocrate_core::{exec_line, exec_line_bytes, Machine};

#[test]
fn print_simple_expression() {
    let mut m = Machine::new();
    let _ = exec_line(&mut m, "?1+2");
    assert_eq!(vram_line(&m, 0), "3");
}

#[test]
fn print_with_string() {
    let mut m = Machine::new();
    let _ = exec_line(&mut m, "?\"HI\"");
    assert_eq!(vram_line(&m, 0), "HI");
}

/// PRINT のセミコロン (`;`) は末尾改行を抑制する。
#[test]
fn print_semicolon_suppresses_newline() {
    let mut m = Machine::new();
    let _ = exec_line_bytes(&mut m, b"?\"A\";");
    let _ = exec_line_bytes(&mut m, b"?\"B\"");
    // 改行抑制なので "A" と "B" が連結して y=0 に "AB"
    assert_eq!(vram_line(&m, 0), "AB");
}

/// PRINT のカンマ (`,`) は値の間にスペース 1 個を入れる。
#[test]
fn print_comma_inserts_space() {
    let mut m = Machine::new();
    let _ = exec_line_bytes(&mut m, b"?1,2,3");
    assert_eq!(vram_line(&m, 0), "1 2 3");
}

/// 空入力行は何もしない (パニックしないこと)。
#[test]
fn empty_line_is_noop() {
    let mut m = Machine::new();
    let r = exec_line_bytes(&mut m, b"");
    assert!(r.is_ok());
}

/// HEX$ で 0xFF を 2 桁指定で出力すると "FF" になる。
#[test]
fn hex_dollar_two_digits() {
    let mut m = Machine::new();
    let _ = exec_line_bytes(&mut m, b"?HEX$(255,2)");
    assert_eq!(vram_line(&m, 0), "FF");
}

/// BIN$ で 0b1010 を 4 桁指定で出力すると "1010" になる。
#[test]
fn bin_dollar_four_digits() {
    let mut m = Machine::new();
    let _ = exec_line_bytes(&mut m, b"?BIN$(10,4)");
    assert_eq!(vram_line(&m, 0), "1010");
}

/// DEC$ の桁指定で右寄せされること。
#[test]
fn dec_dollar_right_justifies() {
    let mut m = Machine::new();
    let _ = exec_line_bytes(&mut m, b"?DEC$(7,3)");
    // 3 桁右寄せ: "  7"
    assert_eq!(vram_line(&m, 0), "  7");
}

/// 実機で特別な働きの無い制御コード (CHR$(1) の「■」など) は文字として表示する。
#[test]
fn print_chr_of_unassigned_control_code_shows_glyph() {
    for c in [1u8, 2, 7, 11, 22, 25, 26, 27] {
        let mut m = Machine::new();
        let _ = exec_line(&mut m, &format!("?CHR$({c})"));
        assert_eq!(m.screen_get(0, 0), c, "CHR$({c})");
    }
}

/// 出力の記録: 有効にすると、PRINT・エラー・OK などで画面へ書いた文字を、書いた順に
/// 取り出せる (CLS や LOCATE でカーソルが戻っても抜けない)。無効なら何も残らない。
#[test]
fn output_capture_records_printed_bytes_in_order() {
    let mut m = Machine::new();
    let _ = exec_line(&mut m, "?\"OFF\"");
    m.set_output_capture(true);
    assert_eq!(m.take_output(), b"", "有効にする前の出力は残らない");
    let _ = exec_line(&mut m, "?1:CLS:?\"HELLO\"");
    let _ = exec_line(&mut m, "LC 5,5:?\"AT\"");
    assert_eq!(m.take_output(), b"1\nHELLO\nAT\n");
    assert_eq!(m.take_output(), b"", "取り出したら空になる");
    m.set_output_capture(false);
    let _ = exec_line(&mut m, "?2");
    assert_eq!(m.take_output(), b"");
}

/// RESET (電源の入れ直し) のあとも、出力の記録は有効なまま。
#[test]
fn output_capture_survives_power_on_reset() {
    let mut m = Machine::new();
    m.set_output_capture(true);
    m.power_on_reset();
    let _ = m.take_output(); // 起動の表示
    let _ = exec_line(&mut m, "?3");
    assert_eq!(m.take_output(), b"3\n");
}
