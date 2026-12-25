//! 端子の入出力 (`OUT` / `IN` / `CLO`) のテスト。
//!
//! 期待値は本家のソースで確かめたもの (`IchigoJam_BASIC/basic.h` の `command_out` と
//! `TOKEN_IN`、`IchigoJam_P/src/io.h` の `IJB_out` / `IJB_in` / `io_init`)。
//! - `OUT` の番号: 1〜6 = OUT1〜6、7 = LED、8〜11 = IN1〜4
//! - `IN` の番号: 1〜4 = IN1〜4、5〜8 = OUT1〜4、9 = ボタン、10〜11 = OUT5〜6
//! - 起動したときと `CLO` のあとは、IN1〜4 がプルアップの入力、OUT1〜6 が 0 の出力、LED は消灯
//! - ボタンはプルアップの端子を GND へ落とすので、押すと 0

mod common;

use common::var;
use ichigocrate_core::{exec_line, BasicError, Machine};

/// 何もつないでいない、起動した直後の `IN()`。IN1〜4 とボタンが 1。
const IDLE_BITS: i16 = 0b001_0000_1111;

/// `line` を実行し、エラーになっていないことを確かめる。
fn run(m: &mut Machine, line: &str) {
    exec_line(m, line).unwrap_or_else(|e| panic!("{line}: {e:?}"));
}
/// 式の値。
fn eval(m: &mut Machine, expr: &str) -> i16 {
    run(m, &format!("A={expr}"));
    var(m, b'A')
}

#[test]
fn unconnected_inputs_read_one_after_boot() {
    let mut m = Machine::new();
    assert_eq!(eval(&mut m, "IN()"), IDLE_BITS);
    assert_eq!(eval(&mut m, "IN(0)"), IDLE_BITS, "IN(0) は IN() と同じ");
    for n in 1..=11 {
        let expected = (IDLE_BITS >> (n - 1)) & 1;
        assert_eq!(eval(&mut m, &format!("IN({n})")), expected, "IN({n})");
    }
}

#[test]
fn in_out_of_range_reads_zero() {
    let mut m = Machine::new();
    for n in ["12", "16", "100", "-1", "-32768"] {
        assert_eq!(eval(&mut m, &format!("IN({n})")), 0, "IN({n})");
    }
}

#[test]
fn out_drives_one_port_and_in_reads_it_back() {
    let mut m = Machine::new();
    // (OUT の番号, IN の番号)。LED (OUT 7) は IN から読めない。
    let ports = [
        (1, 5),
        (2, 6),
        (3, 7),
        (4, 8),
        (5, 10),
        (6, 11),
        (8, 1),
        (9, 2),
        (10, 3),
        (11, 4),
    ];
    for (out, input) in ports {
        // 0 以外は 1 として出す。
        for (value, expected) in [(1, 1), (0, 0), (42, 1), (0, 0)] {
            run(&mut m, &format!("OUT {out},{value}"));
            assert_eq!(
                eval(&mut m, &format!("IN({input})")),
                expected,
                "OUT {out},{value}"
            );
        }
    }
}

#[test]
fn out_with_one_argument_sets_all_output_ports_by_bit() {
    let mut m = Machine::new();
    run(&mut m, "OUT `100101");
    let out_bits = 0b0100_0101_0000;
    assert_eq!(eval(&mut m, "IN()"), IDLE_BITS | out_bits);
    // OUT 0,n は OUT n と同じ。
    run(&mut m, "OUT 0,2");
    assert_eq!(eval(&mut m, "IN()"), IDLE_BITS | 0b10_0000);
}

#[test]
fn out_with_one_argument_leaves_input_ports_as_inputs() {
    let mut m = Machine::new();
    // IN1 (OUT 8) は入力のままなので、0 を書いてもプルアップの 1 が読める。
    run(&mut m, "OUT 0");
    assert_eq!(eval(&mut m, "IN(1)"), 1);
    run(&mut m, "OUT 8,1:OUT 0");
    assert_eq!(
        eval(&mut m, "IN(1)"),
        0,
        "出力にしたあとは OUT 0 で 0 になる"
    );
}

#[test]
fn negative_value_turns_port_into_input() {
    let mut m = Machine::new();
    run(&mut m, "OUT 1,1:OUT 1,-1");
    assert_eq!(eval(&mut m, "IN(5)"), 0, "フロートで、何もつないでいない");
    run(&mut m, "OUT 1,-2");
    assert_eq!(eval(&mut m, "IN(5)"), 1, "プルアップ");
    // 入力のあいだは、OUT n で書いても変わらない。
    run(&mut m, "OUT 0");
    assert_eq!(eval(&mut m, "IN(5)"), 1);
    // -3 以下は入力にするだけで、プルアップはそのまま。
    run(&mut m, "OUT 1,0:OUT 1,-3");
    assert_eq!(eval(&mut m, "IN(5)"), 1);
    run(&mut m, "OUT 8,-1");
    assert_eq!(eval(&mut m, "IN(1)"), 0, "IN1 のプルアップも外せる");
}

#[test]
fn out_to_unknown_port_is_ignored() {
    let mut m = Machine::new();
    for line in ["OUT 12,1", "OUT -1,1", "OUT 100,-2"] {
        run(&mut m, line);
    }
    assert_eq!(eval(&mut m, "IN()"), IDLE_BITS);
}

#[test]
fn clo_restores_boot_state() {
    let mut m = Machine::new();
    run(&mut m, "OUT `1111111:OUT 2,-2:OUT 8,-1:OUT 9,1");
    assert_ne!(eval(&mut m, "IN()"), IDLE_BITS);
    run(&mut m, "CLO");
    assert_eq!(eval(&mut m, "IN()"), IDLE_BITS);
}

#[test]
fn board_button_reads_zero_on_in_9_while_pressed() {
    let mut m = Machine::new();
    m.is_button_pressed = true;
    assert_eq!(eval(&mut m, "IN(9)"), 0);
    assert_eq!(eval(&mut m, "IN()"), 0b1111);
    m.is_button_pressed = false;
    assert_eq!(eval(&mut m, "IN(9)"), 1);
}

#[test]
fn malformed_statements_are_syntax_errors() {
    for line in [
        "OUT",
        "OUT 1,",
        "OUT 1,1,1",
        "OUT 1 A",
        "CLO 1",
        "A=IN(1",
        "A=IN(1,2)",
    ] {
        let mut m = Machine::new();
        assert_eq!(
            exec_line(&mut m, line),
            Err(BasicError::SyntaxError),
            "{line}"
        );
    }
}

#[test]
fn led_is_output_port_7() {
    let mut m = Machine::new();
    assert!(!m.is_led_on());
    for (line, expected) in [
        ("OUT 7,1", true),
        ("LED 0", false),
        ("LED 1", true),
        ("OUT 7,0", false),
        // OUT n では bit 6 が LED。
        ("OUT `1000000", true),
        ("OUT 1", false),
        ("LED 1", true),
        // 入力にすると、LED に電気を送らない。
        ("OUT 7,-1", false),
        ("LED 1:CLO", false),
    ] {
        run(&mut m, line);
        assert_eq!(m.is_led_on(), expected, "{line}");
    }
}

#[test]
fn host_can_drive_input_ports() {
    let mut m = Machine::new();
    // IN1 と GND のあいだのスイッチ。
    m.pins.set_input(1, Some(false));
    assert_eq!(eval(&mut m, "IN(1)"), 0);
    assert_eq!(eval(&mut m, "IN()"), IDLE_BITS & !1);
    m.pins.set_input(1, None);
    assert_eq!(eval(&mut m, "IN(1)"), 1);
    // OUT5 (IN 10) は、入力にしたときだけ外の電圧が読める。
    m.pins.set_input(10, Some(true));
    assert_eq!(eval(&mut m, "IN(10)"), 0, "出力のあいだは、自分の出す値");
    run(&mut m, "OUT 5,-1");
    assert_eq!(eval(&mut m, "IN(10)"), 1);
}

#[test]
fn host_input_survives_clo_and_reset() {
    let mut m = Machine::new();
    m.pins.set_input(2, Some(false));
    for line in ["CLO", "RESET"] {
        run(&mut m, line);
        assert_eq!(eval(&mut m, "IN(2)"), 0, "{line}");
    }
}

#[test]
fn reset_restores_boot_state_of_pins() {
    let mut m = Machine::new();
    run(&mut m, "OUT `1111111:OUT 1,-2:OUT 8,-1");
    run(&mut m, "RESET");
    assert_eq!(eval(&mut m, "IN()"), IDLE_BITS);
    assert!(!m.is_led_on());
}

#[test]
fn host_input_ignores_button_and_unknown_numbers() {
    let mut m = Machine::new();
    for n in [0, 9, 12, 255] {
        m.pins.set_input(n, Some(false));
    }
    assert_eq!(eval(&mut m, "IN()"), IDLE_BITS);
}

#[test]
fn host_can_read_output_ports() {
    let mut m = Machine::new();
    assert_eq!(m.pins.output(1), Some(false));
    assert_eq!(m.pins.output(8), None, "IN1 は、起動したときは入力");
    run(&mut m, "OUT 1,1:OUT 8,1:OUT 2,-1");
    assert_eq!(m.pins.output(1), Some(true));
    assert_eq!(m.pins.output(8), Some(true));
    assert_eq!(m.pins.output(2), None);
    for n in [0, 12, 255] {
        assert_eq!(m.pins.output(n), None, "OUT {n} は無い");
    }
}
