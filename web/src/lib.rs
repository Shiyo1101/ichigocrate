//! IchigoCrate の WebAssembly フロントエンド。
//!
//! eframe/egui は載せず、`ichigocrate-core` を直接駆動して `<canvas>` の 2D
//! コンテキストへ白黒画面をそのまま転送する軽量ランナー。JS 側 (React ラッパや素の
//! HTML) が `requestAnimationFrame` ごとに [`IchigoCrateRunner::tick`] を、キーイベント
//! ごとに [`IchigoCrateRunner::on_key`] を呼ぶ受動オブジェクトとして設計する。これにより
//! 1 ページに複数インスタンスを貼ってもグローバル状態を共有しない。
//!
//! モジュール構成:
//! - [`runner`]: core を駆動する `IchigoCrateRunner` 本体 (JS 公開面)。
//! - [`keymap`]: `KeyboardEvent.code` から HID / BTN コードへの変換。
//! - [`output`]: 画面の文字列化と、onPrint へ流す文字列への変換。
//! - [`storage`]: SAVE/LOAD/FILES の localStorage 実装。
//! - [`http`]: ichigocrate 拡張 `GET` / `POST` の fetch 実装。

mod http;
mod keymap;
mod output;
mod runner;
mod storage;

pub use runner::IchigoCrateRunner;
