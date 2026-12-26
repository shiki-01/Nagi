//! JSON-RPC サーバー本体。`handle_line` は 1 行の入力に対する出力行を返す形で、
//! プロセスを起こさずにテストできる。

use crate::app_modes::AppModeObserver;
use crate::learning::LearningObserver;
use crate::runtime::Runtime;
use crate::setup::{Built, Reloadable, engine_config_from, issue_events, load_user_dict};
use crate::style::ConfiguredStyleBackend;
use nagi_dict::{ImportFormat, UserDictionary, import_user_dict};
use nagi_engine::{ConversionBackend, Engine, EngineConfig, StyleBackend};
use nagi_protocol::PROTOCOL_VERSION;
use nagi_protocol::jsonrpc::{
    ErrorObject, Notification, Request, Response, error_code, parse_message,
};
use nagi_protocol::methods::{
    AcceptRetroReviewParams, ConfigError, EmptyResult, FuzzyStatsItem, GetFuzzyStatsResult,
    GetKeymapParams, GlideInputParams, ImportKeymapParams, ImportSkipReason, ImportUserDictParams,
    ImportUserDictResult, InitializeParams, InitializeResult, InsertReadingTouchParams,
    ListSuppressedResult, NotifyParams, PerformActionParams, ProcessKeyParams, ReconvertParams,
    ReloadConfigResult, ReplaceKeymapParams, RestoreSessionParams, SelectCandidateParams,
    ServerCapabilities, SessionParams, SetContextParams, SetEnvironmentParams,
    SetLayoutGeometryParams, SuppressCandidateParams, SuppressedItem, UpdateCandidatesParams,
    UpdatePreeditParams, UserDictFormat, ValidateKeymapParams, method,
};
use nagi_protocol::methods::{
    EditKeymapResult, EnglishCommitParams, EnglishCommitSource, EnglishSuggestParams,
    EnglishSuggestResult, EnglishSuggestion, EnglishSuggestionKind, ExportKeymapResult,
    ResetKeymapParams, SetKeymapParams,
};
use nagi_protocol::settings::{UpdateSettingsParams, UpdateSettingsResult};
use nagi_protocol::view::InputMode;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// 他 IME から取り込んだ語の追記先（ユーザー辞書ディレクトリ内の Mozc TSV）
const IMPORTED_FILE: &str = "imported.tsv";

/// 設定ファイル・ユーザー辞書の変更を確認する最短の間隔
const POLL_INTERVAL: Duration = Duration::from_secs(1);

/// 入力中の候補を作るまでのデバウンス。キー入力が続く間は、最後のキーのあとに 1 回だけ作る
const COMPOSING_CANDIDATES_DELAY: Duration = Duration::from_millis(25);

/// デバウンス用の世代カウンタ。打鍵ごとに進め、遅延後に自分の世代が最新でなければ何もしない（G-51）
#[derive(Debug, Default)]
struct DebounceGen(AtomicU64);

impl DebounceGen {
    /// 新しい世代を採る
    fn bump(&self) -> u64 {
        self.0.fetch_add(1, Ordering::SeqCst) + 1
    }

    fn is_latest(&self, gen_id: u64) -> bool {
        self.0.load(Ordering::SeqCst) == gen_id
    }
}

/// JSON-RPC サーバー
pub struct Server {
    engine: Arc<Mutex<Engine>>,
    composing_gen: Arc<DebounceGen>,
    live_gen: Arc<DebounceGen>,
    retro_gen: Arc<DebounceGen>,
    runtime: Arc<Runtime>,
    reload: Reloadable,
    initial_mode: InputMode,
    /// スタイル変換のバックエンド。`from_built` / `new` では設定に従う実装、テストでは差し替える
    style: Arc<dyn StyleBackend>,
    /// `style` が設定に従う実装のとき、設定の再読み込みで更新するための同じ実体
    style_config: Option<Arc<ConfiguredStyleBackend>>,
    initialized: bool,
    shutdown: bool,
}

type RpcResult = Result<Value, ErrorObject>;

fn to_value(v: impl Serialize) -> RpcResult {
    serde_json::to_value(v).map_err(|_| ErrorObject::new(error_code::INTERNAL_ERROR, "内部エラー"))
}

/// パラメータを型に変換する。serde のエラー文言には入力値が含まれ得るので、分類だけを返す
fn params<T: DeserializeOwned>(req: &Request) -> Result<T, ErrorObject> {
    let value = req.params.clone().unwrap_or(Value::Null);
    serde_json::from_value(value).map_err(|e| {
        ErrorObject::new(
            error_code::INVALID_PARAMS,
            format!("params が不正です（{:?}）", e.classify()),
        )
    })
}

fn keymap_edit_error(e: crate::keymap_tools::EditError) -> ErrorObject {
    let code = if e.invalid {
        error_code::INVALID_PARAMS
    } else {
        error_code::ENGINE_FAILURE
    };
    ErrorObject::new(code, e.message)
}

/// `params` を省略できるメソッド用（省略・`null` は既定値）
fn params_or_default<T: DeserializeOwned + Default>(req: &Request) -> Result<T, ErrorObject> {
    match &req.params {
        None | Some(Value::Null) => Ok(T::default()),
        Some(_) => params(req),
    }
}

impl Server {
    /// 変換バックエンドだけを指定して作る（学習・設定・ユーザー辞書なし。テスト・簡易用）
    pub fn new(backend: Arc<dyn ConversionBackend>, _profile: &str, config: EngineConfig) -> Self {
        let configured = Arc::new(ConfiguredStyleBackend::new(&Default::default()));
        Server {
            initial_mode: config.initial_mode,
            engine: Arc::new(Mutex::new(Engine::new(backend, config))),
            composing_gen: Arc::default(),
            live_gen: Arc::default(),
            retro_gen: Arc::default(),
            runtime: Runtime::detached(false),
            reload: Reloadable::detached(),
            style: configured.clone(),
            style_config: Some(configured),
            initialized: false,
            shutdown: false,
        }
    }

    /// [`crate::setup::build`] の結果から作る（学習・環境プロファイル・設定の再読み込みを含む）
    pub fn from_built(built: Built) -> Self {
        let (config, keymap_events) = engine_config_from(&built.config);
        for e in keymap_events {
            built.runtime.push_event(e);
        }
        let configured = Arc::new(ConfiguredStyleBackend::new(&built.config.style));
        let mut engine = Engine::new(built.pipeline.clone(), config.clone());
        engine.set_commit_observer(Arc::new(LearningObserver::new(built.runtime.clone())));
        // アプリごとの入力モードの記憶（保存済みを戻し、切り替えを保存先へ通知する）
        engine.load_app_modes(built.runtime.app_modes_snapshot());
        engine.set_mode_observer(Arc::new(AppModeObserver::new(built.runtime.clone())));
        Server {
            initial_mode: config.initial_mode,
            engine: Arc::new(Mutex::new(engine)),
            composing_gen: Arc::default(),
            live_gen: Arc::default(),
            retro_gen: Arc::default(),
            runtime: built.runtime,
            reload: built.reload,
            style: configured.clone(),
            style_config: Some(configured),
            initialized: false,
            shutdown: false,
        }
    }

    /// スタイル変換のバックエンドを差し替える（テスト用。設定の再読み込みでは更新されなくなる）
    pub fn with_style_backend(mut self, style: Arc<dyn StyleBackend>) -> Self {
        self.style = style;
        self.style_config = None;
        self
    }

    /// 取り消された進行中スタイル変換について `style_done` 通知を積む
    fn flush_style_cancellations(&self) {
        let cancelled = self.engine_lock().take_style_cancellations();
        for _ in 0..cancelled {
            self.runtime.push_event(crate::runtime::Event {
                level: nagi_protocol::methods::NotifyLevel::Info,
                code: "style_done",
                message: String::new(),
            });
        }
    }

    /// エンジンが積んだスタイル変換の要求を、バックグラウンドのスレッドで実行する。
    /// 開始時に `style_pending` を、完了（成功・失敗・取り消し）時に `style_done` を通知する。
    /// 実行中に取り消された・古い結果は、エンジンが破棄する
    fn dispatch_style_requests(&self) {
        self.flush_style_cancellations();
        while let Some(req) = self.engine_lock().take_style_request() {
            self.runtime.push_event(crate::runtime::Event {
                level: nagi_protocol::methods::NotifyLevel::Info,
                code: "style_pending",
                message: "スタイル変換中…（Esc でキャンセル）".to_string(),
            });
            let engine = self.engine.clone();
            let runtime = self.runtime.clone();
            let style = self.style.clone();
            std::thread::spawn(move || {
                let result = style.transform(&req);
                let outcome = engine
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .apply_style_result(&req.session_id, req.revision, result);
                let Some(outcome) = outcome else { return };
                let r = outcome.result;
                if let Some(preedit) = r.preedit {
                    runtime.push_preedit_update(UpdatePreeditParams {
                        session_id: req.session_id.clone(),
                        revision: r.revision,
                        preedit,
                    });
                }
                if let Some(candidates) = r.candidates {
                    runtime.push_candidates_update(UpdateCandidatesParams {
                        session_id: req.session_id.clone(),
                        revision: r.revision,
                        candidates,
                    });
                }
                runtime.push_event(crate::runtime::Event {
                    level: nagi_protocol::methods::NotifyLevel::Info,
                    code: "style_done",
                    message: String::new(),
                });
                if let Some(message) = outcome.error {
                    runtime.push_event(crate::runtime::Event {
                        level: nagi_protocol::methods::NotifyLevel::Warning,
                        code: "style_error",
                        message,
                    });
                }
            });
        }
    }

    /// 共有状態（診断・テスト用）
    pub fn runtime(&self) -> &Arc<Runtime> {
        &self.runtime
    }

    /// `shutdown` を受けたか
    pub fn should_shutdown(&self) -> bool {
        self.shutdown
    }

    /// 次のリクエストを待たずに配信すべき通知（`notify`・`update_preedit`・`update_candidates`）の行を
    /// 取り出す。`run` の Wake 処理と同じもの。`run` を使わず自前のループを持つ呼び出し側（C ABI の
    /// iOS フロントエンドなど）が、[`Self::set_wake_callback`] で起こされたあとに呼ぶ。
    /// 初期化前は通知を取り出さず、積んだままにする
    pub fn poll_notifications(&mut self) -> Vec<String> {
        if !self.initialized {
            return Vec::new();
        }
        let mut lines = self.notifications();
        lines.extend(self.async_notifications());
        lines
    }

    /// 配信すべき通知が積まれたときに呼ばれるコールバックを設定する。**任意のスレッドから呼ばれる**
    /// ため、コールバックの中で `Server` を触らず、呼び出し側のキューに積み直して
    /// [`Self::poll_notifications`] を呼ぶこと（`run` はチャンネルへの送信で同じことをしている）
    pub fn set_wake_callback(&mut self, wake: Arc<dyn Fn() + Send + Sync>) {
        let for_events = Arc::clone(&wake);
        // Runtime にイベント（設定再読み込み・ライブ変換等）が積まれたら起こす
        self.runtime.set_event_hook(Box::new(move || for_events()));
        // バックエンドの非同期完了（LLM の sync_budget 超過分）が積まれたら起こす
        self.engine_lock().set_backend_waker(wake);
    }

    /// 1 行の入力を処理し、出力する行（0 行以上）を返す。応答のあとに、積まれた `notify` 通知が続く
    pub fn handle_line(&mut self, line: &str) -> Vec<String> {
        let line = line.trim();
        if line.is_empty() {
            return Vec::new();
        }
        self.poll_changes();
        let request = match parse_message(line) {
            Ok(r) => r,
            Err(e) => return vec![Self::encode(&Response::error(None, e))],
        };
        let id = request.id.clone();
        let outcome = self.dispatch(&request);
        let mut lines = match (id, outcome) {
            // 通知には応答しない
            (None, _) => Vec::new(),
            (Some(id), Ok(result)) => {
                let response = Response {
                    jsonrpc: "2.0".to_string(),
                    id: Some(id),
                    result: Some(result),
                    error: None,
                };
                vec![Self::encode(&response)]
            }
            (Some(id), Err(e)) => vec![Self::encode(&Response::error(Some(id), e))],
        };
        // 初期化前は通知を出さない（フロントが受け取れる状態になってから）
        if self.initialized {
            self.flush_style_cancellations();
            lines.extend(self.notifications());
            lines.extend(self.async_notifications());
        }
        lines
    }

    fn encode(response: &Response) -> String {
        serde_json::to_string(response).unwrap_or_else(|_| {
            r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32603,"message":"内部エラー"}}"#
                .to_string()
        })
    }

    /// バックエンドの非同期完了をプリエディット差し替え通知に変換
    fn async_notifications(&mut self) -> Vec<String> {
        use nagi_protocol::methods::UpdatePreeditParams;
        // 初期化前は通知を出さない（完了通知は取り出さずに残す）
        if !self.initialized {
            return Vec::new();
        }
        let done = self.engine_lock().backend_completions();
        if done.is_empty() {
            return Vec::new();
        }
        let encode = |n: Notification| serde_json::to_string(&n).ok();
        let mut lines = Vec::new();
        for (session_id, result) in self.engine_lock().apply_completions(&done) {
            let revision = result.revision;
            if let Some(preedit) = result.preedit {
                let params = UpdatePreeditParams {
                    session_id: session_id.clone(),
                    revision,
                    preedit,
                };
                lines.extend(
                    Notification::new(method::UPDATE_PREEDIT, params)
                        .ok()
                        .and_then(encode),
                );
            }
            if let Some(candidates) = result.candidates {
                let params = UpdateCandidatesParams {
                    session_id,
                    revision,
                    candidates,
                };
                lines.extend(
                    Notification::new(method::UPDATE_CANDIDATES, params)
                        .ok()
                        .and_then(encode),
                );
            }
        }
        lines
    }

    /// 共有状態に積まれた出来事を `notify` 通知の行にする
    fn notifications(&self) -> Vec<String> {
        let mut lines: Vec<String> = self
            .runtime
            .drain_events()
            .into_iter()
            .filter_map(|e| {
                let params = NotifyParams {
                    level: e.level,
                    message: e.message,
                    code: Some(e.code.to_string()),
                };
                Notification::new(method::NOTIFY, params)
                    .ok()
                    .and_then(|n| serde_json::to_string(&n).ok())
            })
            .collect();
        lines.extend(
            self.runtime
                .drain_candidates_updates()
                .into_iter()
                .filter_map(|p| {
                    Notification::new(method::UPDATE_CANDIDATES, p)
                        .ok()
                        .and_then(|n| serde_json::to_string(&n).ok())
                }),
        );
        lines.extend(
            self.runtime
                .drain_preedit_updates()
                .into_iter()
                .filter_map(|p| {
                    Notification::new(method::UPDATE_PREEDIT, p)
                        .ok()
                        .and_then(|n| serde_json::to_string(&n).ok())
                }),
        );
        lines.extend(
            self.runtime
                .drain_retro_reviews()
                .into_iter()
                .filter_map(|p| {
                    Notification::new(method::RETRO_REVIEW, p)
                        .ok()
                        .and_then(|n| serde_json::to_string(&n).ok())
                }),
        );
        lines
    }

    /// 入力中（変換前）の候補を、デバウンス後にバックグラウンドで作り、`update_candidates` で届ける。
    /// 入力のたびに呼ぶ。古いスレッドは、世代が最新でない（または実行時点の入力と読みが一致しない）
    /// なら何もしない（最新の打鍵の分は必ず 1 回走る）
    fn maybe_schedule_composing_candidates(&self, session_id: &str) {
        let Some(reading) = self.engine_lock().composing_candidate_reading(session_id) else {
            return;
        };
        let engine = self.engine.clone();
        let runtime = self.runtime.clone();
        let session_id = session_id.to_string();
        let gens = self.composing_gen.clone();
        let my_gen = gens.bump();
        std::thread::spawn(move || {
            std::thread::sleep(COMPOSING_CANDIDATES_DELAY);
            if !gens.is_latest(my_gen) {
                return;
            }
            let mut guard = engine
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            // ロック待ちの間に新しい打鍵があれば、そちらのスレッドに任せる
            if !gens.is_latest(my_gen) {
                return;
            }
            let result = guard.refresh_composing_candidates(&session_id, &reading);
            drop(guard);
            if let Some(r) = result
                && let Some(candidates) = r.candidates
            {
                runtime.push_candidates_update(UpdateCandidatesParams {
                    session_id,
                    revision: r.revision,
                    candidates,
                });
            }
        });
    }

    /// 確定後の遡及再評価の対象なら（直前の確定のすぐ後に、2 文字以上の読みの入力が始まった）、
    /// デバウンス後にバックグラウンドで修正候補を求め、`retro_review` 通知で届ける。
    /// 対象でなければスレッドを立てない。同じ確定に対する問い合わせはエンジンが 1 回に絞る
    fn maybe_schedule_retro_review(&self, session_id: &str) {
        let Some(reading) = self.engine_lock().retro_review_reading(session_id) else {
            return;
        };
        let engine = self.engine.clone();
        let runtime = self.runtime.clone();
        let session_id = session_id.to_string();
        let gens = self.retro_gen.clone();
        let my_gen = gens.bump();
        std::thread::spawn(move || {
            std::thread::sleep(COMPOSING_CANDIDATES_DELAY);
            if !gens.is_latest(my_gen) {
                return;
            }
            let mut guard = engine
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if !gens.is_latest(my_gen) {
                return;
            }
            let result = guard.retro_review(&session_id, &reading);
            drop(guard);
            if let Some(params) = result {
                runtime.push_retro_review(params);
            }
        });
    }

    /// ライブ変換の対象なら、デバウンス後に `live_convert` を試みるスレッドを立てる。
    /// 世代カウンタで古いスレッドは何もせず終わる（最新の打鍵の分は必ず 1 回走る。
    /// `Engine::live_convert` も実行時点の入力と reading が一致しない限り何もしない）
    fn maybe_schedule_live_conversion(&self, session_id: &str) {
        let tunables = self.runtime.tunables();
        if !tunables.live_conversion_enabled {
            return;
        }
        let Some(reading) = self.engine_lock().composing_reading(session_id) else {
            return;
        };
        if reading.chars().count() < tunables.live_conversion_min_key_length {
            return;
        }
        let engine = self.engine.clone();
        let runtime = self.runtime.clone();
        let session_id = session_id.to_string();
        let delay = std::time::Duration::from_millis(tunables.live_conversion_delay_ms);
        let gens = self.live_gen.clone();
        let my_gen = gens.bump();
        std::thread::spawn(move || {
            std::thread::sleep(delay);
            if !gens.is_latest(my_gen) {
                return;
            }
            let mut guard = engine
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if !gens.is_latest(my_gen) {
                return;
            }
            let result = guard.live_convert(&session_id, &reading);
            drop(guard);
            if let Some(r) = result
                && let Some(preedit) = r.preedit
            {
                runtime.push_preedit_update(UpdatePreeditParams {
                    session_id,
                    revision: r.revision,
                    preedit,
                });
            }
        });
    }

    /// 設定ファイル・ユーザー辞書の変更の確認、プロファイルの時間経過による復帰、学習の定期保存
    fn poll_changes(&mut self) {
        self.runtime.tick();
        self.runtime.flush_learning(false);
        if self.reload.changed(POLL_INTERVAL) {
            self.reload_all();
        }
    }

    /// 設定ファイルとユーザー辞書を読み直す。設定が壊れていれば旧設定のまま（`ok = false`）
    fn reload_all(&mut self) -> ReloadConfigResult {
        let mut errors = Vec::new();
        let mut ok = true;
        if let Some(path) = self.reload.config_path.clone() {
            match nagi_config::load_file(&path) {
                Ok((mut config, issues)) => {
                    if let Some(ms) = self.reload.cli_sync_budget_ms {
                        config.conversion.sync_budget_ms = ms;
                    }
                    let (new_config, keymap_events) = engine_config_from(&config);
                    self.engine_lock().update_config(new_config);
                    for e in keymap_events {
                        self.runtime.push_event(e);
                    }
                    self.runtime.apply_config(&config);
                    if let Some(style) = &self.style_config {
                        style.update(&config.style);
                    }
                    if let Some(reranker) = &self.reload.reranker {
                        reranker.update(&config.rerank);
                    }
                    self.runtime.set_config_state(Some(path.clone()), false);
                    if config.conversion.model != self.reload.applied_model {
                        self.runtime.push_event(crate::runtime::Event {
                            level: nagi_protocol::methods::NotifyLevel::Info,
                            code: "restart_required",
                            message: "conversion.model の変更は次回起動時に反映されます"
                                .to_string(),
                        });
                    }
                    for e in issue_events(Some(&path), &issues) {
                        self.runtime.push_event(e);
                    }
                    errors.extend(issues.iter().map(|i| ConfigError {
                        line: i.line,
                        message: i.message.clone(),
                    }));
                }
                Err(issues) => {
                    ok = false;
                    self.runtime.set_config_state(Some(path.clone()), true);
                    for e in issue_events(Some(&path), &issues) {
                        self.runtime.push_event(e);
                    }
                    errors.extend(issues.iter().map(|i| ConfigError {
                        line: i.line,
                        message: i.message.clone(),
                    }));
                }
            }
        }
        if let (Some(dir), Some(dict)) =
            (self.reload.user_dict_dir.clone(), self.reload.dict.clone())
        {
            let max_entries = self.runtime.tunables().userdict_max_entries;
            let (user, user_events) = load_user_dict(&dir, max_entries);
            self.runtime.set_overlay(dict.make_overlay(&user));
            for e in user_events {
                self.runtime.push_event(e);
            }
        }
        if let (Some(path), Some(pipeline)) = (
            self.reload.misspellings_path.clone(),
            self.reload.pipeline.as_ref().map(|p| p.0.clone()),
        ) {
            let (misspellings, issues) = crate::misspell::Misspellings::load(Some(&path));
            pipeline.set_misspellings(Arc::new(misspellings));
            for e in crate::setup::misspell_events(&issues) {
                self.runtime.push_event(e);
            }
        }
        if let (Some(path), Some(pipeline)) = (
            self.reload.suppressed_path.clone(),
            self.reload.pipeline.as_ref().map(|p| p.0.clone()),
        ) {
            let (suppressions, issues) = crate::suppress::Suppressions::load(&path);
            pipeline.set_suppressions(Arc::new(suppressions));
            for e in crate::setup::suppress_events(&issues) {
                self.runtime.push_event(e);
            }
        }
        self.reload.mark_read();
        ReloadConfigResult { ok, errors }
    }

    /// キー割当を `config.toml` に保存し、既存のホットリロード経路で即座に反映して、新しい一覧を返す
    fn edit_keymap(&mut self, request: crate::keymap_tools::EditRequest) -> RpcResult {
        let warnings =
            crate::keymap_tools::apply_edit(self.reload.config_path.as_deref(), &request)
                .map_err(keymap_edit_error)?;
        self.reload_all();
        let keymap = crate::keymap_tools::keymap_result(self.engine_lock().keymap(), None);
        to_value(EditKeymapResult { keymap, warnings })
    }

    /// ユーザー辞書の管理・学習の統計（`userdict_tools`）。変更したら辞書を読み直して即座に反映する
    fn userdict_rpc(&mut self, req: &Request) -> RpcResult {
        use crate::userdict_tools as tools;
        use nagi_protocol::userdict::names;
        let tool_error = |e: tools::ToolError| match e {
            tools::ToolError::Invalid(m) => ErrorObject::new(error_code::INVALID_PARAMS, m),
            tools::ToolError::Io(m) => ErrorObject::new(error_code::ENGINE_FAILURE, m),
        };
        let dir = self.reload.user_dict_dir.clone();
        if req.method == names::GET_LEARNING_STATS {
            self.runtime.sync_learning_from_disk();
            let status = self.runtime.status();
            let suppressed = self
                .reload
                .pipeline
                .as_ref()
                .map_or(0, |p| p.0.suppressions().len());
            return to_value(tools::learning_stats(
                status.learning,
                status.learned_entries as usize,
                status.user_dict_entries as usize,
                suppressed,
                dir.as_deref().and_then(std::path::Path::parent),
            ));
        }
        if req.method == names::LIST_LEARNED_WORDS {
            let p: nagi_protocol::userdict::ListLearnedWordsParams = params_or_default(req)?;
            self.runtime.sync_learning_from_disk();
            return to_value(tools::list_learned(&self.runtime.learn_rows(), &p));
        }
        if req.method == names::FORGET_LEARNED_WORD {
            let p: nagi_protocol::userdict::ForgetLearnedWordParams = params(req)?;
            if p.reading.is_empty() || p.surface.is_empty() {
                return Err(ErrorObject::new(
                    error_code::INVALID_PARAMS,
                    "reading と surface は必須です",
                ));
            }
            let removed = self.runtime.learn_forget(&p.reading, &p.surface);
            return to_value(nagi_protocol::userdict::ForgetLearnedWordResult { removed });
        }
        let Some(dir) = dir else {
            return Err(ErrorObject::new(
                error_code::ENGINE_FAILURE,
                "ユーザー辞書の保存先がありません",
            ));
        };
        let max = self.runtime.tunables().userdict_max_entries;
        match req.method.as_str() {
            names::LIST_USER_DICT => to_value(tools::list(&dir, &params_or_default(req)?, max)),
            names::EXPORT_USER_DICT => to_value(tools::export(&dir)),
            names::ADD_USER_DICT_ENTRY => {
                let r = tools::add(&dir, &params(req)?, max).map_err(tool_error)?;
                self.reload_all();
                to_value(r)
            }
            names::UPDATE_USER_DICT_ENTRY => {
                tools::update(&dir, &params(req)?).map_err(tool_error)?;
                self.reload_all();
                to_value(EmptyResult {})
            }
            names::REMOVE_USER_DICT_ENTRIES => {
                let r = tools::remove(&dir, &params(req)?).map_err(tool_error)?;
                self.reload_all();
                to_value(r)
            }
            _ => {
                use base64::Engine as _;
                let p: nagi_protocol::userdict::MergeUserDictParams = params(req)?;
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(p.data_base64.trim())
                    .map_err(|_| {
                        ErrorObject::new(error_code::INVALID_PARAMS, "data_base64 が不正です")
                    })?;
                let r = tools::merge(&dir, &bytes, &p, max).map_err(tool_error)?;
                if r.imported > 0 || r.replaced > 0 {
                    self.reload_all();
                }
                to_value(r)
            }
        }
    }

    /// バックアップの書き出し・プレビュー・適用・復元（`backup_tools`）。適用したら全体を読み直して即座に反映する
    fn backup_rpc(&mut self, req: &Request) -> RpcResult {
        use crate::backup_tools as tools;
        use nagi_protocol::backup::{
            ApplyBackupParams, ExportBackupParams, PreviewBackupParams, RestoreBackupParams, names,
        };
        let config_path = self.reload.config_path.clone();
        let user_dict_dir = self.reload.user_dict_dir.clone();
        let suppressed_path = self.reload.suppressed_path.clone();
        let user_dir = user_dict_dir
            .as_deref()
            .and_then(std::path::Path::parent)
            .or_else(|| suppressed_path.as_deref().and_then(std::path::Path::parent))
            .map(std::path::Path::to_path_buf);
        let runtime = self.runtime.clone();
        let env = tools::Env {
            config_path: config_path.as_deref(),
            user_dict_dir: user_dict_dir.as_deref(),
            suppressed_path: suppressed_path.as_deref(),
            user_dir: user_dir.as_deref(),
            runtime: Some(&runtime),
            userdict_max_entries: runtime.tunables().userdict_max_entries,
            app_version: env!("CARGO_PKG_VERSION"),
            platform: std::env::consts::OS,
            now_unix: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs()),
        };
        let tool_error = |e: crate::userdict_tools::ToolError| match e {
            crate::userdict_tools::ToolError::Invalid(m) => {
                ErrorObject::new(error_code::INVALID_PARAMS, m)
            }
            crate::userdict_tools::ToolError::Io(m) => {
                ErrorObject::new(error_code::ENGINE_FAILURE, m)
            }
        };
        match req.method.as_str() {
            names::EXPORT_BACKUP => {
                let p: ExportBackupParams = params(req)?;
                to_value(tools::export(&env, &p).map_err(tool_error)?)
            }
            names::PREVIEW_BACKUP => {
                let p: PreviewBackupParams = params(req)?;
                to_value(tools::preview(&env, &p.backup).map_err(tool_error)?)
            }
            names::LIST_BACKUPS => to_value(tools::list(&env)),
            names::APPLY_BACKUP | names::RESTORE_BACKUP => {
                let result = if req.method == names::APPLY_BACKUP {
                    let p: ApplyBackupParams = params(req)?;
                    tools::apply(&env, &p.backup, &p.apply, tools::Mode::Merge)
                } else {
                    let p: RestoreBackupParams = params_or_default(req)?;
                    tools::restore(&env, p.name.as_deref())
                };
                // 失敗しても、元に戻した結果をメモリ（辞書・設定）に反映し直しておく
                let result = result.map_err(tool_error);
                self.reload_all();
                to_value(result?)
            }
            _ => Err(ErrorObject::new(
                error_code::METHOD_NOT_FOUND,
                "未知のメソッド",
            )),
        }
    }

    /// 抑制語を編集して即座にファイルへ保存し、パイプラインへ反映する。
    /// `edit` は変更があれば `Ok(true)`、不正な入力なら理由を返す
    fn edit_suppressions(
        &mut self,
        edit: impl FnOnce(&mut crate::suppress::Suppressions) -> Result<bool, &'static str>,
    ) -> Result<(), ErrorObject> {
        let (Some(path), Some(pipeline)) = (
            self.reload.suppressed_path.clone(),
            self.reload.pipeline.as_ref().map(|p| p.0.clone()),
        ) else {
            return Err(ErrorObject::new(
                error_code::ENGINE_FAILURE,
                "抑制語の保存先がありません",
            ));
        };
        let mut next = (*pipeline.suppressions()).clone();
        let changed =
            edit(&mut next).map_err(|m| ErrorObject::new(error_code::INVALID_PARAMS, m))?;
        if changed {
            next.save(&path).map_err(|_| {
                ErrorObject::new(error_code::ENGINE_FAILURE, "抑制語を保存できません")
            })?;
            pipeline.set_suppressions(Arc::new(next));
            // 自分で書いた分は再読み込みしない
            self.reload.mark_suppressed_read();
        }
        Ok(())
    }

    /// 他の IME のユーザー辞書を取り込み、ユーザー辞書ディレクトリの `imported.tsv`（Mozc TSV）に追記する。
    /// 重複は既存の登録を優先する。追記したら辞書を読み直して即座に反映する
    fn import_user_dict(
        &mut self,
        p: &ImportUserDictParams,
    ) -> Result<ImportUserDictResult, ErrorObject> {
        use base64::Engine as _;
        let invalid = |m: &str| ErrorObject::new(error_code::INVALID_PARAMS, m);
        let Some(dir) = self.reload.user_dict_dir.clone() else {
            return Err(ErrorObject::new(
                error_code::ENGINE_FAILURE,
                "ユーザー辞書の保存先がありません",
            ));
        };
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(p.data_base64.trim())
            .map_err(|_| invalid("data_base64 が不正です"))?;
        let hint = p.format.map(|f| match f {
            UserDictFormat::Mozc => ImportFormat::MozcTsv,
            UserDictFormat::MsIme => ImportFormat::MsIme,
            UserDictFormat::Atok => ImportFormat::Atok,
            UserDictFormat::MacPlist => ImportFormat::MacPlist,
            UserDictFormat::TwoColumn => ImportFormat::TwoColumn,
        });
        let (existing, _) = UserDictionary::load_dir(&dir);
        let outcome =
            import_user_dict(&bytes, hint, &existing).map_err(|e| invalid(&e.to_string()))?;
        // 上限（userdict.max_entries）を超える登録は断る（一部だけ取り込むことはしない）
        let max_entries = self.runtime.tunables().userdict_max_entries;
        if !outcome.entries.is_empty()
            && existing.entries.len() + outcome.entries.len() > max_entries
        {
            return Err(invalid(&format!(
                "ユーザー辞書の登録が上限（{max_entries} 件）を超えるため取り込めません（登録済み {} 件、取り込み {} 件）",
                existing.entries.len(),
                outcome.entries.len()
            )));
        }
        if !outcome.entries.is_empty() {
            let io_error = |what: &str| {
                ErrorObject::new(
                    error_code::ENGINE_FAILURE,
                    format!("ユーザー辞書に書き込めません（{what}）"),
                )
            };
            std::fs::create_dir_all(&dir).map_err(|_| io_error("フォルダを作れません"))?;
            let path = dir.join(IMPORTED_FILE);
            let mut text = String::new();
            // 既存の末尾が改行でなければ、行が連結しないよう改行から始める
            if std::fs::read(&path).is_ok_and(|b| !b.is_empty() && !b.ends_with(b"\n")) {
                text.push('\n');
            }
            text.push_str(
                &UserDictionary {
                    entries: outcome.entries.clone(),
                }
                .to_mozc_tsv(),
            );
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)
                .and_then(|mut f| std::io::Write::write_all(&mut f, text.as_bytes()))
                .map_err(|_| io_error("ファイルに追記できません"))?;
            self.reload_all();
        }
        let mut reasons: Vec<ImportSkipReason> = Vec::new();
        for s in &outcome.skipped {
            if let Some(r) = reasons.iter_mut().find(|r| r.reason == s.reason.code()) {
                r.count += 1;
            } else {
                reasons.push(ImportSkipReason {
                    reason: s.reason.code().to_string(),
                    message: s.reason.message().to_string(),
                    count: 1,
                    first_line: s.line as u32,
                });
            }
        }
        Ok(ImportUserDictResult {
            format: match outcome.format {
                ImportFormat::MozcTsv => UserDictFormat::Mozc,
                ImportFormat::MsIme => UserDictFormat::MsIme,
                ImportFormat::Atok => UserDictFormat::Atok,
                ImportFormat::MacPlist => UserDictFormat::MacPlist,
                ImportFormat::TwoColumn => UserDictFormat::TwoColumn,
            },
            total: outcome.total as u32,
            imported: outcome.entries.len() as u32,
            skipped: outcome.skipped.len() as u32,
            skipped_reasons: reasons,
        })
    }

    /// `engine` のロックを取る。ポイズン（他スレッドでのパニック中の取得）でも中身を使って継続する
    /// （IME サーバーは動き続けることを優先し、パニックで全体を落とさない方針）
    fn engine_lock(&self) -> std::sync::MutexGuard<'_, Engine> {
        self.engine
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn require_initialized(&self) -> Result<(), ErrorObject> {
        if self.initialized {
            Ok(())
        } else {
            Err(ErrorObject::new(
                error_code::NOT_INITIALIZED,
                "initialize を先に呼んでください",
            ))
        }
    }

    fn dispatch(&mut self, req: &Request) -> RpcResult {
        match req.method.as_str() {
            method::INITIALIZE => {
                let p: InitializeParams = params(req)?;
                if p.protocol_version != PROTOCOL_VERSION {
                    return Err(ErrorObject::new(
                        error_code::UNSUPPORTED_PROTOCOL_VERSION,
                        format!(
                            "未対応のプロトコルバージョンです（サーバー {PROTOCOL_VERSION}、クライアント {}）",
                            p.protocol_version
                        ),
                    ));
                }
                self.initialized = true;
                // ホストが申告した実行環境（任意）。プロファイル判定に反映する
                if let Some(caps) = &p.capabilities {
                    if let Some(method) = caps.input_method {
                        self.runtime.set_input_method(method);
                    }
                    if let Some(env) = &caps.environment {
                        self.runtime.set_environment(env);
                    }
                    // 接頭辞だけを置き換える候補（H-58）は、フロントが対応を宣言したときだけ出す
                    self.engine_lock()
                        .set_partial_suggestions(caps.partial_suggestions == Some(true));
                    // 拡張入力モード（カタカナ・半角カナ・全角英数・半角英数）は、対応を宣言したときだけ出す
                    self.engine_lock()
                        .set_extended_input_modes(caps.extended_input_modes == Some(true));
                }
                to_value(InitializeResult {
                    protocol_version: PROTOCOL_VERSION,
                    server_name: "nagi-server".to_string(),
                    server_version: env!("CARGO_PKG_VERSION").to_string(),
                    profile: self.runtime.profile().as_str().to_string(),
                    mode: self.initial_mode,
                    capabilities: ServerCapabilities {
                        reconvert: true,
                        live_conversion: false,
                        style_conversion: self
                            .style
                            .style_ids()
                            .iter()
                            .any(|id| self.style.is_available(id)),
                        suppression: Some(true),
                        fuzzy_stats: Some(true),
                        retro_review: Some(true),
                        keymap: Some(true),
                    },
                })
            }
            method::PING => to_value(EmptyResult {}),
            method::SHUTDOWN => {
                self.shutdown = true;
                self.runtime.flush_learning(true);
                to_value(EmptyResult {})
            }
            method::PROCESS_KEY => {
                self.require_initialized()?;
                let p: ProcessKeyParams = params(req)?;
                let result = self
                    .engine_lock()
                    .process_key(&p.session_id, &p.key_event());
                self.dispatch_style_requests();
                self.maybe_schedule_live_conversion(&p.session_id);
                self.maybe_schedule_composing_candidates(&p.session_id);
                self.maybe_schedule_retro_review(&p.session_id);
                to_value(result)
            }
            method::INSERT_READING => {
                self.require_initialized()?;
                // 座標つき（上位互換）の型で受ける。座標を省略した `InsertReadingParams` も読める
                let p: InsertReadingTouchParams = params(req)?;
                let result = self.engine_lock().insert_reading_touch(
                    &p.session_id,
                    &p.input,
                    p.touch,
                    p.flick,
                );
                self.maybe_schedule_live_conversion(&p.session_id);
                self.maybe_schedule_composing_candidates(&p.session_id);
                self.maybe_schedule_retro_review(&p.session_id);
                to_value(result)
            }
            method::GLIDE_INPUT => {
                self.require_initialized()?;
                let p: GlideInputParams = params(req)?;
                let result = self.engine_lock().glide_input(&p);
                self.maybe_schedule_live_conversion(&p.session_id);
                self.maybe_schedule_composing_candidates(&p.session_id);
                self.maybe_schedule_retro_review(&p.session_id);
                to_value(result)
            }
            method::SET_LAYOUT_GEOMETRY => {
                self.require_initialized()?;
                let p: SetLayoutGeometryParams = params(req)?;
                self.engine_lock().set_layout_geometry(&p);
                to_value(EmptyResult {})
            }
            method::PERFORM_ACTION => {
                self.require_initialized()?;
                let p: PerformActionParams = params(req)?;
                let result = self.engine_lock().perform_action(&p.session_id, &p.action);
                self.dispatch_style_requests();
                self.maybe_schedule_live_conversion(&p.session_id);
                self.maybe_schedule_composing_candidates(&p.session_id);
                self.maybe_schedule_retro_review(&p.session_id);
                to_value(result)
            }
            method::FOCUS_IN => {
                self.require_initialized()?;
                let p: SessionParams = params(req)?;
                self.runtime.sync_learning_from_disk();
                to_value(self.engine_lock().focus_in(&p.session_id))
            }
            method::FOCUS_OUT => {
                self.require_initialized()?;
                let p: SessionParams = params(req)?;
                let result = self.engine_lock().focus_out(&p.session_id);
                // フォーカス喪失時に学習を保存する（変更があるときだけ書かれる）
                self.runtime.flush_learning(true);
                to_value(result)
            }
            method::RESET => {
                self.require_initialized()?;
                let p: SessionParams = params(req)?;
                to_value(self.engine_lock().reset(&p.session_id))
            }
            method::RESTORE_SESSION => {
                self.require_initialized()?;
                let p: RestoreSessionParams = params(req)?;
                to_value(
                    self.engine_lock()
                        .restore_session(&p.session_id.clone(), &p),
                )
            }
            method::SET_CONTEXT => {
                self.require_initialized()?;
                let p: SetContextParams = params(req)?;
                let cleared = self.engine_lock().set_context(&p.session_id.clone(), &p);
                // 文脈が変わって入力中のサジェスト・段階 3 英語表示を捨てたら、差分を届けて作り直す
                if let Some(r) = cleared {
                    if let Some(preedit) = r.preedit {
                        self.runtime.push_preedit_update(UpdatePreeditParams {
                            session_id: p.session_id.clone(),
                            revision: r.revision,
                            preedit,
                        });
                    }
                    if let Some(candidates) = r.candidates {
                        self.runtime.push_candidates_update(UpdateCandidatesParams {
                            session_id: p.session_id.clone(),
                            revision: r.revision,
                            candidates,
                        });
                    }
                }
                self.maybe_schedule_composing_candidates(&p.session_id);
                self.maybe_schedule_retro_review(&p.session_id);
                to_value(EmptyResult {})
            }
            method::SET_ENVIRONMENT => {
                self.require_initialized()?;
                let p: SetEnvironmentParams = params(req)?;
                self.runtime.set_environment(&p);
                to_value(EmptyResult {})
            }
            method::GET_KEYMAP => {
                self.require_initialized()?;
                let p: GetKeymapParams = params_or_default(req)?;
                let engine = self.engine_lock();
                to_value(crate::keymap_tools::keymap_result(
                    engine.keymap(),
                    p.preset.as_deref(),
                ))
            }
            method::VALIDATE_KEYMAP => {
                self.require_initialized()?;
                let p: ValidateKeymapParams = params(req)?;
                to_value(crate::keymap_tools::validate_fragment(&p.toml))
            }
            method::SET_KEYMAP => {
                self.require_initialized()?;
                let p: SetKeymapParams = params(req)?;
                self.edit_keymap(crate::keymap_tools::EditRequest::Set {
                    context: p.context,
                    key: p.key,
                    action: p.action,
                })
            }
            method::REPLACE_KEYMAP => {
                self.require_initialized()?;
                let p: ReplaceKeymapParams = params(req)?;
                self.edit_keymap(crate::keymap_tools::EditRequest::Replace {
                    context: p.context,
                    old_key: p.old_key,
                    new_key: p.new_key,
                    action: p.action,
                    disable_old: p.disable_old,
                })
            }
            method::RESET_KEYMAP => {
                self.require_initialized()?;
                let p: ResetKeymapParams = params(req)?;
                self.edit_keymap(crate::keymap_tools::EditRequest::Reset {
                    scope: p.scope,
                    context: p.context,
                })
            }
            method::IMPORT_KEYMAP => {
                self.require_initialized()?;
                let p: ImportKeymapParams = params(req)?;
                self.edit_keymap(crate::keymap_tools::EditRequest::Import {
                    toml: p.toml,
                    merge: p.merge,
                })
            }
            method::EXPORT_KEYMAP => {
                self.require_initialized()?;
                crate::keymap_tools::export_toml(self.reload.config_path.as_deref())
                    .map_err(keymap_edit_error)
                    .and_then(|toml| to_value(ExportKeymapResult { toml }))
            }
            method::GET_KEY_TABLE => {
                self.require_initialized()?;
                to_value({
                    let order = self.engine_lock().config().dakuten_order;
                    nagi_engine::touch::key_table(order)
                })
            }
            method::UNLOAD_MODEL => {
                self.require_initialized()?;
                self.runtime.unload_model();
                to_value(EmptyResult {})
            }
            method::RELOAD_MODEL => {
                self.require_initialized()?;
                self.runtime.reload_model();
                to_value(EmptyResult {})
            }
            method::GET_STATUS => {
                self.require_initialized()?;
                to_value(self.runtime.status())
            }
            method::CLEAR_LEARNING => {
                self.require_initialized()?;
                self.runtime.learn_clear();
                self.engine_lock().clear_app_modes();
                to_value(EmptyResult {})
            }
            method::SUPPRESS_CANDIDATE => {
                self.require_initialized()?;
                let p: SuppressCandidateParams = params(req)?;
                self.edit_suppressions(|s| s.add(&p.reading, &p.surface))?;
                to_value(EmptyResult {})
            }
            method::UNSUPPRESS_CANDIDATE => {
                self.require_initialized()?;
                let p: SuppressCandidateParams = params(req)?;
                self.edit_suppressions(|s| Ok(s.remove(&p.reading, &p.surface)))?;
                to_value(EmptyResult {})
            }
            method::LIST_SUPPRESSED => {
                self.require_initialized()?;
                let items = self
                    .reload
                    .pipeline
                    .as_ref()
                    .map(|p| p.0.suppressions().list())
                    .unwrap_or_default()
                    .into_iter()
                    .map(|(reading, surface)| SuppressedItem { reading, surface })
                    .collect();
                to_value(ListSuppressedResult { items })
            }
            method::GET_FUZZY_STATS => {
                self.require_initialized()?;
                // 個人化がオフなら倍率は使われない（常に 1.0）
                let personalize = self.runtime.fuzzy_personalize();
                let items = self
                    .runtime
                    .fuzzy_stats()
                    .snapshot()
                    .into_iter()
                    .map(|s| FuzzyStatsItem {
                        kind: s.kind,
                        shown: s.shown,
                        adopted: s.adopted,
                        margin_scale: if personalize {
                            s.margin_scale as f64
                        } else {
                            1.0
                        },
                    })
                    .collect();
                to_value(GetFuzzyStatsResult { items })
            }
            method::ACCEPT_RETRO_REVIEW => {
                self.require_initialized()?;
                let p: AcceptRetroReviewParams = params(req)?;
                to_value(
                    self.engine_lock()
                        .accept_retro_review(&p.session_id, p.index),
                )
            }
            method::GET_SETTINGS => {
                self.require_initialized()?;
                to_value(crate::settings::snapshot(
                    self.reload.config_path.as_deref(),
                ))
            }
            method::UPDATE_SETTINGS => {
                self.require_initialized()?;
                let p: UpdateSettingsParams = params(req)?;
                let outcome = crate::settings::apply(self.reload.config_path.as_deref(), p.changes);
                if !outcome.applied.is_empty() {
                    // 次のポーリングを待たず、既存のホットリロード経路で即座に反映する
                    self.reload_all();
                }
                to_value(UpdateSettingsResult {
                    applied: outcome.applied,
                    errors: outcome.errors,
                    snapshot: crate::settings::snapshot(self.reload.config_path.as_deref()),
                })
            }
            m if crate::backup_tools::is_backup_method(m) => {
                self.require_initialized()?;
                self.backup_rpc(req)
            }
            m if crate::userdict_tools::is_userdict_method(m) => {
                self.require_initialized()?;
                self.userdict_rpc(req)
            }
            method::IMPORT_USER_DICT => {
                self.require_initialized()?;
                let p: ImportUserDictParams = params(req)?;
                self.import_user_dict(&p).and_then(to_value)
            }
            method::RELOAD_CONFIG => {
                self.require_initialized()?;
                to_value(self.reload_all())
            }
            method::ENGLISH_SUGGEST => {
                self.require_initialized()?;
                let p: EnglishSuggestParams = params(req)?;
                let limit = p.limit.map_or(6, |n| n.clamp(1, 20) as usize);
                let flick_map = match &p.session_id {
                    Some(id) => self.engine_lock().session_flick_map(id),
                    None => None,
                };
                let assist = self
                    .runtime
                    .english_suggest(&p.word, limit, flick_map.as_ref());
                to_value(english_suggest_result(assist))
            }
            method::ENGLISH_COMMIT => {
                self.require_initialized()?;
                let p: EnglishCommitParams = params(req)?;
                let (app_id, secure) = match &p.session_id {
                    Some(id) => self.engine_lock().session_privacy(id),
                    None => (None, false),
                };
                let source = match p.source {
                    EnglishCommitSource::Typed => crate::english_words::CommitSource::Typed,
                    EnglishCommitSource::Suggestion => {
                        crate::english_words::CommitSource::Suggestion
                    }
                    EnglishCommitSource::Reverted => crate::english_words::CommitSource::Reverted,
                };
                self.runtime
                    .english_commit(&p.word, source, secure, app_id.as_deref());
                to_value(EmptyResult {})
            }
            method::SELECT_CANDIDATE => {
                self.require_initialized()?;
                let p: SelectCandidateParams = params(req)?;
                let result = self.engine_lock().select_candidate(&p.session_id, p.index);
                // 入力中の候補を選んだあとは、残った読みの候補を作り直す
                self.maybe_schedule_composing_candidates(&p.session_id);
                self.maybe_schedule_retro_review(&p.session_id);
                to_value(result)
            }
            method::RECONVERT => {
                self.require_initialized()?;
                let p: ReconvertParams = params(req)?;
                to_value(self.engine_lock().reconvert(&p.session_id, &p.text))
            }
            other => Err(ErrorObject::new(
                error_code::METHOD_NOT_FOUND,
                format!("未知のメソッド: {other}"),
            )),
        }
    }

    /// 入力を EOF または `shutdown` まで処理する。終了時に学習を保存する
    ///
    /// 標準入力を読む専用スレッドとメインループをチャンネルで結び、`Runtime::push_event`
    /// （設定再読み込み・キャリブレーション・ライブ変換等）と、バックエンドの非同期 LLM
    /// 完了通知（`sync_budget` 超過分。[`Self::async_notifications`]）の両方が、次のリクエスト
    /// を待たずに `notify` / `update_preedit` 等を配信できるようにする。
    pub fn run<R, W>(&mut self, input: R, output: &mut W) -> std::io::Result<()>
    where
        R: BufRead + Send + 'static,
        W: Write,
    {
        enum Msg {
            Line(String),
            Eof,
            IoErr(std::io::Error),
            Wake,
        }

        let (tx, rx) = std::sync::mpsc::channel::<Msg>();

        // 通知（Runtime のイベント・バックエンドの非同期完了）が積まれたら Wake を送る
        let tx_wake = tx.clone();
        self.set_wake_callback(Arc::new(move || {
            let _ = tx_wake.send(Msg::Wake);
        }));

        // 標準入力（等）を読む専用スレッド
        let tx_reader = tx.clone();
        let reader_handle = std::thread::Builder::new()
            .name("nagi-stdin-reader".into())
            .spawn(move || {
                let mut input = input;
                let mut line = String::new();
                loop {
                    line.clear();
                    match input.read_line(&mut line) {
                        Ok(0) => {
                            let _ = tx_reader.send(Msg::Eof);
                            break;
                        }
                        Ok(_) => {
                            if tx_reader
                                .send(Msg::Line(std::mem::take(&mut line)))
                                .is_err()
                            {
                                break;
                            }
                        }
                        Err(e) => {
                            let _ = tx_reader.send(Msg::IoErr(e));
                            break;
                        }
                    }
                }
            });

        let result = loop {
            match rx.recv() {
                Ok(Msg::Line(line)) => {
                    for out in self.handle_line(&line) {
                        output.write_all(out.as_bytes())?;
                        output.write_all(b"\n")?;
                    }
                    output.flush()?;
                    if self.shutdown {
                        break Ok(());
                    }
                }
                Ok(Msg::Wake) => {
                    // 初期化前は通知を出さない（handle_line と同じ方針）。溜めたままにする
                    let lines = self.poll_notifications();
                    for out in lines {
                        output.write_all(out.as_bytes())?;
                        output.write_all(b"\n")?;
                    }
                    output.flush()?;
                }
                Ok(Msg::Eof) => break Ok(()),
                Ok(Msg::IoErr(e)) => break Err(e),
                Err(_) => break Ok(()),
            }
        };

        self.runtime.flush_learning(true);
        // reader スレッドは detach してよい（プロセス終了時に回収される。shutdown 後に読み残しを
        // 処理する必要は無い）。ハンドルを明示的に drop して警告を避ける
        if let Ok(handle) = reader_handle {
            drop(handle);
        }
        result
    }
}

/// 英字入力の候補をプロトコルの応答に直す
fn english_suggest_result(assist: nagi_english::Assist) -> EnglishSuggestResult {
    EnglishSuggestResult {
        suggestions: assist
            .items
            .into_iter()
            .map(|i| EnglishSuggestion {
                text: i.text,
                kind: match i.kind {
                    nagi_english::ItemKind::Typed => EnglishSuggestionKind::Typed,
                    nagi_english::ItemKind::Completion => EnglishSuggestionKind::Completion,
                    nagi_english::ItemKind::Correction => EnglishSuggestionKind::Correction,
                },
            })
            .collect(),
        autocorrect: assist.autocorrect,
    }
}

#[cfg(test)]
mod debounce_tests {
    use super::DebounceGen;

    #[test]
    fn only_latest_generation_runs() {
        let g = DebounceGen::default();
        let a = g.bump();
        assert!(g.is_latest(a));
        let b = g.bump();
        assert!(!g.is_latest(a), "古い世代は破棄される");
        assert!(g.is_latest(b), "最新の世代は必ず走る");
    }
}
