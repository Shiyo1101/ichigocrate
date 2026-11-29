//! E2E テスト用の操作の道具。
//!
//! [`Session`] を包み、人がキーボードで操作するのと同じ経路を通す。
//! - プログラム: 貼り付けの経路 ([`Session::queue_paste`]) で読み込む
//! - コマンド: 物理キー (HID) で 1 文字ずつ打つ ([`Session::feed_key`])
//! - 操作: キーの押下・解放を、INKEY 用の文字と BTN 用の押下状態の両方へ伝える
//!   (デスクトップ版 `app/src/main.rs` と同じ対応)
//!
//! 時間はテストが仮想時計で進める。
//! (ゲームごとのテストで使わない道具が dead_code 扱いになるので許可する)

#![allow(dead_code)]

use std::collections::HashMap;

use ichigocrate_core::keycodes as kc;
use ichigocrate_core::paste::prepare_paste;
use ichigocrate_core::render::{render_mono, RenderState, IMG_H, IMG_W};
use ichigocrate_core::session::{Session, FRAME_MS};
use ichigocrate_core::{BasicError, Machine};

use crate::common::{var, MemStore};

/// 貼り付けを取り込み終えるまでに待つフレーム数の上限。
const PASTE_MAX_FRAMES: u32 = 10_000;

/// テストで押すキー。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Left,
    Right,
    Up,
    Down,
    Space,
    ShiftSpace,
    Enter,
    Esc,
    Backspace,
    Delete,
    Home,
    End,
    PageUp,
    PageDown,
    /// 印字可能な ASCII 1 文字 (英字・数字・記号)。
    Char(u8),
}

/// 物理キー (USB HID Usage ID)。
mod hid {
    pub const SPACE: u8 = 0x2c;
    pub const BACKSPACE: u8 = 0x2a;
    pub const HOME: u8 = 0x4a;
    pub const PAGE_UP: u8 = 0x4b;
    pub const DELETE: u8 = 0x4c;
    pub const END: u8 = 0x4d;
    pub const PAGE_DOWN: u8 = 0x4e;
    pub const RIGHT: u8 = 0x4f;
    pub const LEFT: u8 = 0x50;
    pub const DOWN: u8 = 0x51;
    pub const UP: u8 = 0x52;
}

/// ichigocrate を 1 台、キーボードと画面ごと操作する。
pub struct Game {
    session: Session,
    now_ms: f64,
    last_error: Option<BasicError>,
    /// 文字 → (HID, Shift)。キー配列から逆引きして作る。
    typing: HashMap<u8, (u8, bool)>,
}

impl Game {
    /// 電源を入れた直後の状態 (SAVE/LOAD はメモリ上の保存先)。
    pub fn new() -> Self {
        let mut m = Machine::new();
        m.set_storage(Box::new(MemStore::default()));
        let session = Session::new(m);
        let typing = typing_table(&session.machine);
        Self {
            session,
            now_ms: 0.0,
            last_error: None,
            typing,
        }
    }

    /// プログラムを貼り付けた状態。
    pub fn load(src: &str) -> Self {
        let mut g = Self::new();
        g.paste(src);
        g
    }

    /// Cmd+V と同じ経路でプログラムを流し込み、取り込み終わるまで待つ。
    /// 打ち込めない文字・長すぎる行・取り込み中のエラーがあれば失敗する。
    pub fn paste(&mut self, src: &str) {
        let p = prepare_paste(src);
        assert_eq!(p.skipped_chars, 0, "貼り付け: 打ち込めない文字がある");
        assert_eq!(p.long_lines, 0, "貼り付け: 長すぎる行がある");
        self.last_error = None;
        self.session.queue_paste(&p.bytes);
        let mut n = 0;
        while self.session.has_pending_input() {
            assert!(n < PASTE_MAX_FRAMES, "貼り付け: 取り込みが終わらない");
            self.frame();
            n += 1;
        }
        self.frame();
        if let Some(e) = self.last_error {
            panic!("貼り付け: エラー {e:?}\n画面:\n{}", self.screen());
        }
    }

    /// 物理キーで 1 文字ずつ打つ (Enter は押さない)。
    pub fn type_text(&mut self, text: &str) {
        for b in text.bytes() {
            let &(code, shift) = self
                .typing
                .get(&b)
                .unwrap_or_else(|| panic!("打てない文字: {:?}", b as char));
            let err = self.session.feed_key(code, shift, false);
            self.note(err);
        }
    }

    /// 1 行打って Enter を押し、1 フレーム進める。
    pub fn type_line(&mut self, text: &str) {
        self.type_text(text);
        self.press(Key::Enter);
    }

    /// 押して 1 フレーム後に離す。
    pub fn press(&mut self, key: Key) {
        self.key_down(key);
        self.frame();
        self.key_up(key);
    }

    /// 指定フレームのあいだ押し続ける。
    pub fn hold(&mut self, key: Key, frames: u32) {
        self.key_down(key);
        self.frames(frames);
        self.key_up(key);
    }

    /// キーを押す: 文字を 1 つ送り (INKEY 用)、BTN 用の押下状態を立てる。
    pub fn key_down(&mut self, key: Key) {
        let err = match key {
            Key::Enter => self.session.on_enter(),
            Key::Esc => {
                self.session.on_escape();
                None
            }
            _ => {
                let (code, shift) = self.hid_of(key);
                self.session.feed_key(code, shift, false)
            }
        };
        self.note(err);
        if let Some(code) = btn_code(key) {
            self.session.machine.key_set_down(code, true);
        }
    }

    /// キーを離す。
    pub fn key_up(&mut self, key: Key) {
        if let Some(code) = btn_code(key) {
            self.session.machine.key_set_down(code, false);
        }
    }

    /// 仮想時計を n フレーム進める。
    pub fn frames(&mut self, n: u32) {
        for _ in 0..n {
            self.frame();
        }
    }

    /// `cond` を満たすまでフレームを進め、使ったフレーム数を返す。
    /// `max_frames` 以内に満たさなければ、画面を表示して失敗する。
    pub fn run_until(&mut self, max_frames: u32, cond: impl Fn(&Game) -> bool) -> u32 {
        for n in 0..max_frames {
            if cond(self) {
                return n;
            }
            self.frame();
        }
        assert!(
            cond(self),
            "run_until: {max_frames} フレーム以内に条件を満たさない。画面:\n{}",
            self.screen()
        );
        max_frames
    }

    /// 画面 (x, y) の文字コード。範囲外は 0。
    pub fn cell(&self, x: usize, y: usize) -> u8 {
        self.session.machine.screen_get(x as i32, y as i32)
    }

    /// y 行目の文字列。0 は空白、印字可能 ASCII 以外は `?`。末尾の空白は削る。
    pub fn row(&self, y: usize) -> String {
        let (cols, _) = self.screen_size();
        let s: String = (0..cols)
            .map(|x| match self.cell(x, y) {
                0 => ' ',
                c @ 32..=126 => c as char,
                _ => '?',
            })
            .collect();
        s.trim_end().to_string()
    }

    /// 文字コード `c` が最初に現れる位置 (左上から行ごとに探す)。
    pub fn find(&self, c: u8) -> Option<(usize, usize)> {
        let (cols, rows) = self.screen_size();
        (0..rows)
            .flat_map(|y| (0..cols).map(move |x| (x, y)))
            .find(|&(x, y)| self.cell(x, y) == c)
    }

    /// 画面全体 (失敗時の表示用)。
    pub fn screen(&self) -> String {
        let (_, rows) = self.screen_size();
        (0..rows)
            .map(|y| self.row(y))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// 描画結果 (`IMG_W * IMG_H` の 0/1)。カーソルは描かない。
    pub fn pixels(&self) -> Vec<u8> {
        let mut buf = vec![0u8; IMG_W * IMG_H];
        render_mono(&mut buf, &self.session.machine, &self.render_state());
        buf
    }

    /// 描画状態 (反転・拡大など)。カーソルは描かない。
    pub fn render_state(&self) -> RenderState {
        let mut s = RenderState::capture(&self.session.machine, 0);
        s.cursor = None;
        s
    }

    /// カーソル位置 (列, 行)。
    pub fn cursor(&self) -> (i32, i32) {
        let m = &self.session.machine;
        (m.cursorx, m.cursory)
    }

    /// (列数, 行数)。VIDEO の拡大で変わる。
    pub fn screen_size(&self) -> (usize, usize) {
        let m = &self.session.machine;
        (m.screen_cols(), m.screen_rows())
    }

    /// 変数 A〜Z の値。
    pub fn var(&self, name: u8) -> i16 {
        var(&self.session.machine, name)
    }

    pub fn is_running(&self) -> bool {
        self.session.is_running()
    }

    /// 最後に起きたエラー (実行の停止・Enter での即時実行)。
    pub fn last_error(&self) -> Option<BasicError> {
        self.last_error
    }

    /// 音が鳴っているか (BEEP / PLAY)。
    pub fn sound_on(&self) -> bool {
        self.session.machine.psg_sound()
    }

    pub fn led(&self) -> bool {
        self.session.machine.is_led_on
    }

    pub fn session(&mut self) -> &mut Session {
        &mut self.session
    }

    fn frame(&mut self) {
        self.now_ms += FRAME_MS;
        let err = self.session.tick(self.now_ms);
        self.note(err);
    }

    fn note(&mut self, err: Option<BasicError>) {
        if err.is_some() {
            self.last_error = err;
        }
    }

    fn hid_of(&self, key: Key) -> (u8, bool) {
        match key {
            Key::Left => (hid::LEFT, false),
            Key::Right => (hid::RIGHT, false),
            Key::Up => (hid::UP, false),
            Key::Down => (hid::DOWN, false),
            Key::Space => (hid::SPACE, false),
            Key::ShiftSpace => (hid::SPACE, true),
            Key::Backspace => (hid::BACKSPACE, false),
            Key::Delete => (hid::DELETE, false),
            Key::Home => (hid::HOME, false),
            Key::End => (hid::END, false),
            Key::PageUp => (hid::PAGE_UP, false),
            Key::PageDown => (hid::PAGE_DOWN, false),
            Key::Char(c) => *self
                .typing
                .get(&c)
                .unwrap_or_else(|| panic!("打てない文字: {:?}", c as char)),
            Key::Enter | Key::Esc => unreachable!("Enter / ESC は Session へ直接渡す"),
        }
    }
}

/// BTN() が見るキーのコード (`app/src/main.rs` の `key_to_btn_code` と同じ対応)。
fn btn_code(key: Key) -> Option<u8> {
    match key {
        Key::Left => Some(kc::CURSOR_LEFT),
        Key::Right => Some(kc::CURSOR_RIGHT),
        Key::Up => Some(kc::CURSOR_UP),
        Key::Down => Some(kc::CURSOR_DOWN),
        Key::Space | Key::ShiftSpace => Some(kc::SPACE),
        Key::Char(c) if c.is_ascii_alphabetic() || c.is_ascii_digit() => {
            Some(c.to_ascii_uppercase())
        }
        _ => None,
    }
}

/// 打ちたい文字 → (HID, Shift) の表。キー配列を全キー引いて逆引きする。
/// CAPS が ON なら英字の大文字・小文字が反転する ([`Session::feed_key`] と同じ)。
fn typing_table(m: &Machine) -> HashMap<u8, (u8, bool)> {
    let mut table = HashMap::new();
    for shift in [false, true] {
        for code in 0..=u8::MAX {
            let c = m.keymap_lookup(code, shift, false);
            if !(32..=126).contains(&c) {
                continue;
            }
            let c = if m.is_caps_on && c.is_ascii_alphabetic() {
                c ^ 0x20
            } else {
                c
            };
            table.entry(c).or_insert((code, shift));
        }
    }
    table
}
