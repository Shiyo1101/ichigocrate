//! 端子 (GPIO) の状態。`OUT` / `IN` / `CLO` / `LED` が使う。
//!
//! 番号と動きは本家の `IchigoJam_P/src/io.h` に合わせる。同じ端子でも `OUT` と `IN` で
//! 番号が違うので、外から扱うときも BASIC と同じ番号を使う。
//!
//! | `OUT` の番号 | `IN` の番号 | 端子 | 起動したとき |
//! | --- | --- | --- | --- |
//! | 1〜4 | 5〜8 | OUT1〜4 | 出力 (0) |
//! | 5〜6 | 10〜11 | OUT5〜6 | 出力 (0) |
//! | 7 | なし | LED | 出力 (0) |
//! | 8〜11 | 1〜4 | IN1〜4 | 入力 (プルアップ) |
//! | なし | 9 | 本体のボタン | 入力 (プルアップ) |

/// `OUT` で扱える端子の数。
const PORTS: usize = 11;
/// LED がつながっている `OUT` の番号。
pub(crate) const LED_PORT: i16 = 7;
/// IN1 の、`OUT` での番号。ここから後ろは、起動したときに入力になる。
const FIRST_INPUT_PORT: usize = 8;

/// `IN` が読む先。
#[derive(Debug, Clone, Copy)]
enum Source {
    /// `OUT` の番号で表した端子。
    Port(usize),
    Button,
}

/// `IN` の番号 (1 から) の順に並べた、読む先。
const SOURCES: [Source; 11] = [
    Source::Port(8),
    Source::Port(9),
    Source::Port(10),
    Source::Port(11),
    Source::Port(1),
    Source::Port(2),
    Source::Port(3),
    Source::Port(4),
    Source::Button,
    Source::Port(5),
    Source::Port(6),
];

/// `IN` の番号が読む先。無い番号は `None`。
fn source_of(n: usize) -> Option<Source> {
    SOURCES.get(n.checked_sub(1)?).copied()
}

/// `OUT 番号,値` の、入力に切り替える値。
const FLOATING: i16 = -1;
const PULL_UP: i16 = -2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// 0 か 1 を出している。
    Output(bool),
    Input,
}

#[derive(Debug, Clone, Copy)]
struct Pin {
    mode: Mode,
    /// 入力のとき、何もつながっていなければ 1 になるか。
    is_pulled_up: bool,
    /// 外からかかっている電圧。`None` は何もつないでいない。
    external: Option<bool>,
}

impl Pin {
    /// いまの 0 / 1。
    fn level(self) -> bool {
        match self.mode {
            Mode::Output(is_high) => is_high,
            // 何もつながず、プルアップもしていない端子の値は、実機では決まらない。0 とする。
            Mode::Input => self.external.unwrap_or(self.is_pulled_up),
        }
    }
}

/// 全部の端子。`OUT` の番号順に持つ。
#[derive(Debug)]
pub struct Pins([Pin; PORTS]);

impl Default for Pins {
    fn default() -> Self {
        let mut pins = Self(
            [Pin {
                mode: Mode::Input,
                is_pulled_up: false,
                external: None,
            }; PORTS],
        );
        pins.clear();
        pins
    }
}

impl Pins {
    fn port(&self, port: usize) -> Option<&Pin> {
        self.0.get(port.checked_sub(1)?)
    }

    /// `CLO`: 起動したときの入出力に戻す。
    pub(crate) fn clear(&mut self) {
        for (i, pin) in self.0.iter_mut().enumerate() {
            if i + 1 >= FIRST_INPUT_PORT {
                pin.mode = Mode::Input;
                pin.is_pulled_up = true;
            } else {
                pin.mode = Mode::Output(false);
            }
        }
    }

    /// 電源を入れ直したあとの状態。外につないだものは、つながったまま残る。
    pub(crate) fn rebooted(&self) -> Self {
        let mut pins = Self::default();
        for (pin, before) in pins.0.iter_mut().zip(&self.0) {
            pin.external = before.external;
        }
        pins
    }

    /// `OUT 番号,値`: 0 以上なら出力、-1 で入力 (フロート)、-2 で入力 (プルアップ)。
    /// 番号 0 は [`Pins::out_all`]。無い番号は何もしない。
    pub(crate) fn out(&mut self, port: i16, value: i16) {
        if port == 0 {
            self.out_all(value);
            return;
        }
        let Some(pin) = usize::try_from(port)
            .ok()
            .and_then(|port| self.0.get_mut(port - 1))
        else {
            return;
        };
        if value >= 0 {
            pin.mode = Mode::Output(value != 0);
            return;
        }
        pin.mode = Mode::Input;
        match value {
            FLOATING => pin.is_pulled_up = false,
            PULL_UP => pin.is_pulled_up = true,
            // 本家では、ほかの負の数はプルアップを変えない。
            _ => {}
        }
    }

    /// `OUT 値`: bit 0 が 1 番、の順に全部の端子へ出す。入力の端子は入力のまま。
    fn out_all(&mut self, bits: i16) {
        for (i, pin) in self.0.iter_mut().enumerate() {
            if let Mode::Output(is_high) = &mut pin.mode {
                *is_high = bits & (1 << i) != 0;
            }
        }
    }

    /// `IN(番号)`。0 なら全部を、bit 0 が 1 番の順に並べた値。無い番号は 0。
    pub(crate) fn read(&self, n: i16, is_button_pressed: bool) -> i16 {
        let level = |source: Source| match source {
            Source::Port(port) => self.port(port).is_some_and(|pin| pin.level()),
            // ボタンを押すと、プルアップの端子が GND につながる。
            Source::Button => !is_button_pressed,
        };
        if n == 0 {
            return SOURCES.iter().enumerate().fold(0, |bits, (i, &source)| {
                bits | (i16::from(level(source)) << i)
            });
        }
        let source = usize::try_from(n).ok().and_then(source_of);
        i16::from(source.is_some_and(level))
    }

    /// 端子に外から電圧をかける。`n` は `IN` の番号。`None` で、何もつないでいない状態に戻す。
    /// 端子が出力になっているあいだは、出力のほうが勝つ。
    ///
    /// 本体のボタン (9) は [`crate::Machine::is_button_pressed`] で扱うので、ここでは何もしない。
    pub fn set_input(&mut self, n: usize, level: Option<bool>) {
        if let Some(Source::Port(port)) = source_of(n) {
            self.0[port - 1].external = level;
        }
    }

    /// 端子が出している 0 / 1。`port` は `OUT` の番号。入力になっている端子と無い番号は `None`。
    pub fn output(&self, port: usize) -> Option<bool> {
        match self.port(port)?.mode {
            Mode::Output(is_high) => Some(is_high),
            Mode::Input => None,
        }
    }

    pub(crate) fn is_led_on(&self) -> bool {
        self.output(LED_PORT as usize) == Some(true)
    }
}
