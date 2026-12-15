//! エンジン（`imserver`）との JSON-RPC 仲介。
//!
//! - 要求（`wire::Request`）を JSON-RPC に変換し、応答を `wire::Event` へ変換する
//! - 切断を検知したら指数バックオフで再接続し、保持した preedit を `restore_session` で復元する
//! - `revision` が古い非同期通知は破棄する
//!
//! 再接続の待ち時間中はキー入力を待たせず、素通し（`consumed: false`）を返す。

use std::collections::HashMap;
use std::io;
use std::time::{Duration, Instant};

use nagi_protocol::methods::{
    AcceptRetroReviewParams, AcceptRetroReviewResult, NotifyParams, RetroReviewParams, method,
};
use nagi_protocol::{
    ClientCapabilities, InitializeParams, PROTOCOL_VERSION, ProcessKeyParams, ProcessKeyResult,
    SelectCandidateParams, SessionParams, SetContextParams, SurroundingText,
    UpdateCandidatesParams, UpdatePreeditParams,
};
use nagi_protocol::{PerformActionParams, TouchAction};
use serde_json::{Value, json};

use crate::keys::{self, RawKey};
use crate::paging::page_of;
use crate::revision::RevisionGate;
use crate::session::SessionStore;
use crate::view::{preedit_out, scalar_to_utf16};
use crate::wire::{Command, Event, Request};

/// 通常の応答待ち（Space 変換の目標は p95 150ms。LLM の遅延でも入力を長く止めない）
const CALL_TIMEOUT: Duration = Duration::from_secs(5);
/// `initialize` はモデル・辞書の読み込みを含むため長く待つ
const INIT_TIMEOUT: Duration = Duration::from_secs(60);
const BACKOFF_BASE: Duration = Duration::from_millis(100);
const BACKOFF_MAX: Duration = Duration::from_secs(5);
/// 連続失敗がこの回数に達したらユーザーに通知する
const NOTIFY_AFTER_FAILURES: u32 = 3;

/// 再接続待ちの時間（`attempts` 回目の失敗後）
pub fn backoff_delay(attempts: u32) -> Duration {
    let shift = attempts.saturating_sub(1).min(16);
    BACKOFF_BASE.saturating_mul(1 << shift).min(BACKOFF_MAX)
}

pub enum Recv {
    Line(String),
    Closed,
    Timeout,
}

/// エンジンとの行単位の通信路（実体は子プロセス。テストでは差し替える）
pub trait Link {
    fn spawn(&mut self) -> io::Result<()>;
    fn kill(&mut self);
    fn send(&mut self, line: &str) -> io::Result<()>;
    fn recv(&mut self, timeout: Duration) -> Recv;
    fn now(&self) -> Instant;
}

enum CallError {
    /// 切断・タイムアウト（`fail` 済み）
    Down,
    /// エンジンが JSON-RPC エラーを返した（接続は生きている）
    Rpc,
}

pub struct Engine<L: Link> {
    link: L,
    gate: RevisionGate,
    store: SessionStore,
    contexts: HashMap<String, SetContextParams>,
    focused: Option<String>,
    connected: bool,
    attempts: u32,
    retry_at: Option<Instant>,
    next_rpc_id: u64,
    out: Vec<Event>,
}

impl<L: Link> Engine<L> {
    pub fn new(link: L) -> Self {
        Self {
            link,
            gate: RevisionGate::default(),
            store: SessionStore::default(),
            contexts: HashMap::new(),
            focused: None,
            connected: false,
            attempts: 0,
            retry_at: None,
            next_rpc_id: 1,
            out: Vec::new(),
        }
    }

    pub fn link_mut(&mut self) -> &mut L {
        &mut self.link
    }

    /// 溜まったイベントを取り出す
    pub fn drain(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.out)
    }

    // ---- 要求の処理 ----

    pub fn handle(&mut self, req: Request) {
        let id = req.id;
        match req.cmd {
            Command::FocusIn { session } => {
                self.focused = Some(session.clone());
                self.rpc_result(id, &session, method::FOCUS_IN, session_params(&session));
            }
            Command::FocusOut { session } => {
                if self.focused.as_deref() == Some(&session) {
                    self.focused = None;
                }
                self.rpc_result(id, &session, method::FOCUS_OUT, session_params(&session));
                self.store.update(&session, None);
            }
            Command::Reset { session } => {
                self.rpc_result(id, &session, method::RESET, session_params(&session));
                self.store.update(&session, None);
            }
            Command::SetContext {
                session,
                text,
                cursor,
                app_id,
                secure_input,
            } => {
                let surrounding_text = text.map(|text| SurroundingText {
                    cursor: scalar_to_utf16(&text, cursor.unwrap_or(0)),
                    text,
                });
                let params = SetContextParams {
                    session_id: session.clone(),
                    surrounding_text,
                    app_id,
                    secure_input,
                };
                self.contexts.insert(session, params.clone());
                if self.ensure_connected() {
                    self.notify_engine(method::SET_CONTEXT, to_value(&params));
                }
            }
            Command::Key {
                session,
                keysym,
                keycode,
                state,
                release,
            } => {
                let raw = RawKey {
                    keysym,
                    keycode,
                    state,
                    release,
                };
                match keys::normalize(&raw) {
                    None => self.push_passthrough(id, &session),
                    Some(k) => {
                        let params = ProcessKeyParams {
                            session_id: session.clone(),
                            keysym: k.keysym,
                            keycode: k.keycode,
                            text: k.text,
                            modifiers: k.modifiers,
                            kind: k.kind,
                        };
                        self.rpc_result(id, &session, method::PROCESS_KEY, to_value(&params));
                    }
                }
            }
            Command::SelectCandidate { session, index } => {
                let params = SelectCandidateParams {
                    session_id: session.clone(),
                    index,
                };
                self.rpc_result(id, &session, method::SELECT_CANDIDATE, to_value(&params));
            }
            Command::Action { session, action } => {
                self.perform_action(id, session, action);
            }
            Command::AcceptRetroReview { session, index } => {
                self.accept_retro_review(id, &session, index);
            }
            Command::Shutdown => {
                if self.connected {
                    let _ = self.call(method::SHUTDOWN, Value::Null, CALL_TIMEOUT);
                }
                self.connected = false;
                self.link.kill();
            }
        }
    }

    fn perform_action(&mut self, id: u64, session: String, action: TouchAction) {
        let params = PerformActionParams {
            session_id: session.clone(),
            action,
        };
        self.rpc_result(id, &session, method::PERFORM_ACTION, to_value(&params));
    }

    fn accept_retro_review(&mut self, id: u64, session: &str, index: u32) {
        let params = AcceptRetroReviewParams {
            session_id: session.to_string(),
            index,
        };
        let reply = self
            .ensure_connected()
            .then(|| self.call(method::ACCEPT_RETRO_REVIEW, to_value(&params), CALL_TIMEOUT))
            .and_then(Result::ok)
            .and_then(|v| serde_json::from_value::<AcceptRetroReviewResult>(v).ok());
        match reply {
            Some(r) => {
                self.attempts = 0;
                self.out.push(Event::Result {
                    id,
                    session: session.to_string(),
                    consumed: true,
                    commit: Some(r.text),
                    delete_before: Some(r.replace_len_utf16),
                    preedit: None,
                    candidates: None,
                    mode: None,
                    reconvert_selection: false,
                });
            }
            None => self.push_passthrough(id, session),
        }
    }

    /// 応答が `ProcessKeyResult` 形のメソッドを呼び、`Event::Result` にする
    fn rpc_result(&mut self, id: u64, session: &str, rpc: &str, params: Value) {
        let reply = self
            .ensure_connected()
            .then(|| self.call(rpc, params, CALL_TIMEOUT))
            .and_then(Result::ok)
            .and_then(|v| serde_json::from_value::<ProcessKeyResult>(v).ok());
        match reply {
            Some(r) => {
                self.attempts = 0;
                self.gate.record(session, r.revision);
                if let Some(p) = &r.preedit {
                    self.store.update(session, Some(p));
                }
                self.out.push(Event::Result {
                    id,
                    session: session.to_string(),
                    consumed: r.consumed,
                    commit: r.commit,
                    delete_before: r.delete_before,
                    preedit: r.preedit.as_ref().map(preedit_out),
                    candidates: r.candidates.as_ref().map(page_of),
                    mode: r.mode,
                    reconvert_selection: r.reconvert_selection == Some(true),
                });
            }
            None => self.push_passthrough(id, session),
        }
    }

    fn push_passthrough(&mut self, id: u64, session: &str) {
        self.out.push(Event::Result {
            id,
            session: session.to_string(),
            consumed: false,
            commit: None,
            delete_before: None,
            preedit: None,
            candidates: None,
            mode: None,
            reconvert_selection: false,
        });
    }

    // ---- 待機中・非同期 ----

    /// アイドル時にエンジンから届いた 1 行
    pub fn on_server_line(&mut self, line: &str) {
        if let Ok(v) = serde_json::from_str::<Value>(line) {
            self.dispatch_notification(&v);
        }
    }

    /// アイドル時にエンジンの出力が閉じた
    pub fn on_server_closed(&mut self) {
        if self.connected {
            self.fail();
        }
    }

    /// 定期呼び出し。フォーカス中なら、待ち時間が過ぎた時点で再接続して復元する
    pub fn tick(&mut self) {
        if !self.connected && self.focused.is_some() {
            self.ensure_connected();
        }
    }

    fn dispatch_notification(&mut self, v: &Value) {
        let Some(m) = v.get("method").and_then(Value::as_str) else {
            return;
        };
        let params = v.get("params").cloned().unwrap_or(Value::Null);
        match m {
            method::UPDATE_PREEDIT => {
                if let Ok(p) = serde_json::from_value::<UpdatePreeditParams>(params)
                    && self.gate.accept(&p.session_id, p.revision)
                {
                    self.store.update(&p.session_id, Some(&p.preedit));
                    self.out.push(Event::Preedit {
                        session: p.session_id,
                        preedit: preedit_out(&p.preedit),
                    });
                }
            }
            method::UPDATE_CANDIDATES => {
                if let Ok(p) = serde_json::from_value::<UpdateCandidatesParams>(params)
                    && self.gate.accept(&p.session_id, p.revision)
                {
                    self.out.push(Event::Candidates {
                        session: p.session_id,
                        candidates: page_of(&p.candidates),
                    });
                }
            }
            method::RETRO_REVIEW => {
                if let Ok(p) = serde_json::from_value::<RetroReviewParams>(params)
                    && self.gate.accept(&p.session_id, p.revision)
                {
                    self.out.push(Event::RetroReview {
                        session: p.session_id,
                        original_surface: p.original_surface,
                        replace_len_utf16: p.replace_len_utf16,
                        candidates: p.candidates.into_iter().map(Into::into).collect(),
                    });
                }
            }
            "notify" => {
                if let Ok(p) = serde_json::from_value::<NotifyParams>(params) {
                    self.out.push(Event::Notify {
                        level: p.level,
                        code: p.code,
                        message: p.message,
                    });
                }
            }
            _ => {}
        }
    }

    // ---- 接続管理 ----

    fn ensure_connected(&mut self) -> bool {
        if self.connected {
            return true;
        }
        if self.retry_at.is_some_and(|t| self.link.now() < t) {
            return false;
        }
        if self.link.spawn().is_err() {
            self.fail();
            return false;
        }
        let init = InitializeParams {
            protocol_version: PROTOCOL_VERSION,
            client_name: "nagi-linux".into(),
            client_version: env!("CARGO_PKG_VERSION").into(),
            os: "linux".into(),
            capabilities: Some(ClientCapabilities {
                extended_input_modes: Some(true),
                ..Default::default()
            }),
        };
        if self
            .call(method::INITIALIZE, to_value(&init), INIT_TIMEOUT)
            .is_err()
        {
            self.fail();
            return false;
        }
        self.connected = true;
        self.retry_at = None;
        self.gate.reset();
        self.out.push(Event::Status { connected: true });
        self.restore_state();
        self.connected
    }

    /// 再起動後に、保持した preedit・コンテキスト・フォーカスを戻す
    fn restore_state(&mut self) {
        // 途中で切断したら（`fail` 済み）残りは送らない。続けると失敗回数を水増しする
        for p in self.store.restore_params() {
            let _ = self.call(method::RESTORE_SESSION, to_value(&p), CALL_TIMEOUT);
            if !self.connected {
                return;
            }
        }
        let contexts: Vec<_> = self.contexts.values().cloned().collect();
        for c in contexts {
            self.notify_engine(method::SET_CONTEXT, to_value(&c));
            if !self.connected {
                return;
            }
        }
        if let Some(s) = self.focused.clone() {
            let _ = self.call(method::FOCUS_IN, session_params(&s), CALL_TIMEOUT);
        }
    }

    /// 切断・タイムアウトの後始末と、次の再接続時刻の設定
    fn fail(&mut self) {
        let was_connected = self.connected;
        self.connected = false;
        self.link.kill();
        self.attempts += 1;
        self.retry_at = Some(self.link.now() + backoff_delay(self.attempts));
        if was_connected {
            self.out.push(Event::Status { connected: false });
        }
        if self.attempts == NOTIFY_AFTER_FAILURES {
            self.out.push(Event::Notify {
                level: nagi_protocol::methods::NotifyLevel::Error,
                code: Some("engine_unavailable".into()),
                message: "変換エンジン (imserver) に接続できません".into(),
            });
        }
    }

    fn notify_engine(&mut self, rpc: &str, params: Value) {
        let line = json!({"jsonrpc": "2.0", "method": rpc, "params": params}).to_string();
        if self.link.send(&line).is_err() {
            self.fail();
        }
    }

    fn call(&mut self, rpc: &str, params: Value, timeout: Duration) -> Result<Value, CallError> {
        let id = self.next_rpc_id;
        self.next_rpc_id += 1;
        let line = json!({"jsonrpc": "2.0", "id": id, "method": rpc, "params": params}).to_string();
        if self.link.send(&line).is_err() {
            self.fail();
            return Err(CallError::Down);
        }
        let deadline = self.link.now() + timeout;
        loop {
            let remaining = deadline.saturating_duration_since(self.link.now());
            match self.link.recv(remaining) {
                Recv::Line(l) => {
                    let Ok(v) = serde_json::from_str::<Value>(&l) else {
                        continue;
                    };
                    if v.get("id").and_then(Value::as_u64) == Some(id) {
                        return match v.get("error") {
                            Some(e) if !e.is_null() => Err(CallError::Rpc),
                            _ => Ok(v.get("result").cloned().unwrap_or(Value::Null)),
                        };
                    }
                    self.dispatch_notification(&v);
                }
                Recv::Closed | Recv::Timeout => {
                    self.fail();
                    return Err(CallError::Down);
                }
            }
        }
    }
}

fn session_params(session: &str) -> Value {
    to_value(&SessionParams {
        session_id: session.to_string(),
    })
}

fn to_value<T: serde::Serialize>(v: &T) -> Value {
    serde_json::to_value(v).unwrap_or(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paging::Page;
    use std::collections::VecDeque;

    struct Mock {
        sent: Vec<Value>,
        inbox: VecDeque<Recv>,
        spawns: u32,
        fail_spawns: u32,
        crash_next_call: bool,
        replies: HashMap<String, Value>,
        now: Instant,
    }

    impl Mock {
        fn new() -> Self {
            Self {
                sent: Vec::new(),
                inbox: VecDeque::new(),
                spawns: 0,
                fail_spawns: 0,
                crash_next_call: false,
                replies: HashMap::new(),
                now: Instant::now(),
            }
        }
        fn methods(&self) -> Vec<String> {
            self.sent
                .iter()
                .filter_map(|v| v["method"].as_str().map(String::from))
                .collect()
        }
    }

    impl Link for Mock {
        fn spawn(&mut self) -> io::Result<()> {
            if self.fail_spawns > 0 {
                self.fail_spawns -= 1;
                return Err(io::Error::other("spawn"));
            }
            self.spawns += 1;
            self.inbox.clear();
            Ok(())
        }
        fn kill(&mut self) {}
        fn send(&mut self, line: &str) -> io::Result<()> {
            let v: Value = serde_json::from_str(line).unwrap();
            self.sent.push(v.clone());
            if let Some(id) = v.get("id") {
                if self.crash_next_call && v["method"] != "initialize" {
                    self.crash_next_call = false;
                    self.inbox.push_back(Recv::Closed);
                } else {
                    let result = self
                        .replies
                        .get(v["method"].as_str().unwrap())
                        .cloned()
                        .unwrap_or_else(|| json!({"consumed": false, "revision": 1}));
                    let r = json!({"jsonrpc": "2.0", "id": id, "result": result});
                    self.inbox.push_back(Recv::Line(r.to_string()));
                }
            }
            Ok(())
        }
        fn recv(&mut self, _t: Duration) -> Recv {
            self.inbox.pop_front().unwrap_or(Recv::Timeout)
        }
        fn now(&self) -> Instant {
            self.now
        }
    }

    fn engine() -> Engine<Mock> {
        Engine::new(Mock::new())
    }

    fn req(json: &str) -> Request {
        serde_json::from_str(json).unwrap()
    }

    fn preedit_json(text: &str, surface: &str, reading: &str, end: u32) -> Value {
        json!({"text": text, "segments": [{"surface": surface, "reading": reading,
            "kind": "japanese", "range": {"start": 0, "end": end}}], "cursor": end})
    }

    fn key(id: u64, sym: u32) -> Request {
        req(&format!(
            r#"{{"id":{id},"cmd":"key","session":"s","keysym":{sym}}}"#
        ))
    }

    fn results(ev: &[Event]) -> Vec<&Event> {
        ev.iter()
            .filter(|e| matches!(e, Event::Result { .. }))
            .collect()
    }

    #[test]
    fn initialize_requests_extended_input_modes() {
        let mut e = engine();
        e.handle(key(1, 0x61));
        let init = &e.link_mut().sent[0];
        assert_eq!(init["method"], "initialize");
        assert_eq!(init["params"]["capabilities"]["extended_input_modes"], true);
        assert_eq!(init["params"]["client_name"], "nagi-linux");
        let ev = e.drain();
        assert!(ev.contains(&Event::Status { connected: true }));
        assert!(matches!(results(&ev)[0], Event::Result { id: 1, .. }));
    }

    #[test]
    fn process_key_params_are_normalized() {
        let mut e = engine();
        e.handle(req(
            r#"{"id":1,"cmd":"key","session":"s","keysym":65,"keycode":38,"state":1}"#,
        ));
        let call = e.link_mut().sent.last().unwrap().clone();
        assert_eq!(call["method"], "process_key");
        assert_eq!(call["params"]["session_id"], "s");
        assert_eq!(call["params"]["text"], "A");
        assert_eq!(call["params"]["modifiers"]["shift"], true);
        assert_eq!(call["params"]["kind"], "down");
    }

    #[test]
    fn key_release_is_passthrough_without_rpc() {
        let mut e = engine();
        e.handle(req(
            r#"{"id":1,"cmd":"key","session":"s","keysym":97,"release":true}"#,
        ));
        assert!(e.link_mut().sent.is_empty());
        assert!(matches!(
            e.drain()[0],
            Event::Result {
                consumed: false,
                ..
            }
        ));
    }

    #[test]
    fn result_carries_preedit_candidates_and_commit() {
        let mut e = engine();
        e.link_mut().replies.insert(
            "process_key".into(),
            json!({"consumed": true, "commit": "確定", "revision": 3,
                "preedit": preedit_json("かな", "かな", "かな", 2),
                "candidates": {"items": [{"surface": "仮名", "sources": []}, {"surface": "かな", "sources": []}],
                    "selected": 1, "page_size": 9, "visible": true}}),
        );
        e.handle(key(5, 0x61));
        let ev = e.drain();
        let Event::Result {
            id,
            consumed,
            commit,
            preedit,
            candidates,
            ..
        } = results(&ev)[0].clone()
        else {
            unreachable!()
        };
        assert_eq!((id, consumed, commit.as_deref()), (5, true, Some("確定")));
        assert_eq!(preedit.unwrap().cursor, 6);
        let c: Page = candidates.unwrap();
        assert_eq!((c.selected, c.items.len()), (Some(1), 2));
    }

    #[test]
    fn stale_notifications_are_dropped_by_revision() {
        let mut e = engine();
        e.link_mut().replies.insert(
            "process_key".into(),
            json!({"consumed": true, "revision": 5}),
        );
        e.handle(key(1, 0x61));
        e.drain();
        let note = |rev: u32, text: &str| {
            json!({"jsonrpc":"2.0","method":"update_preedit","params":
                {"session_id":"s","revision":rev,"preedit":preedit_json(text,text,text,1)}})
            .to_string()
        };
        e.on_server_line(&note(4, "古"));
        assert!(e.drain().is_empty());
        e.on_server_line(&note(6, "新"));
        let ev = e.drain();
        assert!(matches!(&ev[0], Event::Preedit { preedit, .. } if preedit.text == "新"));
    }

    #[test]
    fn update_candidates_are_gated_and_paged() {
        let mut e = engine();
        e.link_mut().replies.insert(
            "process_key".into(),
            json!({"consumed": true, "revision": 2}),
        );
        e.handle(key(1, 0x61));
        e.drain();
        let items: Vec<Value> = (0..12)
            .map(|i| json!({"surface": format!("c{i}"), "sources": []}))
            .collect();
        let note = |rev: u32| {
            json!({"jsonrpc":"2.0","method":"update_candidates","params":{"session_id":"s",
                "revision":rev,"candidates":{"items":items,"selected":10,"page_size":9,"visible":true}}})
            .to_string()
        };
        e.on_server_line(&note(1));
        assert!(e.drain().is_empty());
        e.on_server_line(&note(2));
        let ev = e.drain();
        let Event::Candidates { candidates, .. } = &ev[0] else {
            panic!("{ev:?}")
        };
        assert_eq!(
            (candidates.base, candidates.selected, candidates.items.len()),
            (9, Some(1), 3)
        );
    }

    #[test]
    fn notify_and_retro_review_are_forwarded() {
        let mut e = engine();
        e.on_server_line(
            r#"{"jsonrpc":"2.0","method":"notify","params":{"level":"info","message":"変換中","code":"style_pending"}}"#,
        );
        e.on_server_line(
            r#"{"jsonrpc":"2.0","method":"notify","params":{"level":"error","message":"失敗","code":"style_error"}}"#,
        );
        e.on_server_line(
            r#"{"jsonrpc":"2.0","method":"retro_review","params":{"session_id":"s","revision":1,
                "original_surface":"橋","replace_len_utf16":1,"candidates":[{"reading":"はし","surface":"箸"}]}}"#,
        );
        let ev = e.drain();
        assert!(matches!(&ev[0], Event::Notify { code: Some(c), .. } if c == "style_pending"));
        assert!(matches!(&ev[1], Event::Notify { code: Some(c), .. } if c == "style_error"));
        let Event::RetroReview {
            candidates,
            replace_len_utf16,
            ..
        } = &ev[2]
        else {
            panic!()
        };
        assert_eq!(
            (candidates[0].surface.as_str(), *replace_len_utf16),
            ("箸", 1)
        );
    }

    #[test]
    fn notification_during_call_is_handled_inline() {
        let mut e = engine();
        e.handle(key(1, 0x61));
        e.drain();
        e.link_mut().inbox.push_back(Recv::Line(
            r#"{"jsonrpc":"2.0","method":"notify","params":{"level":"info","message":"m","code":"style_done"}}"#.into(),
        ));
        e.handle(key(2, 0x62));
        let ev = e.drain();
        assert!(matches!(ev[0], Event::Notify { .. }));
        assert!(matches!(ev[1], Event::Result { id: 2, .. }));
    }

    #[test]
    fn secure_input_and_context_are_propagated() {
        let mut e = engine();
        e.handle(req(
            r#"{"id":1,"cmd":"set_context","session":"s","text":"a😀b","cursor":2,
                "app_id":"firefox","secure_input":true}"#,
        ));
        let ctx = e
            .link_mut()
            .sent
            .iter()
            .find(|v| v["method"] == "set_context")
            .unwrap()
            .clone();
        assert!(ctx.get("id").is_none(), "set_context は通知");
        assert_eq!(ctx["params"]["secure_input"], true);
        assert_eq!(ctx["params"]["app_id"], "firefox");
        assert_eq!(ctx["params"]["surrounding_text"]["cursor"], 3); // 😀 は UTF-16 で 2 単位
    }

    #[test]
    fn crash_restarts_restores_session_and_replays_context() {
        let mut e = engine();
        e.handle(req(r#"{"id":1,"cmd":"focus_in","session":"s"}"#));
        e.handle(req(
            r#"{"id":2,"cmd":"set_context","session":"s","secure_input":false,"app_id":"kate"}"#,
        ));
        e.link_mut().replies.insert(
            "process_key".into(),
            json!({"consumed": true, "revision": 1,
                "preedit": preedit_json("かな", "かな", "かな", 2)}),
        );
        e.handle(key(3, 0x61));
        e.drain();
        // 次の呼び出しでエンジンが落ちる → 素通し
        e.link_mut().crash_next_call = true;
        e.handle(key(4, 0x62));
        let ev = e.drain();
        assert!(matches!(ev[0], Event::Status { connected: false }));
        assert!(matches!(
            results(&ev)[0],
            Event::Result {
                consumed: false,
                ..
            }
        ));
        // バックオフ中は再接続せず素通し
        let spawns = e.link_mut().spawns;
        e.handle(key(5, 0x63));
        assert_eq!(e.link_mut().spawns, spawns);
        assert!(matches!(
            e.drain()[0],
            Event::Result {
                consumed: false,
                ..
            }
        ));
        // 待ち時間が過ぎたら再接続して復元する
        e.link_mut().now += Duration::from_secs(1);
        e.link_mut().sent.clear();
        e.handle(key(6, 0x64));
        assert_eq!(e.link_mut().spawns, spawns + 1);
        let m = e.link_mut().methods();
        assert_eq!(
            m,
            [
                "initialize",
                "restore_session",
                "set_context",
                "focus_in",
                "process_key"
            ]
        );
        let restore = e.link_mut().sent[1].clone();
        assert_eq!(restore["params"]["session_id"], "s");
        assert_eq!(restore["params"]["segments"][0]["reading"], "かな");
        assert_eq!(restore["params"]["cursor"], 2);
        assert_eq!(e.link_mut().sent[2]["params"]["app_id"], "kate");
    }

    #[test]
    fn restore_failure_stops_replay_and_counts_one_failure() {
        let mut e = engine();
        e.handle(req(r#"{"id":1,"cmd":"focus_in","session":"s"}"#));
        e.handle(req(
            r#"{"id":2,"cmd":"set_context","session":"s","app_id":"kate"}"#,
        ));
        e.link_mut().replies.insert(
            "process_key".into(),
            json!({"consumed": true, "revision": 1,
                "preedit": preedit_json("かな", "かな", "かな", 2)}),
        );
        e.handle(key(3, 0x61));
        e.link_mut().crash_next_call = true;
        e.handle(key(4, 0x62));
        assert_eq!(e.attempts, 1);
        // 再接続の復元中（restore_session）に再び落ちる
        e.link_mut().now += Duration::from_secs(1);
        e.link_mut().crash_next_call = true;
        e.link_mut().sent.clear();
        e.drain();
        e.handle(key(5, 0x63));
        assert_eq!(e.link_mut().methods(), ["initialize", "restore_session"]);
        assert_eq!(e.attempts, 2);
        assert!(!e.connected);
        assert!(matches!(
            e.drain().last(),
            Some(Event::Result {
                consumed: false,
                ..
            })
        ));
    }

    #[test]
    fn revision_restarts_from_zero_after_reconnect() {
        let mut e = engine();
        e.link_mut().replies.insert(
            "process_key".into(),
            json!({"consumed": true, "revision": 50}),
        );
        e.handle(key(1, 0x61));
        e.link_mut().crash_next_call = true;
        e.handle(key(2, 0x62));
        e.link_mut().now += Duration::from_secs(1);
        e.link_mut().replies.insert(
            "process_key".into(),
            json!({"consumed": true, "revision": 1}),
        );
        e.handle(key(3, 0x63));
        e.drain();
        e.on_server_line(
            &json!({"jsonrpc":"2.0","method":"update_preedit","params":{"session_id":"s",
                "revision":2,"preedit":preedit_json("あ","あ","あ",1)}})
            .to_string(),
        );
        assert_eq!(e.drain().len(), 1);
    }

    #[test]
    fn backoff_grows_exponentially_and_caps() {
        assert_eq!(backoff_delay(1), Duration::from_millis(100));
        assert_eq!(backoff_delay(2), Duration::from_millis(200));
        assert_eq!(backoff_delay(4), Duration::from_millis(800));
        assert_eq!(backoff_delay(30), Duration::from_secs(5));
    }

    #[test]
    fn repeated_spawn_failures_back_off_and_notify_once() {
        let mut e = engine();
        e.link_mut().fail_spawns = 100;
        let mut notified = 0;
        for i in 0..6 {
            e.handle(key(i, 0x61));
            for ev in e.drain() {
                match ev {
                    Event::Result { consumed, .. } => assert!(!consumed),
                    Event::Notify { code, .. } => {
                        assert_eq!(code.as_deref(), Some("engine_unavailable"));
                        notified += 1;
                    }
                    _ => {}
                }
            }
            e.link_mut().now += Duration::from_secs(10);
        }
        assert_eq!(notified, 1);
        // 復旧したら接続できる
        e.link_mut().fail_spawns = 0;
        e.handle(key(99, 0x61));
        assert!(e.drain().contains(&Event::Status { connected: true }));
    }

    #[test]
    fn idle_close_marks_down_and_tick_reconnects_when_focused() {
        let mut e = engine();
        e.handle(req(r#"{"id":1,"cmd":"focus_in","session":"s"}"#));
        e.drain();
        e.on_server_closed();
        assert!(matches!(e.drain()[0], Event::Status { connected: false }));
        e.tick(); // バックオフ中
        assert_eq!(e.link_mut().spawns, 1);
        e.link_mut().now += Duration::from_secs(1);
        e.tick();
        assert_eq!(e.link_mut().spawns, 2);
    }

    #[test]
    fn focus_out_forgets_preedit_and_actions_are_forwarded() {
        let mut e = engine();
        e.link_mut().replies.insert(
            "process_key".into(),
            json!({"consumed": true, "revision": 1, "preedit": preedit_json("あ", "あ", "あ", 1)}),
        );
        e.handle(key(1, 0x61));
        e.handle(req(r#"{"id":2,"cmd":"focus_out","session":"s"}"#));
        assert!(e.store.preedit("s").is_none());
        e.handle(req(
            r#"{"id":3,"cmd":"action","session":"s","action":{"type":"set_mode","content":"hiragana"}}"#,
        ));
        let call = e.link_mut().sent.last().unwrap().clone();
        assert_eq!(call["method"], "perform_action");
        assert_eq!(call["params"]["action"]["type"], "set_mode");
    }

    #[test]
    fn select_candidate_and_retro_accept() {
        let mut e = engine();
        e.handle(req(
            r#"{"id":1,"cmd":"select_candidate","session":"s","index":11}"#,
        ));
        let call = e.link_mut().sent.last().unwrap().clone();
        assert_eq!(
            (call["method"].as_str(), call["params"]["index"].as_u64()),
            (Some("select_candidate"), Some(11))
        );
        e.link_mut().replies.insert(
            "accept_retro_review".into(),
            json!({"replace_len_utf16": 1, "text": "箸"}),
        );
        e.handle(req(
            r#"{"id":2,"cmd":"accept_retro_review","session":"s","index":0}"#,
        ));
        let ev = e.drain();
        let Event::Result {
            commit,
            delete_before,
            ..
        } = results(&ev)[1].clone()
        else {
            unreachable!()
        };
        assert_eq!((commit.as_deref(), delete_before), (Some("箸"), Some(1)));
    }

    #[test]
    fn shutdown_sends_shutdown_when_connected() {
        let mut e = engine();
        e.handle(key(1, 0x61));
        e.handle(Request {
            id: 2,
            cmd: Command::Shutdown,
        });
        assert_eq!(e.link_mut().methods().last().unwrap(), "shutdown");
    }
}
