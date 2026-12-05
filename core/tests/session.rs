//! セッション層 (ホスト共通の実行状態機械) の結合テスト。
//!
//! かつてフロントエンド側に埋まっていて headless で検証できなかった REPL の
//! 遷移 ("OK" 表示・F キー・RUN 継続・INPUT 対話・ESC 中断) を core 単体で
//! 固定する。

mod common;

use common::{screen_text, vram_line};
use ichigocrate_core::keymap::HID_CAPS_LOCK;
use ichigocrate_core::session::{fkey_binding, Session, FRAME_MS};
use ichigocrate_core::{BasicError, Machine};

fn new_session() -> Session {
    Session::new(Machine::new())
}

/// 文字列を 1 文字ずつタイプする (Enter は含まない)。
fn type_str(s: &mut Session, text: &str) {
    for b in text.bytes() {
        let _ = s.feed_char(b);
    }
}

#[test]
fn starts_idle_with_ok_prompt() {
    let s = new_session();
    assert!(!s.is_running());
    assert!(!s.is_awaiting_input());
    assert!(screen_text(&s.machine).contains("OK"));
}

#[test]
fn immediate_command_prints_ok() {
    let mut s = new_session();
    type_str(&mut s, "LET A,1");
    assert_eq!(s.on_enter(), None);
    // 即時実行は Enter 内で完了し、REPL へ戻って "OK" を表示する。
    assert!(!s.is_running());
    // 起動時 + 実行後で "OK" は 2 回
    assert_eq!(screen_text(&s.machine).matches("OK").count(), 2);
}

#[test]
fn f1_cls_clears_screen_without_ok() {
    let mut s = new_session();
    // 編集途中の行が残っていても F キーは行を消してから投入する。
    type_str(&mut s, "ABC");
    assert_eq!(s.press_fkey(1), None);
    assert!(!s.is_running());
    // 画面は完全な空白のまま ("OK" が出ると空白画面にならない)。
    let text = screen_text(&s.machine);
    assert_eq!(text.trim(), "", "screen should be blank, got: {text:?}");
}

#[test]
fn typed_cls_still_prints_ok() {
    let mut s = new_session();
    // F1 ではなく手入力の CLS は通常の即時コマンドとして "OK" を表示する。
    type_str(&mut s, "CLS");
    assert_eq!(s.on_enter(), None);
    assert_eq!(screen_text(&s.machine).matches("OK").count(), 1);
}

#[test]
fn fkey_bindings_cover_f1_to_f9() {
    assert_eq!(fkey_binding(1), Some(("CLS", true)));
    assert_eq!(fkey_binding(5), Some(("RUN", true)));
    assert_eq!(fkey_binding(9), Some(("FILES", true)));
    assert_eq!(fkey_binding(0), None);
    assert_eq!(fkey_binding(10), None);
}

#[test]
fn fkey_ignored_while_running() {
    let mut s = new_session();
    let _ = s.exec_line(b"10 GOTO 10");
    let _ = s.exec_line(b"RUN");
    assert!(s.is_running());
    let before = screen_text(&s.machine);
    assert_eq!(s.press_fkey(1), None);
    assert_eq!(screen_text(&s.machine), before);
}

#[test]
fn run_infinite_loop_keeps_running_across_ticks() {
    let mut s = new_session();
    let _ = s.exec_line(b"10 GOTO 10");
    let _ = s.exec_line(b"RUN");
    assert!(s.is_running());
    // フレームを進めても無限ループは完了しない (UI を固めず継続する)。
    for i in 0..3 {
        assert_eq!(s.tick(f64::from(i) * FRAME_MS), None);
        assert!(s.is_running());
    }
}

#[test]
fn escape_breaks_running_program() {
    let mut s = new_session();
    let _ = s.exec_line(b"10 GOTO 10");
    let _ = s.exec_line(b"RUN");
    assert!(s.is_running());
    s.on_escape();
    // 停止理由として Break が返る。ユーザ操作として通知を抑えるかは
    // ホスト側の判断 (web は onError へ流さない)。
    assert_eq!(s.tick(0.0), Some(BasicError::Break));
    assert!(!s.is_running());
    assert!(screen_text(&s.machine).contains("Break in 10"));
}

#[test]
fn wait_defers_completion_to_real_time() {
    let mut s = new_session();
    type_str(&mut s, "WAIT 60");
    assert_eq!(s.on_enter(), None);
    assert!(s.is_running());
    // WAIT 発火後の tick で実時間期限 (60 フレーム = 1 秒) へ変換される。
    assert_eq!(s.tick(0.0), None);
    assert!(s.is_waiting());
    assert!(s.is_running());
    // 期限前は完了しない。
    assert_eq!(s.tick(500.0), None);
    assert!(s.is_running());
    // 期限を過ぎたフレームで完了し "OK" が出る。
    assert_eq!(s.tick(1100.0), None);
    assert!(!s.is_running());
    assert_eq!(screen_text(&s.machine).matches("OK").count(), 2);
}

#[test]
fn input_flow_assigns_typed_value() {
    let mut s = new_session();
    type_str(&mut s, "INPUT A:PRINT A*2");
    assert_eq!(s.on_enter(), None);
    assert!(s.is_awaiting_input());
    assert!(!s.is_running());
    type_str(&mut s, "21");
    assert_eq!(s.on_enter(), None);
    assert!(!s.is_awaiting_input());
    // INPUT 確定後は実行が再開され、続きの文が走る。
    assert_eq!(s.tick(0.0), None);
    assert!(!s.is_running());
    assert!(screen_text(&s.machine).contains("42"));
}

#[test]
fn escape_cancels_input_without_assign() {
    let mut s = new_session();
    type_str(&mut s, "A=7:INPUT A");
    assert_eq!(s.on_enter(), None);
    assert!(s.is_awaiting_input());
    s.on_escape();
    assert!(!s.is_awaiting_input());
    assert!(!s.is_running());
    // 中断時は代入されず REPL へ戻る。
    type_str(&mut s, "PRINT A");
    assert_eq!(s.on_enter(), None);
    assert!(screen_text(&s.machine).contains('7'));
}

#[test]
fn immediate_error_is_returned_and_printed() {
    let mut s = new_session();
    type_str(&mut s, "FOOBAR");
    let err = s.on_enter();
    assert!(err.is_some(), "syntax error should be surfaced to the host");
    assert!(screen_text(&s.machine).contains("Syntax error"));
    assert!(!s.is_running());
}

#[test]
fn runtime_error_is_returned_from_tick() {
    let mut s = new_session();
    let _ = s.exec_line(b"10 A=A+1:IF A<2000 GOTO 10");
    let _ = s.exec_line(b"20 GOTO 999");
    let _ = s.exec_line(b"RUN");
    // 1 フレームでは終わらない行数を回してから未定義行番号で停止する。
    let mut err = None;
    for i in 0..10 {
        err = s.tick(f64::from(i) * FRAME_MS);
        if err.is_some() {
            break;
        }
    }
    assert!(err.is_some(), "runtime error should surface via tick");
    assert!(!s.is_running());
}

#[test]
fn line_edit_prints_no_ok() {
    let mut s = new_session();
    type_str(&mut s, "10 PRINT 1");
    assert_eq!(s.on_enter(), None);
    // 行編集 (LIST への追加) は "OK" を出さない (IchigoJam 慣習)。
    assert_eq!(screen_text(&s.machine).matches("OK").count(), 1);
}

#[test]
fn reset_returns_to_power_on_state() {
    let mut s = new_session();
    let _ = s.exec_line(b"10 GOTO 10");
    let _ = s.exec_line(b"RUN");
    assert!(s.is_running());
    s.reset();
    assert!(!s.is_running());
    assert!(!s.is_awaiting_input());
    assert!(screen_text(&s.machine).contains("OK"));
}

/// 英字キー (HID 0x04 = A) を押して、REPL の現在行に出た文字を返す。
fn press_a(s: &mut Session, shift: bool) -> String {
    s.machine.screen_clear_line();
    let _ = s.feed_key(0x04, shift, false);
    vram_line(&s.machine, s.machine.cursory as usize)
}

/// CAPS は既定 ON (Shift なしで大文字、Shift ありで小文字)。CapsLock で反転する。
#[test]
fn caps_lock_toggles_letter_case() {
    let mut s = new_session();
    assert_eq!(press_a(&mut s, false), "A");
    assert_eq!(press_a(&mut s, true), "a");

    let _ = s.feed_key(HID_CAPS_LOCK, false, false);
    assert!(!s.machine.is_caps_on);
    assert_eq!(press_a(&mut s, false), "a");
    assert_eq!(press_a(&mut s, true), "A");

    let _ = s.feed_key(HID_CAPS_LOCK, false, false);
    assert_eq!(press_a(&mut s, false), "A");
}

/// CAPS は英字以外 (数字・記号) には影響しない。
#[test]
fn caps_does_not_affect_non_letters() {
    let mut s = new_session();
    s.machine.screen_clear_line();
    let _ = s.feed_key(0x1e, false, false); // 1
    let _ = s.feed_key(0x1e, true, false); // Shift+1 = !
    assert_eq!(vram_line(&s.machine, s.machine.cursory as usize), "1!");
}

/// OS の CapsLock 状態を受け取るホスト向け: 初回は基準として記録するだけで、
/// 状態が変わったときに CAPS を反転する。
#[test]
fn host_caps_lock_state_toggles_on_change() {
    let mut s = new_session();
    // OS 側が ON のまま起動しても、CAPS は既定の ON のまま
    s.machine.sync_host_caps_lock(true);
    assert!(s.machine.is_caps_on);
    s.machine.sync_host_caps_lock(true);
    assert!(s.machine.is_caps_on, "変化が無ければ反転しない");
    s.machine.sync_host_caps_lock(false);
    assert!(!s.machine.is_caps_on);
    s.machine.sync_host_caps_lock(true);
    assert!(s.machine.is_caps_on);
}

#[test]
fn reset_restores_caps_on() {
    let mut s = new_session();
    let _ = s.feed_key(HID_CAPS_LOCK, false, false);
    assert!(!s.machine.is_caps_on);
    s.reset();
    assert!(s.machine.is_caps_on);
}

/// 画面の各行 (0..24) を文字列で返す。
fn screen_lines(s: &Session) -> Vec<String> {
    (0..24).map(|y| vram_line(&s.machine, y)).collect()
}

/// 1 行ずつ `n*10 ?n` (n=1..=count) を登録する。
fn store_lines(s: &mut Session, count: i32) {
    for n in 1..=count {
        let _ = s.exec_line(format!("{} ?{n}", n * 10).as_bytes());
    }
}

/// 画面に収まらない LIST は、画面 1 枚分ずつ間を置いて表示する (元ファームと同じく
/// 画面の行数 - 1 に達する手前で 40 フレーム待つ)。
#[test]
fn long_list_pauses_between_pages() {
    let mut s = new_session();
    store_lines(&mut s, 40);
    type_str(&mut s, "LIST");
    assert_eq!(s.on_enter(), None);
    assert!(s.is_running(), "1 枚目を表示して一時停止する");
    // 入力行 ("LIST") の下に 22 行表示したところで止まる
    let lines = screen_lines(&s);
    let first = lines
        .iter()
        .position(|l| l == "10 ?1")
        .expect("1 行目が見えている");
    assert_eq!(lines[first - 1], "LIST");
    assert_eq!(lines[first + 21], "220 ?22");
    assert!(!lines.iter().any(|l| l == "230 ?23"), "{lines:?}");

    // 待機 (40 フレーム) が明けるまでは続きを出さない
    assert_eq!(s.tick(0.0), None);
    assert_eq!(s.tick(30.0 * FRAME_MS), None);
    assert!(!screen_lines(&s).iter().any(|l| l == "230 ?23"));

    let mut t_ms = 30.0 * FRAME_MS;
    while s.is_running() {
        t_ms += FRAME_MS;
        assert_eq!(s.tick(t_ms), None);
        assert!(t_ms < 10_000.0, "LIST が終わらない");
    }
    let lines = screen_lines(&s);
    let last = lines
        .iter()
        .position(|l| l == "400 ?40")
        .expect("最終行まで表示する");
    assert_eq!(lines[last + 1], "OK");
}

/// 一時停止中の ESC で LIST を中断する (Break)。
#[test]
fn escape_stops_paged_list() {
    let mut s = new_session();
    store_lines(&mut s, 40);
    type_str(&mut s, "LIST");
    let _ = s.on_enter();
    assert!(s.is_running());
    assert_eq!(s.tick(0.0), None);
    s.on_escape();
    assert_eq!(s.tick(FRAME_MS), Some(BasicError::Break));
    assert!(!s.is_running());
    let lines = screen_lines(&s);
    assert!(lines.iter().any(|l| l == "Break"), "{lines:?}");
    assert!(!lines.iter().any(|l| l == "230 ?23"), "{lines:?}");
}

/// 画面に収まる LIST は待たずに一度で表示する。
#[test]
fn short_list_does_not_pause() {
    let mut s = new_session();
    store_lines(&mut s, 5);
    type_str(&mut s, "LIST");
    assert_eq!(s.on_enter(), None);
    assert!(!s.is_running());
    let lines = screen_lines(&s);
    let last = lines
        .iter()
        .position(|l| l == "50 ?5")
        .expect("全行を表示する");
    assert_eq!(lines[last + 1], "OK");
}

/// WAIT 中の ESC は待機の終了を待たずに中断する (実機の IJB_wait と同じ)。
#[test]
fn escape_interrupts_wait_immediately() {
    let mut s = new_session();
    let _ = s.exec_line(b"10 WAIT 600");
    let _ = s.exec_line(b"20 ?\"AFTER\"");
    let _ = s.exec_line(b"RUN");
    assert_eq!(s.tick(0.0), None);
    assert!(s.is_waiting());
    s.on_escape();
    assert_eq!(s.tick(FRAME_MS), Some(BasicError::Break));
    assert!(!s.is_running());
    assert!(!screen_text(&s.machine).contains("AFTER"));
}

/// プログラム中の `WAIT n` は、実行したフレームから n フレーム後に再開する。
/// 実機の `IJB_wait` は呼んだ時点から n×1/60 秒待つ (IchigoJam_P/src/system.h)。
/// `WAIT n` だけのループは n フレームに 1 回まわる。
#[test]
fn wait_loop_runs_once_per_n_frames() {
    for (n, expected) in [(1, 12), (2, 6), (3, 4)] {
        let mut s = new_session();
        let _ = s.exec_line(format!("10 C=C+1:WAIT {n}:GOTO 10").as_bytes());
        let _ = s.exec_line(b"RUN");
        let mut t_ms = 0.0;
        for _ in 0..12 {
            t_ms += FRAME_MS;
            assert_eq!(s.tick(t_ms), None);
        }
        assert_eq!(
            common::var(&s.machine, b'C'),
            expected,
            "WAIT {n} のループを 12 フレーム回した回数"
        );
    }
}

/// `OK 2` のあいだは、即時実行のあとに OK を出さない。`OK 1` で元に戻る
/// (本家 main.c は `!noresmode` のときだけ OK を出す。`OK 2` で noresmode が立つ)。
/// 即時実行の `OK n` 自体は、その行をそこで止めて OK も出さない
/// (本家 command_ok は即時実行なら `_g.err = -1` (表示しないエラー) にする)。
#[test]
fn ok2_suppresses_ok_prompt() {
    let ok_rows = |s: &Session| {
        screen_text(&s.machine)
            .lines()
            .filter(|l| l.trim_end() == "OK")
            .count()
    };
    let mut s = new_session();
    assert_eq!(ok_rows(&s), 1, "起動時の OK");
    for cmd in ["OK 2", "?5"] {
        type_str(&mut s, cmd);
        assert_eq!(s.on_enter(), None);
    }
    assert_eq!(ok_rows(&s), 1, "OK 2 のあいだは出さない");
    type_str(&mut s, "OK 1");
    assert_eq!(s.on_enter(), None);
    assert_eq!(ok_rows(&s), 1, "即時実行の OK 1 自体は OK を出さない");
    type_str(&mut s, "?6");
    assert_eq!(s.on_enter(), None);
    assert_eq!(ok_rows(&s), 2, "OK 1 のあとは出す");
}

/// 即時実行の `OK` は行をそこで止めるので、同じ行の後ろは実行しない。
#[test]
fn immediate_ok_stops_the_line() {
    let mut s = new_session();
    type_str(&mut s, "OK 1:?7");
    assert_eq!(s.on_enter(), None);
    assert!(
        !screen_text(&s.machine).lines().any(|l| l.trim_end() == "7"),
        "{}",
        screen_text(&s.machine)
    );
}

/// INPUT 中の ESC は Break で止まり、OK は出さない (本家は IJB_input から戻ったあと
/// stopExecute で ERR_BREAK にする。エラーで止まったときは OK を出さない)。
#[test]
fn escape_during_input_breaks_without_ok() {
    let mut s = new_session();
    let _ = s.exec_line(b"10 INPUT A");
    let _ = s.exec_line(b"20 ?\"AFTER\"");
    type_str(&mut s, "RUN");
    assert_eq!(s.on_enter(), None);
    assert!(s.is_awaiting_input());
    s.on_escape();
    assert!(!s.is_awaiting_input());
    assert!(!s.is_running());
    assert_eq!(s.machine.last_error(), Some(BasicError::Break));
    let text = screen_text(&s.machine);
    assert!(text.contains("Break in 10"), "{text}");
    assert!(!text.contains("AFTER"));
    // INPUT のプロンプト "?" の後ろに続けて出ることもあるので、文字列として数える
    assert_eq!(text.matches("OK").count(), 1, "起動時の OK だけ\n{text}");
}

/// OK 2 のあいだは、INPUT 中の ESC でも何も出さない (本家 basic_printError は noresmode なら出さない)。
#[test]
fn escape_during_input_is_silent_in_ok2() {
    let mut s = new_session();
    type_str(&mut s, "OK 2");
    assert_eq!(s.on_enter(), None);
    type_str(&mut s, "INPUT A");
    assert_eq!(s.on_enter(), None);
    assert!(s.is_awaiting_input());
    s.on_escape();
    let text = screen_text(&s.machine);
    assert!(!text.contains("Break"), "{text}");
    // 起動時の OK と、打った "OK 2" の 2 つだけ ("?" の後ろに続く OK も数える)
    assert_eq!(text.matches("OK").count(), 2, "{text}");
}

/// Enter で RUN したときも、最初の WAIT は RUN したフレームから数える。
/// (RUN の最初の実行は on_enter の中で行うので、最後のフレームの時刻を起点にする)
#[test]
fn first_wait_after_typed_run_is_not_longer() {
    let mut s = new_session();
    let _ = s.exec_line(b"10 C=C+1:WAIT 1:GOTO 10");
    let mut t_ms = 0.0;
    for _ in 0..3 {
        t_ms += FRAME_MS;
        assert_eq!(s.tick(t_ms), None);
    }
    type_str(&mut s, "RUN");
    assert_eq!(s.on_enter(), None); // ここで 1 周目 (C=1) と WAIT 1
    assert_eq!(common::var(&s.machine, b'C'), 1);
    for _ in 0..12 {
        t_ms += FRAME_MS;
        assert_eq!(s.tick(t_ms), None);
    }
    assert_eq!(common::var(&s.machine, b'C'), 13, "毎フレーム 1 周する");
}

/// 描画の間隔がぶれても、`WAIT 1` のループは 1 秒に約 60 回まわる。
/// ブラウザの requestAnimationFrame やデスクトップの再描画は、間隔が 1/60 秒から
/// 毎回少しずれる (実測で 15.7〜17.6ms)。実時間の期限をぴったり比べると、早く来た
/// フレームで期限に届かずもう 1 フレーム待ってしまい、ループが 3 割ほど遅くなっていた。
#[test]
fn wait_loop_keeps_60_per_second_with_jittered_frames() {
    // (1 秒あたりの描画回数, ぶれの幅 ms)
    for (hz, jitter_ms) in [(60.0, 1.0), (120.0, 0.5)] {
        let mut s = new_session();
        let _ = s.exec_line(b"10 C=C+1:WAIT 1:GOTO 10");
        let _ = s.exec_line(b"RUN");
        let interval = 1000.0 / hz;
        let mut seed: u32 = 12345;
        let ticks = (hz * 10.0) as u32; // 10 秒ぶん
        for k in 1..=ticks {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            let r = f64::from(seed >> 16) / 65535.0; // 0.0〜1.0
            let t_ms = f64::from(k) * interval + (r * 2.0 - 1.0) * jitter_ms;
            assert_eq!(s.tick(t_ms), None);
        }
        let c = common::var(&s.machine, b'C');
        assert!(
            (597..=602).contains(&c),
            "{hz}Hz の描画で 10 秒: WAIT 1 のループは約 600 回のはず (実際 {c} 回)"
        );
    }
}

/// 出力の記録には、Enter で確定した行 (REPL で打った行・INPUT の答え) も入る。
/// 1 文字ずつではなく、BS などで直したあとの確定した内容が入る。
#[test]
fn output_capture_includes_entered_lines() {
    let mut s = new_session();
    s.machine.set_output_capture(true);
    type_str(&mut s, "?5X");
    let _ = s.feed_char(0x08); // BS で X を消す
    assert_eq!(s.on_enter(), None);
    assert_eq!(s.machine.take_output(), b"?5\n5\nOK\n");

    let _ = s.exec_line(b"10 INPUT A");
    type_str(&mut s, "RUN");
    assert_eq!(s.on_enter(), None);
    assert!(s.is_awaiting_input());
    type_str(&mut s, "7");
    assert_eq!(s.on_enter(), None);
    assert_eq!(common::var(&s.machine, b'A'), 7);
    // 答えたあとの続き (ここではプログラムの終わりと OK) は次のフレームで動く
    assert_eq!(s.tick(FRAME_MS), None);
    assert_eq!(s.machine.take_output(), b"RUN\n?7\nOK\n");
}
