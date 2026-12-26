# ichigocrate-core

IchigoCrate の BASIC インタプリタ本体。REPL・プログラム実行・INPUT 対話・WAIT といった実行状態の管理まで core に持ち、画面の色付け・キーイベントの変換・音声出力・ファイル保存先といったホスト依存の処理はフロントエンド ([app](../app), [web](../web)) に委譲する。

## ディレクトリ構成

```
core/
├── src/
│   ├── lib.rs           # 公開 API + exec_line / exec_line_bytes
│   ├── machine.rs       # Machine 構造体 (元 GLOBAL + RAM) と Storage トレイト
│   ├── session.rs       # ホスト共通の実行状態機械 (REPL / RUN / INPUT / WAIT / GET・POST / 60Hz tick)
│   ├── net.rs           # ichigocrate 拡張 GET・POST: URL 検証・HttpClient トレイト・接続先の判定
│   ├── paste.rs         # 貼り付けたテキストを IchigoCrate の文字コードに整える
│   ├── basic.rs         # 実行ループと文のディスパッチ
│   ├── basic/           # tokenizer / expr (式評価) / commands (各文) / sin
│   ├── screen.rs        # VRAM 操作 + ピクセル描画
│   ├── render.rs        # VRAM → 1bpp 画面ビットマップ (フロント非依存)
│   ├── psg.rs           # MML プレイヤ
│   ├── ram.rs           # RAM レイアウト定数
│   ├── keycodes.rs      # 制御コード/キーコード定数 (画面・入力・BTN 共通)
│   ├── keymap.rs        # HID キーコード → ASCII 変換表 (US/JA)
│   ├── romajikana.rs    # ローマ字 → 半角カナ変換
│   ├── tokens.rs        # トークン定義 (v1.5 互換)
│   ├── errors.rs        # BASIC エラー型 (IchigoJam 標準のエラー番号互換 + 拡張)
│   └── font.rs          # 日本語フォント (256 文字 × 8x8)
└── tests/                # 機能別結合テスト (common ヘルパー共有)
    └── e2e/              # E2E テスト (説明はリポジトリ直下の AGENTS.md)
```

## 移植範囲

元ファームウェア ([ichigojam-firm](https://github.com/IchigoJam/ichigojam-firm) の `IchigoJam_BASIC`) との対応。

### 実装済み

- コマンド: PRINT (`?`), LET, IF / THEN / ELSE, FOR / NEXT, GOTO, GOSUB / RETURN (`GSB` / `RTN`), END, CONT, REM (`'`), INPUT, LIST, NEW, RUN, RENUM, RESET, HELP, OK, CLV (`CLEAR`), CLS, CLT, CLK, CLP, LOAD, SAVE, LRUN, FILES, LED, OUT, CLO, POKE, COPY, LOCATE (`LC`), SCROLL, WAIT, DRAW, BEEP, PLAY, TEMPO, SRND, VIDEO, KBD
- 関数: ABS, RND, PEEK, INKEY, TICK, FREE, VER, LEN, FILE, LINE, POS, SOUND, BTN, IN, SCR, VPEEK, POINT, SIN, COS, ASC, CHR$ / STR$ / DEC$ / HEX$ / BIN$

実機との違い:

- BTN — `BTN(0)` (本体のボタン) は、ホストが `Machine::is_button_pressed` を書いたときだけ 1 になる。押したまま起動すると、実機と同じく 2 秒後に `LRUN` を実行する (ESC で取り消し)。デスクトップ版と、`setButton` を呼ばない Web 版では常に 0
- LED — 状態を持つだけで、点灯の表現 (画面の枠など) はフロントエンドが行う
- OUT / IN / CLO — 端子の状態を持つ。つなぐ部品はホストが用意する ([端子](#端子))
- VIDEO — clkdiv 引数 (実機の省電力用クロック分周) は読み飛ばす
- KBD — 設定はメモリ内のみ (実機はフラッシュへ保存する)

#### 端子

番号と動きは、本家の `IchigoJam_P/src/io.h` に合わせている。同じ端子でも、`OUT` と `IN` で番号が違う。

| 端子 | `OUT` の番号 | `IN` の番号 | 起動したとき・`CLO` のあと |
| --- | --- | --- | --- |
| OUT1〜4 | 1〜4 | 5〜8 | 出力 (0) |
| OUT5〜6 | 5〜6 | 10〜11 | 出力 (0) |
| LED | 7 | なし | 出力 (0) |
| IN1〜4 | 8〜11 | 1〜4 | 入力 (プルアップ) |
| 本体のボタン | なし | 9 | 入力 (プルアップ)。押すと 0 |

- `OUT 番号,値` は、0 で 0、1 以上で 1 を出す。`-1` でフロートの入力、`-2` でプルアップの入力に切り替える
- `OUT 値` は、bit 0 を 1 番として全部の端子へ一度に出す。入力の端子は変わらない
- `IN(番号)` は 0 か 1。`IN()` は、bit 0 を 1 番として全部をまとめた値
- プログラムを止めても、端子の出力は残る
- ホストは `Machine::pins` の `set_input` で部品をつなぎ、`output` で出力を読む
- 何もつないでいないプルアップの入力は 1。フロートの入力は、実機では値が決まらないので 0 とする

### 未実装

実行すると Syntax error になる。

- コマンド: PWM, DAC, UART, BPS, SLEEP, SWITCH, IOT.OUT, WS.LED, STOP (本家にも実装が無い)
- 関数: ANA, USR, I2CR, I2CW, IOT.IN

## ichigocrate 独自拡張

### GET / POST (HTTPS 通信)

```basic
GET "https://kidspod.club/mj/2245"
POST "https://example.com/room/1","MOVE 3"
POST "https://example.com/room/1",#800,16
```

指定した URL へ HTTPS で GET / POST を送る。URL と本文は文字列か、それを置いた RAM のアドレスで渡す。`POST url,アドレス,長さ` なら RAM 上のバイト列をそのまま送る (2KB まで)。

レスポンスは解釈せずに次のように扱う。届くまで実行は止まり、ESC で中断できる。

- 即時実行 — キー入力として流し込む。行番号付きの行はプログラムとして登録される ([kidspod](https://kidspod.club/) の `/mj/<プログラムID>` から取り込める)
- プログラム実行中 — 画面へ出力する
- ステータスが 2xx 以外なら `HTTP 404` のように表示して Network error で止める

#### レスポンスをメモリへ書き込む

```basic
GET  url,書き込み先,最大長
POST url,"文字列",書き込み先,最大長
POST url,送信元,長さ,書き込み先,最大長
```

- 画面にもキー入力にも出さず、書き込み先へそのまま書き込む。空きがあれば後ろに NUL を付ける (`?STR$(#1200)` で表示できる)
- 書き込んだ長さは `NET()` で読める
- 最大長より長いレスポンスは書き込まず Out of memory で止める
- 書き込み先には **NET 領域 `#1200`〜`#19FF` (2KB, ichigocrate 独自)** を使うとよい。ゲームの変数や PCG と衝突せず、RESET でだけ消える

#### 待たずに進める (`NET GET` / `NET POST`)

```basic
NET GET  url,書き込み先,最大長
NET POST url,"文字列",書き込み先,最大長
NET POST url,送信元,長さ,書き込み先,最大長
```

- 頭に `NET` を付けると、レスポンスを待たずに次の文へ進む。書き込み先は必須
- `NET()` は通信中 -1、終われば書き込んだ長さ、失敗すれば -2。失敗してもプログラムは止めない
- リクエストは同時に 1 つだけ。通信中に次を出すと前のものは取り消される

```basic
10 NET GET "https://relay.example/room/42",#1200,2048
20 ' ...ゲームの処理...
30 IF NET()=-1 GOTO 20
40 IF NET()=-2 ?"ERR":END
50 ?STR$(#1200)
```

制限:

- https のみ。内部ネットワーク (localhost・プライベートアドレスなど) へはつながない
- レスポンスは 2KB まで、応答待ちは 10 秒まで。リダイレクトは追わず、Cookie は送らない

通信そのものはホストが `net::HttpClient` を実装して `Machine::set_http_client` で設定する。

### 拡張エラー

| 番号 | メッセージ    | 内容                 |
| ---- | ------------- | -------------------- |
| 13   | Network error | GET・POST の通信失敗 |

## テスト

```bash
cargo test -p ichigocrate-core
```

## アーキテクチャ要点

- 元 C コードのグローバル変数と RAM は `Machine` 構造体に集約している。
- ホストは `session::Session` を通して動かす。キー入力を `feed_key` / `on_enter` / `on_escape` などで渡し、毎フレーム `tick(now_ms)` を呼ぶ。`tick` は 1 フレームあたりの実行文数を制限し (無限ループでも UI を止めない)、WAIT と `TICK()` を実時間に合わせる。
- テストやヘッドレス用途では `exec_line` / `run_to_completion` で `Machine` を直接動かせる (WAIT は無視する)。
- ファイル保存先は `machine::Storage` トレイトで差し替える。描画は `render::render_mono` が 1bpp ビットマップまでを作り、色付けはホストが行う。
