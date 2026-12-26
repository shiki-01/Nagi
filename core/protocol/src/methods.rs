//! JSON-RPC メソッドの params/result 型と method 名定数

use crate::key::{KeyEvent, KeyKind, Modifiers};
use crate::view::{CandidatesView, InputMode, PreeditView, SegmentKind};
use serde::{Deserialize, Serialize};
use typeshare::typeshare;

pub mod method {
    //! JSON-RPC メソッド名

    /// `initialize` メソッド
    pub const INITIALIZE: &str = "initialize";
    /// `process_key` メソッド
    pub const PROCESS_KEY: &str = "process_key";
    /// `focus_in` メソッド
    pub const FOCUS_IN: &str = "focus_in";
    /// `focus_out` メソッド
    pub const FOCUS_OUT: &str = "focus_out";
    /// `set_context` 通知
    pub const SET_CONTEXT: &str = "set_context";
    /// `set_environment` 通知（電源・サーマル・メモリの状態）
    pub const SET_ENVIRONMENT: &str = "set_environment";
    /// `get_status` メソッド
    pub const GET_STATUS: &str = "get_status";
    /// `clear_learning` メソッド（学習データの全削除）
    pub const CLEAR_LEARNING: &str = "clear_learning";
    /// `get_settings` メソッド（GUI 設定画面向けの設定項目と現在値）
    pub const GET_SETTINGS: &str = "get_settings";
    /// `update_settings` メソッド（設定の書き込み）
    pub const UPDATE_SETTINGS: &str = "update_settings";
    /// `import_user_dict` メソッド（他の IME のユーザー辞書の取り込み）
    pub const IMPORT_USER_DICT: &str = "import_user_dict";
    /// `suppress_candidate` メソッド（この読みでこの表記を候補に出さない登録）
    pub const SUPPRESS_CANDIDATE: &str = "suppress_candidate";
    /// `unsuppress_candidate` メソッド（抑制語の解除）
    pub const UNSUPPRESS_CANDIDATE: &str = "unsuppress_candidate";
    /// `list_suppressed` メソッド（抑制語の一覧）
    pub const LIST_SUPPRESSED: &str = "list_suppressed";
    /// `get_fuzzy_stats` メソッド（曖昧入力の「もしかして」候補の採用状況。振り返りの表示用）
    pub const GET_FUZZY_STATS: &str = "get_fuzzy_stats";
    /// `retro_review` 通知（C→F。確定した直後の文節の修正候補。`input.fuzzy.retro_review`）
    pub const RETRO_REVIEW: &str = "retro_review";
    /// `accept_retro_review` メソッド（`retro_review` の修正候補の採用。置換する文字列を返す）
    pub const ACCEPT_RETRO_REVIEW: &str = "accept_retro_review";
    /// `get_key_table` メソッド（タッチ入力: 12 キーの文字表と濁点・小書きの循環）
    pub const GET_KEY_TABLE: &str = "get_key_table";
    /// `get_keymap` メソッド（現在有効なキー割当の一覧。文脈別・出所つき）
    pub const GET_KEYMAP: &str = "get_keymap";
    /// `validate_keymap` メソッド（`[keymap.*]` の TOML 断片の検証。拒否ではなく警告を返す）
    pub const VALIDATE_KEYMAP: &str = "validate_keymap";
    /// `set_keymap` メソッド（1 キーの割当を `config.toml` の `[keymap.*]` に保存・解除する）
    pub const SET_KEYMAP: &str = "set_keymap";
    /// `replace_keymap` メソッド（あるキーを別のキーに置き換える。古いキーの解除・無効化と新しいキーの割当を 1 回の保存で行う）
    pub const REPLACE_KEYMAP: &str = "replace_keymap";
    /// `reset_keymap` メソッド（文脈ごと・全体の利用者の上書きを消す）
    pub const RESET_KEYMAP: &str = "reset_keymap";
    /// `export_keymap` メソッド（利用者の上書きを `[keymap.*]` の TOML 断片で返す）
    pub const EXPORT_KEYMAP: &str = "export_keymap";
    /// `import_keymap` メソッド（`[keymap.*]` の TOML 断片を検証して `config.toml` に反映する）
    pub const IMPORT_KEYMAP: &str = "import_keymap";
    /// `unload_model` メソッド（変換モデルだけをメモリから解放し、辞書のみで動く状態にする）
    pub const UNLOAD_MODEL: &str = "unload_model";
    /// `reload_model` メソッド（解放した変換モデルを再び読み込む）
    pub const RELOAD_MODEL: &str = "reload_model";
    /// `insert_reading` メソッド（タッチ入力: ローマ字を経由せず読みを挿入）
    pub const INSERT_READING: &str = "insert_reading";
    /// `set_layout_geometry` メソッド（タッチ入力: キーボードのキー矩形。曖昧入力のキー近接に使う）
    pub const SET_LAYOUT_GEOMETRY: &str = "set_layout_geometry";
    /// `glide_input` メソッド（タッチ入力: QWERTY のなぞり入力の軌跡から読みを求める）
    pub const GLIDE_INPUT: &str = "glide_input";
    /// `perform_action` メソッド（タッチ UI のボタンから操作を直接実行）
    pub const PERFORM_ACTION: &str = "perform_action";
    /// `select_candidate` メソッド
    pub const SELECT_CANDIDATE: &str = "select_candidate";
    /// `reconvert` メソッド
    pub const RECONVERT: &str = "reconvert";
    /// `restore_session` メソッド
    pub const RESTORE_SESSION: &str = "restore_session";
    /// `reset` メソッド
    pub const RESET: &str = "reset";
    /// `reload_config` メソッド
    pub const RELOAD_CONFIG: &str = "reload_config";
    /// `ping` メソッド
    pub const PING: &str = "ping";
    /// `shutdown` メソッド
    pub const SHUTDOWN: &str = "shutdown";
    /// `update_preedit` 通知（C→F）
    pub const UPDATE_PREEDIT: &str = "update_preedit";
    /// `update_candidates` 通知（C→F）
    pub const UPDATE_CANDIDATES: &str = "update_candidates";
    /// `notify` 通知（C→F）
    pub const NOTIFY: &str = "notify";
    /// `english_suggest` メソッド（英字入力の予測候補・スペル訂正。H-146）
    pub const ENGLISH_SUGGEST: &str = "english_suggest";
    /// `english_commit` メソッド（英字入力で確定した語の学習。H-146）
    pub const ENGLISH_COMMIT: &str = "english_commit";
}

/// `initialize` メソッドの要求パラメータ
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InitializeParams {
    /// プロトコルバージョン
    pub protocol_version: u32,
    /// クライアント名（例：`nagi-macos`）
    pub client_name: String,
    /// クライアントバージョン
    pub client_version: String,
    /// OS 識別子（例：`macos`、`windows`）
    pub os: String,
    /// ホストが把握している実行環境（任意。省略すると従来どおり。後から `set_environment` で更新できる）
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub capabilities: Option<ClientCapabilities>,
}

/// 入力方式（フロントエンドの入力手段）
#[typeshare]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InputMethod {
    /// 物理キーボード（macOS / Windows など）
    Physical,
    /// タッチ（ソフトウェアキーボード。iOS / Android）
    Touch,
}

/// `initialize` でフロントエンドが申告する実行環境（すべて任意）。OS への問い合わせはコアでは行わず、
/// ホストが報告した値でプロファイルを判定する（mobile-design §3-2）
#[typeshare]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientCapabilities {
    /// 入力方式。省略は `physical` 相当
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub input_method: Option<InputMethod>,
    /// 電源・サーマル・メモリ逼迫・メモリ上限（`set_environment` と同じ項目）
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub environment: Option<SetEnvironmentParams>,
    /// `Some(true)` なら、入力中の候補（サジェスト）に「読みの接頭辞だけを置き換える候補」を多数含めてよい
    /// （`CandidateView.covers` が読み全体より短い候補を選ぶと、その分だけ確定して残りは入力中のまま続く
    /// ことにフロントが対応している。iOS の候補バー）。省略・`false` は従来どおりの少数の候補
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub partial_suggestions: Option<bool>,
    /// `Some(true)` なら、応答の `mode` に `katakana` / `hankaku_katakana` / `zenkaku_alnum` /
    /// `hankaku_alnum` が現れてもよい（フロントがそれらの入力モードを解釈できる）。省略・`false` の
    /// クライアントには、かな系は `hiragana`、英数系は `alphanumeric` に読み替えて返す
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub extended_input_modes: Option<bool>,
}

/// サーバーの機能
#[typeshare]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerCapabilities {
    /// 再変換に対応しているか
    pub reconvert: bool,
    /// ライブ変換に対応しているか
    pub live_conversion: bool,
    /// スタイル変換に対応しているか
    pub style_conversion: bool,
    /// 抑制語（`suppress_candidate` / `unsuppress_candidate` / `list_suppressed`）に対応しているか。
    /// 古いサーバーは省略する（省略は非対応と同じ）
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub suppression: Option<bool>,
    /// 曖昧入力の採用状況（`get_fuzzy_stats`）に対応しているか。古いサーバーは省略する
    /// （省略は非対応と同じ）
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub fuzzy_stats: Option<bool>,
    /// 確定後の遡及再評価（`retro_review` 通知・`accept_retro_review`）に対応しているか。
    /// 古いサーバーは省略する（省略は非対応と同じ）。実際に通知が来るかは設定
    /// `input.fuzzy.retro_review` による
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub retro_review: Option<bool>,
    /// キー割当の取得・検証（`get_keymap` / `validate_keymap`）に対応しているか。古いサーバーは
    /// 省略する（省略は非対応と同じ）
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub keymap: Option<bool>,
}

/// `initialize` メソッドの応答
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InitializeResult {
    /// サーバーが対応するプロトコルバージョン
    pub protocol_version: u32,
    /// サーバー名（例：`nagi-engine`）
    pub server_name: String,
    /// サーバーバージョン
    pub server_version: String,
    /// 自動選択されたプロファイル（`minimal`、`light`、`balanced`、`quality` など）
    pub profile: String,
    /// 初期入力モード
    pub mode: InputMode,
    /// サーバーの機能
    pub capabilities: ServerCapabilities,
}

/// 通知レベル
#[typeshare]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotifyLevel {
    /// 情報
    Info,
    /// 警告
    Warning,
    /// エラー
    Error,
}

/// 通知パラメータ
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotifyParams {
    /// 通知レベル
    pub level: NotifyLevel,
    /// メッセージ
    pub message: String,
    /// エラーコード（オプション）
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub code: Option<String>,
}

/// `process_key` メソッドの要求パラメータ
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessKeyParams {
    /// セッション ID
    pub session_id: String,
    /// XKB keysym（数値）
    pub keysym: u32,
    /// OS キーコード
    pub keycode: u32,
    /// 生成されたテキスト
    pub text: String,
    /// 修飾キーの状態
    pub modifiers: Modifiers,
    /// キーの種別
    pub kind: KeyKind,
}

impl ProcessKeyParams {
    /// KeyEvent を構成する
    pub fn key_event(&self) -> KeyEvent {
        KeyEvent {
            keysym: self.keysym,
            keycode: self.keycode,
            text: self.text.clone(),
            modifiers: self.modifiers,
            kind: self.kind,
        }
    }
}

/// `process_key` / `focus_out` / `select_candidate` / `reconvert` / `restore_session` / `reset` の共通応答（描画差分）
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ProcessKeyResult {
    /// キーが消費されたか（IME が処理を行ったか）
    pub consumed: bool,

    /// 確定すべき文字列。None なら確定なし
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub commit: Option<String>,

    /// 更新されたプリエディット。None なら変化なし
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub preedit: Option<PreeditView>,

    /// 更新された候補。None なら変化なし
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub candidates: Option<CandidatesView>,

    /// 入力モードが変わった場合の新しいモード。None なら変化なし
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub mode: Option<InputMode>,

    /// 確定取消（Ctrl+Backspace）が成功した場合、フロントがホストアプリのテキストから
    /// 削除すべき直前の確定文字列の長さ（UTF-16 コード単位）。挿入ではなく削除なので
    /// `commit` とは意味が異なる（両方が同時に Some になることは無い）
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub delete_before: Option<u32>,

    /// 確定済みテキストの再変換の要求（未入力でのかなキー・変換キー等。キーマップの `Reconvert`）。
    /// `Some(true)` なら、フロントは選択中のテキストがあれば `reconvert` で再変換する
    /// （選択が無い・取得できない場合は何もしない）。選択の取得はフロントの仕事なのでコアは要求だけを返す
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub reconvert_selection: Option<bool>,

    /// リビジョン番号（古い非同期通知を破棄するため）
    pub revision: u32,
}

impl ProcessKeyResult {
    /// キーが消費されなかった（素通し）場合の簡易コンストラクタ
    pub fn passthrough(revision: u32) -> Self {
        Self {
            consumed: false,
            revision,
            ..Default::default()
        }
    }
}

/// セッションを指定するパラメータ（`focus_in` / `focus_out` / `reset`）
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionParams {
    /// セッション ID
    pub session_id: String,
}

/// Surrounding Text（周囲のテキスト）
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SurroundingText {
    /// テキスト内容
    pub text: String,
    /// カーソル位置（UTF-16 コード単位）
    pub cursor: u32,
}

/// `set_context` 通知のパラメータ（応答なし）
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetContextParams {
    /// セッション ID
    pub session_id: String,
    /// Surrounding Text（オプション）
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub surrounding_text: Option<SurroundingText>,
    /// アプリケーション ID（オプション）
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub app_id: Option<String>,
    /// Secure Input 有効か（オプション、学習・ログを停止するため）
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub secure_input: Option<bool>,
}

/// `select_candidate` メソッドのパラメータ
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelectCandidateParams {
    /// セッション ID
    pub session_id: String,
    /// 選択する候補のインデックス
    pub index: u32,
}

/// `reconvert` メソッドのパラメータ（確定済みテキストの再変換）
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconvertParams {
    /// セッション ID
    pub session_id: String,
    /// 再変換対象のテキスト
    pub text: String,
}

/// エンジン再起動時の復元セグメント
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestoreSegment {
    /// ひらがな読み
    pub reading: String,
    /// 表示文字列
    pub surface: String,
    /// セグメント種別
    pub kind: SegmentKind,
}

/// `restore_session` メソッドのパラメータ（エンジン再起動後の状態復元）
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestoreSessionParams {
    /// セッション ID
    pub session_id: String,
    /// 復元するセグメント列
    pub segments: Vec<RestoreSegment>,
    /// カーソル位置（segments 連結 reading 上の Unicode スカラー単位での位置）
    pub cursor: u32,
    /// Converting の注目文節インデックス（オプション）
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub focus: Option<u32>,
    /// 復元時に Converting 状態か
    pub converting: bool,
}

/// 設定読み込みエラー
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigError {
    /// エラー行番号
    pub line: u32,
    /// エラーメッセージ
    pub message: String,
}

/// `reload_config` メソッドの応答
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReloadConfigResult {
    /// 読み込み成功したか
    pub ok: bool,
    /// 発生したエラーのリスト
    pub errors: Vec<ConfigError>,
}

/// 空の結果（`ping` / `shutdown` / `focus_in`）
#[typeshare]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmptyResult {}

/// `update_preedit` 通知のパラメータ（C→F、ライブ変換結果など）
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdatePreeditParams {
    /// セッション ID
    pub session_id: String,
    /// リビジョン番号（古い通知は捨てる）
    pub revision: u32,
    /// 新しいプリエディット
    pub preedit: PreeditView,
}

/// `update_candidates` 通知のパラメータ（C→F、ライブ変換結果など）
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateCandidatesParams {
    /// セッション ID
    pub session_id: String,
    /// リビジョン番号（古い通知は捨てる）
    pub revision: u32,
    /// 新しい候補
    pub candidates: CandidatesView,
}

/// サーマル状態（OS が報告するもの）
#[typeshare]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThermalState {
    /// 通常
    Nominal,
    /// やや高い
    Fair,
    /// 高い
    Serious,
    /// 危険
    Critical,
}

/// メモリ逼迫の状態（OS が報告するもの）
#[typeshare]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryPressureState {
    /// 通常
    Normal,
    /// 警告
    Warning,
    /// 危険
    Critical,
}

/// `set_environment` 通知のパラメータ（応答なし）。実行環境の状態を報告し、コアはこれに応じて
/// 環境プロファイルを自動で切り替える（設計書 §4.7）。省略した項目は「前回の値を維持」
#[typeshare]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetEnvironmentParams {
    /// バッテリー駆動か
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub on_battery: Option<bool>,
    /// OS の低電力モードか
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub low_power_mode: Option<bool>,
    /// サーマル状態
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub thermal: Option<ThermalState>,
    /// メモリ逼迫
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub memory_pressure: Option<MemoryPressureState>,
    /// このプロセスが OS から課されているメモリ上限（MB。iOS 拡張の `phys_footprint + 残り` など）。
    /// 上限が小さいと軽いプロファイルに制限し、LLM に必要な量（150MB）未満なら LLM を解放する
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub memory_budget_mb: Option<u32>,
    /// 現在のローカル時刻の UTC からのずれ（分。夏時間を含む今の値。例: 日本 540）。
    /// 日付・時刻の候補（「きょう」「いま」）に使う。`convert.time_zone` が固定されていればそちらが優先
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub utc_offset_minutes: Option<i32>,
}

/// `get_status` の結果: メニューなどで「今どういう状態か・なぜか」を表示するための情報
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusResult {
    /// 現在の環境プロファイル（`quality` / `balanced` / `light` / `minimal`）
    pub profile: String,
    /// そのプロファイルになった理由（日本語）
    pub profile_reason: String,
    /// 変換バックエンド名（診断用）
    pub backend: String,
    /// LLM を使っているか
    pub llm: bool,
    /// 学習が有効か（secure input 中などで一時停止していても、設定として有効なら true）
    pub learning: bool,
    /// 学習データの件数
    pub learned_entries: u32,
    /// ユーザー辞書の語数
    pub user_dict_entries: u32,
    /// 設定ファイルのパス（未解決なら None）
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub config_path: Option<String>,
    /// 直近の設定読み込みに失敗して旧設定で動いているか
    pub config_error: bool,
}

// ---- タッチ入力（モバイル。`insert_reading` / `perform_action`） ----

/// 12 キーのキー（行）。レイアウトの描画はフロント、各キーの文字（タップ・フリック）の対応はコアが持つ
#[typeshare]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KanaKey {
    /// あ行（あ い う え お）
    A,
    /// か行
    Ka,
    /// さ行
    Sa,
    /// た行
    Ta,
    /// な行
    Na,
    /// は行
    Ha,
    /// ま行
    Ma,
    /// や行（や （ ゆ ） よ）
    Ya,
    /// ら行
    Ra,
    /// わ行（わ を ん ー 〜）
    Wa,
    /// 句読点（、 。 ？ ！ …）
    Punct,
}

/// 12 キーの操作
#[typeshare]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyGesture {
    /// タップ（行の先頭の文字。連続してもトグルしない。フリック入力用）
    Tap,
    /// トグル入力のタップ（連続して同じキーを押すと、直前の文字を同じ行の次の文字に置き換える）
    Toggle,
    /// 左フリック
    FlickLeft,
    /// 上フリック
    FlickUp,
    /// 右フリック
    FlickRight,
    /// 下フリック
    FlickDown,
}

/// `insert_reading` の入力
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "content", rename_all = "snake_case")]
pub enum ReadingInput {
    /// 読み（かな・記号）をそのまま挿入する
    Text(String),
    /// 12 キー: キーと操作（タップ・トグル・フリック）から、挿入する文字をコアが決める
    Key12 {
        /// キー（行）
        key: KanaKey,
        /// 操作
        gesture: KeyGesture,
    },
    /// 直前の文字の濁点・半濁点・小書きを循環させる（「゛゜小」キー。か→が、は→ば→ぱ→は、つ→っ→づ→つ）
    Variant,
}

/// `insert_reading` メソッドの要求パラメータ。応答は `process_key` と同じ [`ProcessKeyResult`]
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InsertReadingParams {
    /// セッション ID
    pub session_id: String,
    /// 入力
    pub input: ReadingInput,
}

/// キー内のタッチ位置。押されたキーの矩形内の相対位置（左上が (0, 0)、右下が (1, 1)。
/// 座標系に依存しないので、フロントはキーのローカル座標を幅・高さで割って送る）。
/// 曖昧入力（`input.fuzzy.use_touch_coords`）が、隣のキーとの境界に近い打鍵ほど打ち間違いとして
/// 補正しやすくするのに使う。preedit の間だけメモリに持ち、確定・破棄・フォーカス喪失で消す（ログに出さない）
#[typeshare]
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TouchPoint {
    /// 横の相対位置（0..1）
    pub x: f64,
    /// 縦の相対位置（0..1）
    pub y: f64,
}

/// フリックの詳細（12 キーのかな入力）。方向が閾値に近いときに、隣の方向を低コストで候補にする
#[typeshare]
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FlickDetail {
    /// フリックの角度（度。右 = 0、上 = 90、左 = 180、下 = 270 または -90。反時計回り）
    pub angle_deg: f64,
    /// 指を動かした距離（キー幅を 1 とする）
    pub distance: f64,
}

/// `insert_reading` メソッドの要求パラメータ（座標つき）。[`InsertReadingParams`] に任意項目を足した上位互換で、
/// 項目を省略すれば `InsertReadingParams` と同じ。サーバーは `insert_reading` をこの型で受ける
/// （既存のフロントが `InsertReadingParams` のまま送っても動く）
#[typeshare]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InsertReadingTouchParams {
    /// セッション ID
    pub session_id: String,
    /// 入力
    pub input: ReadingInput,
    /// `input` が QWERTY の 1 文字（`ReadingInput::Text`）のときの、キー内のタッチ位置
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub touch: Option<TouchPoint>,
    /// `input` が 12 キーのフリック（`ReadingInput::Key12`）のときの、角度と距離
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub flick: Option<FlickDetail>,
}

/// キー矩形 1 つ（`set_layout_geometry`）
#[typeshare]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutKey {
    /// フロントのキー ID（識別用。補正には使わない）
    pub id: String,
    /// キーで入力される文字（QWERTY の英字キーは `"q"` など 1 文字。大文字表示でも構わない）。
    /// 英字以外のキー（Shift・空白・数字など）は無視される
    pub label: String,
    /// 左端
    pub x: f64,
    /// 上端
    pub y: f64,
    /// 幅
    pub w: f64,
    /// 高さ
    pub h: f64,
}

/// `set_layout_geometry` メソッドの要求パラメータ。応答は [`EmptyResult`]。
///
/// キーボードのキー矩形を渡すと、曖昧入力のキー近接（どのキーが隣か）を、内蔵の QWERTY ではなく
/// このレイアウトから導出する（QWERTY 以外・カスタム配列でも使える）。座標系はキーボード view の
/// ローカル座標（左上が原点、`width` × `height`）で、`keys` も同じ座標系。単位は問わない
/// （正規化座標 0..1 でもよい）。受け取るまでは内蔵の QWERTY を使う。英字キーが 10 個未満の
/// レイアウト（12 キーのかななど）は無視される
#[typeshare]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetLayoutGeometryParams {
    /// 対象セッション。省略するとすべてのセッションの既定にする
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub session_id: Option<String>,
    /// レイアウトの識別子（同じ識別子・内容なら再計算しない）
    pub layout_id: String,
    /// モード（例：`qwerty`、`kana12`。診断用）
    pub mode: String,
    /// キー矩形
    pub keys: Vec<LayoutKey>,
    /// キーボード view の幅
    pub width: f64,
    /// キーボード view の高さ
    pub height: f64,
}

impl SetLayoutGeometryParams {
    /// 曖昧入力に使えるキー（ラベルが 1 文字の英字）を、小文字の文字とともに返す
    pub fn letter_keys(&self) -> impl Iterator<Item = (char, &LayoutKey)> {
        self.keys.iter().filter_map(|k| {
            let mut it = k.label.chars();
            let c = it.next()?.to_ascii_lowercase();
            (it.next().is_none() && c.is_ascii_lowercase()).then_some((c, k))
        })
    }

    /// 曖昧入力のキー配置として使えるか（英字キーが 10 個以上）
    pub fn is_usable_for_fuzzy(&self) -> bool {
        self.letter_keys().count() >= 10
    }

    /// レイアウトのフリック割り当て（`id = "flick:<dir>:<letter>"`、`label` = フリックで出る 1 文字の
    /// 非英字）から、`フリックで出る文字 → 本来打つつもりだった英字（小文字）` の対応を作る。
    /// 同じ文字が複数の英字に割り当てられていれば曖昧なので除く。`flick:*` が無ければ空
    pub fn flick_letter_map(&self) -> std::collections::HashMap<char, char> {
        use std::collections::hash_map::Entry;
        let mut map = std::collections::HashMap::new();
        let mut ambiguous = std::collections::HashSet::new();
        for k in &self.keys {
            let Some(rest) = k.id.strip_prefix("flick:") else {
                continue;
            };
            let mut letter = rest.rsplit(':').next().unwrap_or("").chars();
            let (Some(l), None) = (letter.next(), letter.next()) else {
                continue;
            };
            let mut label = k.label.chars();
            let (Some(out), None) = (label.next(), label.next()) else {
                continue;
            };
            if !l.is_ascii_alphabetic() || out.is_ascii_alphabetic() {
                continue;
            }
            match map.entry(out) {
                Entry::Vacant(e) => {
                    e.insert(l.to_ascii_lowercase());
                }
                Entry::Occupied(e) => {
                    if *e.get() != l.to_ascii_lowercase() {
                        ambiguous.insert(out);
                    }
                }
            }
        }
        map.retain(|c, _| !ambiguous.contains(c));
        map
    }
}

/// グライド入力の軌跡の点 1 つ。座標は `set_layout_geometry` の `keys` と同じ座標系
/// （キーボード view のローカル座標。左上が原点、単位は問わない）
#[typeshare]
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GlidePoint {
    /// 横
    pub x: f64,
    /// 縦
    pub y: f64,
    /// 時刻（ミリ秒。ストローク内で単調増加。原点は任意。現状の認識では使わない）
    pub t: f64,
}

/// `glide_input` メソッドの要求パラメータ。応答は `process_key` と同じ [`ProcessKeyResult`]。
///
/// 1 ストローク（指を置いてから離すまで）= 1 語。`set_layout_geometry` で QWERTY のキー矩形が
/// 渡されていて、`input.glide` が有効なときだけ認識する（それ以外・認識できない軌跡は
/// `consumed = false` で何も変えない）。認識できたら、入力中だった文字列は確定し、
/// 認識した読み（最有力）を入力中（Composing）に入れて、読みの候補を変換した表記を
/// 出所 `Glide` の候補として返す（`CandidateView.reading` に読みが入る）。
/// 座標系・点数・時刻の使い方は `docs/glide-input.md`
#[typeshare]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GlideInputParams {
    /// セッション ID
    pub session_id: String,
    /// 軌跡（時刻順。2000 点まで。超えた分は等間隔に間引く）
    pub points: Vec<GlidePoint>,
    /// 軌跡を取ったレイアウトの識別子（`set_layout_geometry` の `layout_id`）。渡した場合、
    /// コアが保持している配置の識別子と違えば（レイアウトの切替直後の古い軌跡）認識しない
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub layout_id: Option<String>,
}

/// 左右の方向
#[typeshare]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TouchDirection {
    /// 左
    Left,
    /// 右
    Right,
}

/// `perform_action` で実行する操作（タッチ UI のボタンやジェスチャーに対応する）
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "content", rename_all = "snake_case")]
pub enum TouchAction {
    /// 空白キー: 入力中は変換、変換中は次の候補。未入力なら消費しない（フロントが空白を入れる）
    Space,
    /// 改行（確定）キー: 入力中・変換中は確定。未入力なら消費しない（フロントが改行を入れる）
    Enter,
    /// 変換を開始する
    StartConvert,
    /// 予測変換
    Predict,
    /// 次の候補
    NextCandidate,
    /// 前の候補
    PrevCandidate,
    /// 確定
    Commit,
    /// 変換中: 先頭から注目文節（複数文節の選択中は選択範囲の末尾）までを確定し、残りの文節は
    /// 変換中のまま続ける（注目は残りの先頭へ）。注目文節が最後の文節なら `Commit` と同じ。
    /// 入力中（変換前）は `Commit` と同じ
    CommitFocused,
    /// 取消
    Cancel,
    /// 1 文字削除（未入力なら消費しない）
    Backspace,
    /// カーソル直後を削除
    DeleteForward,
    /// 入力中のカーソル移動
    MoveCursor(TouchDirection),
    /// カーソルを先頭へ
    MoveCursorHome,
    /// カーソルを末尾へ
    MoveCursorEnd,
    /// 注目文節の移動
    MoveFocus(TouchDirection),
    /// 文節の区切りの伸縮
    ResizeSegment(TouchDirection),
    /// 複数文節の選択
    ExtendSelection(TouchDirection),
    /// 注目文節の学習を削除
    DeleteLearning,
    /// カタカナに変換
    ToKatakana,
    /// ひらがなに変換
    ToHiragana,
    /// 半角化
    ToHankaku,
    /// 選択範囲（注目文節〜選択末尾）のみ再変換
    ConvertSelection,
    /// スタイル変換をプリセット ID で実行（`[[style.actions]]` の `id`）
    StyleAction(String),
    /// 入力モードのトグル
    ToggleMode,
    /// 入力モードを設定
    SetMode(InputMode),
    /// 直前の確定の取消
    UndoCommit,
}

/// `perform_action` メソッドの要求パラメータ。応答は `process_key` と同じ [`ProcessKeyResult`]
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PerformActionParams {
    /// セッション ID
    pub session_id: String,
    /// 操作
    pub action: TouchAction,
}

// ---- 12 キーの文字表（`get_key_table`） ----

/// 12 キーのうち 1 つのキー（行）の文字表。入力される文字の決定はコア（`insert_reading`）が行うので、
/// フロントはこれを押下ポップアップの表示などにだけ使う
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyTableEntry {
    /// キー（行）
    pub key: KanaKey,
    /// タップ（中央）で入る文字
    pub center: String,
    /// 左フリックで入る文字
    pub left: String,
    /// 上フリックで入る文字
    pub up: String,
    /// 右フリックで入る文字
    pub right: String,
    /// 下フリックで入る文字
    pub down: String,
    /// トグル入力で連続して押したときの文字の循環（先頭から順に進み、末尾の次は先頭に戻る）
    pub toggle: Vec<String>,
}

/// `get_key_table` メソッドの応答
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyTableResult {
    /// 各キーの文字表（レイアウト順）
    pub keys: Vec<KeyTableEntry>,
    /// 「゛゜小」キーの循環（`variant`）。各要素が 1 つの循環で、末尾の次は先頭に戻る
    /// （例：`["は", "ば", "ぱ"]`）。循環に含まれない文字は変化しない
    pub variants: Vec<Vec<String>>,
}

// ---- 他の IME のユーザー辞書の取り込み（`import_user_dict`） ----

/// 取り込む辞書の形式（`import_user_dict` のヒント・結果）
#[typeshare]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UserDictFormat {
    /// Mozc / Google 日本語入力の TSV
    Mozc,
    /// Microsoft IME のテキスト
    MsIme,
    /// ATOK のテキスト
    Atok,
    /// macOS 標準のユーザ辞書（XML plist）
    MacPlist,
    /// `読み<TAB>単語` の 2 列テキスト
    TwoColumn,
}

/// `import_user_dict` メソッドの要求パラメータ
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportUserDictParams {
    /// ファイルの中身（バイト列そのものを base64 で。文字コードの判定はコアが行う）
    pub data_base64: String,
    /// 形式のヒント。省略するとファイルの先頭の行と構造から自動判定する
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<UserDictFormat>,
}

/// 取り込みをスキップした理由ごとの件数
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportSkipReason {
    /// 理由の識別子（`missing_columns` / `invalid_reading` / `empty_surface` /
    /// `duplicate_in_file` / `duplicate_existing`）
    pub reason: String,
    /// 表示用の説明（日本語）
    pub message: String,
    /// 件数
    pub count: u32,
    /// 最初に見つかった行番号（plist では辞書の通し番号）
    pub first_line: u32,
}

/// `suppress_candidate` / `unsuppress_candidate` メソッドの要求パラメータ
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuppressCandidateParams {
    /// 読み（ひらがな。カタカナは変換して扱う）
    pub reading: String,
    /// 候補に出さない表記
    pub surface: String,
}

/// 抑制語 1 件
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuppressedItem {
    /// 読み（ひらがな）
    pub reading: String,
    /// 表記
    pub surface: String,
}

/// `list_suppressed` メソッドの応答
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListSuppressedResult {
    /// 登録されている抑制語（読み・表記の順）
    pub items: Vec<SuppressedItem>,
}

/// 曖昧入力の「もしかして」候補の採用状況（補正の種類ごと）
#[typeshare]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FuzzyStatsItem {
    /// 補正の種類（`voicing` / `substitute` / `transpose` / `insert` / `delete` / `mixed`）
    pub kind: String,
    /// 候補として提示された回数
    pub shown: u32,
    /// 選ばれて確定された回数
    pub adopted: u32,
    /// 今の出やすさの倍率（1.0 未満は出やすく、1.0 超は出にくい。データ不足・個人化オフは 1.0）
    pub margin_scale: f64,
}

/// `get_fuzzy_stats` メソッドの応答
#[typeshare]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GetFuzzyStatsResult {
    /// 種類ごとの採用状況（記録のある種類だけ。種類の名前順）
    pub items: Vec<FuzzyStatsItem>,
}

/// 確定後の遡及再評価の修正候補 1 件
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetroReviewCandidate {
    /// 補正後の読み（ひらがな）
    pub reading: String,
    /// 補正後の表記（直前に確定した文字列と置き換える文字列）
    pub surface: String,
}

/// `retro_review` 通知のパラメータ（C→F）: 直前に確定した文節が打ち間違いだった可能性の修正候補。
/// 確定済みの文字列の置換はフロントが行う（`accept_retro_review` が置換する文字列を返す）。
/// 確定の取り消し・カーソル移動・次の確定・フォーカス喪失などで候補は無効になる
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetroReviewParams {
    /// セッション ID
    pub session_id: String,
    /// リビジョン番号（古い通知は捨てる）
    pub revision: u32,
    /// 直前に確定した文字列（置換される側）
    pub original_surface: String,
    /// 置換される文字列の長さ（UTF-16 コード単位）
    pub replace_len_utf16: u32,
    /// 修正候補（良い順）
    pub candidates: Vec<RetroReviewCandidate>,
}

/// `accept_retro_review` メソッドのパラメータ
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AcceptRetroReviewParams {
    /// セッション ID
    pub session_id: String,
    /// 採用する候補のインデックス（直近の `retro_review` 通知の `candidates` の位置）
    pub index: u32,
}

/// `accept_retro_review` メソッドの応答
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AcceptRetroReviewResult {
    /// 直前の確定文字列のうち、置き換える長さ（UTF-16 コード単位。カーソルの手前から数える）
    pub replace_len_utf16: u32,
    /// 置き換える文字列。空なら有効な候補が無いので何もしない（すでに無効になった・範囲外）
    pub text: String,
}

/// `import_user_dict` メソッドの応答
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportUserDictResult {
    /// 判定（または指定）された形式
    pub format: UserDictFormat,
    /// 読み取った項目の総数
    pub total: u32,
    /// 取り込んだ件数
    pub imported: u32,
    /// スキップした件数
    pub skipped: u32,
    /// スキップの理由ごとの内訳
    pub skipped_reasons: Vec<ImportSkipReason>,
}

// ---- キー割当（`get_keymap` / `validate_keymap`） ----

/// キー割当の文脈
#[typeshare]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeymapContext {
    /// 全文脈・全入力モードで有効（モード切替キーなど）
    Common,
    /// 未入力（Direct）
    Direct,
    /// ローマ字入力中（Composing）。`[keymap.composing]` で上書きできる
    Composing,
    /// 変換中（Converting。候補選択・範囲選択を含む）。`[keymap.converting]` で上書きできる
    Converting,
}

/// キー割当の出所
#[typeshare]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeymapSource {
    /// 内蔵の既定の割当
    Default,
    /// 選択中のプリセットの割当
    Preset,
    /// 利用者の `[keymap.*]` の上書き
    User,
}

/// 有効なキー割当 1 件
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeymapBinding {
    /// 文脈
    pub context: KeymapContext,
    /// キー仕様文字列（`Ctrl+Shift+Right` 形式。`[keymap.*]` にそのまま書ける）
    pub key: String,
    /// Action 名（`[keymap.*]` の値と同じ書式。`SetMode:Alphanumeric` のように上書きできないものも含む）
    pub action: String,
    /// 出所
    pub source: KeymapSource,
    /// `common` のうち、どの入力モードで有効か（`kana` = かな系のみ、`passthrough` = 英数系のみ）。
    /// 省略はすべてのモード
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub when_mode: Option<String>,
}

/// 同梱のキーマッププリセット
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeymapPresetInfo {
    /// `keymap.preset` に書く名前
    pub name: String,
    /// 表示名（日本語）
    pub label: String,
    /// 説明（日本語）
    pub description: String,
}

/// 割り当てられる Action
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeymapActionInfo {
    /// Action 名（`[keymap.*]` の値）
    pub name: String,
    /// 表示名（日本語）
    pub label: String,
    /// 割り当てられる文脈（`composing` / `converting`）
    pub contexts: Vec<KeymapContext>,
}

/// `get_keymap` メソッドの要求パラメータ
#[typeshare]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GetKeymapParams {
    /// 一覧を作るプリセット。省略すると現在の設定（`keymap.preset`）。指定すると、そのプリセットに
    /// 切り替えたときの一覧（現在の利用者の上書きは常にプリセットに優先して残る）
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub preset: Option<String>,
}

/// `get_keymap` メソッドの応答
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GetKeymapResult {
    /// 一覧の対象のプリセット名（正規の名前。未知の名前を指定した場合は `standard`）
    pub preset: String,
    /// 同梱のプリセット
    pub presets: Vec<KeymapPresetInfo>,
    /// 割り当てられる Action の一覧
    pub actions: Vec<KeymapActionInfo>,
    /// 有効な割当（文脈別。同じ文脈・同じキーは出所の優先が高い 1 件だけ）。印字可能な文字キー
    /// （文字入力）と、数字による候補選択以外の文字入力は含まない
    pub bindings: Vec<KeymapBinding>,
}

/// キー割当の検証結果の種別
#[typeshare]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeymapIssueKind {
    /// TOML の構文・形式の誤り（その行は無視される）
    Syntax,
    /// 解釈できないキー（その行は無視される）
    InvalidKey,
    /// 解釈できない Action（その行は無視される）
    InvalidAction,
    /// 未知のプリセット名（標準が使われる）
    UnknownPreset,
    /// 同じ文脈で同じキーを 2 回以上割り当てている（後のものが有効）
    DuplicateBinding,
    /// 重要なキー（Enter / Esc / Space / 矢印 / Backspace）の割当を変えている
    OverridesEssentialKey,
    /// 文字入力のキー（修飾なしの印字文字・候補選択の数字）を奪う
    ShadowsTextInput,
    /// OS が先に処理するキー（Alt+F4・Win/Cmd 系など）なので届かないことがある
    OsReserved,
}

/// キー割当の検証で見つかった問題 1 件。`errors` は無視される行、`warnings` は有効だが注意が要るもの
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeymapIssue {
    /// 種別
    pub kind: KeymapIssueKind,
    /// 断片内の行番号（1 始まり。特定できなければ 0）
    pub line: u32,
    /// 文脈（キー・Action に関する問題のとき）
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub context: Option<KeymapContext>,
    /// キー仕様文字列（書かれたまま）
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub key: Option<String>,
    /// 日本語の説明
    pub message: String,
}

/// `validate_keymap` メソッドの要求パラメータ
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidateKeymapParams {
    /// `[keymap.composing]` / `[keymap.converting]`（と任意で `[keymap]` の `preset`）だけを含む
    /// TOML の断片
    pub toml: String,
}

/// `validate_keymap` メソッドの応答
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidateKeymapResult {
    /// 無視される行（構文・キー・Action の誤り）
    pub errors: Vec<KeymapIssue>,
    /// 有効だが注意が要るもの（二重割当・重要キーの上書き・文字入力との衝突・OS 予約キー）。
    /// 拒否ではなく確認のための情報
    pub warnings: Vec<KeymapIssue>,
}

// ---- キー割当の編集（`set_keymap` / `reset_keymap` / `export_keymap` / `import_keymap`） ----

/// `set_keymap` メソッドの要求パラメータ
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetKeymapParams {
    /// 文脈。上書きできるのは `composing` / `converting` だけ（`common` / `direct` は `INVALID_PARAMS`）
    pub context: KeymapContext,
    /// キー仕様文字列（`Ctrl+Shift+Right` 形式）
    pub key: String,
    /// 割り当てる Action 名。省略（`null`）するとそのキーの利用者の上書きを解除する
    /// （既定・プリセットの割当があればそれに戻る）
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub action: Option<String>,
}

/// `replace_keymap` メソッドの要求パラメータ（キーの付け替え。`config.toml` への書き込みは 1 回で、
/// 途中の状態は作らない）
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplaceKeymapParams {
    /// 文脈。上書きできるのは `composing` / `converting` だけ
    pub context: KeymapContext,
    /// 置き換える（元の）キー
    pub old_key: String,
    /// 新しいキー。検証（二重割当・重要キー・OS 予約キーなど）はこのキーに対して行い、警告は応答に入る
    pub new_key: String,
    /// 新しいキーに割り当てる Action 名
    pub action: String,
    /// `true` なら元のキーを `NoOp`（何もしない）で上書きして無効にする（既定・プリセット由来のキー）。
    /// `false` なら元のキーの利用者の上書きを解除する（既定・プリセットの割当があればそれに戻る）
    #[serde(default)]
    pub disable_old: bool,
}

/// `reset_keymap` の範囲
#[typeshare]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeymapResetScope {
    /// 指定した文脈の利用者の上書きをすべて消す
    Context,
    /// すべての文脈の利用者の上書きを消す（`keymap.preset` は変えない）
    All,
}

/// `reset_keymap` メソッドの要求パラメータ
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResetKeymapParams {
    /// 範囲
    pub scope: KeymapResetScope,
    /// `scope = context` のときの文脈（`composing` / `converting`）
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub context: Option<KeymapContext>,
}

/// `import_keymap` メソッドの要求パラメータ
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportKeymapParams {
    /// `[keymap]`（`preset`）・`[keymap.composing]`・`[keymap.converting]` だけを含む TOML の断片。
    /// 解釈できない行（`validate_keymap` の `errors`）が 1 つでもあれば、何も反映せず `INVALID_PARAMS`
    pub toml: String,
    /// `true` なら既存の上書きを残して足す。省略・`false` は既存の上書きをすべて断片の内容に置き換える
    #[serde(default)]
    pub merge: bool,
}

/// キー割当を編集した結果（`set_keymap` / `reset_keymap` / `import_keymap` の応答）
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditKeymapResult {
    /// 保存して設定を読み直した後の一覧（`get_keymap` の既定の応答と同じ）
    pub keymap: GetKeymapResult,
    /// 保存した内容への注意（二重割当・重要キーの上書き・文字入力との衝突・OS 予約キー。保存は済んでいる）
    pub warnings: Vec<KeymapIssue>,
}

/// `export_keymap` メソッドの応答
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportKeymapResult {
    /// 利用者の上書き（`keymap.preset` が標準以外ならそれも）を `[keymap.*]` の TOML 断片にしたもの。
    /// 上書きが無ければ空文字列
    pub toml: String,
}

/// `english_suggest` メソッドの要求パラメータ（英字入力の予測候補・スペル訂正。H-146）。
///
/// 英字のレイアウトで打っている途中の語（カーソル直前の、英字・アポストロフィ・ハイフンの並び）を渡す。
/// 状態は持たない（セッションの preedit とは独立）。語が空なら候補も空
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnglishSuggestParams {
    /// セッション ID（学習の停止の判断に使う。省略可）
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub session_id: Option<String>,
    /// 打っている途中の語（大文字小文字は打ったまま）
    pub word: String,
    /// 返す候補の最大件数（打ったままの語を含む。省略時は 6、最大 20）
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub limit: Option<u32>,
}

/// 英字入力の候補の種類
#[typeshare]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EnglishSuggestionKind {
    /// 打ったままの語
    Typed,
    /// 補完（打った語で始まる語）
    Completion,
    /// 訂正（打ち間違いの直し先）
    Correction,
}

/// 英字入力の候補 1 件
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnglishSuggestion {
    /// 表記（打った語の大文字小文字の形を写したもの）
    pub text: String,
    /// 種類
    pub kind: EnglishSuggestionKind,
}

/// `english_suggest` メソッドの応答
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct EnglishSuggestResult {
    /// 候補（先頭は打ったままの語。語が空なら空）
    pub suggestions: Vec<EnglishSuggestion>,
    /// 自信の高い訂正（自動修正の対象）。適用するかはフロントの設定で決める。無ければ省略
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub autocorrect: Option<String>,
}

/// 英字入力で確定した語の入り方
#[typeshare]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum EnglishCommitSource {
    /// 打ったまま確定した（スペース・句読点・改行で語が終わった）
    #[default]
    Typed,
    /// 候補から選んだ
    Suggestion,
    /// 自動修正を取り消して、打ったままに戻した
    Reverted,
}

/// `english_commit` メソッドの要求パラメータ（英字入力で確定した語の学習）。
///
/// 学習は通常の学習と同じ条件（`learning.enabled`・`[input.english] learn`・停止リストのアプリ・
/// secure input）で止める。パスワード欄では呼ばないこと
#[typeshare]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnglishCommitParams {
    /// セッション ID（学習の停止の判断に使う。省略可）
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub session_id: Option<String>,
    /// 確定した語
    pub word: String,
    /// 入り方（省略時は打ったまま）
    #[serde(default)]
    pub source: EnglishCommitSource,
}

#[cfg(test)]
mod flick_map_tests {
    use super::*;

    fn key(id: &str, label: &str) -> LayoutKey {
        LayoutKey {
            id: id.into(),
            label: label.into(),
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0,
        }
    }

    fn params(extra: &[(&str, &str)]) -> SetLayoutGeometryParams {
        let mut keys: Vec<LayoutKey> = "qwertyuiop"
            .chars()
            .map(|c| key(&c.to_string(), &c.to_string()))
            .collect();
        keys.extend(extra.iter().map(|(i, l)| key(i, l)));
        SetLayoutGeometryParams {
            session_id: None,
            layout_id: "t".into(),
            mode: "qwerty".into(),
            keys,
            width: 10.0,
            height: 1.0,
        }
    }

    #[test]
    fn flick_entries_do_not_disturb_letter_keys() {
        let p = params(&[("flick:up:t", "5"), ("flick:up:q", "!")]);
        assert_eq!(p.letter_keys().count(), 10);
        assert!(p.is_usable_for_fuzzy());
        let m = p.flick_letter_map();
        assert_eq!(m.get(&'5'), Some(&'t'));
        assert_eq!(m.get(&'!'), Some(&'q'));
        assert_eq!(m.len(), 2);
    }

    #[test]
    fn no_flick_entries_is_empty() {
        assert!(params(&[]).flick_letter_map().is_empty());
    }

    #[test]
    fn duplicate_output_on_different_letters_is_dropped() {
        let p = params(&[
            ("flick:up:t", "5"),
            ("flick:up:y", "5"),
            ("flick:down:a", "@"),
            ("flick:up:a", "@"),
        ]);
        let m = p.flick_letter_map();
        assert_eq!(m.get(&'5'), None);
        assert_eq!(m.get(&'@'), Some(&'a'));
    }

    #[test]
    fn malformed_entries_are_ignored() {
        let p = params(&[
            ("flick:up:t", "ab"),
            ("flick:up:y", "x"),
            ("flick:up:1", "3"),
            ("flick:up:", "4"),
        ]);
        assert!(p.flick_letter_map().is_empty());
    }
}
