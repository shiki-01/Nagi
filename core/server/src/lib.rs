//! Nagi サーバー: stdin/stdout の改行区切り JSON-RPC 2.0 ループと、変換パイプラインの組み立て。
//!
//! フロントエンドの子プロセスとして動き、キーイベントを受けて描画差分を返す。入力内容
//! （キーの文字・preedit・確定文字列）はログに一切出さない。
//!
//! - [`setup`] — 起動オプション・設定・辞書・モデル・学習・ユーザー辞書の読み込み
//! - [`fuzzy`] — 曖昧入力（タイプミス補正の「もしかして」候補）
//! - [`fuzzy_eval`] — 曖昧入力の評価用部品（タイプミスの注入・集計。`nagi-fuzzy-eval`）
//! - [`misspell`] — 誤り辞書（読みの書き間違い → 正しい読み。曖昧入力の「もしかして」候補）
//! - [`suppress`] — 抑制語（利用者が登録した「この読みでこの表記は候補に出さない」）
//! - [`glide`] — グライド入力（なぞり軌跡から読みの候補を求める認識器と索引）
//! - [`pipeline`] — 学習 → ユーザー辞書 → LLM → システム辞書 の変換パイプライン
//! - [`runtime`] — 環境プロファイル・学習・ユーザー辞書・ランキング設定・通知の共有状態
//! - [`learning`] — 確定を学習に記録する observer
//! - [`server`] — JSON-RPC ループ
//! - [`stderr_log`] — stderr への診断出力（書き込み失敗で panic しない `elog!`）
//! - [`settings`] — GUI 設定画面向けの設定 RPC（`get_settings` / `update_settings`）
//! - [`calibration`] — キャリブレーション推論の実測結果のファイルへの永続化
//! - [`install_data`] — `imserver --install-data`（辞書・モデルの取得と組み立て。feature `data-install`）
//! - [`update_check`] — アップデート確認（`config.toml` の `[update] auto_check`）
//! - [`update_manual`] — 手動の更新確認（`imserver --check-update`。間引きなしの一回限りの動作）
//! - [`app_modes`] — アプリごとの入力モードの記憶の永続化（`app_modes.tsv`。H-49）
//! - [`auto_english`] — 英語の自動判定に対する学習補正（`auto_english.tsv`）
//! - [`english_words`] — 英字入力で学習した英単語（`english_words.tsv`。H-146）
//! - [`backup_tools`] — 設定・辞書・抑制語・学習の一括バックアップ（書き出し・プレビュー・全か無かの適用・復元）
//! - [`userdict_tools`] — ユーザー辞書の管理（一覧・登録・編集・削除・書き出し・取り込み）と学習の統計
//! - [`update_stage`] — Windows の自動更新（`--stage-updates` の取得・保存と `--apply-update-prepare` の再検証）

pub mod app_modes;
pub mod auto_english;
pub mod backup_tools;
pub mod calibration;
pub mod english_words;
pub mod fuzzy;
pub mod fuzzy_eval;
pub mod fuzzy_stats;
pub mod glide;
pub mod install_data;
pub mod keymap_tools;
pub mod learning;
pub mod misspell;
pub mod pipeline;
pub mod rerank;
pub mod runtime;
pub mod server;
pub mod settings;
pub mod setup;
pub mod stderr_log;
pub mod style;
pub mod suppress;
pub mod update_check;
pub mod update_manual;
pub mod update_stage;
pub mod userdict_tools;

pub use pipeline::Pipeline;
pub use runtime::{Effective, Event, Runtime, Tunables};
pub use server::Server;
pub use setup::{
    Built, DEFAULT_MODEL_FILE, MIN_MEMORY_BUDGET_FOR_LLM_MB, ModelLoader, ServerOptions, build,
    build_with_loader, parse_args,
};
