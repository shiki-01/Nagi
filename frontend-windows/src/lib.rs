//! Nagi Windows フロントエンド（Phase 5）の OS 非依存部分。
//!
//! TSF/COM 層は含まず、Linux でもテストできる純粋なロジックだけを置く。
//! macOS 版（`frontend-macos/Sources/NagiClient` / `NagiIME/KeyNormalizer.swift`）と同じ設計で、
//! ロジックはコア側に置き、ここは変換とプロセス管理のみを行う。
//!
//! - [`keynorm`]: Windows 仮想キー → `KeyEvent`（XKB keysym 正規化）
//! - [`client`]: 改行区切り JSON-RPC 2.0 クライアントと通信路 trait
//! - [`revision`]: revision による古い非同期通知の破棄
//! - [`supervisor`]: エンジン子プロセスの指数バックオフ再起動と `restore_session`
//! - [`session`]: セッションごとの最新 preedit の保持（`restore_session` の材料）
//! - [`candidates`] — 候補ウィンドウのページング・行モデル・寸法・表示位置
//! - [`candidate_style`] — 変換 UI（候補ウィンドウ・通知・モード表示・下線）の見た目: テンプレート + 明示値 → 実効値
//! - [`environment`] — 電源・メモリ・負荷 → `set_environment` の params
//! - [`context`] — 周辺テキスト・secure input → `set_context` の params
//! - [`preedit_style`] — preedit の下線などの表示属性の描画計画
//! - [`status`] — 通知・メニュー・入力モードの文言
//! - [`mode`] — 入力モードの OS（コンパートメント）との同期（同じモードなら送らない）
//! - [`focus`] — focus_in / focus_out の冪等な判定と、キャレットの composition 範囲外判定
//! - [`reconvert`] — 再変換の対象テキストの判定
//! - [`retro`] — 確定後の遡及再評価（`retro_review`）の提案の状態機械・文言・配置
//! - [`toast`] — 通知パネルの配置、モード切替ポップアップの判定・配置
//! - [`ui_element`] — UILess モード（`ITfCandidateListUIElement`）の候補リストのモデル
//! - [`icon`] — Nagi のロゴ・モード表示つきアイコンの描画と .ico の生成
//! - [`indicator`] — タスクバー・言語バーのアイコンの配色（設定 `windows.indicator_icon` とテーマ）
//! - [`diag`] — 診断ログ（tsf.log）の整形・ローテーション判断・イベントの文言（入力内容は含めない）
//! - [`engine_log`] — imserver の stderr の保存先（ホスト pid ごとのファイル）と古いファイルの掃除
//! - [`placement`] — アプリ単位の表示位置の補正（候補ウィンドウ・モード切替ポップアップ）
//! - [`anchor_wait`] — 候補の表示保留（H-102）のタイムアウト付きステートマシン
//! - [`process_memory`] — imserver の常駐メモリの診断（型・ログ文言。取得は TSF 層）
//! - [`registration`] — COM サーバー登録に書く値（ThreadingModel など。H-124）
//! - [`process`]: 子プロセス（imserver）の stdin/stdout を通信路にする実装

#![warn(missing_docs)]
#![forbid(unsafe_code)]

pub mod anchor_wait;
pub mod candidate_style;
pub mod candidates;
pub mod client;
pub mod context;
pub mod diag;
pub mod engine_log;
pub mod environment;
pub mod focus;
pub mod icon;
pub mod indicator;
pub mod keynorm;
pub mod mode;
pub mod placement;
pub mod preedit_style;
pub mod process;
pub mod process_memory;
pub mod reconvert;
pub mod register_word;
pub mod registration;
pub mod retro;
pub mod revision;
pub mod session;
pub mod status;
pub mod supervisor;
pub mod theme;
pub mod toast;
pub mod ui_element;

#[cfg(test)]
mod testing;
