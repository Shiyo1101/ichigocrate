// Copyright 2014-2024 the IchigoJam authors. All rights reserved. MIT license.
// https://github.com/IchigoJam/ichigojam-firm/blob/main/IchigoJam_BASIC/tokens_v1.5.h

//! BASIC トークン定義 (IchigoJam v1.5 互換)。
//!
//! v1.4 との差分は KBD/DAC が 126/127 に挿入され、IOT.OUT 以降が +2
//! シフトしている点。KBD コマンドは実装、DAC は出力先がないため未対応
//! (SYNTAX ERROR で受ける) としつつトークン番号は予約しておく。

#![allow(dead_code)]

pub const N_TOKEN_OFFSET: u16 = 4;
pub const N_TOKEN: usize = 136;
pub const N_TOKEN_EXPRESSION: u16 = TOKEN_LET; // 式モード時のみマッチさせる上限

pub const TOKEN_NULL: u16 = 0;
pub const TOKEN_VAR: u16 = 1;
pub const TOKEN_NUMBER: u16 = 2;
pub const TOKEN_ERROR: u16 = 3;
pub const TOKEN_LAND_1: u16 = 4;
pub const TOKEN_LOR_1: u16 = 5;
pub const TOKEN_NOT: u16 = 6;
pub const TOKEN_AND: u16 = 7;
pub const TOKEN_XOR: u16 = 8;
pub const TOKEN_SHIFT_R: u16 = 9;
pub const TOKEN_SHIFT_L: u16 = 10;
pub const TOKEN_ASTER: u16 = 11;
pub const TOKEN_SLASH: u16 = 12;
pub const TOKEN_MOD_1: u16 = 13;
pub const TOKEN_MOD_2: u16 = 14;
pub const TOKEN_PLUS: u16 = 15;
pub const TOKEN_MINUS: u16 = 16;
pub const TOKEN_OR: u16 = 17;
pub const TOKEN_EQEQ: u16 = 18;
pub const TOKEN_EQ: u16 = 19;
pub const TOKEN_NE_1: u16 = 20;
pub const TOKEN_NE_2: u16 = 21;
pub const TOKEN_NE_3: u16 = 22;
pub const TOKEN_LE: u16 = 23;
pub const TOKEN_LT: u16 = 24;
pub const TOKEN_GE: u16 = 25;
pub const TOKEN_GT: u16 = 26;
pub const TOKEN_LAND_2: u16 = 27;
pub const TOKEN_LOR_2: u16 = 28;
pub const TOKEN_LNOT_1: u16 = 29;
pub const TOKEN_LNOT_2: u16 = 30;
pub const TOKEN_ARRAY: u16 = 31;
pub const TOKEN_ARRAY_E: u16 = 32;
pub const TOKEN_PAREN_B: u16 = 33;
pub const TOKEN_PAREN_E: u16 = 34;
pub const TOKEN_STRING: u16 = 35;
pub const TOKEN_AT: u16 = 36;
pub const TOKEN_USR: u16 = 37;
pub const TOKEN_ABS: u16 = 38;
pub const TOKEN_RND: u16 = 39;
pub const TOKEN_PEEK_1: u16 = 40; // "ASC(" (PEEK の別名)
pub const TOKEN_INKEY: u16 = 41;
pub const TOKEN_TICK: u16 = 42;
pub const TOKEN_SCR: u16 = 43;
pub const TOKEN_PEEK_2: u16 = 44;
pub const TOKEN_POINT: u16 = 45;
pub const TOKEN_IN: u16 = 46;
pub const TOKEN_ANA: u16 = 47;
pub const TOKEN_I2CR: u16 = 48;
pub const TOKEN_I2CW: u16 = 49;
pub const TOKEN_BTN: u16 = 50;
pub const TOKEN_POS: u16 = 51;
pub const TOKEN_SOUND: u16 = 52;
pub const TOKEN_VPEEK: u16 = 53;
pub const TOKEN_LEN: u16 = 54;
pub const TOKEN_FILE: u16 = 55;
pub const TOKEN_LINE: u16 = 56;
pub const TOKEN_LEFT: u16 = 57;
pub const TOKEN_RIGHT: u16 = 58;
pub const TOKEN_UP: u16 = 59;
pub const TOKEN_DOWN: u16 = 60;
pub const TOKEN_SPACE: u16 = 61;
pub const TOKEN_FREE: u16 = 62;
pub const TOKEN_VER: u16 = 63;
pub const TOKEN_IOT_IN: u16 = 64;
pub const TOKEN_SIN: u16 = 65;
pub const TOKEN_COS: u16 = 66;
pub const TOKEN_LET: u16 = 67;
pub const TOKEN_IF: u16 = 68;
pub const TOKEN_FOR: u16 = 69;
pub const TOKEN_NEXT: u16 = 70;
pub const TOKEN_GOTO: u16 = 71;
pub const TOKEN_GOSUB_1: u16 = 72;
pub const TOKEN_RETURN_1: u16 = 73;
pub const TOKEN_GOSUB_2: u16 = 74;
pub const TOKEN_RETURN_2: u16 = 75;
pub const TOKEN_PRINT_1: u16 = 76;
pub const TOKEN_LOCATE_1: u16 = 77;
pub const TOKEN_PRINT_2: u16 = 78;
pub const TOKEN_LOCATE_2: u16 = 79;
pub const TOKEN_POKE: u16 = 80;
pub const TOKEN_SCROLL: u16 = 81;
pub const TOKEN_COPY: u16 = 82;
pub const TOKEN_WAIT: u16 = 83;
pub const TOKEN_OUT: u16 = 84;
pub const TOKEN_PWM: u16 = 85;
pub const TOKEN_LED: u16 = 86;
pub const TOKEN_BEEP: u16 = 87;
pub const TOKEN_PLAY: u16 = 88;
pub const TOKEN_TEMPO: u16 = 89;
pub const TOKEN_UART: u16 = 90;
pub const TOKEN_SRND: u16 = 91;
pub const TOKEN_CLT: u16 = 92;
pub const TOKEN_CLS: u16 = 93;
pub const TOKEN_CLV_1: u16 = 94;
pub const TOKEN_CLK: u16 = 95;
pub const TOKEN_CLP: u16 = 96;
pub const TOKEN_CLO: u16 = 97;
pub const TOKEN_CLV_2: u16 = 98;
pub const TOKEN_VIDEO: u16 = 99;
pub const TOKEN_SLEEP: u16 = 100;
pub const TOKEN_INPUT: u16 = 101;
pub const TOKEN_REM_1: u16 = 102;
pub const TOKEN_DRAW: u16 = 103;
pub const TOKEN_NEW: u16 = 104;
pub const TOKEN_LIST: u16 = 105;
pub const TOKEN_RUN: u16 = 106;
pub const TOKEN_END: u16 = 107;
pub const TOKEN_STOP: u16 = 108;
pub const TOKEN_CONT: u16 = 109;
pub const TOKEN_LOAD: u16 = 110;
pub const TOKEN_LRUN: u16 = 111;
pub const TOKEN_SAVE: u16 = 112;
pub const TOKEN_FILES: u16 = 113;
pub const TOKEN_RENUM: u16 = 114;
pub const TOKEN_BPS: u16 = 115;
pub const TOKEN_LCD: u16 = 116;
pub const TOKEN_OK: u16 = 117;
pub const TOKEN_HELP: u16 = 118;
pub const TOKEN_RESET: u16 = 119;
pub const TOKEN_ELSE: u16 = 120;
pub const TOKEN_TO: u16 = 121;
pub const TOKEN_STEP: u16 = 122;
pub const TOKEN_THEN: u16 = 123;
pub const TOKEN_REM_2: u16 = 124;
pub const TOKEN_COMMA: u16 = 125;
pub const TOKEN_KBD: u16 = 126;
pub const TOKEN_DAC: u16 = 127;
pub const TOKEN_IOT_OUT: u16 = 128;
pub const TOKEN_WS_LED: u16 = 129;
pub const TOKEN_CHR: u16 = 130;
pub const TOKEN_STR: u16 = 131;
pub const TOKEN_DEC: u16 = 132;
pub const TOKEN_HEX: u16 = 133;
pub const TOKEN_BIN: u16 = 134;
pub const TOKEN_SEMICOLON: u16 = 135;
// ---- 以降は ichigocrate 独自拡張 (元ファームの番号と衝突しないよう末尾に追加) ----
pub const TOKEN_GET: u16 = 136;
pub const TOKEN_POST: u16 = 137;
pub const TOKEN_NET_FN: u16 = 138;
pub const TOKEN_NET: u16 = 139;

/// 末尾に追加した独自拡張のうち、式の中で使える関数のトークン。式の中では
/// [`N_TOKEN_EXPRESSION`] 未満の予約語しか照合しないため、これらは個別に照合する。
pub const EXPRESSION_EXTENSION_TOKENS: &[u16] = &[TOKEN_NET_FN];

/// 各エントリは `length_byte + chars` 形式 (length は length byte 自身を含む)。
/// 移植元の `TOKENS[]` バイナリ表現と一致させる。
pub const TOKENS: &[u8] = b"\x03&&\x03||\x02~\x02&\x02^\x03>>\x03<<\x02*\x02/\x02%\x04MOD\x02+\x02-\x02|\x03==\x02=\x03!=\x03<>\x03><\x03<=\x02<\x03>=\x02>\x04AND\x03OR\x02!\x04NOT\x02[\x02]\x02(\x02)\x02\"\x02@\x05USR(\x05ABS(\x05RND(\x05ASC(\x07INKEY(\x06TICK(\x05SCR(\x06PEEK(\x07POINT(\x04IN(\x05ANA(\x06I2CR(\x06I2CW(\x05BTN(\x05POS(\x07SOUND(\x07VPEEK(\x05LEN(\x07FILE()\x07LINE()\x05LEFT\x06RIGHT\x03UP\x05DOWN\x06SPACE\x07FREE()\x05VER(\x09IOT.IN()\x05SIN(\x05COS(\x04LET\x03IF\x04FOR\x05NEXT\x05GOTO\x04GSB\x04RTN\x06GOSUB\x07RETURN\x02?\x03LC\x06PRINT\x07LOCATE\x05POKE\x07SCROLL\x05COPY\x05WAIT\x04OUT\x04PWM\x04LED\x05BEEP\x05PLAY\x06TEMPO\x05UART\x05SRND\x04CLT\x04CLS\x04CLV\x04CLK\x04CLP\x04CLO\x06CLEAR\x06VIDEO\x06SLEEP\x06INPUT\x04REM\x05DRAW\x04NEW\x05LIST\x04RUN\x04END\x05STOP\x05CONT\x05LOAD\x05LRUN\x05SAVE\x06FILES\x06RENUM\x04BPS\x07SWITCH\x03OK\x05HELP\x06RESET\x05ELSE\x03TO\x05STEP\x05THEN\x02'\x02,\x04KBD\x04DAC\x08IOT.OUT\x07WS.LED\x06CHR$(\x06STR$(\x06DEC$(\x06HEX$(\x06BIN$(\x02;\x04GET\x05POST\x06NET()\x04NET";

/// `src[start..]` の先頭に予約語があれば、そのトークンと終わりの位置を返す。
///
/// トークン表の順に照合し、最初に一致したものを返す。大文字・小文字は区別せず、
/// 予約語の文字の間の空白は読み飛ばす。`src` の外は 0 として扱う。
/// `expr_mode` では [`N_TOKEN_EXPRESSION`] 未満の予約語と
/// [`EXPRESSION_EXTENSION_TOKENS`] だけを照合する (式の中の照合)。
pub fn match_keyword(src: &[u8], start: usize, expr_mode: bool) -> Option<(u16, usize)> {
    let mut p = 0usize;
    for i in 0..N_TOKEN {
        let len = TOKENS[p] as usize;
        let code = i as u16 + N_TOKEN_OFFSET;
        let skip =
            expr_mode && code >= N_TOKEN_EXPRESSION && !EXPRESSION_EXTENSION_TOKENS.contains(&code);
        if !skip {
            let mut pos = start;
            let mut hit = true;
            for &want in &TOKENS[p + 1..p + len] {
                let c = loop {
                    let c = src.get(pos).copied().unwrap_or(0);
                    pos += 1;
                    if c != b' ' {
                        break c;
                    }
                };
                if c.to_ascii_uppercase() != want {
                    hit = false;
                    break;
                }
            }
            if hit {
                return Some((code, pos));
            }
        }
        p += len;
    }
    None
}

/// 1 行に現れる予約語のトークンを、現れた順に返す (E2E の網羅チェック用)。
///
/// 照合は [`match_keyword`] で行う (式の中かどうかは区別しない)。
/// - 文字列リテラル (`"…"`) の中は読まない (`"` 自体は [`TOKEN_STRING`] として返す)
/// - `REM` と `'` より後ろは読まない
/// - 数値 (10 進、`#` の 16 進、`` ` `` の 2 進) は読み飛ばす
/// - 予約語でない文字 (変数名など) は 1 文字ずつ飛ばす
pub fn keywords_in_line(line: &[u8]) -> Vec<u16> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < line.len() {
        let c = line[i];
        if c == b' ' || c == b':' {
            i += 1;
        } else if c.is_ascii_digit() {
            i = skip_while(line, i, |c| c.is_ascii_digit());
        } else if c == b'#' {
            i = skip_while(line, i + 1, |c| c.is_ascii_hexdigit());
        } else if c == b'`' {
            i = skip_while(line, i + 1, |c| c == b'0' || c == b'1');
        } else if let Some((code, end)) = match_keyword(line, i, false) {
            out.push(code);
            if code == TOKEN_REM_1 || code == TOKEN_REM_2 {
                break;
            }
            i = if code == TOKEN_STRING {
                skip_while(line, end, |c| c != b'"') + 1
            } else {
                end
            };
        } else {
            i += 1;
        }
    }
    out
}

fn skip_while(line: &[u8], mut i: usize, f: impl Fn(u8) -> bool) -> usize {
    while i < line.len() && f(line[i]) {
        i += 1;
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keywords_skip_string_and_rem() {
        assert_eq!(
            keywords_in_line(b"10 ?\"GOTO\":REM PRINT"),
            [TOKEN_PRINT_1, TOKEN_STRING, TOKEN_REM_1]
        );
        assert_eq!(keywords_in_line(b"20 'LIST"), [TOKEN_REM_2]);
    }

    #[test]
    fn keywords_split_glued_words() {
        assert_eq!(
            keywords_in_line(b"FOR I=0TOK"),
            [TOKEN_FOR, TOKEN_EQ, TOKEN_TO]
        );
        assert_eq!(keywords_in_line(b"LC X,21"), [TOKEN_LOCATE_1, TOKEN_COMMA]);
    }

    #[test]
    fn keywords_skip_numbers() {
        // #ABC の C や `101 の 1 を予約語・変数として読まない
        assert_eq!(keywords_in_line(b"A=#FC+`101"), [TOKEN_EQ, TOKEN_PLUS]);
    }
}
