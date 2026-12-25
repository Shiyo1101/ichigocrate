//! ホスト共通のセッション駆動層。
//!
//! REPL・プログラム実行・INPUT 対話・WAIT・`GET` の応答待ち・60Hz tick からなる実行状態機械を
//! ここに集約する。ネイティブ (egui) / Web (wasm) のフロントエンドは
//! 「キーイベントの変換」「描画」「音声」「ストレージ実装」だけを持ち、
//! 状態遷移はすべて [`Session`] のメソッドを通す。
//!
//! かつて両フロントエンドが同じ状態機械を別々に実装しており、修正が二重に
//! なるうえ挙動も乖離していた (F1 の CLS 抑止バグはその典型)。"OK" の表示
//! 判定を含む遷移を一箇所へ寄せるのが本モジュールの目的。
//!
//! 時刻はミリ秒 (`f64`) で外部から注入する。ネイティブは起動からの経過 ms、
//! Web は `performance.now()` をそのまま渡せばよい。

use std::collections::VecDeque;

use crate::errors::BasicError;
use crate::keycodes as kc;
use crate::keymap::HID_CAPS_LOCK;
use crate::machine::{BasicResult, Machine, PC_NULL};
use crate::net::{
    HttpCompletion, HttpError, HttpResponse, ResponseSink, MAX_RESPONSE_BYTES, NET_FAILED,
    REQUEST_TIMEOUT_MS,
};
use crate::ram::{OFFSET_RAM_VRAM, SIZE_RAM_VRAM};
use crate::{exec_line_bytes, LineOutcome};

/// IchigoCrate の論理 1 フレーム = 1/60 秒 (ミリ秒)。
pub const FRAME_MS: f64 = 1000.0 / 60.0;

/// 1 フレームで進める最大文数。無限ループのプログラムでも UI を凍結させない。
const MAX_STEPS_PER_FRAME: usize = 2000;

/// 1 回の tick で追いつく PSG / `TICK()` の 60Hz tick の上限。バックグラウンド
/// 放置からの復帰時に、音と TICK() が一気に進むのを防ぐ (WAIT の数え方には使わない)。
const MAX_CATCHUP_TICKS: u64 = 8;

/// ボタンを押したまま起動したとき、自動実行 (`LRUN`) を始めるまでのフレーム数 (2 秒)。
/// この間に ESC を押すと取り消せる。
const AUTO_RUN_WAIT_FRAMES: u64 = 120;

/// IchigoJam 標準準拠の F1-F9 コマンド割当。bool は「Enter まで自動実行するか」。
/// false のものはカーソルを残し、ユーザがスロット番号などを続けて入力できる。
const FKEY_BINDINGS: [(&str, bool); 9] = [
    ("CLS", true),
    ("LOAD", false),
    ("SAVE", false),
    ("LIST", true),
    ("RUN", true),
    ("?FREE()", true),
    ("?VER()", true),
    ("VIDEO", false),
    ("FILES", true),
];

/// F キー番号 (F1=1 .. F9=9) の割当を返す。
pub fn fkey_binding(n: u8) -> Option<(&'static str, bool)> {
    FKEY_BINDINGS.get(n.wrapping_sub(1) as usize).copied()
}

/// keymap の戻り値のうち REPL 編集を進める「制御コード」群。
/// これらは `input_control` 経由で画面エディタへ流す。
pub fn is_edit_control_code(c: u8) -> bool {
    matches!(
        c,
        kc::BACKSPACE
            | kc::DELETE
            | kc::CURSOR_LEFT
            | kc::CURSOR_RIGHT
            | kc::CURSOR_UP
            | kc::CURSOR_DOWN
            | kc::TAB
            | kc::HOME
            | kc::END
            | kc::PAGE_UP
            | kc::PAGE_DOWN
            | kc::INSERT_TOGGLE
            | kc::LINE_SPLIT
    )
}

/// ichigocrate 1 台ぶんの実行セッション。
///
/// `machine` は描画 (VRAM/PCG)・キー押下状態 (BTN)・keymap 参照などのために
/// フロントエンドから直接読み書きしてよいが、実行状態 (プログラム開始/停止・
/// INPUT 対話・"OK" 表示) を動かす操作は必ず Session のメソッドを使うこと。
pub struct Session {
    pub machine: Machine,
    /// プログラム実行中フラグ (REPL 行確定や RUN で true)。
    is_running: bool,
    /// INPUT 対話入力待ち中の値開始 VRAM 座標 (cursorx, cursory)。
    input_origin: Option<(i32, i32)>,
    /// 次回の実行完了時に "OK" 表示を抑止するフラグ。F1 (CLS) は画面を消す
    /// のが目的なので、直後に "OK" が出ると空白画面にならず UX を損なう。
    suppress_next_ok: bool,
    /// 次の 60Hz の境目の時刻 (ms)。`None` は初回 tick 未到達。
    ///
    /// 境目は最初の tick の時刻から半フレームずらして置く。描画の間隔 (rAF など) は
    /// 毎回少しぶれるので、境目が描画の時刻と重なると、早く来た描画で境目に届かず
    /// フレームが進まないことがある。間に置けば、ぶれても 1 回の描画で 1 つずつ進む。
    next_tick_ms: Option<f64>,
    /// 起動してから進んだ 60Hz のフレーム数 (WAIT の数え方に使う。上限で止めない)。
    frame_count: u64,
    /// WAIT が明けるフレーム ([`Self::frame_count`] の値)。
    wait_until_frame: Option<u64>,
    /// 起動時の自動実行を始めるフレーム ([`Self::frame_count`] の値)。待っているあいだは
    /// 実行中として扱い、キー入力を行編集へ流さない。
    auto_run_at_frame: Option<u64>,
    /// 応答待ちのリクエストの番号と、待ち始めた時刻 (ms)。タイムアウト判定に使う。
    http_started: Option<(u32, f64)>,
    /// 即時実行の `GET` で受け取り、キー入力として流し込む残りのバイト列。
    pending_feed: VecDeque<u8>,
}

impl Session {
    /// ストレージ設定済みの `machine` を受け取り、電源 ON 状態で開始する。
    pub fn new(machine: Machine) -> Self {
        let mut session = Self {
            machine,
            is_running: false,
            input_origin: None,
            suppress_next_ok: false,
            next_tick_ms: None,
            frame_count: 0,
            wait_until_frame: None,
            auto_run_at_frame: None,
            http_started: None,
            pending_feed: VecDeque::new(),
        };
        session.reset();
        session
    }

    /// プログラム実行中か (REPL 待機の対義)。
    pub fn is_running(&self) -> bool {
        self.is_running
    }

    /// INPUT 文の対話入力待ち中か。
    pub fn is_awaiting_input(&self) -> bool {
        self.input_origin.is_some()
    }

    /// WAIT の待ち中か。フロントエンドの再描画スケジュールの判断に使う。
    pub fn is_waiting(&self) -> bool {
        self.wait_until_frame.is_some()
    }

    /// 実機の RESET ボタン (電源 ON/OFF による再起動) 相当。
    pub fn reset(&mut self) {
        self.machine.power_on_reset();
        if !self.machine.is_auto_run_pending {
            self.machine.put_str("OK\n");
        }
        self.is_running = false;
        self.input_origin = None;
        self.suppress_next_ok = false;
        self.wait_until_frame = None;
        self.auto_run_at_frame = None;
        self.http_started = None;
        self.pending_feed.clear();
    }

    /// 実行中プログラムの中断要求 (ESC 相当)。次の step で Break になる。
    pub fn break_program(&mut self) {
        self.machine.is_esc_pressed = true;
    }

    /// 1 フレーム進める。60Hz tick (PSG/frames) の実時間同期、WAIT 期限の管理、
    /// 実行中プログラムの継続実行を行う。プログラムがエラーで停止したときは
    /// その理由を返す (画面へのエラーメッセージは出力済み)。
    pub fn tick(&mut self, now_ms: f64) -> Option<BasicError> {
        // 60Hz の境目を、前回からいくつ越えたか数える (境目は半フレームずらして置く)。
        let next = self.next_tick_ms.get_or_insert(now_ms + FRAME_MS / 2.0);
        let mut elapsed: u64 = 0;
        if *next <= now_ms {
            elapsed = ((now_ms - *next) / FRAME_MS) as u64 + 1;
            *next += FRAME_MS * elapsed as f64;
        }
        self.frame_count += elapsed;
        // 音と TICK() は、長く止まっていたあとに一気に進めない。
        for _ in 0..elapsed.min(MAX_CATCHUP_TICKS) {
            self.machine.frames = self.machine.frames.wrapping_add(1);
            self.machine.psg_tick();
        }

        if self
            .wait_until_frame
            .is_some_and(|until| self.frame_count >= until)
        {
            self.wait_until_frame = None;
        }
        self.arm_wait();
        // 待機中 (WAIT・LIST の一時停止) の ESC は待たずに効かせる。実機の `IJB_wait` も
        // ESC で待機を打ち切る。止めるのは次の step (Break) が行う。
        if self.machine.is_esc_pressed {
            self.wait_until_frame = None;
        }

        self.arm_auto_run();
        self.machine.is_program_running = self.is_running;

        let mut err = self.poll_network(now_ms).or(self.poll_auto_run());
        if err.is_none()
            && self.is_running
            && self.auto_run_at_frame.is_none()
            && self.wait_until_frame.is_none()
            && !self.machine.is_awaiting_network()
        {
            err = self.step_chunk();
            // このフレームで実行した WAIT は、実行したこのフレームから数える
            // (実機の `IJB_wait` は呼んだ時点から n×1/60 秒待つ)。
            self.arm_wait();
        }
        // REPL へ戻ったら、GET で受け取った応答をキー入力として流し込む。
        let feed_err = self.feed_pending_input();
        let err = err.or(feed_err);

        // 待機 (REPL) 中はカーソルを表示し挿入モードを同期する。毎フレーム
        // 行わないと、コマンド実行後に次のキー入力まで点滅カーソルが出ない。
        self.sync_before_input();
        err
    }

    /// BASIC 側で積まれた WAIT を、今のフレームから数えた明けのフレームへ変換する。
    fn arm_wait(&mut self) {
        if self.machine.wait_frames > 0 {
            let base = self.wait_until_frame.unwrap_or(self.frame_count);
            self.wait_until_frame = Some(base + u64::from(self.machine.wait_frames));
            self.machine.wait_frames = 0;
        }
    }

    /// ボタンを押したまま起動していたら、自動実行を待ち始める。BASIC の `RESET` でも
    /// 起動し直すので、[`Self::reset`] ではなく tick で受け取る。
    fn arm_auto_run(&mut self) {
        if std::mem::take(&mut self.machine.is_auto_run_pending) {
            self.is_running = true;
            self.auto_run_at_frame = Some(self.frame_count + AUTO_RUN_WAIT_FRAMES);
        }
    }

    /// 待ち時間が過ぎたら、スロット 0 のプログラムを実行する (本家 `IchigoJam_P/src/main.c`
    /// の起動の処理)。その間に ESC を押していれば、実行せずに Break と表示する。
    fn poll_auto_run(&mut self) -> Option<BasicError> {
        if self.frame_count < self.auto_run_at_frame? {
            return None;
        }
        self.auto_run_at_frame = None;
        self.is_running = false;
        self.machine.is_program_running = false;
        if std::mem::take(&mut self.machine.is_esc_pressed) {
            self.machine.psg_beep(10, 3);
            self.machine.put_str("Break\n");
            return Some(BasicError::Break);
        }
        self.run_line(b"LRUN")
    }

    /// Enter キー 1 押下ぶんの処理。実行中は inkey_queue (INKEY/INPUT) へ、INPUT
    /// 待ち中は値確定、REPL 中は現在行の実行。即時実行がエラーで止まった
    /// ときはその理由を返す。
    pub fn on_enter(&mut self) -> Option<BasicError> {
        self.sync_before_input();
        if self.machine.is_executing() {
            self.machine.key_push(b'\n');
            return None;
        }
        if self.input_origin.is_some() {
            self.complete_input();
            return None;
        }
        self.execute_current_line()
    }

    /// 貼り付けたテキスト ([`crate::paste::prepare_paste`] で整えたバイト列) を、
    /// 打ち込んだのと同じようにキー入力として流し込む。`GET` の応答の流し込みと同じく、
    /// REPL で待機している間に 1 行ずつ Enter を押した扱いで入力する。ESC で残りを取り消せる。
    pub fn queue_paste(&mut self, bytes: &[u8]) {
        self.pending_feed.extend(bytes.iter().copied());
    }

    /// 流し込み待ちのキー入力 (貼り付け・`GET` の応答) が残っているか。
    pub fn has_pending_input(&self) -> bool {
        !self.pending_feed.is_empty()
    }

    /// ESC キー 1 押下ぶんの処理。実行中なら Break 要求、INPUT 待ち中なら
    /// 入力を破棄して REPL へ戻る。
    pub fn on_escape(&mut self) {
        self.machine.is_esc_pressed = true;
        self.pending_feed.clear();
        if self.input_origin.is_some() {
            self.cancel_input();
        }
    }

    /// 解決済みの 1 文字をモード適応で流す。実行中は inkey_queue (INKEY/INPUT) へ、
    /// 停止中は REPL 行編集へ振り分ける。改行は [`Self::on_enter`] と同じ扱い。
    pub fn feed_char(&mut self, c: u8) -> Option<BasicError> {
        self.sync_before_input();
        if self.machine.is_executing() {
            self.machine.key_push(c);
            return None;
        }
        match c {
            b'\n' | b'\r' => return self.on_enter(),
            // カナモード中の Backspace は未確定バッファ管理のため input_putc を通す。
            _ if is_edit_control_code(c) => {
                if c == kc::BACKSPACE && self.machine.is_kana_mode {
                    self.machine.input_putc(c);
                } else {
                    self.machine.input_control(c);
                }
            }
            // グラフィック文字 (128-255) はローマ字 → カナ変換を通さない。
            _ if c >= 128 => self.machine.screen_putc(c),
            _ => self.machine.input_putc(c),
        }
        None
    }

    /// 物理キー 1 押下 (HID Usage ID + 修飾キー) を現在の KBD 配列で文字へ解決し、
    /// [`Self::feed_char`] へ流す。割当の無いキーは無視する。
    ///
    /// CapsLock ([`HID_CAPS_LOCK`]) は CAPS を反転する。CAPS が ON の間は英字の
    /// 大文字小文字を反転する (既定 ON なので Shift なしで大文字、Shift ありで小文字)。
    pub fn feed_key(&mut self, hid: u8, shift: bool, alt: bool) -> Option<BasicError> {
        if hid == HID_CAPS_LOCK {
            self.machine.toggle_caps();
            return None;
        }
        let c = self.machine.keymap_lookup(hid, shift, alt);
        if c == 0 {
            return None;
        }
        let c = if self.machine.is_caps_on && c.is_ascii_alphabetic() {
            c ^ 0x20 // ASCII 英字の大文字小文字反転
        } else {
            c
        };
        self.feed_char(c)
    }

    /// F キー (F1=1 .. F9=9) の割当コマンド投入。REPL 待機中のみ受理し、
    /// 実行中・INPUT 待ち中は何もしない。
    ///
    /// 本家同様、カーソル行に何が書かれていても消してから書き込むので、
    /// 編集途中の行があってもコマンドは常に単独で表示・実行される。
    pub fn press_fkey(&mut self, n: u8) -> Option<BasicError> {
        if self.is_running || self.input_origin.is_some() {
            return None;
        }
        let (cmd, run) = fkey_binding(n)?;
        self.sync_before_input();
        self.machine.screen_clear_line();
        for b in cmd.bytes() {
            self.machine.screen_putc(b);
        }
        if run {
            // CLS 直後は画面を空白のまま保ちたいので "OK" 表示を抑止する。
            self.suppress_next_ok = cmd == "CLS";
            return self.execute_current_line();
        }
        None
    }

    /// REPL 1 行を画面エディタを介さず直接実行する。停止中 (REPL) のみ受理し、
    /// 実行中・INPUT 待ち中は無視する。
    pub fn exec_line(&mut self, line: &[u8]) -> Option<BasicError> {
        if self.is_running || self.input_origin.is_some() {
            return None;
        }
        self.machine.is_program_running = false;
        self.run_line(line)
    }

    /// Enter 確定時: カーソル行を生バイト列として取り出し REPL 実行する。
    fn execute_current_line(&mut self) -> Option<BasicError> {
        // Enter の改行を VRAM へ書き込んでから行を読む。
        self.machine.screen_putc(b'\n');
        let start = self.machine.screen_line_start();
        let line = self.read_vram_text(start);
        if line.is_empty() {
            return None;
        }
        // 確定した行は、Enter の改行と合わせて出力の記録へ入れる。
        self.machine.record_output(&line);
        self.machine.record_output(b"\n");
        self.run_line(&line)
    }

    /// 1 行を REPL 実行し、結果に応じて実行継続・INPUT 待ちへ遷移する。
    fn run_line(&mut self, line: &[u8]) -> Option<BasicError> {
        self.machine.is_esc_pressed = false;
        match exec_line_bytes(&mut self.machine, line) {
            Ok(LineOutcome::Executed) => self.finish_executed(),
            // 行編集 (LIST 追加・削除) は OK を表示しない (IchigoJam 慣習)。
            Ok(LineOutcome::Edited) => None,
            Ok(LineOutcome::AwaitingInput) => {
                self.begin_input();
                None
            }
            // エラーメッセージは VRAM に出力済み (basic_print_error)。
            Err(e) => Some(e),
        }
    }

    /// VRAM の `start` から最初の空セル (0) 直前までを生バイト列で取り出す。
    ///
    /// String 経由にしないのは、0x80-0xFF のグラフィック文字が UTF-8 に展開されて
    /// しまうため。
    fn read_vram_text(&self, start: usize) -> Vec<u8> {
        let text = &self.machine.ram[start..OFFSET_RAM_VRAM + SIZE_RAM_VRAM];
        let len = text.iter().position(|&b| b == 0).unwrap_or(text.len());
        text[..len].to_vec()
    }

    /// 実行完了の "OK" を表示する。直前の F1 (CLS) が抑止を予約していれば
    /// 表示せずに予約を消費する。
    fn print_ok_unless_suppressed(&mut self) {
        let suppressed = std::mem::take(&mut self.suppress_next_ok);
        let skipped = std::mem::take(&mut self.machine.is_ok_prompt_skipped);
        // `OK 2` (応答を出さない) のあいだも出さない (本家 main.c の `!noresmode`)
        // ボタンを押したままの `RESET` では、起動の表示と同じく出さない
        let is_silent = self.machine.is_quiet_mode || self.machine.is_auto_run_pending;
        if !suppressed && !skipped && !is_silent {
            self.machine.put_str("OK\n");
        }
    }

    /// 行実行が `Executed` を返した後の共通処理。
    ///
    /// 本家 IchigoJam は実行後も pc を非 NULL に残し後続の step で完了する設計
    /// なので、即時文はここで 1 フレーム分まで同期実行して完了させる。
    /// 終わらなければ (RUN の無限ループ等) is_running を立ててフレーム側へ
    /// 委譲し、UI を固めない。
    fn finish_executed(&mut self) -> Option<BasicError> {
        if self.machine.pc == PC_NULL {
            self.print_ok_unless_suppressed();
            return None;
        }
        self.is_running = true;
        self.machine.is_program_running = true;
        if self.wait_until_frame.is_none() {
            let err = self.step_chunk();
            // フレームの外 (Enter で RUN したときの最初の実行) で積まれた WAIT も、
            // 今のフレームから数える。
            self.arm_wait();
            return err;
        }
        None
    }

    /// プログラム実行を 1 フレーム分 (最大 [`MAX_STEPS_PER_FRAME`] 文) 進める。
    /// 完了・INPUT 待ち・WAIT 発火で打ち切る。ここが実行完了の唯一の到達点で、
    /// "OK" 表示と `suppress_next_ok` の消費もここで行う。
    fn step_chunk(&mut self) -> Option<BasicError> {
        for _ in 0..MAX_STEPS_PER_FRAME {
            if self.machine.wait_frames > 0 {
                break; // ステップ中に WAIT 発火 → 次フレームへ
            }
            if self.machine.is_awaiting_network() {
                break; // GET の応答待ち → tick で応答を受け取ってから再開
            }
            if let Some(res) = self.machine.basic_step() {
                self.is_running = false;
                self.machine.is_esc_pressed = false;
                return match res {
                    BasicResult::Execute => {
                        self.print_ok_unless_suppressed();
                        None
                    }
                    BasicResult::Input => {
                        self.begin_input();
                        None
                    }
                    // エラーメッセージは VRAM に出力済み。停止理由を返す。
                    BasicResult::StopOrErr => self.machine.last_error(),
                    BasicResult::Edit => None,
                };
            }
            if self.machine.pc == PC_NULL {
                self.is_running = false;
                self.print_ok_unless_suppressed();
                break;
            }
        }
        None
    }

    /// `GET` / `POST` の応答待ちを処理する。
    ///
    /// 応答を待って止めている場合は、届けば受け渡して実行を再開させ、失敗・タイムアウト・
    /// ESC なら実行を止めてその理由を返す。`NET GET` / `NET POST` (待たない) の場合は
    /// 実行に関わらず結果を受け取り、`NET()` の値で知らせる (失敗してもエラーにしない)。
    fn poll_network(&mut self, now_ms: f64) -> Option<BasicError> {
        let pending = self.machine.http_pending?;
        if pending.wait && self.machine.is_esc_pressed {
            return Some(self.abort_network(pending.id, BasicError::Break));
        }
        // 待たないリクエストは別のリクエストに置き換わることがあるので、番号ごとに計る
        let started = match self.http_started {
            Some((id, ms)) if id == pending.id => ms,
            _ => {
                self.http_started = Some((pending.id, now_ms));
                now_ms
            }
        };
        let (result, timed_out) = match self.take_completion(pending.id) {
            Some(completion) => (accept_response(completion.result, pending.sink), false),
            None if now_ms - started >= REQUEST_TIMEOUT_MS => (
                Err(NetFailure {
                    error: BasicError::NetworkError,
                    status: None,
                }),
                true,
            ),
            None => return None,
        };
        match result {
            Ok(body) => {
                self.machine.http_pending = None;
                self.http_started = None;
                self.deliver_response(body, pending.sink);
                None
            }
            Err(_) if !pending.wait => {
                if timed_out {
                    if let Some(client) = self.machine.http_client.as_mut() {
                        client.cancel(pending.id);
                    }
                }
                self.machine.http_pending = None;
                self.http_started = None;
                self.machine.net_received_len = NET_FAILED;
                None
            }
            Err(failure) => {
                // 失敗の理由がわかるよう、ステータスを表示してから止める
                if let Some(status) = failure.status {
                    if !self.machine.is_quiet_mode {
                        if self.machine.cursory == -1 {
                            self.machine.cursory = 0;
                        }
                        self.machine.put_str(&format!("HTTP {status}\n"));
                    }
                }
                Some(self.abort_network(pending.id, failure.error))
            }
        }
    }

    /// 受け入れた応答を、受け取り方に応じて渡す。
    fn deliver_response(&mut self, body: Vec<u8>, sink: ResponseSink) {
        match sink {
            // メモリへはそのまま書く。空きがあれば NUL を付けて ?STR$() で表示できるようにする
            ResponseSink::Memory { offset, max } => {
                self.machine.ram[offset..][..body.len()].copy_from_slice(&body);
                if body.len() < max {
                    self.machine.ram[offset + body.len()] = 0;
                }
                // 2KB 以下なので i16 に収まる
                self.machine.net_received_len = body.len() as i16;
            }
            // 応答は解釈しない。CR だけは捨てる (CRLF の応答で改行が二重にならないように)。
            ResponseSink::Input => {
                self.pending_feed
                    .extend(body.into_iter().filter(|&b| b != b'\r'));
            }
            ResponseSink::Screen => {
                for b in body.into_iter().filter(|&b| b != b'\r') {
                    self.machine.put_chr(b);
                }
            }
        }
    }

    /// ホストから届いた結果のうち、リクエスト `id` のものを取り出す。
    /// 取り消し済みの古いリクエストの結果は読み捨てる。
    fn take_completion(&mut self, id: u32) -> Option<HttpCompletion> {
        let client = self.machine.http_client.as_mut()?;
        while let Some(completion) = client.poll() {
            if completion.id == id {
                return Some(completion);
            }
        }
        None
    }

    /// 応答待ちを打ち切り、`err` で実行を止める (エラーメッセージを表示する)。
    fn abort_network(&mut self, id: u32, err: BasicError) -> BasicError {
        if let Some(client) = self.machine.http_client.as_mut() {
            client.cancel(id);
        }
        self.machine.http_pending = None;
        self.http_started = None;
        self.pending_feed.clear();
        self.machine.last_error = Some(err);
        self.machine.basic_print_error(err);
        self.is_running = false;
        self.machine.is_program_running = false;
        self.machine.is_esc_pressed = false;
        err
    }

    /// `GET` の応答を、利用者が打ち込んだのと同じようにキー入力として流し込む。
    ///
    /// REPL で待機している間だけ流し、改行ごとに Enter を押した扱いにする。行番号付きの
    /// 行は LIST に登録され、それ以外の行はその場で実行される。流した行がプログラムを
    /// 走らせたり INPUT 待ちに入ったりしたら中断し、REPL へ戻ってから続きを流す。
    /// 各行は画面上の行を消してから書き込む (画面に残った文字が行に混ざらないように)。
    fn feed_pending_input(&mut self) -> Option<BasicError> {
        let mut first_err = None;
        let mut at_line_start = true;
        while !self.is_running && self.input_origin.is_none() && !self.machine.is_awaiting_network()
        {
            let Some(b) = self.pending_feed.pop_front() else {
                break;
            };
            if b == b'\n' {
                first_err = first_err.or(self.on_enter());
                at_line_start = true;
                continue;
            }
            // 改行以外の制御コードは画面編集の操作になってしまうので流さない。
            if b < b' ' {
                continue;
            }
            self.sync_before_input();
            if std::mem::take(&mut at_line_start) {
                self.machine.screen_clear_line();
            }
            // ローマ字カナ変換を通さず、受け取ったバイトをそのまま書く。
            self.machine.screen_putc(b);
        }
        first_err
    }

    /// INPUT 入力待ちの開始。プロンプトは表示済みなので、現在のカーソル位置
    /// (プロンプト直後) を入力値の開始位置として記録する。
    fn begin_input(&mut self) {
        self.input_origin = Some((self.machine.cursorx, self.machine.cursory));
        self.machine.is_esc_pressed = false;
    }

    /// INPUT の入力確定。プロンプト直後から行末までの VRAM を値テキストとして
    /// 読み取り、変数へ反映して実行を再開する。
    fn complete_input(&mut self) {
        let (ox, oy) = self.input_origin.take().unwrap_or((0, 0));
        let w = self.machine.screen_cols();
        let start = OFFSET_RAM_VRAM + ox.max(0) as usize + oy.max(0) as usize * w;
        let line = self.read_vram_text(start);

        // 答えの改行は input_complete が画面へ書く (記録にも入る) ので、ここでは文字だけ足す。
        self.machine.record_output(&line);
        self.machine.input_complete(&line);
        // pc は INPUT 文の直後を指すので、実行を再開する。
        self.is_running = true;
    }

    /// INPUT 入力中の ESC 中断。代入せずに入力待ちを解除し、Break で止まって REPL へ戻る。
    ///
    /// 本家は INPUT から戻ったあと stopExecute で ERR_BREAK にするので、OK は出さず、
    /// エラー表示 (`OK 2` のあいだは出さない) だけが出る。実行中の ESC と同じ経路を
    /// 通すため、ESC が押された状態で 1 文だけ進める (最初の確認で Break になる)。
    fn cancel_input(&mut self) {
        self.input_origin = None;
        self.machine.cancel_input();
        self.machine.is_esc_pressed = true;
        let _ = self.machine.basic_step();
        self.is_running = false;
        self.machine.is_esc_pressed = false;
    }

    /// キー入力処理の前にマシン状態をフレームの実行状況へ同期する。
    ///
    /// `is_program_running` を立てることで `input_putc`/`input_control` が
    /// 実行中の対話編集を無視する。判定に `pc` を使えないのが要点で、`pc` は
    /// ESC ブレーク後も CONT 用に残るため、停止しても入力が復活しなく
    /// なってしまう。非実行 (REPL) 中は挿入/上書きモードを同期しカーソルを
    /// 表示する。
    fn sync_before_input(&mut self) {
        self.machine.is_program_running = self.is_running;
        if !self.is_running {
            self.machine.sync_insert_mode();
            self.machine.is_cursor_visible = true;
        }
    }
}

/// 受け入れなかった応答 (止めるときのエラーと、表示する HTTP ステータス)。
struct NetFailure {
    error: BasicError,
    status: Option<u16>,
}

/// 届いた結果を受け入れるか判定し、受け入れるなら本文を返す。
///
/// 2xx 以外のステータスでは本文は使わない (エラーページを流し込んでも無関係なエラーが
/// 出るだけ)。書き込み先に入りきらない応答は途中で切らない (切ると対戦の状態がずれる)。
fn accept_response(
    result: Result<HttpResponse, HttpError>,
    sink: ResponseSink,
) -> Result<Vec<u8>, NetFailure> {
    let network_error = |status| NetFailure {
        error: BasicError::NetworkError,
        status,
    };
    // 通信失敗・本文が大きすぎる場合 (HttpError のどれでも) は Network error
    let response = result.map_err(|_: HttpError| network_error(None))?;
    if response.body.len() > MAX_RESPONSE_BYTES {
        return Err(network_error(None));
    }
    if !response.is_success() {
        return Err(network_error(Some(response.status)));
    }
    if let ResponseSink::Memory { max, .. } = sink {
        if response.body.len() > max {
            return Err(NetFailure {
                error: BasicError::OutOfMemory,
                status: None,
            });
        }
    }
    Ok(response.body)
}
