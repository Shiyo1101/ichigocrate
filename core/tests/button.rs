//! 本体のボタン (`BTN(0)`) と、押したまま起動したときの自動実行のテスト。
//!
//! 期待値は本家のソースで確かめたもの。
//! - `BTN(0)` は、押しているあいだ 1 (`IchigoJam_P/src` の `IJB_btn`)
//! - 押したまま起動すると、起動の表示も OK も出さず、2 秒後に LRUN を実行する。その間に
//!   ESC を押していれば、LRUN の代わりに Break と表示する (`IchigoJam_P/src/main.c`)

mod common;

use common::{screen_text, var, MemStore};
use ichigocrate_core::session::{Session, FRAME_MS};
use ichigocrate_core::{exec_line, Machine};

/// 自動実行までの待ち時間 (2 秒) のフレーム数。
const BOOT_WAIT_FRAMES: u32 = 120;

/// ボタンを押したまま、スロット 0 に `program` が入った状態で電源を入れる。
fn boot_with_button(program: &[&str]) -> Session {
    let mut m = Machine::new();
    m.set_storage(Box::new(MemStore::default()));
    for line in program {
        exec_line(&mut m, line).unwrap();
    }
    exec_line(&mut m, "SAVE 0").unwrap();
    m.is_button_pressed = true;
    Session::new(m)
}

/// `frames` フレーム進める。`now` は続きの時刻。
fn advance(s: &mut Session, now: &mut f64, frames: u32) {
    for _ in 0..frames {
        let _ = s.tick(*now);
        *now += FRAME_MS;
    }
}

#[test]
fn btn_reads_board_button_while_pressed() {
    let mut s = Session::new(Machine::new());
    for (pressed, expected) in [(false, 0), (true, 1), (false, 0)] {
        s.machine.is_button_pressed = pressed;
        let _ = s.exec_line(b"A=BTN(0):B=BTN():C=BTN(-1)");
        assert_eq!(var(&s.machine, b'A'), expected);
        assert_eq!(var(&s.machine, b'B'), expected);
        assert_eq!(var(&s.machine, b'C'), 0, "BTN(-1) はキーだけを調べる");
    }
}

#[test]
fn boot_without_button_shows_banner_and_ok() {
    let mut s = Session::new(Machine::new());
    let mut now = 0.0;
    advance(&mut s, &mut now, BOOT_WAIT_FRAMES + 10);
    let text = screen_text(&s.machine);
    assert!(text.contains("IchigoCrate BASIC"));
    assert_eq!(text.matches("OK").count(), 1);
    assert!(!s.is_running());
}

#[test]
fn boot_with_button_runs_slot_zero_after_two_seconds() {
    let mut s = boot_with_button(&["10 A=A+1", "20 WAIT 1:GOTO 10"]);
    let mut now = 0.0;
    advance(&mut s, &mut now, BOOT_WAIT_FRAMES - 5);
    assert_eq!(
        screen_text(&s.machine).trim(),
        "",
        "待っているあいだは何も出さない"
    );
    assert_eq!(var(&s.machine, b'A'), 0);

    advance(&mut s, &mut now, 20);
    assert!(var(&s.machine, b'A') > 0);
    assert!(s.is_running());
    assert_eq!(screen_text(&s.machine).trim(), "");
}

#[test]
fn boot_with_button_prints_ok_once_when_program_ends() {
    let mut s = boot_with_button(&["10 PRINT \"HI\""]);
    let mut now = 0.0;
    advance(&mut s, &mut now, BOOT_WAIT_FRAMES + 10);
    let text = screen_text(&s.machine);
    assert!(text.contains("HI"));
    assert_eq!(text.matches("OK").count(), 1);
    assert!(!s.is_running());
}

#[test]
fn escape_during_boot_wait_cancels_auto_run() {
    let mut s = boot_with_button(&["10 A=1"]);
    let mut now = 0.0;
    advance(&mut s, &mut now, 10);
    s.on_escape();
    advance(&mut s, &mut now, BOOT_WAIT_FRAMES);
    let text = screen_text(&s.machine);
    assert!(text.contains("Break"));
    assert_eq!(var(&s.machine, b'A'), 0);

    // 取り消したあとは、ふつうに使える。
    let _ = s.exec_line(b"A=7");
    assert_eq!(var(&s.machine, b'A'), 7);
}

#[test]
fn releasing_button_after_power_on_still_runs() {
    let mut s = boot_with_button(&["10 A=5"]);
    s.machine.is_button_pressed = false;
    let mut now = 0.0;
    advance(&mut s, &mut now, BOOT_WAIT_FRAMES + 10);
    assert_eq!(var(&s.machine, b'A'), 5);
}

#[test]
fn reset_command_checks_button_again() {
    let mut m = Machine::new();
    m.set_storage(Box::new(MemStore::default()));
    let mut s = Session::new(m);
    for line in ["10 A=9", "SAVE 0", "NEW"] {
        let _ = s.exec_line(line.as_bytes());
    }
    s.machine.is_button_pressed = true;
    let _ = s.exec_line(b"RESET");
    assert!(
        s.machine.is_button_pressed,
        "RESET でボタンが離れることはない"
    );
    assert_eq!(screen_text(&s.machine).trim(), "");

    let mut now = 0.0;
    advance(&mut s, &mut now, BOOT_WAIT_FRAMES + 10);
    assert_eq!(var(&s.machine, b'A'), 9);
}

#[test]
fn power_cycle_during_boot_wait_starts_over() {
    let mut s = boot_with_button(&["10 A=3"]);
    let mut now = 0.0;
    advance(&mut s, &mut now, BOOT_WAIT_FRAMES - 5);
    s.machine.is_button_pressed = false;
    s.reset();
    advance(&mut s, &mut now, 30);
    assert_eq!(
        var(&s.machine, b'A'),
        0,
        "前の待ち時間が残っていてはいけない"
    );
    assert!(screen_text(&s.machine).contains("OK"));
}
