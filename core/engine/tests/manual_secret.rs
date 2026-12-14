//! 手動シークレットモード（`Action::ToggleSecret`）。secure input と同じ基準で学習などを止め、
//! `set_context` の上書きとは独立に保たれる（設計書 §4.9・§4.11）。

use nagi_engine::{
    CommitContext, CommitObserver, CommittedSegment, Engine, EngineConfig, KeyContext, KeyMap,
    MockBackend, StateKind, parse_key,
};
use nagi_protocol::methods::SetContextParams;
use std::sync::{Arc, Mutex};

/// 確定の通知のときの secure input（= observer が学習を止めるかの判断材料）を記録する
#[derive(Default)]
struct Recorder {
    commits: Mutex<Vec<bool>>,
}

impl CommitObserver for Recorder {
    fn on_commit(&self, ctx: &CommitContext<'_>, _segments: &[CommittedSegment]) {
        self.commits.lock().unwrap().push(ctx.secure_input);
    }
    fn on_forget(&self, _ctx: &CommitContext<'_>, _reading: &str, _surface: &str) -> bool {
        false
    }
}

fn engine() -> (Engine, Arc<Recorder>) {
    let backend = MockBackend::new().with_sentence("きょう", vec![("きょう", vec!["今日", "京"])]);
    let bindings: Vec<_> = [
        KeyContext::Direct,
        KeyContext::Composing,
        KeyContext::Converting,
    ]
    .into_iter()
    .map(|c| (c, "Ctrl+s".to_string(), "ToggleSecret".to_string()))
    .collect();
    let (keymap, warnings) = KeyMap::with_preset("standard", &bindings);
    assert!(warnings.is_empty(), "{warnings:?}");
    let config = EngineConfig {
        keymap,
        ..EngineConfig::default()
    };
    let mut e = Engine::new(Arc::new(backend), config);
    let rec = Arc::new(Recorder::default());
    e.set_commit_observer(rec.clone());
    (e, rec)
}

fn press(e: &mut Engine, key: &str) -> nagi_protocol::ProcessKeyResult {
    e.process_key("s", &parse_key(key).unwrap())
}

fn type_str(e: &mut Engine, keys: &str) {
    for c in keys.chars() {
        press(e, &c.to_string());
    }
}

fn set_secure(e: &mut Engine, secure: bool) {
    e.set_context(
        "s",
        &SetContextParams {
            session_id: "s".into(),
            surrounding_text: None,
            app_id: None,
            secure_input: Some(secure),
        },
    );
}

#[test]
fn manual_secret_marks_commits_secure_and_toggles_back() {
    let (mut e, rec) = engine();
    // 入力中に ON にしても、入力内容は壊れない
    type_str(&mut e, "kyou");
    let r = press(&mut e, "Ctrl+s");
    assert!(r.consumed);
    assert_eq!(e.snapshot("s").unwrap().state, StateKind::Composing);
    assert_eq!(e.composing_reading("s").as_deref(), Some("きょう"));
    press(&mut e, "Space");
    press(&mut e, "Enter");
    // 変換中に OFF に戻す
    type_str(&mut e, "kyou");
    press(&mut e, "Space");
    assert_eq!(e.snapshot("s").unwrap().state, StateKind::Converting);
    let r = press(&mut e, "Ctrl+s");
    assert!(r.consumed);
    assert_eq!(e.snapshot("s").unwrap().state, StateKind::Converting);
    press(&mut e, "Enter");
    assert_eq!(*rec.commits.lock().unwrap(), [true, false]);
}

#[test]
fn manual_secret_survives_set_context() {
    let (mut e, rec) = engine();
    type_str(&mut e, "kyou");
    press(&mut e, "Ctrl+s");
    // フロントが secure_input=false を報告しても、手動シークレットは解除されない
    set_secure(&mut e, false);
    press(&mut e, "Space");
    press(&mut e, "Enter");
    assert_eq!(*rec.commits.lock().unwrap(), [true]);
    // secure input も手動も OFF で初めて学習対象に戻る
    set_secure(&mut e, true);
    press(&mut e, "Ctrl+s"); // 手動を OFF にしても secure input が残る
    type_str(&mut e, "kyou");
    press(&mut e, "Space");
    press(&mut e, "Enter");
    set_secure(&mut e, false);
    type_str(&mut e, "kyou");
    press(&mut e, "Space");
    press(&mut e, "Enter");
    assert_eq!(*rec.commits.lock().unwrap(), [true, true, false]);
}

#[test]
fn manual_secret_toggles_in_direct_state() {
    let (mut e, rec) = engine();
    assert_eq!(e.snapshot("s").map(|x| x.state), None);
    let r = press(&mut e, "Ctrl+s");
    assert!(r.consumed, "Direct でも消費して切り替わる");
    assert_eq!(e.snapshot("s").unwrap().state, StateKind::Direct);
    type_str(&mut e, "kyou");
    press(&mut e, "Space");
    press(&mut e, "Enter");
    press(&mut e, "Ctrl+s");
    type_str(&mut e, "kyou");
    press(&mut e, "Space");
    press(&mut e, "Enter");
    assert_eq!(*rec.commits.lock().unwrap(), [true, false]);
}
