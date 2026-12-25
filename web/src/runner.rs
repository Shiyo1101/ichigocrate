//! `<canvas>` へ白黒画面をそのまま転送しながら core を駆動する受動ランナー本体。
//!
//! 実行状態機械 (REPL/RUN/INPUT/WAIT) は core の [`Session`] が持ち、ここは
//! ブラウザイベントの変換・canvas 描画・JS コールバックだけを担う。

use ichigocrate_core::{
    ram::IJB_SIZEOF_ARRAY,
    render::{cursor_blink_phase, render_mono, RenderState, IMG_H, IMG_W},
    session::Session,
    BasicError, Machine,
};
use wasm_bindgen::prelude::*;
use wasm_bindgen::{Clamped, JsCast};
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, ImageData};

use crate::http::FetchHttpClient;
use crate::keymap::{code_to_btn_code, code_to_hid};
use crate::output::{output_text, screen_text};
use crate::storage::WebStorage;

/// ichigocrate を 1 台抱えるランナー。JS から `new IchigoCrateRunner(canvas)` で生成。
#[wasm_bindgen]
pub struct IchigoCrateRunner {
    /// 実行状態機械 (REPL/RUN/INPUT/WAIT) を持つ core 共通セッション。
    session: Session,
    ctx: CanvasRenderingContext2d,
    /// 使い回す 1bpp バッファ (0=消灯 1=点灯)。
    mono: Vec<u8>,
    /// 使い回す RGBA バッファ (canvas へ転送)。
    rgba: Vec<u8>,
    /// 起動時刻 (ms)。カーソル点滅位相の基準。`None` は初回 tick 未到達。
    start_ms: Option<f64>,
    /// onPrint コールバック (画面出力ストリーミング)。未登録なら出力の記録も止める。
    on_print: Option<js_sys::Function>,
    /// onError コールバック (実行時エラー通知)。即時文・RUN 中の停止理由を構造化して流す。
    on_error: Option<js_sys::Function>,
}

#[wasm_bindgen]
impl IchigoCrateRunner {
    /// `canvas` を描画先に紐付けてランナーを生成する。canvas の解像度は論理
    /// 画面サイズ (IMG_W×IMG_H) に設定し、拡大表示は CSS 側に委ねる。
    ///
    /// `storage_prefix` は SAVE/LOAD/FILES の localStorage キー接頭辞 (複数
    /// インスタンスのスロット分離用、既定 "")。`persist` が false なら永続化せず
    /// セッション内のみ有効な揮発ストレージになる (既定 true)。
    #[wasm_bindgen(constructor)]
    pub fn new(
        canvas: &HtmlCanvasElement,
        storage_prefix: Option<String>,
        persist: Option<bool>,
    ) -> Result<Self, JsValue> {
        console_error_panic_hook::set_once();

        canvas.set_width(IMG_W as u32);
        canvas.set_height(IMG_H as u32);
        let ctx = canvas
            .get_context("2d")?
            .ok_or_else(|| JsValue::from_str("2d context unavailable"))?
            .dyn_into::<CanvasRenderingContext2d>()?;

        let mut machine = Machine::new();
        machine.set_storage(Box::new(WebStorage::new(
            storage_prefix.unwrap_or_default(),
            persist.unwrap_or(true),
        )));
        machine.set_http_client(Box::<FetchHttpClient>::default());
        let session = Session::new(machine);

        Ok(Self {
            session,
            ctx,
            mono: vec![0; IMG_W * IMG_H],
            rgba: vec![0; IMG_W * IMG_H * 4],
            start_ms: None,
            on_print: None,
            on_error: None,
        })
    }

    /// 1 フレーム進めて再描画する。`now_ms` は `performance.now()` を渡す。
    pub fn tick(&mut self, now_ms: f64) {
        let start_ms = *self.start_ms.get_or_insert(now_ms);

        if let Some(e) = self.session.tick(now_ms) {
            self.report_error(e);
        }

        self.emit_output();
        self.render(cursor_blink_phase(now_ms - start_ms));
    }

    /// キーイベントを 1 件処理する。`code` は `KeyboardEvent.code` (物理キー位置)、
    /// `shift`/`alt` は対応する修飾キー状態、`pressed` は keydown=true / keyup=false。
    ///
    /// 物理キー位置で keymap を引くため、`KBD` コマンドの US/JA 切替が OS の
    /// 入力レイアウトに依らず効く。
    ///
    /// `caps_lock` は `KeyboardEvent.getModifierState("CapsLock")` を渡す (省略可)。
    /// macOS のブラウザは CapsLock の keydown/keyup が不規則なので、押下ではなく
    /// 状態の変化で CAPS を反転する。
    pub fn on_key(
        &mut self,
        code: &str,
        shift: bool,
        alt: bool,
        pressed: bool,
        caps_lock: Option<bool>,
    ) {
        if let Some(caps_lock) = caps_lock {
            self.session.machine.sync_host_caps_lock(caps_lock);
        }
        // INKEY()/BTN() 用の押下状態は押下/解放の両方を反映する。
        if let Some(btn) = code_to_btn_code(code) {
            self.session.machine.key_set_down(btn, pressed);
        }
        if !pressed {
            return;
        }

        // ホスト側で別処理するキー (keymap には流さない)。状態に応じた
        // 振り分けは Session が担う。
        match code {
            "Enter" | "NumpadEnter" => {
                if let Some(e) = self.session.on_enter() {
                    self.report_error(e);
                }
                return;
            }
            "Escape" => {
                self.session.on_escape();
                return;
            }
            "F10" => {
                self.session.machine.toggle_kana();
                return;
            }
            _ => {}
        }

        // F1-F9 コマンド割当。受理条件 (REPL 待機中のみ) は Session が判定する。
        if let Some(n) = fkey_number(code) {
            if let Some(e) = self.session.press_fkey(n) {
                self.report_error(e);
            }
            return;
        }

        let Some(hid) = code_to_hid(code, self.session.machine.keyboard_id()) else {
            return;
        };
        if let Some(e) = self.session.feed_key(hid, shift, alt) {
            self.report_error(e);
        }
    }

    /// 現在カナモードか (タイトル表示などに使う)。
    pub fn is_kana(&self) -> bool {
        self.session.machine.is_kana_mode
    }

    /// LED が点灯中か (`LED 1` で true)。実機 LED の代わりにフロント側が画面枠を
    /// 赤くするなどの表示に使う (枠描画はフロントの責務)。
    pub fn is_led(&self) -> bool {
        self.session.machine.is_led_on()
    }
}

/// 外部制御 API (`IchigoCrateHandle`)。
///
/// ブラウザからの直接キー入力に加え、JS/TS から入力・実行・状態取得を行うための
/// 命令インターフェイス。すべて [`IchigoCrateRunner`] のメソッドとして公開し、内部で
/// `core` の公開関数へ委譲する。React ラッパはこの面を `IchigoCrateHandle` という
/// ref 型として露出する。
///
/// **実行モデルの制約:** プログラムは無限ループが常態なので「`exec()` の戻りで完了を
/// 待つ」設計は採らない。`exec`/`run`/`loadProgram` は **停止中 (REPL) のみ受理**し、
/// 実行中は `type`/`keyDown`/`break` だけが有効 (フレーム途中に割り込まない)。
#[wasm_bindgen]
impl IchigoCrateRunner {
    /// 文字列をタイプ入力する (キーボード入力と同等)。実行中は INKEY()/INPUT へ、
    /// 停止中は REPL 行編集へ流れる。ASCII 以外の文字は無視する (グラフィック文字を
    /// 流したいときは将来の bytes 版を使う想定)。
    #[wasm_bindgen(js_name = "type")]
    pub fn type_text(&mut self, text: &str) {
        for b in text.chars().filter(char::is_ascii).map(|ch| ch as u8) {
            if let Some(e) = self.session.feed_char(b) {
                self.report_error(e);
            }
        }
    }

    /// REPL の 1 行を直接実行する (画面エディタを介さない最もクリーンな経路)。
    /// 実行中・入力待ち中は無視される。
    #[wasm_bindgen(js_name = "exec")]
    pub fn exec(&mut self, line: &str) {
        self.exec_line_str(line);
    }

    /// 複数行をまとめて投入する (行番号付きは LIST 領域へ格納される)。
    #[wasm_bindgen(js_name = "loadProgram")]
    pub fn load_program(&mut self, text: &str) {
        for line in text.split(['\n', '\r']).filter(|l| !l.is_empty()) {
            self.exec_line_str(line);
        }
    }

    /// `RUN` 相当。格納済みプログラムの実行を開始する。
    #[wasm_bindgen(js_name = "run")]
    pub fn run(&mut self) {
        self.exec_line_str("RUN");
    }

    /// 実機の RESET ボタン (電源 ON/OFF による再起動) 相当。LED・画面・
    /// カナ入力・VIDEO 設定なども含めて丸ごと起動直後の状態へ戻る。
    #[wasm_bindgen(js_name = "reset")]
    pub fn reset(&mut self) {
        self.session.reset();
        // 起動の表示と OK は onPrint へ流さない (起動直後と同じ)
        let _ = self.session.machine.take_output();
    }

    /// INKEY()/BTN() 用の物理キー押下。`code` は IchigoCrate のキーコード
    /// (例: 28=←, 32=スペース, 88='X')。
    #[wasm_bindgen(js_name = "keyDown")]
    pub fn key_down(&mut self, code: u8) {
        self.session.machine.key_set_down(code, true);
    }

    /// INKEY()/BTN() 用の物理キー解放。
    #[wasm_bindgen(js_name = "keyUp")]
    pub fn key_up(&mut self, code: u8) {
        self.session.machine.key_set_down(code, false);
    }

    /// 押しているキーをすべて離したことにする (BTN() がすべて 0 になる)。
    ///
    /// キーを押したままフォーカスが外れると、keyup が届かず BTN() が押しっぱなしに
    /// なる。canvas やウィンドウのフォーカスが外れたとき、タブが裏に回ったときに呼ぶ。
    #[wasm_bindgen(js_name = "releaseKeys")]
    pub fn release_keys(&mut self) {
        self.session.machine.key_clear_down();
    }

    /// 本体のボタンを押す / 離す。`BTN(0)` で読める。押したまま `reset()` すると、
    /// 実機と同じく 2 秒後にスロット 0 のプログラムを自動で実行する (ESC で取り消し)。
    #[wasm_bindgen(js_name = "setButton")]
    pub fn set_button(&mut self, is_pressed: bool) {
        self.session.machine.is_button_pressed = is_pressed;
    }

    /// 端子に外から電圧をかける。`n` は `IN` の番号 (1〜4 = IN1〜4、5〜8 = OUT1〜4、
    /// 10〜11 = OUT5〜6)。`level` を省くと、何もつないでいない状態に戻す。出力になって
    /// いる端子では、出力のほうが勝つ。9 (本体のボタン) は `setButton` で扱う。
    #[wasm_bindgen(js_name = "setInput")]
    pub fn set_input(&mut self, n: usize, level: Option<bool>) {
        self.session.machine.pins.set_input(n, level);
    }

    /// 端子が出している 0 / 1。`port` は `OUT` の番号 (1〜6 = OUT1〜6、7 = LED、
    /// 8〜11 = IN1〜4)。入力になっている端子と、無い番号は `undefined`。
    pub fn output(&self, port: usize) -> Option<bool> {
        self.session.machine.pins.output(port)
    }

    /// 鳴っている音の高さ (Hz)。鳴っていなければ 0。音を出すのはフロントエンドの役目で、
    /// `tick` のたびにこの値を読んで矩形波を鳴らす。
    #[wasm_bindgen(js_name = "toneHz")]
    pub fn tone_hz(&self) -> f32 {
        self.session.machine.current_tone_hz
    }

    /// 実行中プログラムを中断する (ESC 相当)。暴走停止に使う。
    #[wasm_bindgen(js_name = "break")]
    pub fn break_(&mut self) {
        self.session.break_program();
    }

    /// 画面 (VRAM) を文字列スナップショットとして取得する。各行の末尾空白は
    /// 詰め、行は改行で連結する。印字不能・グラフィック文字は `?` に潰す。
    #[wasm_bindgen(js_name = "getScreenText")]
    pub fn get_screen_text(&self) -> String {
        screen_text(&self.session.machine)
    }

    /// 変数 A-Z の値を取得する (`name` の先頭 1 文字、大小無視)。
    #[wasm_bindgen(js_name = "getVar")]
    pub fn get_var(&self, name: &str) -> i16 {
        match name.bytes().next().map(|b| b.to_ascii_uppercase()) {
            Some(up @ b'A'..=b'Z') => self
                .session
                .machine
                .var_get(IJB_SIZEOF_ARRAY + usize::from(up - b'A')),
            _ => 0,
        }
    }

    /// メモリ (PEEK 相当) を読む。
    #[wasm_bindgen(js_name = "peek")]
    pub fn peek(&self, addr: i32) -> u8 {
        self.session.machine.peek(addr)
    }

    /// 画面出力ストリーミングのコールバックを登録する。`cb(chunk: string)` が
    /// フレームごとに新規出力分を受け取る。流れるのは PRINT・エラー表示・OK・LIST などの
    /// 出力と、Enter で確定した行 (REPL で打った行・INPUT の答え)。`null`/未指定で解除。
    ///
    /// core が記録した出力をそのまま流すので、CLS や LOCATE でカーソルが戻っても
    /// 取りこぼさない。カナやグラフィックの文字は `?` になる。画面そのものの状態は
    /// [`get_screen_text`] で取る。
    #[wasm_bindgen(js_name = "onPrint")]
    pub fn on_print(&mut self, cb: Option<js_sys::Function>) {
        // 登録した時点から記録を始める (それより前の出力は流さない)
        self.session.machine.set_output_capture(cb.is_some());
        self.on_print = cb;
    }

    /// 実行時エラーのコールバックを登録する。`cb({ code, message })` が、即時文
    /// (`exec`/`type` の改行確定) または RUN 中のプログラムが停止理由付きで止まった
    /// ときに呼ばれる。`code` は IchigoJam 標準のエラー番号 (1..=12)、`message` は
    /// 画面表示と同じ文言。`null`/未指定で解除。
    ///
    /// ESC=Break による中断は意図的操作なのでエラーとしては通知しない (画面には
    /// 従来どおり `Break in NN` が出る)。
    #[wasm_bindgen(js_name = "onError")]
    pub fn on_error(&mut self, cb: Option<js_sys::Function>) {
        self.on_error = cb;
    }
}

/// `KeyboardEvent.code` の `"F1"`-`"F9"` を F キー番号 1-9 へ変換する。
fn fkey_number(code: &str) -> Option<u8> {
    let n = code.strip_prefix('F')?.parse::<u8>().ok()?;
    (1..=9).contains(&n).then_some(n)
}

impl IchigoCrateRunner {
    /// REPL 1 行を直接実行し、エラーがあれば onError へ流す。
    fn exec_line_str(&mut self, line: &str) {
        if let Some(e) = self.session.exec_line(line.as_bytes()) {
            self.report_error(e);
        }
    }

    /// 記録した新しい出力を onPrint コールバックへ流す。
    fn emit_output(&mut self) {
        let Some(cb) = &self.on_print else {
            return;
        };
        let chunk = output_text(&self.session.machine.take_output());
        if !chunk.is_empty() {
            let _ = cb.call1(&JsValue::NULL, &JsValue::from_str(&chunk));
        }
    }

    /// 停止理由を構造化して onError へ流す (登録時のみ)。`Break` は意図的中断なので
    /// 通知しない。
    fn report_error(&self, e: BasicError) {
        if e == BasicError::Break {
            return;
        }
        let Some(cb) = &self.on_error else {
            return;
        };
        let obj = js_sys::Object::new();
        let _ = js_sys::Reflect::set(&obj, &"code".into(), &JsValue::from(e.code()));
        let _ = js_sys::Reflect::set(&obj, &"message".into(), &JsValue::from_str(&e.to_string()));
        let _ = cb.call1(&JsValue::NULL, &obj);
    }

    fn render(&mut self, blink_phase: u32) {
        let state = RenderState::capture(&self.session.machine, blink_phase);
        render_mono(&mut self.mono, &self.session.machine, &state);
        for (px, &on) in self.rgba.chunks_exact_mut(4).zip(&self.mono) {
            let v = if on != 0 { u8::MAX } else { 0 };
            px.copy_from_slice(&[v, v, v, u8::MAX]);
        }
        if let Ok(img) = ImageData::new_with_u8_clamped_array_and_sh(
            Clamped(&self.rgba),
            IMG_W as u32,
            IMG_H as u32,
        ) {
            let _ = self.ctx.put_image_data(&img, 0.0, 0.0);
        }
    }
}
