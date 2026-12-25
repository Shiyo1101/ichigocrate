// Copyright 2014-2024 the IchigoJam authors. All rights reserved. MIT license.
// https://github.com/IchigoJam/ichigojam-firm/blob/main/IchigoJam_BASIC/basic.h

//! `command_*` 群 — 各文 (PRINT, FOR, IF, SAVE, …) と `command_edit`、
//! および `print_dec` / `print_radix`。共通パース処理は `super::tokenizer`。
//!
//! 各 `command_*` は [`BResult`] を返し、エラーは `?` で呼出元へ伝搬する。
//! 表示は最上位の `basic_step` に集約されるため、ここでは `return Err(...)`
//! するだけでよい。

use crate::errors::*;
use crate::machine::{calc_div, calc_mod, strlen8, ListCursor, Machine, PC_NULL};
use crate::net::{
    parse_https_url, HttpMethod, HttpRequest, PendingHttp, ResponseSink, MAX_REQUEST_BYTES,
    NET_FAILED, NET_PENDING,
};
use crate::pins::LED_PORT;
use crate::ram::*;
use crate::tokens::*;

/// LIST で画面 1 枚分を表示するごとに置く待機 (フレーム数)。元ファームの `IJB_wait(40, 1)`。
const LIST_PAGE_WAIT_FRAMES: u32 = 40;

/// 10 進表記の桁数 (負数は `-` の分を含む)。元ファームの `getBeam`。
fn decimal_digits(n: i16) -> usize {
    let digits = (n as i32).unsigned_abs().checked_ilog10().unwrap_or(0) as usize + 1;
    digits + usize::from(n < 0)
}

impl Machine {
    /// 行番号付きの入力で LIST 領域へ追加/削除を行う。
    /// プログラム実行中 (pc が LIST 内) は呼ばれない前提。
    pub(super) fn command_edit(&mut self, number: i16) -> BResult<()> {
        if number <= 0 || self.pc_in_list() {
            return Err(ERR_SYNTAX_ERROR);
        }
        let found = self.list_find(number);
        if self.list_get_number(found) == number {
            let len = self.list_get_length(found) as u16 + 4;
            let mut dst = found as usize;
            let mut src = found as usize + len as usize;
            while src < self.list_size as usize {
                self.ram[OFFSET_RAM_LIST + dst] = self.ram[OFFSET_RAM_LIST + src];
                dst += 1;
                src += 1;
            }
            self.list_size -= len;
            self.list_set_number(self.list_size, 0);
        }

        // 末尾スペース除去 (1 個は残す)
        while self.pc > 0 && self.ram_at(self.pc - 1) == b' ' {
            if self.pc < 2 || self.ram_at(self.pc - 2) != b' ' {
                break;
            }
            self.pc -= 1;
        }
        if self.ram_at(self.pc) == 0 {
            return Ok(()); // 行番号のみ → 削除のみで終了
        }

        // 挿入位置より後ろを新しい行長ぶんだけ後方へずらして隙間を作る。
        let len_str = strlen8(&self.ram, self.pc);
        let align = (len_str & 1) as u16;
        let mut src = self.list_size as i32;
        let dst_end = self.list_size + len_str as u16 + align + 4;
        if dst_end as usize + 2 > IJB_SIZEOF_LIST {
            return Err(ERR_OUT_OF_MEMORY);
        }
        self.list_size = dst_end;
        let mut dst = dst_end as i32;
        while src > found as i32 {
            dst -= 1;
            src -= 1;
            self.ram[OFFSET_RAM_LIST + dst as usize] = self.ram[OFFSET_RAM_LIST + src as usize];
        }

        // 隙間へ行ヘッダ (行番号・長さ) と本文をコピーする。
        self.list_set_number(self.list_size, 0);
        self.list_set_number(found, number);
        self.list_set_length(found, len_str as u8);
        let mut dst = found as usize + 3;
        loop {
            let c = self.ram_at(self.pc);
            self.pc += 1;
            self.ram[OFFSET_RAM_LIST + dst] = c;
            dst += 1;
            if c == 0 {
                break;
            }
        }
        if align == 1 {
            self.ram[OFFSET_RAM_LIST + dst] = 0;
        }
        Ok(())
    }

    // ---- 制御フロー ----

    pub(super) fn command_rem(&mut self) {
        while self.pc < self.ram.len() && self.ram[self.pc] != 0 {
            self.pc += 1;
        }
    }

    pub(super) fn command_let(&mut self, terminator: u16) -> BResult<()> {
        let t = self.token_get();
        let v: usize = match t.code {
            TOKEN_VAR => t.value as usize,
            TOKEN_ARRAY => {
                let v = self.token_get_array_index()?;
                // 配列 + COMMA は連続代入 (A(i),v0,v1,... を順に埋める)
                if terminator == TOKEN_COMMA {
                    return self.command_let_array_chain(v, terminator);
                }
                v
            }
            _ => return Err(ERR_SYNTAX_ERROR),
        };
        if self.token_get().code != terminator {
            return Err(ERR_SYNTAX_ERROR);
        }
        self.command_let2(v)?;
        self.expect_statement_end()
    }

    /// `A(i),v0,v1,...` の連続代入。`start` から順に配列要素へ書き込む。
    fn command_let_array_chain(&mut self, start: usize, terminator: u16) -> BResult<()> {
        if self.token_get().code != terminator {
            return Err(ERR_SYNTAX_ERROR);
        }
        let mut v = start;
        self.command_let2(v)?;
        loop {
            let t = self.token_get();
            if t.code != terminator {
                self.token_back();
                return self.expect_statement_end();
            }
            v += 1;
            if v >= IJB_SIZEOF_ARRAY {
                return Err(ERR_INDEX_OUT_OF_RANGE);
            }
            self.command_let2(v)?;
        }
    }

    fn command_let2(&mut self, v: usize) -> BResult<i16> {
        let value = self.eval_expression()?;
        self.var_set(v, value);
        Ok(value)
    }

    pub(super) fn command_if(&mut self) -> BResult<()> {
        let b = self.eval_expression()?;
        if b != 0 {
            let t = self.token_get();
            if t.code != TOKEN_THEN {
                self.token_back();
            }
        } else {
            // 偽分岐: ELSE か行末まで読み飛ばす
            loop {
                let code = self.token_get().code;
                if code == TOKEN_NULL {
                    if self.ram_at(self.pc) == 0 {
                        break;
                    }
                    self.pc += 1;
                } else if code == TOKEN_STRING {
                    self.skip_string_literal();
                } else if code == TOKEN_ELSE {
                    break;
                } else if code == TOKEN_IF || code == TOKEN_REM_1 || code == TOKEN_REM_2 {
                    self.command_rem();
                    break;
                }
            }
        }
        Ok(())
    }

    pub(super) fn command_for(&mut self) -> BResult<()> {
        if self.for_depth as usize >= IJB_SIZEOF_FOR_STACK {
            return Err(ERR_STACK_OVERFLOW);
        }
        self.for_stack[self.for_depth as usize] = self.pc;
        self.for_depth += 1;

        let v = self.parse_lvalue_index()?;
        let t = self.token_get();
        if t.code != TOKEN_EQ && t.code != TOKEN_COMMA {
            return Err(ERR_SYNTAX_ERROR);
        }
        let ival = self.command_let2(v)?;
        self.expect_token(TOKEN_TO)?;
        let to = self.eval_expression()?;
        let mut step: i16 = 1;
        let t = self.token_get();
        if t.code != TOKEN_STEP {
            self.token_back();
        } else {
            step = self.eval_expression()?;
        }
        if (step > 0 && ival > to) || (step < 0 && ival < to) {
            return Err(ERR_ILLEGAL_ARGUMENT);
        }
        self.expect_statement_end()
    }

    pub(super) fn command_next(&mut self) -> BResult<()> {
        if self.for_depth == 0 {
            return Err(ERR_NOT_MATCH);
        }
        self.expect_statement_end()?;
        let bkpc = self.pc;
        self.pc = self.for_stack[self.for_depth as usize - 1];
        let v = self.parse_lvalue_index()?;
        let t = self.token_get();
        if t.code != TOKEN_EQ && t.code != TOKEN_COMMA {
            return Err(ERR_SYNTAX_ERROR);
        }
        let ival = self.eval_expression()?;
        self.expect_token(TOKEN_TO)?;
        let to = self.eval_expression()?;
        let mut step: i16 = 1;
        let t = self.token_get();
        if t.code != TOKEN_STEP {
            self.token_back();
        } else {
            step = self.eval_expression()?;
        }
        self.expect_statement_end()?;

        let cur = self.var_get(v);
        if cur == to {
            self.pc = bkpc;
            self.for_depth -= 1;
            return Ok(());
        }
        if ival <= to {
            if cur.wrapping_add(step) > to {
                self.pc = bkpc;
                self.for_depth -= 1;
                return Ok(());
            }
        } else if cur.wrapping_add(step) < to {
            self.pc = bkpc;
            self.for_depth -= 1;
            return Ok(());
        }
        self.var_set(v, cur.wrapping_add(step));
        Ok(())
    }

    pub(super) fn command_goto(&mut self) -> BResult<()> {
        let n = self.eval_expression()?;
        let idx = self.list_find_goto(n);
        if idx < 0 {
            return Err(ERR_UNDEFINED_LINE);
        }
        self.expect_statement_end()?;
        self.list_set_pc(idx as u16);
        Ok(())
    }

    pub(super) fn command_gosub(&mut self) -> BResult<()> {
        if self.gosub_depth as usize >= IJB_SIZEOF_GOSUB_STACK {
            return Err(ERR_STACK_OVERFLOW);
        }
        let n = self.eval_expression()?;
        let idx = self.list_find_goto(n);
        if idx < 0 {
            return Err(ERR_UNDEFINED_LINE);
        }
        self.expect_statement_end()?;
        self.gosub_stack[self.gosub_depth as usize] = self.pc;
        self.gosub_depth += 1;
        self.list_set_pc(idx as u16);
        Ok(())
    }

    pub(super) fn command_return(&mut self) -> BResult<()> {
        if self.gosub_depth == 0 {
            return Err(ERR_NOT_MATCH);
        }
        self.expect_statement_end()?;
        self.gosub_depth -= 1;
        self.pc = self.gosub_stack[self.gosub_depth as usize];
        Ok(())
    }

    pub(super) fn command_cont(&mut self) -> BResult<()> {
        self.expect_statement_end()?;
        if !self.pc_in_list() {
            self.pc = self.break_resume_pc;
        }
        if self.pc_in_list() {
            let mut index: u16 = 0;
            loop {
                let n = self.list_get_number(index);
                let size = self.list_get_length(index) as usize;
                if self.pc < OFFSET_RAM_LIST + index as usize + size + 4 {
                    let i = self.list_find_goto(n);
                    if i < 0 {
                        return Err(ERR_UNDEFINED_LINE);
                    }
                    self.list_set_pc(i as u16);
                    break;
                }
                if n == 0 {
                    break;
                }
                index = index.wrapping_add(size as u16).wrapping_add(4);
            }
        }
        Ok(())
    }

    pub(super) fn command_end(&mut self) -> BResult<()> {
        self.expect_statement_end()?;
        self.pc = PC_NULL;
        self.break_resume_pc = PC_NULL;
        Ok(())
    }

    pub(super) fn command_run(&mut self) -> BResult<()> {
        self.expect_statement_end()?;
        self.gosub_depth = 0;
        self.for_depth = 0;
        self.key_clear_key();
        if self.list_size > 0 {
            self.list_set_pc(0);
        } else {
            self.pc = PC_NULL;
            self.break_resume_pc = PC_NULL;
        }
        Ok(())
    }

    pub(super) fn command_at(&mut self) -> BResult<()> {
        // ラベル行はコメントとして扱う
        while self.pc < self.ram.len() && self.ram[self.pc] != 0 && self.ram[self.pc] != b':' {
            self.pc += 1;
        }
        self.expect_statement_end()
    }

    pub(super) fn command_ok(&mut self) -> BResult<()> {
        // 引数 2 で「応答抑制 (is_quiet_mode)」を有効化。それ以外は解除。
        let mut quiet = false;
        if self.token_get_char() != 0 {
            quiet = self.eval_expression()? == 2;
        }
        self.expect_statement_end()?;
        self.is_quiet_mode = quiet;
        // 即時実行なら、行をここで止めて OK も出さない (本家 command_ok の `_g.err = -1`)。
        // プログラムの中では何もせず続ける。
        if !self.pc_in_list() {
            self.pc = PC_NULL;
            self.is_ok_prompt_skipped = true;
        }
        Ok(())
    }

    // ---- 入出力 (画面, 変数, ピクセル) ----

    pub(super) fn command_print(&mut self) -> BResult<()> {
        let mut retflg = true;
        loop {
            let t = self.token_get();
            if t.code == TOKEN_NULL || t.code == TOKEN_ELSE {
                self.token_back();
                break;
            }
            match t.code {
                TOKEN_STRING => self.print_string_literal(),
                TOKEN_CHR => loop {
                    let n = self.eval_expression()?;
                    self.put_chr((n & 0xff) as u8);
                    let t = self.token_get();
                    if t.code == TOKEN_COMMA {
                        continue;
                    }
                    if t.code != TOKEN_PAREN_E {
                        return Err(ERR_SYNTAX_ERROR);
                    }
                    break;
                },
                TOKEN_DEC => {
                    let (n2, m) = self.parse_format_args(0)?;
                    self.print_dec(n2, m);
                }
                TOKEN_HEX => {
                    let (n2, m) = self.parse_format_args(0)?;
                    self.print_radix(n2 as u16, m, 4);
                }
                TOKEN_BIN => {
                    let (n2, m) = self.parse_format_args(0)?;
                    self.print_radix(n2 as u16, m, 1);
                }
                TOKEN_STR => {
                    let (n, m) = self.parse_format_args(-1)?;
                    self.put_str_from_mem(n as i32, m);
                }
                TOKEN_ERROR => return Err(ERR_SYNTAX_ERROR),
                _ => {
                    self.token_back();
                    let n = self.eval_expression()?;
                    self.put_num(n as i32);
                }
            }
            retflg = true;
            let t = self.token_get();
            if t.code == TOKEN_NULL || t.code == TOKEN_ELSE {
                self.token_back();
                break;
            }
            if t.code == TOKEN_COMMA {
                self.put_chr(b' ');
            } else if t.code == TOKEN_SEMICOLON {
                retflg = false;
            } else {
                return Err(ERR_SYNTAX_ERROR);
            }
        }
        if retflg {
            self.put_chr(b'\n');
        }
        self.expect_statement_end()
    }

    /// INPUT [prompt,] var: プロンプトを表示し、対話入力で 1 行受け取って
    /// 変数へ代入する。文字列リテラルがあればそれを、無ければ `?` を出す。
    ///
    /// 実際の代入は入力確定後に [`Machine::input_complete`] が行う。ここでは
    /// プロンプトを出し、代入先を `input_pending` に記録して入力待ち状態へ
    /// 遷移するだけ。`pc` は INPUT 文の直後を指すため、入力確定後はそのまま
    /// 実行を継続できる。
    pub(super) fn command_input(&mut self) -> BResult<()> {
        let t = self.token_get();
        let target = if t.code == TOKEN_STRING {
            self.print_string_literal();
            self.expect_token(TOKEN_COMMA)?;
            self.parse_lvalue_index()?
        } else {
            self.put_chr(b'?');
            self.token_back();
            self.parse_lvalue_index()?
        };
        self.expect_statement_end()?;
        self.input_pending = Some(target);
        Ok(())
    }

    pub(super) fn command_new(&mut self) -> BResult<()> {
        self.expect_statement_end()?;
        self.ram[OFFSET_RAM_LIST..OFFSET_RAM_LIST + SIZE_RAM_LIST].fill(0);
        self.list_size = 0;
        self.pc = PC_NULL;
        self.break_resume_pc = PC_NULL;
        Ok(())
    }

    /// 実機の電源 ON/OFF による再起動と同一 ([`Machine::power_on_reset`])。
    pub(super) fn command_reset(&mut self) -> BResult<()> {
        self.expect_statement_end()?;
        self.power_on_reset();
        Ok(())
    }

    pub(super) fn command_list(&mut self) -> BResult<()> {
        let mut min = 0i16;
        let mut max = 0i32;
        if self.token_get_char() != 0 {
            min = self.eval_expression()?;
            let code = self.token_get().code;
            match code {
                TOKEN_COMMA => {
                    max = self.eval_expression()? as i32;
                }
                TOKEN_NULL | TOKEN_ELSE => {
                    if min < 0 {
                        max = -min as i32;
                        min = 0;
                    } else {
                        max = min as i32;
                    }
                    self.token_back();
                }
                _ => return Err(ERR_SYNTAX_ERROR),
            }
        }
        if max == 0 {
            max = 1 << 14;
            if min as i32 > max {
                max = -1;
            }
        }
        self.expect_statement_end()?;
        self.list_cursor = Some(ListCursor {
            index: 0,
            rows: 0,
            min,
            max,
            counted: false,
        });
        self.list_continue()
    }

    /// LIST の表示を進める。画面 1 枚分 (画面の行数 - 1) を超える手前で
    /// [`LIST_PAGE_WAIT_FRAMES`] だけ待機を積んで一時停止し、続きを `list_cursor` に
    /// 残す (再開は次の `step_once`)。各行の表示前に ESC を確かめ、押されていれば中断する。
    pub(super) fn list_continue(&mut self) -> BResult<()> {
        let Some(mut cur) = self.list_cursor.take() else {
            return Ok(());
        };
        loop {
            let num = self.list_get_number(cur.index);
            if num == 0 || num as i32 > cur.max {
                return Ok(());
            }
            if num >= cur.min {
                let text_start = OFFSET_RAM_LIST + cur.index as usize + 3;
                if !std::mem::take(&mut cur.counted) {
                    // 行番号 + 空白 + 本文が画面上で占める行数 (元ファームの計算どおり)
                    let len = decimal_digits(num) + strlen8(&self.ram, text_start) + 2;
                    let rows = (len / self.text_cols) as i32 + 1;
                    cur.rows += rows;
                    if cur.rows >= self.text_rows as i32 - 1 {
                        cur.rows = rows;
                        cur.counted = true;
                        self.wait_frames = self.wait_frames.saturating_add(LIST_PAGE_WAIT_FRAMES);
                        self.list_cursor = Some(cur);
                        return Ok(());
                    }
                }
                if self.is_break_requested() {
                    return Err(ERR_BREAK);
                }
                self.put_num(num as i32);
                self.put_chr(b' ');
                let mut p = text_start;
                while p < self.ram.len() && self.ram[p] != 0 {
                    let c = self.ram[p];
                    self.put_chr(c);
                    p += 1;
                }
                self.put_chr(b'\n');
            }
            cur.index = cur
                .index
                .wrapping_add(self.list_get_length(cur.index) as u16)
                .wrapping_add(4);
        }
    }

    pub(super) fn command_led(&mut self) -> BResult<()> {
        let n = self.eval_expression()?;
        // 本家も、LED は OUT 7 と同じ。
        self.pins.out(LED_PORT, i16::from(n != 0));
        self.expect_statement_end()
    }

    /// `OUT 値` は全部の端子へ、`OUT 番号,値` は 1 つの端子へ出す。
    pub(super) fn command_out(&mut self) -> BResult<()> {
        let n = self.eval_expression()?;
        if self.token_get().code == TOKEN_COMMA {
            let value = self.eval_expression()?;
            self.pins.out(n, value);
        } else {
            self.token_back();
            self.pins.out(0, n);
        }
        self.expect_statement_end()
    }

    pub(super) fn command_clo(&mut self) -> BResult<()> {
        self.pins.clear();
        self.expect_statement_end()
    }

    pub(super) fn command_wait(&mut self) -> BResult<()> {
        let n = self.eval_expression()?;
        self.parse_optional_trailing_arg(1)?;
        // フレームベースの協調的待機。UI アプリは毎フレーム wait_frames を
        // 1 ずつ減らし、0 になるまで basic_step を呼ばない。
        self.wait_frames = self.wait_frames.saturating_add(n.max(0) as u32);
        Ok(())
    }

    pub(super) fn command_cls(&mut self) -> BResult<()> {
        self.expect_statement_end()?;
        self.screen_clear();
        Ok(())
    }

    pub(super) fn command_clt(&mut self) -> BResult<()> {
        self.expect_statement_end()?;
        self.reset_tick_counters();
        Ok(())
    }

    pub(super) fn command_clv(&mut self) -> BResult<()> {
        self.expect_statement_end()?;
        self.clear_vars();
        Ok(())
    }

    pub(super) fn command_locate(&mut self) -> BResult<()> {
        let x = self.eval_expression()?;
        let code = self.token_get().code;
        let (x, y) = if code == TOKEN_COMMA {
            let y = self.eval_expression()?;
            let code = self.token_get().code;
            if code == TOKEN_COMMA {
                self.is_cursor_visible = self.eval_expression()? != 0;
            } else {
                self.is_cursor_visible = false;
                self.token_back();
            }
            (x as i32, y as i32)
        } else {
            self.token_back();
            let y = calc_div(x as i32, self.text_cols as i32);
            let x = calc_mod(x as i32, self.text_cols as i32);
            (x, y)
        };
        self.expect_statement_end()?;
        self.screen_locate(x, y);
        Ok(())
    }

    /// VIDEO n[,clkdiv] — 映像モード切替。
    ///
    /// ```text
    /// VIDEO 0 - 表示オフ
    /// VIDEO 1 - 通常
    /// VIDEO 2 - 反転
    /// VIDEO 3 - 拡大
    /// VIDEO 4 - 拡大反転
    /// ```
    ///
    /// `(video - 1) >> 1` が拡大段階 (最大 3 でクリップ)、`video & 1 == 0`
    /// が反転フラグ。clkdiv (省電力時のクロック分周) は実機固有なので
    /// デスクトップ移植では読み飛ばすだけ。
    pub(super) fn command_video(&mut self) -> BResult<()> {
        let video = self.eval_expression()?;
        // 第 2 引数 (clkdiv) は実機専用。値は捨てるが構文だけ受理する。
        let _clkdiv = self.parse_optional_trailing_arg(1)?;
        self.expect_statement_end()?;

        if video != 0 {
            let video = video.max(0);
            self.is_screen_inverted = (video & 1) == 0; // VIDEO 2, 4 -> 反転
            let big = (((video - 1) >> 1).min(3)) as u8; // VIDEO 3, 4 -> 拡大
            if big != self.screen_zoom_shift {
                // 拡大段階が変わると論理画面サイズも変わるため一旦クリアする。
                self.screen_zoom_shift = big;
                self.video_on();
                self.screen_clear();
            } else {
                self.video_on();
            }
        } else {
            self.is_video_enabled = false;
        }
        Ok(())
    }

    pub(super) fn command_scroll(&mut self) -> BResult<()> {
        let dir = self.eval_expression()?;
        self.expect_statement_end()?;
        self.screen_scroll(dir as i32);
        Ok(())
    }

    pub(super) fn command_poke(&mut self) -> BResult<()> {
        let mut n1 = self.eval_expression()?;
        self.expect_token(TOKEN_COMMA)?;
        let n2 = self.eval_expression()?;
        self.poke(n1 as i32, n2 as u8);
        loop {
            let code = self.token_get().code;
            if code != TOKEN_COMMA {
                self.token_back();
                return self.expect_statement_end();
            }
            n1 = n1.wrapping_add(1);
            let n2 = self.eval_expression()?;
            self.poke(n1 as i32, n2 as u8);
        }
    }

    pub(super) fn command_copy(&mut self) -> BResult<()> {
        let mut dst = self.eval_expression()?;
        self.expect_token(TOKEN_COMMA)?;
        let mut src = self.eval_expression()?;
        self.expect_token(TOKEN_COMMA)?;
        let len = self.eval_expression()?;
        if len > 0 {
            for _ in 0..len {
                let v = self.peek(src as i32);
                self.poke(dst as i32, v);
                dst = dst.wrapping_add(1);
                src = src.wrapping_add(1);
            }
        } else {
            for _ in 0..(-len) {
                let v = self.peek(src as i32);
                self.poke(dst as i32, v);
                dst = dst.wrapping_sub(1);
                src = src.wrapping_sub(1);
            }
        }
        self.expect_statement_end()
    }

    pub(super) fn command_clp(&mut self) -> BResult<()> {
        self.reset_pcg_to_font();
        self.expect_statement_end()
    }

    pub(super) fn command_clk(&mut self) -> BResult<()> {
        self.key_clear_key();
        self.expect_statement_end()
    }

    pub(super) fn command_srnd(&mut self) -> BResult<()> {
        let n = self.eval_expression()?;
        self.expect_statement_end()?;
        self.random_seed(n as i32);
        Ok(())
    }

    /// `KBD n` (Ver1.5 〜): キーボードレイアウトを切り替える。`!!n` で 0/1
    /// に正規化 (0 = US, 1 = JA)。`keyboard_id` を更新するとホスト側の
    /// [`crate::keymap::lookup`] が引く表が切り替わり、物理キー位置から
    /// 引いた文字が US/JA で変わる (例: Shift+2 が US で `@`、JA で `"`)。
    /// `VER(2)` も同値を返す。実機の `keycode2ascii` 差し替え相当だが、
    /// フラッシュ永続化はメモリ内のみ。
    pub(super) fn command_kbd(&mut self) -> BResult<()> {
        let n = self.eval_expression()?;
        self.expect_statement_end()?;
        self.keyboard_id = u8::from(n != 0);
        Ok(())
    }

    /// DRAW は 2〜5 個のカンマ区切り値を取り、その個数で点/線と既定 cmd を
    /// 決める。`cmd` は描画モード (0=消去, 1=描画, 2=反転)。
    ///
    /// ```text
    /// DRAW x,y            → 点を描画           PSET(x, y, 1)
    /// DRAW x,y,c          → 点を cmd c で描画   PSET(x, y, c)
    /// DRAW x1,y1,x2,y2    → 線を描画           LINE(x1,y1,x2,y2, 1)
    /// DRAW x1,y1,x2,y2,c  → 線を cmd c で描画   LINE(x1,y1,x2,y2, c)
    /// ```
    pub(super) fn command_draw(&mut self) -> BResult<()> {
        let mut args = [0i32; 5];
        let mut count = 0usize;
        while count < args.len() {
            args[count] = self.eval_expression()? as i32;
            count += 1;
            if self.token_get().code != TOKEN_COMMA {
                break;
            }
        }
        self.expect_statement_end()?;
        match count {
            2 => {
                self.screen_pset(args[0], args[1], 1);
            }
            3 => {
                self.screen_pset(args[0], args[1], args[2]);
            }
            4 => self.screen_line(args[0], args[1], args[2], args[3], 1),
            5 => self.screen_line(args[0], args[1], args[2], args[3], args[4]),
            // 引数 1 個以下は座標が揃わないので構文エラー。
            _ => return Err(ERR_SYNTAX_ERROR),
        }
        Ok(())
    }

    // ---- SAVE / LOAD / LRUN / FILES (ホストストレージ経由) ----

    pub(super) fn command_save(&mut self) -> BResult<()> {
        let n = self.parse_optional_expr(self.last_file_slot as i16)?;
        self.expect_statement_end()?;

        let list_size = self.list_size as usize;
        let data: Vec<u8> = self.ram[OFFSET_RAM_LIST..OFFSET_RAM_LIST + list_size].to_vec();
        let ok = if let Some(s) = self.storage.as_mut() {
            s.save(n as u8, &data)
        } else {
            false
        };
        if !ok {
            return Err(ERR_FILE_ERROR);
        }
        self.last_file_slot = n as u8;
        if !self.is_quiet_mode {
            self.put_str("Saved ");
            self.put_num(list_size as i32);
            self.put_str("byte\n");
        }
        Ok(())
    }

    pub(super) fn command_load(&mut self, lrun: bool) -> BResult<()> {
        let n = self.parse_optional_expr(self.last_file_slot as i16)?;
        let mut m: i16 = 0;
        if lrun {
            let code = self.token_get().code;
            if code == TOKEN_COMMA {
                m = self.eval_expression()?;
            } else {
                self.token_back();
            }
        }
        self.expect_statement_end()?;

        self.ram[OFFSET_RAM_LIST..OFFSET_RAM_LIST + SIZE_RAM_LIST].fill(0);
        self.list_size = 0;
        self.pc = PC_NULL;
        self.break_resume_pc = PC_NULL;

        let max = SIZE_RAM_LIST - 2;
        let mut buf = vec![0u8; max];
        let read = self.storage.as_mut().and_then(|s| s.load(n as u8, &mut buf));
        let Some(read) = read else {
            return Err(ERR_FILE_ERROR);
        };
        self.ram[OFFSET_RAM_LIST..OFFSET_RAM_LIST + read].copy_from_slice(&buf[..read]);

        // 行を辿って list_size を再算出 (壊れた SAVE データの検出を兼ねる)
        let mut index: u16 = 0;
        let mut bk_num = 0i16;
        loop {
            let num = self.list_get_number(index);
            if num == 0 {
                break;
            }
            if num <= bk_num {
                return Err(ERR_FILE_ERROR);
            }
            bk_num = num;
            let next = (index as usize) + self.list_get_length(index) as usize + 4;
            if next >= max {
                return Err(ERR_FILE_ERROR);
            }
            index = next as u16;
        }
        self.list_size = index;
        self.last_file_slot = n as u8;

        if !lrun && !self.is_quiet_mode {
            self.put_str("Loaded ");
            self.put_num(index as i32);
            self.put_str("byte\n");
        }

        if lrun {
            self.gosub_depth = 0;
            self.for_depth = 0;
            if self.list_size > 0 {
                let start = if m > 0 {
                    let i = self.list_find_goto(m);
                    if i < 0 {
                        return Err(ERR_UNDEFINED_LINE);
                    }
                    i as u16
                } else {
                    0
                };
                self.list_set_pc(start);
            }
        }
        Ok(())
    }

    pub(super) fn command_files(&mut self) -> BResult<()> {
        let slot_count = self.storage.as_ref().map_or(0, |s| s.slot_count());
        let mut endn = slot_count.saturating_sub(1) as i16;
        let mut startn = 0i16;
        if self.token_get_char() != 0 {
            endn = self.eval_expression()?;
            let t = self.token_get();
            if t.code != TOKEN_COMMA {
                self.token_back();
            } else {
                startn = endn;
                endn = self.eval_expression()?;
            }
        }
        self.expect_statement_end()?;

        const PEEK_LEN: usize = SCREEN_W;
        /// プログラムの 1 行の見出し (行番号 2 バイト + 長さ 1 バイト)。
        const LINE_HEADER_LEN: usize = 3;
        let mut buf = [0u8; PEEK_LEN];
        for i in startn..=endn {
            if i < 0 {
                continue;
            }
            // 実機の SAVE はフラッシュの 1 セクタ全体を書くので、どのスロットも 32 バイト
            // 読める。ここでは使っている分だけを保存するため、行の見出しが読めれば表示する
            // (読めなかった残りは 0 で、行の終わりとして扱われる)。
            buf.fill(0);
            let res = self.storage.as_mut().and_then(|s| s.peek(i as u8, &mut buf));
            let b = self.put_num(i as i32);
            if res.is_some_and(|n| n >= LINE_HEADER_LEN) {
                let line_num = i16::from_le_bytes([buf[0], buf[1]]);
                if line_num > 0 {
                    self.put_chr(b' ');
                    let mut len = buf[2] as usize;
                    let max_show = PEEK_LEN.saturating_sub(3 + b as usize);
                    if len > max_show {
                        len = max_show;
                    }
                    for &c in &buf[3..3 + len] {
                        if c == 0 {
                            break;
                        }
                        self.put_chr(c);
                    }
                }
            }
            self.put_chr(b'\n');
        }
        Ok(())
    }

    /// GET url[,書き込み先,最大長] (ichigocrate 拡張): `url` (文字列またはそのアドレス) へ
    /// HTTPS の GET を発行し、応答が届くまで実行を止める。書き込み先を書くと応答を
    /// そこへ書き込み、省くと即時実行ならキー入力として流し込み、プログラム実行中なら
    /// 画面へ出力する (応答の処理は Session が行う)。
    ///
    /// `wait` が偽 (`NET GET`) なら応答を待たずに次の文へ進む。書き込み先が必須。
    pub(super) fn command_get(&mut self, wait: bool) -> BResult<()> {
        let url = self.eval_expression()?;
        let args = self.parse_rest_args()?;
        let url = parse_https_url(self.ram_string(url)?).ok_or(ERR_ILLEGAL_ARGUMENT)?;
        let sink = match *args.as_slice() {
            [] if wait => self.default_sink(),
            [dst, max] => memory_sink(dst, max)?,
            _ => return Err(ERR_SYNTAX_ERROR),
        };
        self.start_http(url, HttpMethod::Get, sink, wait)
    }

    /// POST url,本文[,書き込み先,最大長] (ichigocrate 拡張): `url` へ HTTPS の POST を発行する。
    /// 本文は `"文字列"` (またはそのアドレス) か `アドレス,長さ` (生のバイト列)。
    /// 引数の数で区別する (1 つ・3 つなら文字列、2 つ・4 つならバイト列)。
    /// 応答の扱いは GET と同じ (`wait` が偽なら `NET POST`)。
    pub(super) fn command_post(&mut self, wait: bool) -> BResult<()> {
        let url = self.eval_expression()?;
        let args = self.parse_rest_args()?;
        let url = parse_https_url(self.ram_string(url)?).ok_or(ERR_ILLEGAL_ARGUMENT)?;
        let (body, sink) = match *args.as_slice() {
            [data] => (self.ram_string(data)?, None),
            [data, len] => (self.ram_bytes(data, len)?, None),
            [data, dst, max] => (self.ram_string(data)?, Some((dst, max))),
            [data, len, dst, max] => (self.ram_bytes(data, len)?, Some((dst, max))),
            _ => return Err(ERR_SYNTAX_ERROR),
        };
        if body.len() > MAX_REQUEST_BYTES {
            return Err(ERR_ILLEGAL_ARGUMENT);
        }
        let body = body.to_vec();
        let sink = match sink {
            None if wait => self.default_sink(),
            None => return Err(ERR_SYNTAX_ERROR),
            Some((dst, max)) => memory_sink(dst, max)?,
        };
        self.start_http(url, HttpMethod::Post { body }, sink, wait)
    }

    /// NET GET ... / NET POST ... (ichigocrate 拡張): 応答を待たずに次の文へ進む GET / POST。
    /// 書き込み先 (`,書き込み先,最大長`) が必須。通信中は `NET()` が -1 になり、終われば
    /// 書き込んだ長さ、失敗すれば -2 になる。失敗してもプログラムは止めない。
    pub(super) fn command_net(&mut self) -> BResult<()> {
        match self.token_get().code {
            TOKEN_GET => self.command_get(false),
            TOKEN_POST => self.command_post(false),
            _ => Err(ERR_SYNTAX_ERROR),
        }
    }

    /// `,式` の並びを文末まで読む (最初の引数の後ろ)。
    fn parse_rest_args(&mut self) -> BResult<Vec<i16>> {
        let mut args = Vec::new();
        while self.token_get().code == TOKEN_COMMA {
            args.push(self.eval_expression()?);
        }
        self.token_back();
        self.expect_statement_end()?;
        Ok(args)
    }

    /// 書き込み先を省いたときの受け取り方。
    fn default_sink(&self) -> ResponseSink {
        if self.pc_in_list() {
            ResponseSink::Screen
        } else {
            ResponseSink::Input
        }
    }

    /// リクエストをホストへ渡し、応答待ちにする。リクエストは同時に 1 つだけなので、
    /// `NET GET` / `NET POST` が通信中なら取り消す (`NET()` はいったん失敗の値になる)。
    fn start_http(
        &mut self,
        url: String,
        method: HttpMethod,
        sink: ResponseSink,
        wait: bool,
    ) -> BResult<()> {
        let Some(client) = self.http_client.as_mut() else {
            return Err(ERR_NETWORK_ERROR);
        };
        if let Some(previous) = self.http_pending.take() {
            client.cancel(previous.id);
            self.net_received_len = NET_FAILED;
        }
        let id = self.http_next_id;
        self.http_next_id = id.wrapping_add(1);
        client.start(HttpRequest { id, method, url });
        self.http_pending = Some(PendingHttp { id, sink, wait });
        if !wait {
            self.net_received_len = NET_PENDING;
        }
        Ok(())
    }

    /// 仮想アドレス `addr` から `len` バイト。
    fn ram_bytes(&self, addr: i16, len: i16) -> BResult<&[u8]> {
        let range = ram_range(addr, len)?;
        Ok(&self.ram[range])
    }

    /// 仮想アドレス `addr` から `"` か NUL の手前までのバイト列 (文字列リテラル本体)。
    fn ram_string(&self, addr: i16) -> BResult<&[u8]> {
        let start = (addr as u16 as usize)
            .checked_sub(OFFSET_RAMROM)
            .filter(|&p| p < SIZE_RAM)
            .ok_or(ERR_ILLEGAL_ARGUMENT)?;
        let rest = &self.ram[start..SIZE_RAM];
        let len = rest
            .iter()
            .position(|&c| c == b'"' || c == 0)
            .unwrap_or(rest.len());
        Ok(&rest[..len])
    }

    pub(super) fn command_help(&mut self) -> BResult<()> {
        self.put_str("#000 CHAR\n#700 PCG\n#800 VAR\n#900 VRAM\n#C00 LIST\n#1200 NET\n");
        self.expect_statement_end()
    }

    /// RENUM [start[,step]]: 行番号を `start` から `step` 刻みで振り直し、
    /// GOTO/GOSUB の数値リテラル参照もあわせて書き換える。
    ///
    /// 桁数の制約: 新しい番号の桁数が元の桁数より大きい場合、行内に詰め直す
    /// 余地がないため `Illegal argument` を返す (本移植では桁を詰め直す
    /// シフトは行わず、拒否で統一する)。
    pub(super) fn command_renum(&mut self) -> BResult<()> {
        let mut start = 10i16;
        if self.token_get_char() != 0 {
            start = self.eval_expression()?;
        }
        let step = self.parse_optional_trailing_arg(10)?;
        if start <= 0 || step <= 0 {
            return Err(ERR_ILLEGAL_ARGUMENT);
        }

        // パス 1: 現在の行番号一覧 (old, index) を集める。pass 2 の参照書換時に
        // 「行番号 X は何番目の行か」を引くために使う。
        let mut lines: Vec<(i16, u16)> = Vec::new();
        let mut index: u16 = 0;
        loop {
            let num = self.list_get_number(index);
            if num == 0 {
                break;
            }
            lines.push((num, index));
            index = index
                .wrapping_add(self.list_get_length(index) as u16)
                .wrapping_add(4);
        }

        // パス 2: 各行を走査し、GOTO/GOSUB の直後に来る数値リテラルを
        // 新しい行番号に書き換える。番号自体の付け替えはパス 3 でやる。
        for &(_, line_idx) in &lines {
            self.renum_rewrite_line(line_idx, start, step, &lines)?;
        }

        // パス 3: 行番号自体を振り直す
        let mut current = start;
        for &(_, line_idx) in &lines {
            self.list_set_number(line_idx, current);
            current = current.wrapping_add(step);
        }
        Ok(())
    }

    /// 1 行ぶんを走査し、GOTO/GOSUB に続く数値リテラル (TOKEN_NUMBER) を
    /// 新しい番号で上書きする。`last_token_start_pc..pc` の範囲に右詰めで書き、空いた
    /// 上位桁はスペースで埋める。トークナイザ状態は呼出後に元へ戻す。
    fn renum_rewrite_line(
        &mut self,
        line_idx: u16,
        start: i16,
        step: i16,
        lines: &[(i16, u16)],
    ) -> BResult<()> {
        // トークナイザ状態を退避 (token_get は self.pc / last_token_start_pc 等を進めるため)
        let saved_pc = self.pc;
        let saved_token_start_pc = self.last_token_start_pc;
        let saved_token_end_pc = self.last_token_end_pc;
        let saved_bk = self.last_token;
        let saved_expr_mode = self.is_expr_mode;

        self.is_expr_mode = false;
        let line_start = OFFSET_RAM_LIST + line_idx as usize + 3;
        let line_len = self.list_get_length(line_idx) as usize;
        let line_end = line_start + line_len;
        self.pc = line_start;
        // 直前トークンキャッシュは線をまたぐと整合性が崩れるためクリア
        self.last_token_start_pc = 0;
        self.last_token_end_pc = 0;

        let mut result: BResult<()> = Ok(());
        while self.pc < line_end {
            let t = self.token_get();
            match t.code {
                TOKEN_NULL => break,
                TOKEN_STRING => {
                    self.skip_string_literal();
                }
                TOKEN_REM_1 | TOKEN_REM_2 | TOKEN_ERROR => break,
                TOKEN_GOTO | TOKEN_GOSUB_1 | TOKEN_GOSUB_2 => {
                    let next = self.token_get();
                    if next.code == TOKEN_NUMBER {
                        // この時点で last_token_start_pc = 先頭桁の位置、pc = 末尾桁の次
                        let digit_start = self.last_token_start_pc;
                        let digit_end = self.pc;
                        let oldnum = next.value;
                        // 新しい番号 = start + (oldnum 未満の行数) * step
                        let cnt = lines.iter().take_while(|(n, _)| *n < oldnum).count() as i16;
                        let newnum = start.wrapping_add(cnt.wrapping_mul(step));
                        if let Err(e) = self.write_decimal_in_place(digit_start, digit_end, newnum)
                        {
                            result = Err(e);
                            break;
                        }
                    }
                }
                _ => {}
            }
        }

        // トークナイザ状態を復元
        self.pc = saved_pc;
        self.last_token_start_pc = saved_token_start_pc;
        self.last_token_end_pc = saved_token_end_pc;
        self.last_token = saved_bk;
        self.is_expr_mode = saved_expr_mode;
        result
    }

    /// `[start, end)` を `value` の 10 進表記で右詰め上書きする。
    /// 桁数が範囲に収まらない場合は `Illegal argument`。空いた上位桁はスペース。
    fn write_decimal_in_place(&mut self, start: usize, end: usize, value: i16) -> BResult<()> {
        let width = end - start;
        // 桁数算出 (0 と負値は特別扱い: 負はそもそも RENUM の番号にならないが
        // 防御的に符号無しで桁数を測る)
        let mut digits = 0usize;
        let mut tmp = value as u32;
        if tmp == 0 {
            digits = 1;
        } else {
            while tmp > 0 {
                tmp /= 10;
                digits += 1;
            }
        }
        if digits > width {
            return Err(ERR_ILLEGAL_ARGUMENT);
        }
        let mut n = value as u32;
        for i in 0..width {
            let pos = end - 1 - i;
            if i < digits {
                self.ram[pos] = b'0' + (n % 10) as u8;
                n /= 10;
            } else {
                self.ram[pos] = b' ';
            }
        }
        Ok(())
    }

    // ---- PSG (BEEP / PLAY / TEMPO) ----

    pub(super) fn command_beep(&mut self) -> BResult<()> {
        // 既定値は本家 IchigoJam 標準の TONE=10, LEN=3。
        let code = self.token_get().code;
        self.token_back();
        let (tone, len) = if code == TOKEN_NULL || code == TOKEN_ELSE {
            (10i16, 3i16)
        } else {
            let tone = self.eval_expression()?;
            let len = if self.token_get().code == TOKEN_COMMA {
                self.eval_expression()?
            } else {
                self.token_back();
                3
            };
            (tone, len)
        };
        self.expect_statement_end()?;
        self.psg_beep(tone, len);
        Ok(())
    }

    pub(super) fn command_play(&mut self) -> BResult<()> {
        let code = self.token_get().code;
        self.token_back();
        let mml = if code == TOKEN_NULL || code == TOKEN_ELSE {
            None
        } else {
            Some(self.eval_expression()? as i32)
        };
        self.psg_play_mml(mml);
        self.expect_statement_end()
    }

    pub(super) fn command_tempo(&mut self) -> BResult<()> {
        let tempo = self.eval_expression()?;
        self.expect_statement_end()?;
        self.psg_tempo(tempo);
        Ok(())
    }

    // ---- PRINT のフォーマット出力ヘルパ ----

    /// `m <= 0` で無装飾、`m > 0` で右寄せ。桁あふれ時は下位 m 桁を符号無しで。
    fn print_dec(&mut self, n2: i16, m: i16) {
        if m <= 0 {
            self.put_num(n2 as i32);
            return;
        }
        let decimal_width = Machine::decimal_width(n2 as i32);
        if (decimal_width as i16) <= m {
            for _ in 0..(m as u32 - decimal_width) {
                self.put_chr(b' ');
            }
            self.put_num(n2 as i32);
            return;
        }
        // 桁数オーバー: 下位 m 桁のみ出力 (符号は捨てる)
        let mut n2 = (n2 as i32).abs();
        let mut decimal_width = 5i32;
        let mut d: u32 = 10000;
        while d > 0 {
            let c = (n2 as u32) / d;
            if decimal_width <= m as i32 {
                self.put_chr(c as u8 + b'0');
            }
            n2 -= (c * d) as i32;
            decimal_width -= 1;
            d /= 10;
        }
    }

    /// `bits_per_digit` は HEX=4 / BIN=1。`m == 0` は最小桁数で出力。
    fn print_radix(&mut self, value: u16, mut m: i16, bits_per_digit: u32) {
        if m == 0 {
            let mut n = value;
            loop {
                m += 1;
                n >>= bits_per_digit;
                if n == 0 {
                    break;
                }
            }
        }
        // u16 を超える桁数を受け付けると shift >= 16 で >> がパニックする。
        let max_digits = (16 / bits_per_digit) as i16;
        if m > max_digits {
            m = max_digits;
        }
        for i in (0..m).rev() {
            let shift = i as u32 * bits_per_digit;
            let mask = (1u16 << bits_per_digit) - 1;
            let digit = ((value >> shift) & mask) as u8;
            let c = if digit >= 10 {
                digit + b'A' - 10
            } else {
                digit + b'0'
            };
            self.put_chr(c);
        }
    }
}

/// 応答の書き込み先。範囲が RAM の外にかかる・最大長が負なら Illegal argument。
fn memory_sink(dst: i16, max: i16) -> BResult<ResponseSink> {
    let range = ram_range(dst, max)?;
    Ok(ResponseSink::Memory {
        offset: range.start,
        max: range.len(),
    })
}

/// 仮想アドレス `addr` から `len` バイトの RAM 上の範囲。RAM の外にかかる・
/// `len` が負なら Illegal argument。
fn ram_range(addr: i16, len: i16) -> BResult<std::ops::Range<usize>> {
    let len = usize::try_from(len).map_err(|_| ERR_ILLEGAL_ARGUMENT)?;
    let start = (addr as u16 as usize)
        .checked_sub(OFFSET_RAMROM)
        .ok_or(ERR_ILLEGAL_ARGUMENT)?;
    let end = start.checked_add(len).ok_or(ERR_ILLEGAL_ARGUMENT)?;
    if end > SIZE_RAM {
        return Err(ERR_ILLEGAL_ARGUMENT);
    }
    Ok(start..end)
}
