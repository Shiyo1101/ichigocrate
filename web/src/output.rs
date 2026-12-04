//! 画面 (VRAM) を文字列として取り出す処理と、onPrint (画面出力ストリーミング) へ
//! 流す文字列への変換。
//!
//! onPrint へ流すのは、core が記録した出力 ([`Machine::take_output`])。画面の差分から
//! 推測しないので、CLS や LOCATE でカーソルが戻っても取りこぼさない。canvas や JS に
//! 依存しないのでネイティブで単体テストできる。

use ichigocrate_core::keycodes::{
    BACKSPACE, CURSOR_DOWN, CURSOR_LEFT, DELETE, END, FORM_FEED, HOME, INSERT_TOGGLE, KANA_TOGGLE,
    LINE_DELETE, LINE_SPLIT, LOCATE_PREFIX, PAGE_DOWN, PAGE_UP, SHIFT_SPACE,
};
use ichigocrate_core::Machine;

/// VRAM の 1 バイトを onPrint 用の文字へ変換する (印字不能・グラフィックは `?`)。
fn screen_char(c: u8) -> char {
    match c {
        0 => ' ',
        32..=126 => c as char,
        _ => '?',
    }
}

fn cells_to_string(cells: &[u8]) -> String {
    cells.iter().map(|&c| screen_char(c)).collect()
}

/// 画面全体を、各行の末尾空白を詰めて改行で連結した文字列にする。
pub(crate) fn screen_text(machine: &Machine) -> String {
    let cols = machine.screen_cols();
    machine
        .vram()
        .chunks(cols)
        .take(machine.screen_rows())
        .map(|row| cells_to_string(row).trim_end().to_owned())
        .collect::<Vec<_>>()
        .join("\n")
}

/// core が記録した出力のバイト列 ([`Machine::take_output`]) を、onPrint へ流す文字列にする。
///
/// - 印字できる ASCII はそのまま、改行は改行、タブは空白 2 つ (画面と同じ)
/// - 画面の操作だけをする制御コード (カーソル移動・BS・行削除など) は流さない。
///   LOCATE の続き (21 のあとの座標 2 バイト、またはスクロール方向 1 バイト) も流さない
/// - それ以外 (カナ・グラフィック・`CHR$(1)` などの記号) は `?`
pub(crate) fn output_text(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    let mut locate_pending: u8 = 0;
    for &b in bytes {
        if locate_pending > 0 {
            // 1 バイト目が制御コードならスクロール方向で、続きはこれだけ (screen_putc と同じ)
            locate_pending = u8::from(locate_pending == 2 && b >= b' ');
            continue;
        }
        match b {
            b'\n' => out.push('\n'),
            b'\t' => out.push_str("  "),
            0 => out.push(' '),
            LOCATE_PREFIX => locate_pending = 2,
            b'\r'
            | BACKSPACE
            | DELETE
            | CURSOR_LEFT..=CURSOR_DOWN
            | LINE_SPLIT
            | FORM_FEED
            | LINE_DELETE
            | HOME
            | END
            | PAGE_UP
            | PAGE_DOWN
            | SHIFT_SPACE
            | KANA_TOGGLE
            | INSERT_TOGGLE => {}
            _ => out.push(screen_char(b)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ichigocrate_core::session::Session;

    fn capturing_session() -> Session {
        let mut session = Session::new(Machine::new());
        session.machine.set_output_capture(true);
        session
    }

    #[test]
    fn streams_print_output_without_banner() {
        let mut session = capturing_session();
        assert_eq!(
            output_text(&session.machine.take_output()),
            "",
            "起動の表示は流さない"
        );
        session.exec_line(b"PRINT 1+2");
        assert_eq!(output_text(&session.machine.take_output()), "3\nOK\n");
        assert_eq!(output_text(&session.machine.take_output()), "");
    }

    /// CLS で画面の上へ戻ったあとの出力も、onPrint へ流れる。
    #[test]
    fn output_after_cls_is_streamed() {
        let mut session = capturing_session();
        session.exec_line(b"PRINT 1");
        assert_eq!(output_text(&session.machine.take_output()), "1\nOK\n");
        session.exec_line(b"CLS:PRINT \"HELLO\"");
        assert_eq!(output_text(&session.machine.take_output()), "HELLO\nOK\n");
    }

    /// 画面の操作だけをする制御コードと LOCATE の続きは流さず、記号やカナは `?` にする。
    #[test]
    fn output_text_drops_screen_controls() {
        let bytes = [
            b'A',
            CURSOR_LEFT,
            BACKSPACE,
            1,
            0xB1,
            b'\t',
            LOCATE_PREFIX,
            40,
            37,
            b'B',
            LOCATE_PREFIX,
            28,
            b'C',
            b'\n',
        ];
        assert_eq!(output_text(&bytes), "A??  BC\n");
    }

    #[test]
    fn screen_text_trims_trailing_spaces_per_row() {
        let mut session = Session::new(Machine::new());
        session.exec_line(b"CLS:PRINT \"HI\"");
        let text = screen_text(&session.machine);
        assert!(text.starts_with("HI\nOK\n\n"));
        assert_eq!(text.split('\n').count(), session.machine.screen_rows());
    }
}
