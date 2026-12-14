//! スタイル変換（`Action::StyleAction`）の状態機械（設計書 §4.9・§4.12）。

use nagi_engine::{
    Action, CommitContext, CommitObserver, CommittedSegment, Engine, EngineConfig, KeyContext,
    KeyMap, MockBackend, StateKind, parse_action, parse_key,
};
use nagi_protocol::view::SegmentKind;
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Recorder {
    kinds: Mutex<Vec<SegmentKind>>,
}

impl CommitObserver for Recorder {
    fn on_commit(&self, _ctx: &CommitContext<'_>, segments: &[CommittedSegment]) {
        self.kinds
            .lock()
            .unwrap()
            .extend(segments.iter().map(|s| s.kind));
    }
    fn on_forget(&self, _ctx: &CommitContext<'_>, _reading: &str, _surface: &str) -> bool {
        false
    }
}

fn engine() -> (Engine, Arc<Recorder>) {
    let backend = MockBackend::new()
        .with_sentence("きょう", vec![("きょう", vec!["今日", "京"])])
        .with_sentence("あした", vec![("あした", vec!["明日"])])
        .with_sentence(
            "きょうあしたきょう",
            vec![
                ("きょう", vec!["今日"]),
                ("あした", vec!["明日"]),
                ("きょう", vec!["今日"]),
            ],
        );
    let bindings: Vec<_> = [KeyContext::Composing, KeyContext::Converting]
        .into_iter()
        .map(|c| {
            (
                c,
                "Ctrl+t".to_string(),
                "StyleAction(formalize)".to_string(),
            )
        })
        .collect();
    let (keymap, warnings) = KeyMap::with_preset("standard", &bindings);
    assert!(warnings.is_empty(), "{warnings:?}");
    let config = EngineConfig {
        keymap,
        persona: Some("丁寧".into()),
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

fn kind(e: &Engine) -> StateKind {
    e.snapshot("s").unwrap().state
}

fn text(e: &Engine) -> String {
    e.snapshot("s").unwrap().preedit.text
}

#[test]
fn parse_style_action() {
    assert_eq!(
        parse_action("StyleAction(formalize)"),
        Ok(Action::StyleAction("formalize".into()))
    );
    assert_eq!(
        parse_action("StyleAction:formalize"),
        Ok(Action::StyleAction("formalize".into()))
    );
    assert!(parse_action("StyleAction()").is_err());
    let a = Action::StyleAction("x".into());
    assert_eq!(parse_action(&a.to_string()), Ok(a));
}

#[test]
fn from_composing_whole_text_then_apply_and_undo() {
    let (mut e, rec) = engine();
    type_str(&mut e, "kyou");
    press(&mut e, "Ctrl+t");
    assert_eq!(kind(&e), StateKind::StyleAction);
    let req = e.take_style_request().expect("要求が積まれる");
    assert_eq!(
        (
            req.style_id.as_str(),
            req.text.as_str(),
            req.persona.as_deref()
        ),
        ("formalize", "きょう", Some("丁寧"))
    );
    assert!(!req.secure_input);
    assert!(e.take_style_request().is_none());
    let out = e
        .apply_style_result("s", req.revision, Ok("  本日  ".into()))
        .unwrap();
    assert!(out.error.is_none());
    assert_eq!(kind(&e), StateKind::Converting);
    assert_eq!(text(&e), "本日");
    // Backspace で元へ戻る（Undo）
    press(&mut e, "Backspace");
    assert_eq!(kind(&e), StateKind::Converting);
    assert_eq!(text(&e), "きょう");
    // 再度適用して確定: 学習の対象外（kind = Styled）
    press(&mut e, "Ctrl+t");
    let req = e.take_style_request().unwrap();
    e.apply_style_result("s", req.revision, Ok("本日".into()));
    let r = press(&mut e, "Enter");
    assert_eq!(r.commit.as_deref(), Some("本日"));
    assert_eq!(rec.kinds.lock().unwrap().as_slice(), [SegmentKind::Styled]);
}

#[test]
fn escape_on_styled_undoes() {
    let (mut e, _) = engine();
    type_str(&mut e, "kyou");
    press(&mut e, "Ctrl+t");
    let req = e.take_style_request().unwrap();
    e.apply_style_result("s", req.revision, Ok("本日".into()));
    press(&mut e, "Esc");
    assert_eq!(text(&e), "きょう");
}

#[test]
fn cancel_discards_late_result() {
    let (mut e, _) = engine();
    type_str(&mut e, "kyou");
    press(&mut e, "Ctrl+t");
    let req = e.take_style_request().unwrap();
    // 実行中のほかのキーは消費されるだけで、入力は変わらない
    let r = press(&mut e, "a");
    assert!(r.consumed);
    assert_eq!(kind(&e), StateKind::StyleAction);
    assert_eq!(text(&e), "きょう");
    press(&mut e, "Esc");
    assert_eq!(kind(&e), StateKind::Composing);
    assert_eq!(text(&e), "きょう");
    assert!(
        e.apply_style_result("s", req.revision, Ok("本日".into()))
            .is_none()
    );
    assert_eq!(text(&e), "きょう");
}

#[test]
fn stale_revision_ignored_and_newer_applies() {
    let (mut e, _) = engine();
    type_str(&mut e, "kyou");
    press(&mut e, "Ctrl+t");
    let old = e.take_style_request().unwrap();
    press(&mut e, "Esc");
    press(&mut e, "Ctrl+t");
    let new = e.take_style_request().unwrap();
    assert_ne!(old.revision, new.revision);
    assert!(
        e.apply_style_result("s", old.revision, Ok("古".into()))
            .is_none()
    );
    assert_eq!(kind(&e), StateKind::StyleAction);
    assert!(
        e.apply_style_result("s", new.revision, Ok("新".into()))
            .is_some()
    );
    assert_eq!(text(&e), "新");
}

#[test]
fn error_restores_original() {
    let (mut e, _) = engine();
    type_str(&mut e, "kyou");
    press(&mut e, "Ctrl+t");
    let req = e.take_style_request().unwrap();
    let out = e
        .apply_style_result("s", req.revision, Err("モデルが未設定です".into()))
        .unwrap();
    assert_eq!(out.error.as_deref(), Some("モデルが未設定です"));
    assert_eq!(kind(&e), StateKind::Composing);
    assert_eq!(text(&e), "きょう");
    // 空の結果も失敗として扱う
    press(&mut e, "Ctrl+t");
    let req = e.take_style_request().unwrap();
    let out = e
        .apply_style_result("s", req.revision, Ok("  ".into()))
        .unwrap();
    assert!(out.error.is_some());
    assert_eq!(text(&e), "きょう");
}

#[test]
fn converting_single_focus_uses_whole_text_and_range_uses_selection() {
    let (mut e, _) = engine();
    type_str(&mut e, "kyouasitakyou");
    press(&mut e, "Space");
    assert_eq!(kind(&e), StateKind::Converting);
    let whole_text = text(&e);
    // 単一注目: 全文
    press(&mut e, "Ctrl+t");
    assert_eq!(e.take_style_request().unwrap().text, whole_text);
    press(&mut e, "Esc");
    assert_eq!(kind(&e), StateKind::Converting);
    // 複数文節を選択すると、選択範囲だけが対象で、結果は選択範囲だけを置き換える
    press(&mut e, "Ctrl+Shift+Right");
    {
        assert_eq!(kind(&e), StateKind::RangeSelecting);
        press(&mut e, "Ctrl+t");
        let req = e.take_style_request().unwrap();
        assert_eq!(kind(&e), StateKind::StyleAction);
        assert_eq!(req.text, "今日明日");
        e.apply_style_result("s", req.revision, Ok("★".into()));
        assert_eq!(text(&e), "★今日");
        press(&mut e, "Backspace");
        assert_eq!(text(&e), whole_text);
    }
}

#[test]
fn nothing_to_style_in_direct() {
    let (mut e, _) = engine();
    let r = press(&mut e, "Ctrl+t");
    assert!(!r.consumed);
    assert!(e.take_style_request().is_none());
    assert_eq!(kind(&e), StateKind::Direct);
}

#[test]
fn secure_input_flag_is_passed() {
    let (mut e, _) = engine();
    e.set_context(
        "s",
        &nagi_protocol::methods::SetContextParams {
            session_id: "s".into(),
            surrounding_text: None,
            app_id: None,
            secure_input: Some(true),
        },
    );
    type_str(&mut e, "kyou");
    press(&mut e, "Ctrl+t");
    assert!(e.take_style_request().unwrap().secure_input);
}
