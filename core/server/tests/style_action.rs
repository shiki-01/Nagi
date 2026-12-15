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

/// `Ctrl+t` を打ち、応答と同時返却された通知（モックが即座に完了した場合に `handle_line` 末尾で
/// 回収されることがある）の両方を返す
fn ctrl_t_with_notes(s: &mut Server, id: i64) -> (Value, Vec<Value>) {
    let req = json!({"jsonrpc":"2.0","id":id,"method":"process_key","params":{
        "session_id":"s","keysym":116,"keycode":0,"text":"",
        "modifiers":{"ctrl":true},"kind":"down"}});
    let lines = s.handle_line(&req.to_string());
    let mut parsed = lines
        .into_iter()
        .map(|l| serde_json::from_str::<Value>(&l).expect("応答は JSON"));
    let resp = parsed.next().expect("応答がある");
    (resp, parsed.collect())
}

/// `timeout` までに届いた通知（`initial` の分＋`poll_notifications`）をすべて集め、
/// `stop` が真になるまで待つ
fn collect_all_until<F: Fn(&[Value]) -> bool>(
    s: &mut Server,
    initial: &[Value],
    timeout: Duration,
    stop: F,
) -> Vec<Value> {
    let mut out: Vec<Value> = initial.to_vec();
    if stop(&out) {
        return out;
    }
    let until = Instant::now() + timeout;
    while Instant::now() < until {
        for line in s.poll_notifications() {
            let v: Value = serde_json::from_str(&line).unwrap();
            out.push(v);
        }
        if stop(&out) {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    out
}

/// 通知の行を集める（`method` が一致するもの）。`initial` に既に含まれていればそれを返し、
/// なければ `timeout` まで `poll_notifications` を待つ
fn wait_notes(s: &mut Server, initial: &[Value], method: &str, timeout: Duration) -> Vec<Value> {
    collect_all_until(s, initial, timeout, |out| {
        out.iter().any(|v| v["method"] == method)
    })
    .into_iter()
    .filter(|v| v["method"] == method)
    .collect()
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
    let (r, initial) = ctrl_t_with_notes(&mut s, 3);
    assert_eq!(r["result"]["consumed"], true);
    let all = collect_all_until(&mut s, &initial, Duration::from_secs(5), |out| {
        out.iter().any(|v| v["method"] == "update_preedit")
            && out
                .iter()
                .any(|v| v["method"] == "notify" && v["params"]["code"] == "style_done")
    });
    let notes: Vec<&Value> = all
        .iter()
        .filter(|v| v["method"] == "update_preedit")
        .collect();
    assert_eq!(notes.len(), 1, "update_preedit が 1 件届く");
    assert_eq!(notes[0]["params"]["preedit"]["text"], "本日");
    let notifies: Vec<&Value> = all.iter().filter(|v| v["method"] == "notify").collect();
    let codes: Vec<&str> = notifies
        .iter()
        .filter_map(|v| v["params"]["code"].as_str())
        .collect();
    assert_eq!(codes, ["style_pending", "style_done"]);
    assert_eq!(notifies[0]["params"]["level"], "info");
    assert_eq!(
        notifies[0]["params"]["message"],
        "スタイル変換中…（Esc でキャンセル）"
    );
    assert_eq!(notifies[1]["params"]["level"], "info");
    assert_eq!(notifies[1]["params"]["message"], "");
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
    let (_, initial) = ctrl_t_with_notes(&mut s, 3);
    let all = collect_all_until(&mut s, &initial, Duration::from_secs(5), |n| {
        n.iter()
            .any(|v| v["method"] == "notify" && v["params"]["code"] == "style_error")
    });
    let notes: Vec<&Value> = all.iter().filter(|v| v["method"] == "notify").collect();
    let codes: Vec<&str> = notes
        .iter()
        .filter_map(|v| v["params"]["code"].as_str())
        .collect();
    assert_eq!(codes, ["style_pending", "style_done", "style_error"]);
    assert_eq!(notes[2]["params"]["message"], "モデルが未設定です");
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
    let (_, initial) = ctrl_t_with_notes(&mut s, 3);
    let start_codes: Vec<&str> = initial
        .iter()
        .filter(|v| v["method"] == "notify")
        .filter_map(|v| v["params"]["code"].as_str())
        .collect();
    assert_eq!(start_codes, ["style_pending"]);
    // 実行中に Esc でキャンセルすると即座に style_done が届く
    let cancel_lines = s.handle_line(
        &json!({"jsonrpc":"2.0","id":4,"method":"perform_action","params":{
            "session_id":"s","action":{"type":"cancel"}}})
        .to_string(),
    );
    let cancel_notes: Vec<Value> = cancel_lines
        .iter()
        .skip(1)
        .map(|l| serde_json::from_str::<Value>(l).unwrap())
        .collect();
    let cancel_codes: Vec<&str> = cancel_notes
        .iter()
        .filter(|v| v["method"] == "notify")
        .filter_map(|v| v["params"]["code"].as_str())
        .collect();
    assert_eq!(cancel_codes, ["style_done"]);
    // ゲートを開放しても update_preedit や重複した style_done は届かない
    gate.store(true, Ordering::SeqCst);
    let notes = wait_notes(
        &mut s,
        &initial,
        "update_preedit",
        Duration::from_millis(500),
    );
    assert!(notes.is_empty(), "取り消した結果は届かない: {notes:?}");
    let late_notes: Vec<Value> =
        collect_all_until(&mut s, &[], Duration::from_millis(100), |_| false)
            .into_iter()
            .filter(|v| v["method"] == "notify")
            .collect();
    assert!(late_notes.is_empty(), "重複通知は届かない: {late_notes:?}");
}

#[test]
fn cancel_signals_running_transform() {
    let gate = Arc::new(AtomicBool::new(false));
    let mock = Arc::new(Mock {
        available: true,
        result: Ok("本日".into()),
        gate: Some(gate.clone()),
        seen: Mutex::new(Vec::new()),
    });
    let mut s = server(mock.clone());
    init(&mut s);
    key(&mut s, 2, 'k');
    key(&mut s, 20, 'a');
    ctrl_t_with_notes(&mut s, 3);
    let token = loop {
        if let Some(r) = mock.seen.lock().unwrap().first() {
            break r.cancel.clone();
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    assert!(!token.is_cancelled(), "実行中は立たない");
    call(
        &mut s,
        json!({"jsonrpc":"2.0","id":4,"method":"perform_action","params":{
            "session_id":"s","action":{"type":"cancel"}}}),
    );
    assert!(token.is_cancelled(), "Esc で推論側へ取り消しが伝わる");
    gate.store(true, Ordering::SeqCst);
}
