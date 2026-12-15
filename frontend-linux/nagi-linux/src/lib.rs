//! Nagi の Linux フロント共通基盤（Fcitx5 / 将来の IBus から共用）。
//!
//! ロジックはコア（`imserver`）に置き、ここは OS 入力イベントの正規化・JSON-RPC の仲介・
//! エンジンの寿命管理（指数バックオフ再起動と `restore_session`）・古い通知の破棄だけを担う。
//! C++ のアドオンは `nagi-linux-bridge`（`main.rs`）と改行区切り JSON（`wire`）で話す。

#![forbid(unsafe_code)]

pub mod engine;
pub mod keys;
pub mod paging;
pub mod process;
pub mod revision;
pub mod session;
pub mod view;
pub mod wire;
