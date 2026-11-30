# AGENTS.md

このリポジトリで作業するエージェント (と開発者) 向けのメモ。

## 確認のコマンド

CI (`.github/workflows/ci.yml`) と同じ確認を手元で回す。Rust のバージョンは `rust-toolchain.toml` で固定している。

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo build -p ichigocrate-web --target wasm32-unknown-unknown
```

整形 (`cargo fmt --all -- --check`) は、変更前から差分の出るファイルがいくつかある。全体を整形すると関係ない差分が混ざるので、触ったファイルだけを整形する。

## 名前

- 「IchigoJam」は株式会社 jig.jp の登録商標。**このプロジェクト自身は IchigoCrate と書き、IchigoJam とは呼ばない** (コメント・ドキュメント・画面の文言・関数名も)
- 「IchigoJam」と書くのは、元のファームウェアや実機をあえて指すときだけ (「IchigoJam 標準と互換」「実機 IchigoJam」「本家の〜」など)
- コード中の「実機」は IchigoJam のハードウェアを指す

## 元のファームウェアとの関係

- 移植元は [ichigojam-firm](https://github.com/IchigoJam/ichigojam-firm) (`IchigoJam_BASIC/basic.h` などの BASIC 本体と、`IchigoJam_P` などの機種ごとの実装)。**動きはこのソースで確かめてから実装・修正する**。推測や今の出力を正解にしない
- 再現できないハードウェアの命令・関数 (GPIO、USR など) は、何もしない処理で済ませず **Syntax error にする**。そのうえで core/README の「未実装」に書く。本家にも実装が無いもの (STOP など) も同じ
- ichigocrate 独自の拡張 (GET / POST / NET など) は、本家のトークン番号と重ならないよう末尾に足す (`core/src/tokens.rs`)
- GET / POST の安全上の決まり (https のみ、内部ネットワークへつながないなど) は、core/README・app/README・web/README の「GET / POST」の節にある。通信まわりを変えるときは先に読む

## コミット

- コミットメッセージは日本語で、`種類(範囲): 内容` の形にする (例: `fix(core): …`、`test(core): …`、`docs: …`、`ci: …`)。範囲は `core` / `app` / `web` / `samples` など
- 不具合の修正は、先に失敗するテストを書いて、修正前に失敗することを確かめてから直す。修正のコミットには、そのテストを含める
- E2E などの別の作業の途中で見つけた core の不具合は、その作業とは別のコミットで直す

## E2E テスト (`core/tests/e2e/`)

オリジナルのゲームを打ち込み、キーで操作して、画面と動作が正しいかを確かめる。

```bash
cargo test -p ichigocrate-core --test e2e
```

CI でも「E2E tests」の手順で回る。

### 構成

| ファイル | 内容 |
| --- | --- |
| `driver.rs` | 操作の道具 `Game`。プログラムは貼り付けの経路 (Cmd+V と同じ) で読み込み、コマンドは物理キー (HID) で打ち、キーの押下は INKEY 用の文字と BTN 用の押下状態の両方へ伝える。時間は仮想時計で進め、画面のマス・描画の画素・変数・音・LED を確かめる |
| `programs/*.bas` | ゲームのプログラム (UTF-8) |
| `star_catch.rs` ほか | ゲームごとのテスト。冒頭のコメントにゲームの仕様 (テストの期待値の根拠) を書く |
| `editor_flow.rs` | REPL の操作シナリオ (編集キー・SAVE/LOAD・未実装命令の Syntax error など) |
| `selftest.rs` | BASIC 自身が演算・関数を確かめるプログラム。期待値の根拠は冒頭の表 |
| `coverage.rs` | 実装済みの予約語が、どこかの E2E で使われていることを確かめる |

### 決まりごと

- **期待値は、ゲームの仕様と本家ファームウェア ([ichigojam-firm](https://github.com/IchigoJam/ichigojam-firm)) のソースから決める**。ichigocrate の今の出力を写さない (不具合を正解として固定してしまう)
- **ゲームはオリジナルにする**。既存の有名ゲームを再現しない
- **1 本 1024 バイト以内**、1 行は `paste::MAX_LINE_CHARS` 以内
- **制御コードとグラフィック文字は `CHR$()` で書く** (貼り付けの経路が飛ばす)。半角カナは直接書いてよい
- **乱数の具体値に頼らない**。状態は画面や変数から読む
- **`INKEY()` は 1 ループに 1 回だけ読む** (`K=INKEY()`)。続けて 2 回読むとキーを取りこぼすのは本家 IchigoJam の仕様で、エミュレータのタイミングは変えない
- `POINT` は、ドット用の文字 (128〜143) 以外で 0 でない文字のマスを全点灯として扱う (本家どおり)。空白も壁になるので、消すときは `CHR$(0)` を書く
- **予約語を足したら、どれかの E2E で使う** (使っていないと `coverage.rs` が落ちる)。どうしても外すなら `EXCLUDED` に理由を書く
- ループは `WAIT` を基本にして、E2E 全体を debug ビルドで数秒以内に保つ (今は約 0.1 秒)
- **E2E で core の不具合が見つかったら**、本家で正しい動きを確かめてから core を直し、テストとは別のコミットにする。仕様か判断できないときは止めて確認する

### ゲームを足す手順

1. `programs/<名前>.bas` を書く
2. `<名前>.rs` を作り、冒頭にゲームの仕様を書いてからテストを書く (`include_str!("programs/<名前>.bas")` で読む)
3. `main.rs` に `mod <名前>;` を足す
4. `coverage.rs` の `PROGRAMS` に足す
