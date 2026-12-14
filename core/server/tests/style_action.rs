//! スタイル変換の非同期実行（`StyleAction` → `StyleBackend::transform` → `update_preedit` / `notify`）。

use nagi_engine::{EngineConfig, KanaBackend, KeyContext, KeyMap, StyleBackend, StyleRequest};
use nagi_server::Server;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct Mock {
    available: bool,
    result: Result<String, String>,
    /// 立てるまで `transform` を待たせる（キャンセルの競合を作る）
    gate: Option<Arc<AtomicBool>>,
    seen: Mutex<Vec<StyleRequest>>,
}

impl Mock {
    fn new(available: bool, result: Result<String, String>) -> Arc<Self> {
        Arc::new(Mock {
            available,
            result,
            gate: None,
            seen: Mutex::new(Vec::new()),
        })
    }
}

impl StyleBackend for Mock {
    fn style_ids(&self) -> Vec<String> {
        vec!["formalize".into()]
    }
    fn is_available(&self, id: &str) -> bool {
        self.available && id == "formalize"
    }
    fn transform(&self, req: &StyleRequest) -> Result<String, String> {
        self.seen.lock().unwrap().push(req.clone());
        if let Some(gate) = &self.gate {
            while !gate.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        self.result.clone()
    }
}

fn server(style: Arc<Mock>) -> Server {
    let bindings = [(
        KeyContext::Composing,
        "Ctrl+t".into(),
        "StyleAction(formalize)".into(),
    )];
    let (keymap, _) = KeyMap::with_preset("standard", &bindings);
    let config = EngineConfig {
        keymap,
        ..EngineConfig::default()
    };
    Server::new(Arc::new(KanaBackend), "balanced", config).with_style_backend(style)
}

fn call(s: &mut Server, request: Value) -> Value {
    let lines = s.handle_line(&request.to_string());
    serde_json::from_str(&lines[0]).expect("応答は JSON")
}

fn init(s: &mut Server) -> Value {
    call(
        s,
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
            "protocol_version":1,"client_name":"t","client_version":"0","os":"linux"}}),
    )
}

fn key(s: &mut Server, id: i64, c: char) -> Value {
    call(
        s,
        json!({"jsonrpc":"2.0","id":id,"method":"process_key","params":{
            "session_id":"s","keysym":c as u32,"keycode":0,"text":c.to_string(),
            "modifiers":{},"kind":"down"}}),
    )
}

/// `Ctrl+t` を打つ（`process_key` の JSON の形は `ProcessKeyParams` に従う）
fn ctrl_t(s: &mut Server, id: i64) -> Value {
    call(
        s,
        json!({"jsonrpc":"2.0","id":id,"method":"process_key","params":{
            "session_id":"s","keysym":116,"keycode":0,"text":"",
            "modifiers":{"ctrl":true},"kind":"down"}}),
    )
}

/// 通知の行を集める（`method` が一致するもの）。`timeout` までに 1 件以上出たら返す
fn wait_notes(s: &mut Server, method: &str, timeout: Duration) -> Vec<Value> {
    let until = Instant::now() + timeout;
    let mut out = Vec::new();
    while Instant::now() < until {
        for line in s.poll_notifications() {
            let v: Value = serde_json::from_str(&line).unwrap();
            if v["method"] == method {
                out.push(v);
            }
        }
        if !out.is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    out
}

#[test]
fn capabilities_follow_backend_availability() {
    let mut s = server(Mock::new(true, Ok(String::new())));
    let r = init(&mut s);
    assert_eq!(r["result"]["capabilities"]["style_conversion"], true);
    let mut s = server(Mock::new(false, Ok(String::new())));
    let r = init(&mut s);
    assert_eq!(r["result"]["capabilities"]["style_conversion"], false);
    // 既定（モデル未設定・アクション未定義）は従来どおり false
    let mut s = Server::new(Arc::new(KanaBackend), "balanced", EngineConfig::default());
    let r = init(&mut s);
    assert_eq!(r["result"]["capabilities"]["style_conversion"], false);
}

#[test]
fn success_arrives_as_update_preedit() {
    let mock = Mock::new(true, Ok(" 本日 ".into()));
    let mut s = server(mock.clone());
    init(&mut s);
    key(&mut s, 2, 'k');
    key(&mut s, 20, 'a');
    let r = ctrl_t(&mut s, 3);
    assert_eq!(r["result"]["consumed"], true);
    let notes = wait_notes(&mut s, "update_preedit", Duration::from_secs(5));
    assert_eq!(notes.len(), 1, "update_preedit が 1 件届く");
    assert_eq!(notes[0]["params"]["preedit"]["text"], "本日");
    let seen = mock.seen.lock().unwrap();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].style_id, "formalize");
}

#[test]
fn failure_arrives_as_notice_and_keeps_input() {
    let mut s = server(Mock::new(true, Err("モデルが未設定です".into())));
    init(&mut s);
    key(&mut s, 2, 'k');
    key(&mut s, 20, 'a');
    ctrl_t(&mut s, 3);
    let notes = wait_notes(&mut s, "notify", Duration::from_secs(5));
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0]["params"]["code"], "style_error");
    assert_eq!(notes[0]["params"]["message"], "モデルが未設定です");
    // 入力は失われない: 続けて確定すると元の読みが出る
    let r = call(
        &mut s,
        json!({"jsonrpc":"2.0","id":9,"method":"perform_action","params":{
            "session_id":"s","action":{"type":"enter"}}}),
    );
    assert!(
        r["result"]["commit"]
            .as_str()
            .is_some_and(|c| !c.is_empty())
    );
}

#[test]
fn cancel_while_running_discards_late_result() {
    let gate = Arc::new(AtomicBool::new(false));
    let mock = Arc::new(Mock {
        available: true,
        result: Ok("本日".into()),
        gate: Some(gate.clone()),
        seen: Mutex::new(Vec::new()),
    });
    let mut s = server(mock);
    init(&mut s);
    key(&mut s, 2, 'k');
    key(&mut s, 20, 'a');
    ctrl_t(&mut s, 3);
    // 実行中に Esc でキャンセルしてから、結果を返させる
    call(
        &mut s,
        json!({"jsonrpc":"2.0","id":4,"method":"perform_action","params":{
            "session_id":"s","action":{"type":"cancel"}}}),
    );
    gate.store(true, Ordering::SeqCst);
    let notes = wait_notes(&mut s, "update_preedit", Duration::from_millis(500));
    assert!(notes.is_empty(), "取り消した結果は届かない: {notes:?}");
}
