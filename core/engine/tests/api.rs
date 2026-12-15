//! `Engine` の公開 API（差分・revision・セッション・文脈）のテスト

use nagi_engine::{Engine, EngineConfig, KanaBackend, StateKind, parse_key};
use nagi_protocol::methods::{SetContextParams, SurroundingText};
use nagi_protocol::view::InputMode;
use std::sync::Arc;

fn engine() -> Engine {
    Engine::new(Arc::new(KanaBackend), EngineConfig::default())
}

fn press(e: &mut Engine, session: &str, key: &str) -> nagi_protocol::ProcessKeyResult {
    e.process_key(session, &parse_key(key).unwrap())
}

#[test]
fn revision_increases_only_when_something_changes() {
    let mut e = engine();
    let r0 = press(&mut e, "s", "Space"); // Direct の Space は素通し・変化なし
    assert!(!r0.consumed);
    assert!(r0.preedit.is_none() && r0.candidates.is_none() && r0.mode.is_none());
    let r1 = press(&mut e, "s", "k");
    let r2 = press(&mut e, "s", "a");
    assert!(r1.revision > r0.revision);
    assert!(r2.revision > r1.revision);
    // 何も変わらないキー（Composing 中の Up は消費のみ）
    let r3 = press(&mut e, "s", "Up");
    assert!(r3.consumed);
    assert_eq!(r3.revision, r2.revision);
    assert!(r3.preedit.is_none());
    // 確定だけでも revision は進む
    let r4 = press(&mut e, "s", "Enter");
    assert_eq!(r4.commit.as_deref(), Some("か"));
    assert!(r4.revision > r3.revision);
}

#[test]
fn flags_changed_never_changes_state() {
    let mut e = engine();
    press(&mut e, "s", "k");
    let mut key = parse_key("Eisu").unwrap();
    key.kind = nagi_protocol::KeyKind::FlagsChanged;
    let before = e.snapshot("s").unwrap();
    let r = e.process_key("s", &key);
    assert!(!r.consumed);
    assert_eq!(e.snapshot("s").unwrap(), before);
}

fn flags(sym: &str, meta: bool) -> nagi_protocol::KeyEvent {
    let mut key = parse_key("Eisu").unwrap();
    key.keysym = match sym {
        "super_r" => nagi_protocol::key::keysym::SUPER_R,
        _ => nagi_protocol::key::keysym::SHIFT_L,
    };
    key.kind = nagi_protocol::KeyKind::FlagsChanged;
    key.modifiers.meta = meta;
    key
}

#[test]
fn right_command_tap_switches_to_hiragana() {
    let mut e = engine();
    press(&mut e, "s", "Eisu");
    assert_eq!(e.snapshot("s").unwrap().mode, InputMode::Alphanumeric);
    // 押下だけでは何も起きない
    let down = e.process_key("s", &flags("super_r", true));
    assert!(!down.consumed);
    assert_eq!(e.snapshot("s").unwrap().mode, InputMode::Alphanumeric);
    // 離すとかなモード。修飾キーの変化そのものは消費しない
    let up = e.process_key("s", &flags("super_r", false));
    assert!(!up.consumed);
    assert_eq!(e.snapshot("s").unwrap().mode, InputMode::Hiragana);
    assert_eq!(up.mode, Some(InputMode::Hiragana));
}

#[test]
fn right_command_with_other_key_is_not_a_tap() {
    let mut e = engine();
    press(&mut e, "s", "Eisu");
    // ⌘C のように他のキーを挟んだら単独タップではない
    e.process_key("s", &flags("super_r", true));
    press(&mut e, "s", "Meta+c");
    e.process_key("s", &flags("super_r", false));
    assert_eq!(e.snapshot("s").unwrap().mode, InputMode::Alphanumeric);
    // 他の修飾キーを挟んだ場合も同じ
    e.process_key("s", &flags("super_r", true));
    e.process_key("s", &flags("shift_l", true));
    e.process_key("s", &flags("super_r", false));
    assert_eq!(e.snapshot("s").unwrap().mode, InputMode::Alphanumeric);
    // 押下を見ていない離上（フォーカス移動など）は何もしない
    e.process_key("s", &flags("super_r", false));
    assert_eq!(e.snapshot("s").unwrap().mode, InputMode::Alphanumeric);
}

#[test]
fn sessions_are_isolated_and_can_end() {
    let mut e = engine();
    press(&mut e, "a", "k");
    press(&mut e, "b", "Eisu");
    assert_eq!(e.snapshot("a").unwrap().state, StateKind::Composing);
    assert_eq!(e.snapshot("b").unwrap().mode, InputMode::Alphanumeric);
    assert_eq!(e.snapshot("a").unwrap().mode, InputMode::Hiragana);
    assert!(e.snapshot("c").is_none());
    e.end_session("a");
    assert!(e.snapshot("a").is_none());
    // 終了後に同じ ID を使うと新しいセッションになる
    let r = press(&mut e, "a", "k");
    assert_eq!(r.preedit.unwrap().text, "k");
}

#[test]
fn focus_out_commits_pending_n_as_kana() {
    let mut e = engine();
    press(&mut e, "s", "k");
    press(&mut e, "s", "a");
    press(&mut e, "s", "n");
    let r = e.focus_out("s");
    assert!(r.consumed);
    assert_eq!(r.commit.as_deref(), Some("かん"));
    assert_eq!(e.snapshot("s").unwrap().state, StateKind::Direct);
    // Direct での focus_out は何もしない
    let r = e.focus_out("s");
    assert!(r.commit.is_none() && r.preedit.is_none());
}

#[test]
fn surrounding_text_feeds_left_context_unless_secure() {
    use std::sync::Mutex;
    struct Spy(Mutex<Vec<String>>);
    impl nagi_engine::ConversionBackend for Spy {
        fn name(&self) -> &str {
            "spy"
        }
        fn convert_sentence(&self, reading: &str, left: &str) -> Vec<nagi_engine::BackendSegment> {
            self.0.lock().unwrap().push(left.to_string());
            KanaBackend.convert_sentence(reading, left)
        }
        fn segment_candidates(
            &self,
            _: &str,
            _: &str,
            _: usize,
        ) -> Vec<nagi_engine::BackendCandidate> {
            Vec::new()
        }
    }
    let spy = Arc::new(Spy(Mutex::new(Vec::new())));
    let mut e = Engine::new(spy.clone(), EngineConfig::default());
    let ctx = |text: &str, cursor: u32, secure: Option<bool>| SetContextParams {
        session_id: "s".into(),
        surrounding_text: Some(SurroundingText {
            text: text.into(),
            cursor,
        }),
        app_id: None,
        secure_input: secure,
    };
    // カーソル手前（UTF-16 の 5 単位 = 「私の名前は」）だけが左文脈になる
    e.set_context("s", &ctx("私の名前はほげ", 5, None));
    press(&mut e, "s", "a");
    press(&mut e, "s", "Space");
    assert_eq!(spy.0.lock().unwrap().last().unwrap(), "私の名前は");
    press(&mut e, "s", "Escape");
    press(&mut e, "s", "Escape");
    // secure input 中は文脈を持たない（以降の文脈も保存しない）
    e.set_context("s", &ctx("秘密", 2, Some(true)));
    press(&mut e, "s", "a");
    press(&mut e, "s", "Space");
    assert_eq!(spy.0.lock().unwrap().last().unwrap(), "");
    press(&mut e, "s", "Escape");
    press(&mut e, "s", "Escape");
    e.set_context("s", &ctx("別の文", 3, None));
    press(&mut e, "s", "a");
    press(&mut e, "s", "Space");
    assert_eq!(spy.0.lock().unwrap().last().unwrap(), "");
}

#[test]
fn multi_scalar_text_is_inserted_whole() {
    let mut e = engine();
    let mut key = parse_key("a").unwrap();
    key.keysym = 0;
    key.text = "👨\u{200d}👩".to_string();
    let r = e.process_key("s", &key);
    assert!(r.consumed);
    assert_eq!(r.preedit.unwrap().text, "👨\u{200d}👩");
}

#[test]
fn engine_is_send() {
    fn assert_send<T: Send>() {}
    assert_send::<Engine>();
}

// ---- 確定の通知（学習）と設定の差し替え ----

use nagi_engine::{
    BackendCandidate, BackendSegment, BackendSentence, CommitContext, CommitObserver,
    CommittedSegment, Completion, ConversionBackend, InitialView, MockBackend,
};
use nagi_protocol::view::{CandidateSource, SegmentKind};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// (セッション ID, アプリ ID, secure input, 確定した文節)
type CommitRecord = (String, Option<String>, bool, Vec<CommittedSegment>);

#[derive(Default)]
struct Recorder {
    commits: Mutex<Vec<CommitRecord>>,
    forgets: Mutex<Vec<(String, String)>>,
    forget_result: Mutex<bool>,
}

impl CommitObserver for Recorder {
    fn on_commit(&self, ctx: &CommitContext<'_>, segments: &[CommittedSegment]) {
        self.commits.lock().unwrap().push((
            ctx.session_id.to_string(),
            ctx.app_id.map(str::to_string),
            ctx.secure_input,
            segments.to_vec(),
        ));
    }

    fn on_forget(&self, _ctx: &CommitContext<'_>, reading: &str, surface: &str) -> bool {
        self.forgets
            .lock()
            .unwrap()
            .push((reading.to_string(), surface.to_string()));
        *self.forget_result.lock().unwrap()
    }
}

/// `convert_sentence` の呼び出し（reading, left_context）を記録するテスト用バックエンド。
/// 登録した reading にはその表記を返し、無ければ読みをそのまま返す
#[derive(Default)]
struct ChunkRecordingBackend {
    calls: Mutex<Vec<(String, String)>>,
    table: std::collections::HashMap<String, String>,
}

impl ChunkRecordingBackend {
    fn new() -> Self {
        Self::default()
    }

    fn with_chunk(mut self, reading: &str, surface: &str) -> Self {
        self.table.insert(reading.to_string(), surface.to_string());
        self
    }

    fn calls(&self) -> Vec<(String, String)> {
        self.calls.lock().unwrap().clone()
    }
}

impl ConversionBackend for ChunkRecordingBackend {
    fn name(&self) -> &str {
        "chunk-recording"
    }

    fn convert_sentence(&self, reading: &str, left_context: &str) -> Vec<BackendSegment> {
        self.calls
            .lock()
            .unwrap()
            .push((reading.to_string(), left_context.to_string()));
        let surface = self
            .table
            .get(reading)
            .cloned()
            .unwrap_or_else(|| reading.to_string());
        vec![BackendSegment {
            reading: reading.to_string(),
            surface,
            sources: vec![],
        }]
    }

    fn segment_candidates(&self, _: &str, _: &str, _: usize) -> Vec<BackendCandidate> {
        Vec::new()
    }
}

fn mock_engine() -> (Engine, Arc<Recorder>) {
    let backend = MockBackend::new().with_sentence(
        "きょうはいい",
        vec![
            ("きょうは", vec!["今日は", "京は"]),
            ("いい", vec!["いい", "良い"]),
        ],
    );
    let mut e = Engine::new(Arc::new(backend), EngineConfig::default());
    let rec = Arc::new(Recorder::default());
    e.set_commit_observer(rec.clone());
    (e, rec)
}

fn type_str(e: &mut Engine, session: &str, keys: &str) {
    for c in keys.chars() {
        press(e, session, &c.to_string());
    }
}

#[test]
fn observer_receives_converted_segments_with_left_context() {
    let (mut e, rec) = mock_engine();
    e.set_context(
        "s",
        &SetContextParams {
            session_id: "s".into(),
            surrounding_text: Some(SurroundingText {
                text: "私は".into(),
                cursor: 2,
            }),
            app_id: Some("com.example.editor".into()),
            secure_input: None,
        },
    );
    type_str(&mut e, "s", "kyouhaii");
    press(&mut e, "s", "Space");
    press(&mut e, "s", "Space"); // 候補窓で「京は」を選ぶ
    assert_eq!(e.snapshot("s").unwrap().preedit.segments[0].surface, "京は");
    press(&mut e, "s", "Enter");
    let commits = rec.commits.lock().unwrap();
    assert_eq!(commits.len(), 1);
    let (session, app, secure, segs) = &commits[0];
    assert_eq!(
        (session.as_str(), app.as_deref(), *secure),
        ("s", Some("com.example.editor"), false)
    );
    assert_eq!(segs.len(), 2);
    assert_eq!(
        (segs[0].reading.as_str(), segs[0].surface.as_str()),
        ("きょうは", "京は")
    );
    assert_eq!(segs[0].left_context, "私は");
    assert_eq!(
        segs[1].left_context, "私は京は",
        "前の文節の確定表記が文脈に入る"
    );
    assert_eq!(segs[0].kind, SegmentKind::Japanese);
}

#[test]
fn observer_is_not_called_without_conversion() {
    let (mut e, rec) = mock_engine();
    type_str(&mut e, "s", "ka");
    press(&mut e, "s", "Enter"); // 変換せずに確定
    type_str(&mut e, "s", "ka");
    e.focus_out("s");
    type_str(&mut e, "s", "ka");
    press(&mut e, "s", "Escape");
    assert!(rec.commits.lock().unwrap().is_empty());
}

#[test]
fn observer_sees_secure_input_flag() {
    let (mut e, rec) = mock_engine();
    e.set_context(
        "s",
        &SetContextParams {
            session_id: "s".into(),
            surrounding_text: None,
            app_id: None,
            secure_input: Some(true),
        },
    );
    type_str(&mut e, "s", "ka");
    press(&mut e, "s", "Space");
    press(&mut e, "s", "Enter");
    let commits = rec.commits.lock().unwrap();
    assert_eq!(commits.len(), 1);
    assert!(
        commits[0].2,
        "secure input 中であることが observer に伝わる"
    );
}

#[test]
fn ctrl_delete_asks_observer_to_forget_and_rebuilds_candidates() {
    let (mut e, rec) = mock_engine();
    type_str(&mut e, "s", "kyouhaii");
    press(&mut e, "s", "Space");
    press(&mut e, "s", "Space"); // 候補窓を出す（選択は「京は」）
    // 忘れられなければ候補は変わらない
    let before = e.snapshot("s").unwrap().candidates;
    press(&mut e, "s", "Ctrl+Delete");
    assert_eq!(
        *rec.forgets.lock().unwrap(),
        [("きょうは".to_string(), "京は".to_string())]
    );
    assert_eq!(e.snapshot("s").unwrap().candidates, before);
    // 忘れられたら候補一覧を作り直し、窓は開いたまま・選択表記は維持
    *rec.forget_result.lock().unwrap() = true;
    let r = press(&mut e, "s", "Ctrl+Delete");
    assert!(r.consumed);
    let snap = e.snapshot("s").unwrap();
    assert!(snap.candidates.visible);
    assert_eq!(snap.candidates.items[0].surface, "京は");
    assert_eq!(snap.candidates.selected, 0);
    // Composing / Direct では何も起きない
    press(&mut e, "s", "Escape");
    let n = rec.forgets.lock().unwrap().len();
    press(&mut e, "s", "Ctrl+Delete");
    assert_eq!(rec.forgets.lock().unwrap().len(), n);
}

#[test]
fn update_config_applies_to_existing_sessions() {
    use nagi_romaji::{PunctuationStyle, ShiftLetterMode};
    let mut e = engine();
    press(&mut e, "s", "k");
    press(&mut e, "s", "a");
    assert_eq!(press(&mut e, "s", ",").preedit.unwrap().text, "か、");
    let config = EngineConfig {
        punctuation: PunctuationStyle::Western,
        shift_letter: ShiftLetterMode::SingleUpper,
        page_size: 5,
        ..EngineConfig::default()
    };
    e.update_config(config);
    assert_eq!(e.config().page_size, 5);
    assert_eq!(press(&mut e, "s", ",").preedit.unwrap().text, "か、，");
    // 新しいセッションでも新設定
    assert_eq!(press(&mut e, "t", ",").preedit.unwrap().text, "，");
    assert_eq!(e.snapshot("t").unwrap().candidates.page_size, 5);
}

// ---- select_candidate（絶対インデックス） ----

#[test]
fn select_candidate_picks_absolute_index_and_closes_window() {
    let (mut e, _rec) = mock_engine();
    type_str(&mut e, "s", "kyouhaii");
    press(&mut e, "s", "Space");
    // 候補ウィンドウを開かずに、絶対 index=1（2番目の候補 "京は"）を直接選択できる
    let r = e.select_candidate("s", 1);
    assert!(r.consumed);
    let snap = e.snapshot("s").unwrap();
    assert_eq!(snap.preedit.segments[0].surface, "京は");
    assert!(!snap.candidates.visible, "選択後は候補ウィンドウを閉じる");
}

#[test]
fn select_candidate_out_of_range_is_a_no_op_for_the_surface() {
    let (mut e, _rec) = mock_engine();
    type_str(&mut e, "s", "kyouhaii");
    press(&mut e, "s", "Space");
    let before = e.snapshot("s").unwrap().preedit.segments[0].surface.clone();
    let r = e.select_candidate("s", 9999);
    assert!(r.consumed);
    assert_eq!(e.snapshot("s").unwrap().preedit.segments[0].surface, before);
}

#[test]
fn select_candidate_does_nothing_outside_converting() {
    let mut e = engine();
    let r = e.select_candidate("s", 0);
    assert!(r.consumed);
    assert!(e.snapshot("s").unwrap().preedit.segments.is_empty());
}

// ---- ToHankaku ----

/// `ToHankaku` に既定のキー割当は無いため、`KeyMap::with_overrides` で
/// `[keymap.converting]` に一時的に `Ctrl+j` を割り当てて使う
fn engine_with_hankaku_override() -> Engine {
    let (keymap, warnings) = nagi_engine::KeyMap::with_overrides(&[(
        nagi_engine::KeyContext::Converting,
        "Ctrl+j".to_string(),
        "ToHankaku".to_string(),
    )]);
    assert!(warnings.is_empty(), "{warnings:?}");
    Engine::new(
        Arc::new(KanaBackend),
        EngineConfig {
            keymap,
            ..EngineConfig::default()
        },
    )
}

#[test]
fn to_hankaku_converts_katakana_segment_to_halfwidth_kana() {
    let mut e = engine_with_hankaku_override();
    type_str(&mut e, "s", "aiu");
    // Composing 中の F7（ToKatakana）で Converting へ移り、カタカナ表記になる
    press(&mut e, "s", "F7");
    assert_eq!(
        e.snapshot("s").unwrap().preedit.segments[0].surface,
        "アイウ"
    );
    let r = press(&mut e, "s", "Ctrl+j");
    assert!(r.consumed);
    assert_eq!(e.snapshot("s").unwrap().preedit.segments[0].surface, "ｱｲｳ");
}

#[test]
fn to_hankaku_is_a_no_op_when_not_convertible() {
    let mut e = engine_with_hankaku_override();
    type_str(&mut e, "s", "aiu");
    // Space（StartConvert）: KanaBackend はひらがなのまま返す
    press(&mut e, "s", "Space");
    let before = e.snapshot("s").unwrap().preedit.segments[0].surface.clone();
    assert_eq!(before, "あいう");
    let r = press(&mut e, "s", "Ctrl+j");
    assert!(r.consumed);
    assert_eq!(e.snapshot("s").unwrap().preedit.segments[0].surface, before);
}

// ---- 予測変換（Tab） ----

#[test]
fn predict_enters_converting_when_backend_has_predictions() {
    let backend = MockBackend::new().with_predictions("きょ", vec!["今日", "教"]);
    let mut e = Engine::new(Arc::new(backend), EngineConfig::default());
    type_str(&mut e, "s", "kyo");
    let r = press(&mut e, "s", "Tab");
    assert!(r.consumed);
    let snap = e.snapshot("s").unwrap();
    assert_eq!(snap.state, StateKind::Converting);
    assert_eq!(snap.preedit.segments[0].surface, "今日");
    assert!(snap.candidates.visible);
    assert_eq!(
        snap.candidates
            .items
            .iter()
            .map(|c| c.surface.as_str())
            .collect::<Vec<_>>(),
        ["今日", "教"]
    );
}

#[test]
fn predict_does_nothing_when_backend_has_no_predictions() {
    let mut e = engine(); // KanaBackend（predict は既定実装で常に空）
    type_str(&mut e, "s", "a");
    let r = press(&mut e, "s", "Tab");
    assert!(r.consumed);
    assert_eq!(e.snapshot("s").unwrap().state, StateKind::Composing);
}

#[test]
fn predict_is_hidden_while_secure_input_is_active() {
    let backend = MockBackend::new().with_predictions("きょ", vec!["今日"]);
    let mut e = Engine::new(Arc::new(backend), EngineConfig::default());
    e.set_context(
        "s",
        &SetContextParams {
            session_id: "s".into(),
            surrounding_text: None,
            app_id: None,
            secure_input: Some(true),
        },
    );
    type_str(&mut e, "s", "kyo");
    press(&mut e, "s", "Tab");
    // secure input 中は予測を開かない（入力中のまま）
    assert_eq!(e.snapshot("s").unwrap().state, StateKind::Composing);
}

#[test]
fn predict_respects_min_chars() {
    let backend = MockBackend::new().with_predictions("あ", vec!["亜"]);
    let mut e = Engine::new(
        Arc::new(backend),
        EngineConfig {
            predict_min_chars: 2,
            ..EngineConfig::default()
        },
    );
    type_str(&mut e, "s", "a");
    let r = press(&mut e, "s", "Tab");
    assert!(r.consumed);
    // "あ" は1文字なので min_chars=2 では予測されない
    assert_eq!(e.snapshot("s").unwrap().state, StateKind::Composing);
}

// ---- 確定直後の次語予測 ----

fn next_word_engine(enabled: bool) -> (Engine, Arc<Recorder>) {
    let backend = MockBackend::new()
        .with_sentence(
            "きょうはいい",
            vec![
                ("きょうは", vec!["今日は", "京は"]),
                ("いい", vec!["いい", "良い"]),
            ],
        )
        .with_next_words("いい", vec!["天気", "感じ"]);
    let mut e = Engine::new(
        Arc::new(backend),
        EngineConfig {
            next_word_enabled: enabled,
            next_word_count: 5,
            ..EngineConfig::default()
        },
    );
    let rec = Arc::new(Recorder::default());
    e.set_commit_observer(rec.clone());
    (e, rec)
}

fn convert_and_commit(e: &mut Engine, session: &str) -> nagi_protocol::methods::ProcessKeyResult {
    type_str(e, session, "kyouhaii");
    press(e, session, "Space");
    press(e, session, "Enter")
}

#[test]
fn next_words_appear_after_commit_and_vanish_on_input() {
    let (mut e, rec) = next_word_engine(true);
    let r = convert_and_commit(&mut e, "s");
    assert_eq!(r.commit.as_deref(), Some("今日はいい"));
    let c = r.candidates.expect("確定直後に次語候補が差分に含まれる");
    assert!(c.visible);
    assert_eq!(
        c.items
            .iter()
            .map(|i| i.surface.as_str())
            .collect::<Vec<_>>(),
        ["天気", "感じ"]
    );
    assert_eq!(c.items[0].sources, [CandidateSource::Learned]);
    // バイグラムの「直前の語」が observer へ渡る（先頭は空、2 つ目以降は前の文節の表記）
    let commits = rec.commits.lock().unwrap();
    let prevs: Vec<&str> = commits[0].3.iter().map(|s| s.prev_word.as_str()).collect();
    assert_eq!(prevs, ["", "今日は"]);
    drop(commits);
    // 入力が始まったら消える
    let r = press(&mut e, "s", "a");
    let c = r.candidates.expect("候補が消える差分");
    assert!(!c.visible && c.items.is_empty());
}

#[test]
fn cancel_dismisses_next_words_and_consumes() {
    let (mut e, _rec) = next_word_engine(true);
    convert_and_commit(&mut e, "s");
    let r = e.perform_action("s", &nagi_protocol::methods::TouchAction::Cancel);
    assert!(r.consumed, "次語候補の破棄は消費する");
    let c = r.candidates.expect("候補バーを閉じる差分");
    assert!(!c.visible && c.items.is_empty());
    // もう一度 Cancel しても消す物が無いので消費しない
    let r = e.perform_action("s", &nagi_protocol::methods::TouchAction::Cancel);
    assert!(!r.consumed);
}

#[test]
fn next_words_are_off_when_disabled() {
    let (mut e, _rec) = next_word_engine(false);
    let r = convert_and_commit(&mut e, "s");
    assert!(r.candidates.is_none_or(|c| c.items.is_empty()));
}

#[test]
fn next_words_not_shown_after_plain_hiragana_commit_or_secure_input() {
    let (mut e, _rec) = next_word_engine(true);
    // 変換を経ないひらがな確定は文脈にならない
    type_str(&mut e, "s", "ii");
    let r = press(&mut e, "s", "Enter");
    assert_eq!(r.commit.as_deref(), Some("いい"));
    assert!(r.candidates.is_none_or(|c| c.items.is_empty()));
    // secure input 中は出さない
    e.set_context(
        "t",
        &nagi_protocol::methods::SetContextParams {
            session_id: "t".into(),
            secure_input: Some(true),
            surrounding_text: None,
            app_id: None,
        },
    );
    let r = convert_and_commit(&mut e, "t");
    assert!(r.candidates.is_none_or(|c| c.items.is_empty()));
}

#[test]
fn selecting_a_next_word_commits_it_and_notifies_the_pair() {
    let (mut e, rec) = next_word_engine(true);
    convert_and_commit(&mut e, "s");
    let r = e.select_candidate("s", 1);
    assert_eq!(r.commit.as_deref(), Some("感じ"));
    let commits = rec.commits.lock().unwrap();
    let seg = &commits.last().unwrap().3[0];
    assert_eq!(
        (
            seg.reading.as_str(),
            seg.surface.as_str(),
            seg.prev_word.as_str()
        ),
        ("", "感じ", "いい")
    );
    drop(commits);
    // 範囲外・候補なしは何もしない
    let r = e.select_candidate("s", 0);
    assert!(r.commit.is_none());
}

fn secure_ctx(session: &str, secure: Option<bool>) -> nagi_protocol::methods::SetContextParams {
    nagi_protocol::methods::SetContextParams {
        session_id: session.into(),
        secure_input: secure,
        surrounding_text: None,
        app_id: None,
    }
}

#[test]
fn word_committed_during_secure_input_is_not_carried_into_later_bigrams() {
    let (mut e, rec) = next_word_engine(true);
    e.set_context("s", &secure_ctx("s", Some(true)));
    let r = convert_and_commit(&mut e, "s");
    assert!(r.candidates.is_none_or(|c| c.items.is_empty()));
    e.set_context("s", &secure_ctx("s", Some(false)));
    convert_and_commit(&mut e, "s");
    let commits = rec.commits.lock().unwrap();
    assert_eq!(commits.len(), 2);
    assert!(commits[0].2 && !commits[1].2);
    // secure 中の語は、secure でなくなった後の確定の prev_word に入らない
    let prevs: Vec<&str> = commits[1].3.iter().map(|s| s.prev_word.as_str()).collect();
    assert_eq!(prevs, ["", "今日は"]);
    assert!(commits[0].3.iter().all(|s| s.prev_word.is_empty()));
}

#[test]
fn next_words_are_dropped_by_reset_focus_out_and_context_change() {
    type Op = fn(&mut Engine) -> Option<nagi_protocol::methods::ProcessKeyResult>;
    let ops: [(&str, Op); 4] = [
        ("reset", |e| Some(e.reset("s"))),
        ("focus_out", |e| Some(e.focus_out("s"))),
        ("別テキストの set_context", |e| {
            e.set_context(
                "s",
                &nagi_protocol::methods::SetContextParams {
                    session_id: "s".into(),
                    secure_input: None,
                    surrounding_text: Some(nagi_protocol::methods::SurroundingText {
                        text: "別の文".into(),
                        cursor: 3,
                    }),
                    app_id: None,
                },
            );
            None
        }),
        ("別アプリへの set_context", |e| {
            e.set_context(
                "s",
                &nagi_protocol::methods::SetContextParams {
                    session_id: "s".into(),
                    secure_input: None,
                    surrounding_text: None,
                    app_id: Some("other.app".into()),
                },
            );
            None
        }),
    ];
    for (name, op) in ops {
        let (mut e, _rec) = next_word_engine(true);
        let r = convert_and_commit(&mut e, "s");
        assert!(r.candidates.is_some_and(|c| c.visible), "{name}: 前提");
        let direct = op(&mut e);
        let has_direct = direct.is_some();
        if let Some(r) = direct {
            let c = r
                .candidates
                .unwrap_or_else(|| panic!("{name}: バーを消す差分"));
            assert!(!c.visible && c.items.is_empty(), "{name}");
        }
        let r = e.select_candidate("s", 0);
        assert!(r.commit.is_none(), "{name}: 古い次語が挿入された");
        if !has_direct {
            let c = r
                .candidates
                .unwrap_or_else(|| panic!("{name}: バーを消す差分"));
            assert!(!c.visible && c.items.is_empty(), "{name}");
        }
    }
}

#[test]
fn mode_switch_keeps_next_words() {
    let (mut e, _rec) = next_word_engine(true);
    convert_and_commit(&mut e, "s");
    press(&mut e, "s", "Eisu");
    let r = e.select_candidate("s", 0);
    assert_eq!(r.commit.as_deref(), Some("天気"));
}

// ---- ライブ変換（live_convert） ----

#[test]
fn live_convert_updates_composing_preedit_with_converted_surface() {
    let (mut e, _rec) = mock_engine();
    type_str(&mut e, "s", "kyouhaii");
    // まだ Composing のまま（Space を押していない）
    assert_eq!(e.snapshot("s").unwrap().state, StateKind::Composing);
    let r = e.live_convert("s", "きょうはいい");
    let r = r.expect("変換結果が読みと異なるので通知されるはず");
    let preedit = r.preedit.expect("preedit が差分に含まれるはず");
    assert_eq!(preedit.text, "今日はいい");
    // 状態は Composing のまま（Converting へは遷移しない）
    assert_eq!(e.snapshot("s").unwrap().state, StateKind::Composing);
    // reading は保持される（ルビ表示用）
    let snap = e.snapshot("s").unwrap();
    assert_eq!(
        snap.preedit
            .segments
            .iter()
            .map(|s| s.reading.as_str())
            .collect::<Vec<_>>()
            .join(""),
        "きょうはいい"
    );
}

#[test]
fn live_convert_ignores_stale_reading() {
    let (mut e, _rec) = mock_engine();
    type_str(&mut e, "s", "kyouhaii");
    // 実際の入力（"きょうはいい"）と異なる reading を渡すと無視される
    let r = e.live_convert("s", "ちがうよみ");
    assert!(r.is_none());
    assert_eq!(e.snapshot("s").unwrap().preedit.text, "きょうはいい");
}

#[test]
fn live_convert_does_nothing_outside_composing() {
    let mut e = engine();
    let r = e.live_convert("s", "");
    assert!(r.is_none());
}

#[test]
fn live_convert_keeps_cursor_position_consistent() {
    let (mut e, _rec) = mock_engine();
    type_str(&mut e, "s", "kyouhaii");
    press(&mut e, "s", "Left");
    press(&mut e, "s", "Left");
    // Left 2 回で、カーソルは読み上の "きょうは" と "いい" の境界（読み4文字目）に来る
    let r = e.live_convert("s", "きょうはいい").expect("変換されるはず");
    let preedit = r.preedit.expect("preedit が差分に含まれるはず");
    assert_eq!(preedit.text, "今日はいい");
    // カーソルは変換後も対応する文節境界（"今日は" の直後）に来る（surface 上の長さが
    // reading と異なるため、変換前と同じ UTF-16 数値になるとは限らない）
    assert_eq!(preedit.cursor, preedit.segments[0].range.end);
    assert_eq!(preedit.segments[0].range.end, 3); // "今日は" の UTF-16 長
}

#[test]
fn live_convert_splits_long_input_into_chunks() {
    let backend = ChunkRecordingBackend::new()
        .with_chunk("あいう", "亜伊宇")
        .with_chunk("えお", "絵尾");
    let mut e = Engine::new(
        Arc::new(backend),
        EngineConfig {
            composing_chunk_len: 3,
            ..EngineConfig::default()
        },
    );
    type_str(&mut e, "s", "aiueo");
    let r = e.live_convert("s", "あいうえお").expect("変換されるはず");
    let preedit = r.preedit.expect("preedit が差分に含まれるはず");
    // 3文字ずつ("あいう" / "えお")に分けてそれぞれ変換された結果が連結される
    assert_eq!(preedit.text, "亜伊宇絵尾");
}

#[test]
fn live_convert_chunking_passes_previous_chunk_surface_as_left_context() {
    let backend = Arc::new(
        ChunkRecordingBackend::new()
            .with_chunk("あいう", "亜伊宇")
            .with_chunk("えお", "絵尾"),
    );
    let mut e = Engine::new(
        backend.clone(),
        EngineConfig {
            composing_chunk_len: 3,
            ..EngineConfig::default()
        },
    );
    type_str(&mut e, "s", "aiueo");
    e.live_convert("s", "あいうえお");
    let calls = backend.calls();
    assert_eq!(
        calls.len(),
        2,
        "2チャンクに分かれて2回呼ばれるはず: {calls:?}"
    );
    assert_eq!(calls[0].0, "あいう");
    assert_eq!(calls[1].0, "えお");
    // 2つ目のチャンクの左文脈には、1つ目のチャンクの変換結果（"亜伊宇"）が含まれる
    assert!(
        calls[1].1.ends_with("亜伊宇"),
        "左文脈に前のチャンクの結果が含まれるはず: {:?}",
        calls[1].1
    );
}

#[test]
fn live_convert_does_not_chunk_input_shorter_than_chunk_len() {
    let (mut e, _rec) = mock_engine();
    // mock_engine の既定 composing_chunk_len は 30。既存の短い入力の挙動が変わらないことを確認
    type_str(&mut e, "s", "kyouhaii");
    let r = e.live_convert("s", "きょうはいい").expect("変換されるはず");
    let preedit = r.preedit.expect("preedit が差分に含まれるはず");
    assert_eq!(preedit.text, "今日はいい");
}

// ---- ライブ変換: 追記中の固定部分（G-43） ----

#[test]
fn live_append_keeps_fixed_part_and_appends_kana() {
    let (mut e, _rec) = mock_engine();
    type_str(&mut e, "s", "kyouhaii");
    e.live_convert("s", "きょうはいい").expect("変換されるはず");
    // 結果が届いた後の追記: 全体をひらがなに戻さず、固定部分 + 追記のかな
    let r = press(&mut e, "s", "a");
    assert_eq!(r.preedit.expect("preedit").text, "今日はいいあ");
    // 保留ローマ字だけの追加でも固定部分は保たれる
    let r = press(&mut e, "s", "k");
    let p = e.snapshot("s").unwrap().preedit;
    assert_eq!(p.text, "今日はいいあk");
    assert!(r.consumed);
}

#[test]
fn live_convert_after_append_reconverts_whole_reading_and_replaces_provisional_view() {
    let backend = Arc::new(
        ChunkRecordingBackend::new()
            .with_chunk("あいう", "亜伊宇")
            .with_chunk("あいうえお", "愛が上尾"),
    );
    let mut e = Engine::new(backend.clone(), EngineConfig::default());
    type_str(&mut e, "s", "aiu");
    e.live_convert("s", "あいう").expect("変換されるはず");
    type_str(&mut e, "s", "eo");
    // 打鍵中（デバウンス満了前）は固定部分 + 追記のかなの暫定表示。バックエンドは呼ばれない
    assert_eq!(e.snapshot("s").unwrap().preedit.text, "亜伊宇えお");
    assert_eq!(backend.calls().len(), 1);
    // デバウンス満了: 全文を再変換した結果で表示が置き換わる（ひらがなには戻らない）
    let r = e.live_convert("s", "あいうえお").expect("変換されるはず");
    assert_eq!(r.preedit.expect("preedit").text, "愛が上尾");
    let calls = backend.calls();
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert_eq!(calls[1].0, "あいうえお");
    // reading が真実: 全 segment の reading の連結は入力の reading と一致する
    let readings: String = e
        .snapshot("s")
        .unwrap()
        .preedit
        .segments
        .iter()
        .map(|s| s.reading.as_str())
        .collect();
    assert_eq!(readings, "あいうえお");
}

#[test]
fn live_append_then_backspace_discards_conversion() {
    let (mut e, _rec) = mock_engine();
    type_str(&mut e, "s", "kyouhaii");
    e.live_convert("s", "きょうはいい").expect("変換されるはず");
    press(&mut e, "s", "a");
    press(&mut e, "s", "BackSpace");
    // 固定部分も破棄され、ひらがなで1文字削除された状態
    assert_eq!(e.snapshot("s").unwrap().preedit.text, "きょうはいい");
    // もう一度 Backspace でも変換は復活しない
    press(&mut e, "s", "BackSpace");
    assert_eq!(e.snapshot("s").unwrap().preedit.text, "きょうはい");
}

/// (preedit テキスト, 保留ローマ字, reading の連結) のスナップショット
fn view(e: &Engine) -> (String, String, String) {
    let p = e.snapshot("s").unwrap().preedit;
    let reading = p.segments.iter().map(|s| s.reading.as_str()).collect();
    // pending は text 上の UTF-16 範囲なので、該当部分の文字列に直す
    let units: Vec<u16> = p.text.encode_utf16().collect();
    let pending = p.pending.map_or_else(String::new, |r| {
        String::from_utf16(&units[r.start as usize..r.end as usize]).unwrap()
    });
    (p.text, pending, reading)
}

#[test]
fn backspace_rolls_back_mismatch_flush_so_next_vowel_completes_kana() {
    let mut e = engine();
    type_str(&mut e, "s", "hennkp");
    let (text, pending, _) = view(&e);
    assert_eq!((text.as_str(), pending.as_str()), ("へんkp", "p"));
    press(&mut e, "s", "BackSpace");
    let (text, pending, reading) = view(&e);
    assert_eq!((text.as_str(), pending.as_str()), ("へんk", "k"));
    // reading（保留を含まない）は k を持たない
    assert_eq!(reading, "へん");
    press(&mut e, "s", "a");
    let (text, pending, reading) = view(&e);
    assert_eq!((text.as_str(), pending.as_str()), ("へんか", ""));
    assert_eq!(reading, "へんか");
}

#[test]
fn backspace_rolls_back_sokuon_and_n_consonant() {
    let mut e = engine();
    type_str(&mut e, "s", "kk");
    press(&mut e, "s", "BackSpace");
    assert_eq!(view(&e), ("k".into(), "k".into(), String::new()));
    press(&mut e, "s", "a");
    assert_eq!(view(&e).0, "か");
    press(&mut e, "s", "Escape");
    // nk → ん + 保留 k。Backspace で保留 n に戻る
    type_str(&mut e, "s", "nk");
    assert_eq!(view(&e), ("んk".into(), "k".into(), "ん".into()));
    press(&mut e, "s", "BackSpace");
    assert_eq!(view(&e), ("n".into(), "n".into(), String::new()));
    press(&mut e, "s", "a");
    assert_eq!(view(&e).0, "な");
}

#[test]
fn second_backspace_is_conventional() {
    let mut e = engine();
    type_str(&mut e, "s", "hennkp");
    press(&mut e, "s", "BackSpace"); // へん + 保留 k
    press(&mut e, "s", "BackSpace"); // 保留 k を消す
    assert_eq!(view(&e), ("へん".into(), String::new(), "へん".into()));
    press(&mut e, "s", "BackSpace"); // 確定済みの末尾
    assert_eq!(view(&e).0, "へ");
}

#[test]
fn cursor_move_discards_backspace_history() {
    let mut e = engine();
    type_str(&mut e, "s", "hennkp");
    press(&mut e, "s", "Left");
    press(&mut e, "s", "Right");
    press(&mut e, "s", "BackSpace");
    // 履歴が無いので、確定済みの p を1文字消すだけ（k は Literal のまま）
    assert_eq!(view(&e), ("へんk".into(), String::new(), "へんk".into()));
    press(&mut e, "s", "a");
    assert_eq!(view(&e).0, "へんkあ");
}

#[test]
fn backspace_rollback_with_live_conversion_discards_it_and_keeps_reading_true() {
    let (mut e, _rec) = mock_engine();
    type_str(&mut e, "s", "kyouhaiik");
    e.live_convert("s", "きょうはいい").expect("変換されるはず");
    type_str(&mut e, "s", "p");
    press(&mut e, "s", "BackSpace");
    // ライブ変換は破棄されひらがな表示に戻り、k は保留に戻る
    assert_eq!(
        view(&e),
        ("きょうはいいk".into(), "k".into(), "きょうはいい".into())
    );
    // 次の文字入力まで再開しない
    assert!(e.live_convert("s", "きょうはいい").is_none());
    press(&mut e, "s", "a");
    let (text, pending, reading) = view(&e);
    assert_eq!((text.as_str(), pending.as_str()), ("きょうはいいか", ""));
    assert_eq!(reading, "きょうはいいか");
}

#[test]
fn live_append_enter_commits_fixed_plus_tail_and_learns_only_fixed() {
    let (mut e, rec) = mock_engine();
    type_str(&mut e, "s", "kyouhaii");
    e.live_convert("s", "きょうはいい").expect("変換されるはず");
    type_str(&mut e, "s", "a");
    let r = press(&mut e, "s", "Return");
    assert_eq!(r.commit.as_deref(), Some("今日はいいあ"));
    let committed = rec.commits.lock().unwrap();
    let readings: Vec<String> = committed
        .iter()
        .flat_map(|c| c.3.iter().map(|s| s.reading.clone()))
        .collect();
    assert!(!readings.contains(&"あ".to_string()), "{readings:?}");
}

#[test]
fn live_result_for_non_prefix_reading_is_discarded() {
    let (mut e, _rec) = mock_engine();
    type_str(&mut e, "s", "kyouhaii");
    e.live_convert("s", "きょうはいい").expect("変換されるはず");
    // 文中編集（カーソルが末尾でない）は reading 表示にフォールバックする
    press(&mut e, "s", "Left");
    type_str(&mut e, "s", "a");
    assert_eq!(e.snapshot("s").unwrap().preedit.text, "きょうはいあい");
    // 古くなった reading での live_convert は無視される
    assert!(e.live_convert("s", "きょうはいい").is_none());
}

// ---- Esc の状態別挙動（G-45） ----

#[test]
fn esc_on_plain_reading_discards_all_input() {
    let (mut e, _rec) = mock_engine();
    type_str(&mut e, "s", "kyouhaii");
    press(&mut e, "s", "Escape");
    let snap = e.snapshot("s").unwrap();
    assert_eq!(snap.state, StateKind::Direct);
    assert_eq!(snap.preedit.text, "");
}

#[test]
fn esc_on_live_conversion_returns_to_reading_without_deleting() {
    let (mut e, _rec) = mock_engine();
    type_str(&mut e, "s", "kyouhaii");
    e.live_convert("s", "きょうはいい").expect("変換されるはず");
    assert_eq!(e.snapshot("s").unwrap().preedit.text, "今日はいい");
    press(&mut e, "s", "Escape");
    let snap = e.snapshot("s").unwrap();
    assert_eq!(snap.state, StateKind::Composing);
    assert_eq!(snap.preedit.text, "きょうはいい");
    // ひらがな表示になったので、もう一度 Esc で入力全体を破棄する
    press(&mut e, "s", "Escape");
    let snap = e.snapshot("s").unwrap();
    assert_eq!(snap.state, StateKind::Direct);
    assert_eq!(snap.preedit.text, "");
}

#[test]
fn esc_on_live_conversion_with_appended_tail_returns_to_full_reading() {
    let (mut e, _rec) = mock_engine();
    type_str(&mut e, "s", "kyouhaii");
    e.live_convert("s", "きょうはいい").expect("変換されるはず");
    type_str(&mut e, "s", "a");
    assert_eq!(e.snapshot("s").unwrap().preedit.text, "今日はいいあ");
    press(&mut e, "s", "Escape");
    let snap = e.snapshot("s").unwrap();
    assert_eq!(snap.state, StateKind::Composing);
    assert_eq!(snap.preedit.text, "きょうはいいあ");
}

#[test]
fn esc_on_converting_returns_to_composing_reading() {
    let (mut e, _rec) = mock_engine();
    type_str(&mut e, "s", "kyouhaii");
    press(&mut e, "s", "Space");
    assert_eq!(e.snapshot("s").unwrap().state, StateKind::Converting);
    press(&mut e, "s", "Escape");
    let snap = e.snapshot("s").unwrap();
    assert_eq!(snap.state, StateKind::Composing);
    assert_eq!(snap.preedit.text, "きょうはいい");
}

#[test]
fn esc_on_converting_after_live_conversion_returns_to_reading() {
    let (mut e, _rec) = mock_engine();
    type_str(&mut e, "s", "kyouhaii");
    e.live_convert("s", "きょうはいい").expect("変換されるはず");
    press(&mut e, "s", "Space");
    press(&mut e, "s", "Escape");
    let snap = e.snapshot("s").unwrap();
    assert_eq!(snap.state, StateKind::Composing);
    assert_eq!(snap.preedit.text, "きょうはいい");
}

#[test]
fn esc_on_range_selecting_clears_selection_first_then_returns_to_composing() {
    let (mut e, _rec) = mock_engine();
    type_str(&mut e, "s", "kyouhaii");
    press(&mut e, "s", "Space");
    press(&mut e, "s", "Ctrl+Shift+Right");
    // 選択解除 → 変換取り消し。どちらの段階でも入力は失われない
    press(&mut e, "s", "Escape");
    assert_ne!(e.snapshot("s").unwrap().state, StateKind::Direct);
    press(&mut e, "s", "Escape");
    let snap = e.snapshot("s").unwrap();
    assert_eq!(snap.state, StateKind::Composing);
    assert_eq!(snap.preedit.text, "きょうはいい");
}

// ---- ライブ変換の抑制（G-46） ----

#[test]
fn backspace_suppresses_live_convert_until_next_input() {
    let (mut e, _rec) = mock_engine();
    type_str(&mut e, "s", "kyouhaii");
    e.live_convert("s", "きょうはいい").expect("変換されるはず");
    press(&mut e, "s", "BackSpace");
    assert_eq!(e.snapshot("s").unwrap().preedit.text, "きょうはい");
    // デバウンス後のライブ変換は反映されず、サーバーのスケジュール判定にも掛からない
    assert!(e.composing_reading("s").is_none());
    assert!(e.live_convert("s", "きょうはい").is_none());
    assert_eq!(e.snapshot("s").unwrap().preedit.text, "きょうはい");
    // 文字を入力すると再開する
    type_str(&mut e, "s", "i");
    assert_eq!(e.composing_reading("s").as_deref(), Some("きょうはいい"));
    assert!(e.live_convert("s", "きょうはいい").is_some());
}

#[test]
fn delete_forward_suppresses_live_convert() {
    let (mut e, _rec) = mock_engine();
    type_str(&mut e, "s", "kyouhaii");
    press(&mut e, "s", "Home");
    press(&mut e, "s", "Delete");
    assert!(e.live_convert("s", "ょうはいい").is_none());
}

#[test]
fn esc_and_converting_cancel_suppress_live_convert() {
    let (mut e, _rec) = mock_engine();
    type_str(&mut e, "s", "kyouhaii");
    e.live_convert("s", "きょうはいい").expect("変換されるはず");
    press(&mut e, "s", "Escape");
    assert!(e.live_convert("s", "きょうはいい").is_none());
    assert_eq!(e.snapshot("s").unwrap().preedit.text, "きょうはいい");

    press(&mut e, "s", "Space");
    press(&mut e, "s", "BackSpace"); // 変換の取り消し
    assert_eq!(e.snapshot("s").unwrap().state, StateKind::Composing);
    assert!(e.live_convert("s", "きょうはいい").is_none());
    // Space 変換などの明示操作は抑制の影響を受けない
    press(&mut e, "s", "Space");
    assert_eq!(e.snapshot("s").unwrap().state, StateKind::Converting);
    assert_eq!(e.snapshot("s").unwrap().preedit.text, "今日はいい");
}

#[test]
fn enter_commits_reading_while_suppressed() {
    let (mut e, _rec) = mock_engine();
    type_str(&mut e, "s", "kyouhaii");
    e.live_convert("s", "きょうはいい").expect("変換されるはず");
    press(&mut e, "s", "BackSpace");
    let r = press(&mut e, "s", "Return");
    assert_eq!(r.commit.as_deref(), Some("きょうはい"));
}

// ---- ライブ変換の LLM 遅延完了（G-47） ----

#[test]
fn completion_replaces_live_conversion_with_full_result() {
    let (mut e, backend) = deferred_engine();
    for k in ["k", "y", "o", "u"] {
        press(&mut e, "s", k);
    }
    // 予算超過で辞書寄り（読みそのまま）の結果しか得られなかったライブ変換
    e.live_convert("s", "きょう");
    assert_eq!(e.snapshot("s").unwrap().preedit.text, "きょう");
    backend.ready.store(true, Ordering::SeqCst);
    let updates = e.apply_completions(&done("きょう", ""));
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0].1.preedit.as_ref().unwrap().text, "今日");
    assert_eq!(e.snapshot("s").unwrap().state, StateKind::Composing);
    // 同じ結果の再通知は何もしない
    assert!(e.apply_completions(&done("きょう", "")).is_empty());
}

#[test]
fn completion_is_ignored_for_live_conversion_after_more_input_or_suppression() {
    let (mut e, backend) = deferred_engine();
    for k in ["k", "y", "o", "u"] {
        press(&mut e, "s", k);
    }
    e.live_convert("s", "きょう");
    backend.ready.store(true, Ordering::SeqCst);
    // 追記後は、デバウンス後の live_convert が全文を変換するので完了通知では何もしない
    press(&mut e, "s", "a");
    assert!(e.apply_completions(&done("きょう", "")).is_empty());
    // 抑制中も反映しない
    press(&mut e, "s", "BackSpace");
    assert!(e.apply_completions(&done("きょう", "")).is_empty());
}

// ---- preedit の cursor は surface 基準（text 上の UTF-16） ----

#[test]
fn live_conversion_cursor_is_on_surface_at_end_even_when_surface_is_longer() {
    // reading 2 文字 → surface 5 文字（reading 基準の値を surface に当てるとずれる）
    let backend = Arc::new(ChunkRecordingBackend::new().with_chunk("きょ", "今日は晴"));
    let mut e = Engine::new(backend, EngineConfig::default());
    type_str(&mut e, "s", "kyo");
    let r = e.live_convert("s", "きょ").expect("変換されるはず");
    let p = r.preedit.expect("preedit");
    assert_eq!(p.text, "今日は晴");
    assert_eq!(p.cursor, 4);
}

#[test]
fn live_append_cursor_is_at_end_of_surface_text() {
    let (mut e, _rec) = mock_engine();
    type_str(&mut e, "s", "kyouhaii");
    e.live_convert("s", "きょうはいい").expect("変換されるはず");
    type_str(&mut e, "s", "a");
    let p = e.snapshot("s").unwrap().preedit;
    assert_eq!(p.text, "今日はいいあ");
    assert_eq!(p.cursor, 6);
}

// ---- 文全体N-best（`initial_view = "sentence"`） ----

/// `sentence_candidates` に複数の文全体候補を登録できるテスト用バックエンド。
/// `convert_sentence` は先頭の候補にフォールバックする（`initial_view = segment` や、
/// 候補が1件だけの場合の通常経路で使われる）。`segment_candidates` は常に空
#[derive(Default)]
struct SentenceNBestBackend {
    reading: String,
    sentences: Vec<Vec<(&'static str, &'static str)>>,
}

impl SentenceNBestBackend {
    fn new(reading: &str, sentences: Vec<Vec<(&'static str, &'static str)>>) -> Self {
        SentenceNBestBackend {
            reading: reading.to_string(),
            sentences,
        }
    }

    fn backend_segments(segs: &[(&'static str, &'static str)]) -> Vec<BackendSegment> {
        segs.iter()
            .map(|(r, s)| BackendSegment {
                reading: r.to_string(),
                surface: s.to_string(),
                sources: vec![],
            })
            .collect()
    }
}

impl ConversionBackend for SentenceNBestBackend {
    fn name(&self) -> &str {
        "sentence-nbest-test"
    }

    fn convert_sentence(&self, reading: &str, _left_context: &str) -> Vec<BackendSegment> {
        if reading == self.reading
            && let Some(first) = self.sentences.first()
        {
            return Self::backend_segments(first);
        }
        vec![BackendSegment {
            reading: reading.to_string(),
            surface: reading.to_string(),
            sources: vec![],
        }]
    }

    fn segment_candidates(&self, _: &str, _: &str, _: usize) -> Vec<BackendCandidate> {
        Vec::new()
    }

    fn sentence_candidates(
        &self,
        reading: &str,
        _left_context: &str,
        limit: usize,
    ) -> Vec<BackendSentence> {
        if reading != self.reading {
            return Vec::new();
        }
        self.sentences
            .iter()
            .take(limit)
            .map(|segs| BackendSentence {
                segments: Self::backend_segments(segs),
            })
            .collect()
    }
}

/// 読み「きょうはいい」に対して、文全体の表記が異なる2つの分割を返すバックエンド
fn sentence_nbest_backend() -> Arc<SentenceNBestBackend> {
    Arc::new(SentenceNBestBackend::new(
        "きょうはいい",
        vec![
            vec![("きょうは", "今日は"), ("いい", "いい")],
            vec![("きょうは", "京は"), ("いい", "いい")],
        ],
    ))
}

/// 同じ表記の文全体候補（出所だけが異なる）を返すバックエンド
struct DuplicateSentenceBackend;

impl ConversionBackend for DuplicateSentenceBackend {
    fn name(&self) -> &str {
        "duplicate-sentence-test"
    }

    fn convert_sentence(&self, reading: &str, _: &str) -> Vec<BackendSegment> {
        vec![BackendSegment {
            reading: reading.to_string(),
            surface: "代替".to_string(),
            sources: vec![CandidateSource::Learned],
        }]
    }

    fn segment_candidates(&self, _: &str, _: &str, _: usize) -> Vec<BackendCandidate> {
        Vec::new()
    }

    fn sentence_candidates(&self, reading: &str, _: &str, _: usize) -> Vec<BackendSentence> {
        let one = |surface: &str, source: CandidateSource| BackendSentence {
            segments: vec![BackendSegment {
                reading: reading.to_string(),
                surface: surface.to_string(),
                sources: vec![source],
            }],
        };
        vec![
            one("代替", CandidateSource::Learned),
            one("代替", CandidateSource::Llm),
            one("代替", CandidateSource::Learned),
            one("大体", CandidateSource::SystemDict),
        ]
    }
}

#[test]
fn sentence_view_merges_duplicate_surfaces_and_unions_sources() {
    let mut e = Engine::new(Arc::new(DuplicateSentenceBackend), EngineConfig::default());
    type_str(&mut e, "s", "daitai");
    let r = press(&mut e, "s", "Space");
    let candidates = r.candidates.expect("候補ウィンドウが開くはず");
    let count = candidates
        .items
        .iter()
        .filter(|c| c.surface == "代替")
        .count();
    assert_eq!(count, 1, "同じ表記は 1 行にまとまる");
    let first = &candidates.items[0];
    assert_eq!(first.surface, "代替");
    assert!(first.sources.contains(&CandidateSource::Learned));
    assert!(first.sources.contains(&CandidateSource::Llm));
    // 行と文節構成の添字対応が崩れていない: 2 つ目の行を選ぶと「大体」になる
    assert_eq!(candidates.items[1].surface, "大体");
    let r = press(&mut e, "s", "Space");
    assert_eq!(r.preedit.expect("preedit").text, "大体");
}

#[test]
fn sentence_view_shows_multiple_whole_sentence_candidates() {
    let mut e = Engine::new(sentence_nbest_backend(), EngineConfig::default());
    type_str(&mut e, "s", "kyouhaii");
    let r = press(&mut e, "s", "Space");
    let candidates = r.candidates.expect("候補ウィンドウが開くはず");
    assert!(candidates.visible);
    let surfaces: Vec<&str> = candidates
        .items
        .iter()
        .map(|c| c.surface.as_str())
        .collect();
    // N-best のあとに、末尾の「形式の変換」（ひらがな・全角カタカナ・半角カタカナ・全角英数・半角英数）
    assert_eq!(
        surfaces,
        [
            "今日はいい",
            "京はいい",
            "きょうはいい",
            "キョウハイイ",
            "ｷｮｳﾊｲｲ",
            "ｋｙｏｕｈａｉｉ",
            "kyouhaii"
        ]
    );
    // まだ1つの「メガ文節」のまま（文節には分かれていない）
    let preedit = r.preedit.expect("preedit も差分に含まれるはず");
    assert_eq!(preedit.segments.len(), 1);
    assert_eq!(preedit.text, "今日はいい");
}

/// 文全体表示（メガ文節）は 1 文節に見えるので、注目文節までの確定は全体の確定になる
/// （内部の文節分割の先頭だけを確定しない）
#[test]
fn commit_focused_on_whole_sentence_view_commits_everything() {
    use nagi_protocol::methods::TouchAction;
    let mut e = Engine::new(sentence_nbest_backend(), EngineConfig::default());
    type_str(&mut e, "s", "kyouhaii");
    press(&mut e, "s", "Space");
    assert_eq!(e.snapshot("s").unwrap().preedit.segments.len(), 1);
    let r = e.perform_action("s", &TouchAction::CommitFocused);
    assert_eq!(r.commit.as_deref(), Some("今日はいい"));
    assert_eq!(e.snapshot("s").unwrap().state, StateKind::Direct);
}

#[test]
fn next_candidate_switches_whole_sentence_surface_without_segmenting() {
    let mut e = Engine::new(sentence_nbest_backend(), EngineConfig::default());
    type_str(&mut e, "s", "kyouhaii");
    press(&mut e, "s", "Space");
    let r = press(&mut e, "s", "Space"); // NextCand
    let preedit = r.preedit.expect("preedit が差分に含まれるはず");
    assert_eq!(preedit.text, "京はいい");
    assert_eq!(preedit.segments.len(), 1, "まだ1つの文節のまま");
}

#[test]
fn moving_focus_expands_selected_candidate_into_segments() {
    let mut e = Engine::new(sentence_nbest_backend(), EngineConfig::default());
    type_str(&mut e, "s", "kyouhaii");
    press(&mut e, "s", "Space");
    press(&mut e, "s", "Space"); // 選択を「京はいい」に進める
    let r = press(&mut e, "s", "Right"); // MoveFocus: 候補選択以外の操作なので展開される
    let preedit = r.preedit.expect("preedit が差分に含まれるはず");
    assert_eq!(preedit.text, "京はいい");
    let surfaces: Vec<&str> = preedit
        .segments
        .iter()
        .map(|s| s.surface.as_str())
        .collect();
    assert_eq!(
        surfaces,
        ["京は", "いい"],
        "選択中の候補の文節分割に展開される"
    );
}

#[test]
fn segment_initial_view_bypasses_sentence_n_best() {
    let mut e = Engine::new(
        sentence_nbest_backend(),
        EngineConfig {
            initial_view: InitialView::Segment,
            ..EngineConfig::default()
        },
    );
    type_str(&mut e, "s", "kyouhaii");
    let r = press(&mut e, "s", "Space");
    let preedit = r.preedit.expect("preedit が差分に含まれるはず");
    // convert_sentence の1-bestにフォールバック（メガ文節ではなく通常の複数文節）
    assert_eq!(preedit.text, "今日はいい");
    assert_eq!(preedit.segments.len(), 2);
    assert!(
        r.candidates.is_none_or(|c| !c.visible),
        "1回目のStartConvertでは候補ウィンドウはまだ開かない"
    );
}

#[test]
fn single_sentence_candidate_falls_back_to_normal_conversion() {
    let backend = Arc::new(SentenceNBestBackend::new(
        "きょうはいい",
        vec![vec![("きょうは", "今日は"), ("いい", "いい")]],
    ));
    let mut e = Engine::new(backend, EngineConfig::default());
    type_str(&mut e, "s", "kyouhaii");
    let r = press(&mut e, "s", "Space");
    let preedit = r.preedit.expect("preedit が差分に含まれるはず");
    assert_eq!(
        preedit.segments.len(),
        2,
        "候補が1件のみ（多様性が無い）なら通常の文節ごとの変換にフォールバック"
    );
    assert_eq!(preedit.text, "今日はいい");
}

// ---- 非同期の変換結果の差し替え ----

/// `ready` になるまでは読みそのまま、なったあとは「きょう → 今日」を返す
#[derive(Default)]
struct Deferred {
    ready: AtomicBool,
}

impl ConversionBackend for Deferred {
    fn name(&self) -> &str {
        "deferred"
    }

    fn convert_sentence(&self, reading: &str, _left_context: &str) -> Vec<BackendSegment> {
        let surface = if self.ready.load(Ordering::SeqCst) && reading == "きょう" {
            "今日"
        } else {
            reading
        };
        vec![BackendSegment {
            reading: reading.to_string(),
            surface: surface.to_string(),
            sources: vec![CandidateSource::SystemDict],
        }]
    }

    fn segment_candidates(&self, _: &str, _: &str, _: usize) -> Vec<BackendCandidate> {
        Vec::new()
    }
}

fn done(reading: &str, left: &str) -> [Completion; 1] {
    [Completion {
        reading: reading.to_string(),
        left_context: left.to_string(),
    }]
}

fn deferred_engine() -> (Engine, Arc<Deferred>) {
    let backend = Arc::new(Deferred::default());
    (
        Engine::new(backend.clone(), EngineConfig::default()),
        backend,
    )
}

fn type_and_convert(e: &mut Engine) -> nagi_protocol::ProcessKeyResult {
    for k in ["k", "y", "o", "u"] {
        press(e, "s", k);
    }
    press(e, "s", "Space")
}

#[test]
fn completion_replaces_untouched_converting_preedit() {
    let (mut e, backend) = deferred_engine();
    let space = type_and_convert(&mut e);
    assert_eq!(space.preedit.as_ref().unwrap().text, "きょう");

    backend.ready.store(true, Ordering::SeqCst);
    let updates = e.apply_completions(&done("きょう", ""));
    assert_eq!(updates.len(), 1);
    let (id, result) = &updates[0];
    assert_eq!(id, "s");
    assert_eq!(result.preedit.as_ref().unwrap().text, "今日");
    assert!(result.revision > space.revision, "revision が進む");
    assert_eq!(e.snapshot("s").unwrap().preedit.text, "今日");
    assert_eq!(e.snapshot("s").unwrap().state, StateKind::Converting);

    // 同じ結果の再通知は何もしない（revision も進まない）
    assert!(e.apply_completions(&done("きょう", "")).is_empty());
    assert_eq!(e.snapshot("s").unwrap().revision, result.revision);
}

#[test]
fn completion_is_ignored_after_user_operation() {
    let (mut e, backend) = deferred_engine();
    type_and_convert(&mut e);
    press(&mut e, "s", "Space"); // 候補送り（ユーザー操作）
    backend.ready.store(true, Ordering::SeqCst);
    assert!(e.apply_completions(&done("きょう", "")).is_empty());
}

#[test]
fn completion_with_other_key_is_ignored() {
    let (mut e, backend) = deferred_engine();
    type_and_convert(&mut e);
    backend.ready.store(true, Ordering::SeqCst);
    assert!(e.apply_completions(&done("きょうは", "")).is_empty());
    assert!(e.apply_completions(&done("きょう", "別の文脈")).is_empty());
    assert_eq!(e.snapshot("s").unwrap().preedit.text, "きょう");
}

#[test]
fn completion_is_ignored_while_composing() {
    let (mut e, backend) = deferred_engine();
    for k in ["k", "y", "o", "u"] {
        press(&mut e, "s", k);
    }
    backend.ready.store(true, Ordering::SeqCst);
    assert!(e.apply_completions(&done("きょう", "")).is_empty());
}

// ---- ライブ変換中の確定（G-39）と「ん」の重複（G-40） ----

#[test]
fn enter_during_live_conversion_commits_surface_and_notifies_observer() {
    let (mut e, rec) = mock_engine();
    e.set_context(
        "s",
        &SetContextParams {
            session_id: "s".into(),
            surrounding_text: Some(SurroundingText {
                text: "私は".into(),
                cursor: 2,
            }),
            app_id: None,
            secure_input: None,
        },
    );
    type_str(&mut e, "s", "kyouhaii");
    e.live_convert("s", "きょうはいい").expect("反映される");
    let r = press(&mut e, "s", "Enter");
    assert_eq!(r.commit.as_deref(), Some("今日はいい"));
    assert_eq!(e.snapshot("s").unwrap().state, StateKind::Direct);
    let commits = rec.commits.lock().unwrap();
    assert_eq!(commits.len(), 1, "学習フックが呼ばれる");
    let segs = &commits[0].3;
    assert_eq!(
        segs.iter()
            .map(|s| (s.reading.as_str(), s.surface.as_str()))
            .collect::<Vec<_>>(),
        [("きょうは", "今日は"), ("いい", "いい")]
    );
    assert_eq!(segs[0].left_context, "私は");
}

#[test]
fn enter_without_live_result_does_not_notify_observer() {
    let (mut e, rec) = mock_engine();
    type_str(&mut e, "s", "kyouhaii");
    let r = press(&mut e, "s", "Enter");
    assert_eq!(r.commit.as_deref(), Some("きょうはいい"));
    assert!(rec.commits.lock().unwrap().is_empty());
}

#[test]
fn undo_after_live_commit_restores_reading() {
    let (mut e, _rec) = mock_engine();
    type_str(&mut e, "s", "kyouhaii");
    e.live_convert("s", "きょうはいい").expect("反映される");
    press(&mut e, "s", "Enter");
    let r = press(&mut e, "s", "Ctrl+BackSpace");
    assert_eq!(r.delete_before, Some(5));
    assert_eq!(e.snapshot("s").unwrap().preedit.text, "きょうはいい");
}

#[test]
fn n_input_never_duplicates_nn_in_composing_reading() {
    // (入力, 期待する reading)。ライブ変換 ON でも reading（= ライブ変換の入力）が二重にならない
    let cases = [
        ("nn", "ん"),
        ("nnk", "ん"),
        ("nnka", "んか"),
        ("nna", "んあ"),
        ("konn", "こん"),
        ("konni", "こんい"),
        ("kanji", "かんじ"),
        ("kanj", "かん"),
    ];
    for (input, reading) in cases {
        let (mut e, _rec) = mock_engine();
        type_str(&mut e, "s", input);
        assert_eq!(
            e.composing_reading("s").as_deref(),
            Some(reading),
            "入力 {input}"
        );
        // 反映後も確定内容は表示と一致する
        e.live_convert("s", reading);
        let shown = e.snapshot("s").unwrap().preedit.text;
        let r = press(&mut e, "s", "Enter");
        assert_eq!(r.commit.as_deref(), Some(shown.as_str()), "入力 {input}");
    }
}

#[test]
fn converting_backspace_cancels_and_discards_live_view() {
    let (mut e, _rec) = mock_engine();
    type_str(&mut e, "s", "kyouhaii");
    e.live_convert("s", "きょうはいい").expect("変換されるはず");
    press(&mut e, "s", "Space");
    assert_eq!(e.snapshot("s").unwrap().state, StateKind::Converting);
    let r = press(&mut e, "s", "BackSpace");
    assert!(r.commit.is_none());
    // 文字は削除されず、ライブ変換の表示も残らずひらがなに戻る
    let snap = e.snapshot("s").unwrap();
    assert_eq!(snap.state, StateKind::Composing);
    assert_eq!(snap.preedit.text, "きょうはいい");
    // その後の Space はもう一度変換に入る
    press(&mut e, "s", "Space");
    assert_eq!(e.snapshot("s").unwrap().state, StateKind::Converting);
}

#[test]
fn kana_key_in_direct_requests_reconvert_once() {
    let mut e = engine();
    let r = press(&mut e, "s", "Kana");
    assert!(r.consumed);
    assert_eq!(r.reconvert_selection, Some(true));
    assert_eq!(e.snapshot("s").unwrap().mode, InputMode::Hiragana);
    // 要求は 1 回の応答だけで返す
    let r = press(&mut e, "s", "a");
    assert_eq!(r.reconvert_selection, None);
}

#[test]
fn kana_key_from_alphanumeric_switches_mode_first() {
    let mut e = engine();
    press(&mut e, "s", "Eisu");
    let r = press(&mut e, "s", "Kana");
    assert_eq!(r.mode, Some(InputMode::Hiragana));
    assert_eq!(r.reconvert_selection, None);
}

// ---- Space 変換: 読み全体の辞書候補を N-best の後ろに足す ----

/// 文全体の N-best と、読み全体の文節候補（同音異義語）を別々に返すテスト用バックエンド
struct HomophoneBackend {
    reading: &'static str,
    nbest: Vec<&'static str>,
    segments: Vec<&'static str>,
}

impl ConversionBackend for HomophoneBackend {
    fn name(&self) -> &str {
        "homophone-test"
    }

    fn convert_sentence(&self, reading: &str, _: &str) -> Vec<BackendSegment> {
        let surface = if reading == self.reading {
            self.nbest[0]
        } else {
            reading
        };
        vec![BackendSegment {
            reading: reading.to_string(),
            surface: surface.to_string(),
            sources: vec![CandidateSource::SystemDict],
        }]
    }

    fn segment_candidates(&self, reading: &str, _: &str, limit: usize) -> Vec<BackendCandidate> {
        if reading != self.reading {
            return Vec::new();
        }
        self.segments
            .iter()
            .take(limit)
            .map(|s| BackendCandidate {
                surface: s.to_string(),
                sources: vec![CandidateSource::SystemDict],
                reading: None,
            })
            .collect()
    }

    fn sentence_candidates(&self, reading: &str, _: &str, limit: usize) -> Vec<BackendSentence> {
        if reading != self.reading {
            return Vec::new();
        }
        self.nbest
            .iter()
            .take(limit)
            .map(|s| BackendSentence {
                segments: vec![BackendSegment {
                    reading: reading.to_string(),
                    surface: s.to_string(),
                    sources: vec![CandidateSource::Llm],
                }],
            })
            .collect()
    }
}

fn homophone_engine(segments: Vec<&'static str>) -> Engine {
    Engine::new(
        Arc::new(HomophoneBackend {
            reading: "かみ",
            nbest: vec!["紙", "神"],
            segments,
        }),
        EngineConfig::default(),
    )
}

fn candidate_surfaces(r: &nagi_protocol::ProcessKeyResult) -> Vec<String> {
    r.candidates
        .as_ref()
        .expect("候補の差分")
        .items
        .iter()
        .map(|c| c.surface.clone())
        .collect()
}

#[test]
fn sentence_view_appends_whole_reading_dictionary_candidates_after_nbest() {
    let mut e = homophone_engine(vec!["神", "紙", "髪", "上", "かみ", "カミ"]);
    type_str(&mut e, "s", "kami");
    let r = press(&mut e, "s", "Space");
    // N-best（紙・神）が先頭のまま、重複しない辞書候補が続き、末尾に全角英数・半角英数
    assert_eq!(
        candidate_surfaces(&r),
        [
            "紙",
            "神",
            "髪",
            "上",
            "かみ",
            "カミ",
            "ｶﾐ",
            "ｋａｍｉ",
            "kami"
        ]
    );
    let items = &r.candidates.as_ref().unwrap().items;
    // 同じ表記は出所を併記する
    assert_eq!(
        items[1].sources,
        [CandidateSource::Llm, CandidateSource::SystemDict]
    );
    assert_eq!(items[2].sources, [CandidateSource::SystemDict]);
    // 先頭は従来どおり N-best の 1 件目
    assert_eq!(r.preedit.unwrap().text, "紙");
}

#[test]
fn sentence_view_dictionary_candidate_can_be_selected_and_committed() {
    let mut e = homophone_engine(vec!["神", "髪"]);
    type_str(&mut e, "s", "kami");
    press(&mut e, "s", "Space");
    press(&mut e, "s", "Space"); // 神
    let r = press(&mut e, "s", "Space"); // 髪（辞書候補）
    assert_eq!(r.preedit.unwrap().text, "髪");
    let r = press(&mut e, "s", "Enter");
    assert_eq!(r.commit.as_deref(), Some("髪"));
}

#[test]
fn sentence_view_dictionary_candidates_are_capped() {
    let many: Vec<&'static str> = (0..80)
        .map(|i| &*Box::leak(format!("語{i}").into_boxed_str()))
        .collect();
    let mut e = homophone_engine(many);
    type_str(&mut e, "s", "kami");
    let r = press(&mut e, "s", "Space");
    let surfaces = candidate_surfaces(&r);
    assert_eq!(surfaces.len(), 50);
    assert_eq!(&surfaces[..3], ["紙", "神", "語0"]);
}

#[test]
fn sentence_view_without_nbest_diversity_keeps_segment_path() {
    // N-best が 1 件だけなら従来どおり文節経路（辞書候補は文節の候補一覧に出る）
    let mut e = Engine::new(
        Arc::new(HomophoneBackend {
            reading: "かみ",
            nbest: vec!["紙"],
            segments: vec!["神", "髪"],
        }),
        EngineConfig::default(),
    );
    type_str(&mut e, "s", "kami");
    let r = press(&mut e, "s", "Space");
    assert!(r.candidates.is_none_or(|c| !c.visible));
    assert_eq!(e.snapshot("s").unwrap().preedit.text, "紙");
}

// ---- 入力中のサジェストの選択 ----

fn suggest_engine() -> Engine {
    let backend = MockBackend::new().with_sentence(
        "きょうはあめ",
        vec![
            ("きょう", vec!["今日", "京"]),
            ("は", vec!["は"]),
            ("あめ", vec!["雨", "飴"]),
        ],
    );
    Engine::new(Arc::new(backend), EngineConfig::default())
}

/// サジェスト付きの Composing にして、候補の表記一覧を返す（サーバーのデバウンス後の更新と同じ）
fn type_with_suggest(e: &mut Engine, keys: &str) -> Vec<String> {
    type_str(e, "s", keys);
    let reading = e.composing_candidate_reading("s").expect("対象の読み");
    let r = e
        .refresh_composing_candidates("s", &reading)
        .expect("候補が作られる");
    candidate_surfaces(&r)
}

fn selected(e: &Engine) -> u32 {
    e.snapshot("s").unwrap().candidates.selected
}

#[test]
fn suggest_next_and_prev_cycle_through_candidates() {
    let mut e = suggest_engine();
    let items = type_with_suggest(&mut e, "kyouhaame");
    let n = items.len() as u32;
    assert!(n >= 3);
    // 未選択 → 先頭 → ... → 末尾 → 先頭
    let r = press(&mut e, "s", "Down");
    assert!(r.consumed);
    assert_eq!(selected(&e), 0);
    for i in 1..n {
        press(&mut e, "s", "Down");
        assert_eq!(selected(&e), i);
    }
    press(&mut e, "s", "Down");
    assert_eq!(selected(&e), 0);
    // 先頭の前は未選択（selected は 0 のまま。次の ↑ で末尾）
    press(&mut e, "s", "Up");
    press(&mut e, "s", "Up");
    assert_eq!(selected(&e), n - 1);
    press(&mut e, "s", "Up");
    assert_eq!(selected(&e), n - 2);
    // Tab も SuggestNext
    press(&mut e, "s", "Tab");
    assert_eq!(selected(&e), n - 1);
    // 状態は Composing のまま、候補は表示されたまま
    let snap = e.snapshot("s").unwrap();
    assert_eq!(snap.state, StateKind::Composing);
    assert!(snap.candidates.visible);
}

#[test]
fn suggest_selection_is_reported_as_candidates_diff() {
    let mut e = suggest_engine();
    type_with_suggest(&mut e, "kyouhaame");
    press(&mut e, "s", "Down");
    let r = press(&mut e, "s", "Down");
    assert_eq!(r.candidates.expect("選択が変わった差分").selected, 1);
}

#[test]
fn enter_commits_the_selected_suggestion() {
    let mut e = suggest_engine();
    let items = type_with_suggest(&mut e, "kyouhaame");
    let index = items.iter().position(|s| s == "京").unwrap();
    for _ in 0..=index {
        press(&mut e, "s", "Down");
    }
    let r = press(&mut e, "s", "Enter");
    // 部分変換の候補: その分だけ確定し、残りは入力中のまま
    assert_eq!(r.commit.as_deref(), Some("京"));
    let snap = e.snapshot("s").unwrap();
    assert_eq!(snap.state, StateKind::Composing);
    assert_eq!(snap.preedit.text, "はあめ");
    assert_eq!(e.snapshot("s").unwrap().candidates.selected, 0);
}

#[test]
fn enter_commits_whole_suggestion_and_learns_it() {
    let (mut e, rec) = suggest_engine_with_observer();
    type_with_suggest(&mut e, "kyouhaame");
    press(&mut e, "s", "Down"); // 先頭 = 読み全体の最良
    let r = press(&mut e, "s", "Enter");
    assert_eq!(r.commit.as_deref(), Some("今日は雨"));
    assert_eq!(e.snapshot("s").unwrap().state, StateKind::Direct);
    assert_eq!(rec.commits.lock().unwrap().len(), 1);
}

fn suggest_engine_with_observer() -> (Engine, Arc<Recorder>) {
    let mut e = suggest_engine();
    let rec = Arc::new(Recorder::default());
    e.set_commit_observer(rec.clone());
    (e, rec)
}

#[test]
fn enter_without_selection_commits_the_displayed_reading() {
    let mut e = suggest_engine();
    type_with_suggest(&mut e, "kyouhaame");
    let r = press(&mut e, "s", "Enter");
    assert_eq!(r.commit.as_deref(), Some("きょうはあめ"));
}

#[test]
fn escape_clears_suggest_selection_only() {
    let mut e = suggest_engine();
    type_with_suggest(&mut e, "kyouhaame");
    press(&mut e, "s", "Down");
    press(&mut e, "s", "Down");
    assert_eq!(selected(&e), 1);
    let r = press(&mut e, "s", "Escape");
    assert!(r.consumed);
    assert!(r.commit.is_none());
    let snap = e.snapshot("s").unwrap();
    assert_eq!(snap.state, StateKind::Composing);
    assert_eq!(snap.preedit.text, "きょうはあめ");
    assert_eq!(snap.candidates.selected, 0);
    assert!(snap.candidates.visible);
    // 選択が無ければ従来どおり入力全体の破棄
    press(&mut e, "s", "Escape");
    assert_eq!(e.snapshot("s").unwrap().state, StateKind::Direct);
}

#[test]
fn other_keys_clear_suggest_selection_and_work_as_before() {
    for key in ["a", "BackSpace", "Left", "Home", "End", "Delete"] {
        let mut e = suggest_engine();
        type_with_suggest(&mut e, "kyouhaame");
        press(&mut e, "s", "Down");
        press(&mut e, "s", "Down");
        assert_eq!(selected(&e), 1);
        press(&mut e, "s", key);
        assert_eq!(selected(&e), 0, "{key}");
    }
    // Space は変換（選択は解除）
    let mut e = suggest_engine();
    type_with_suggest(&mut e, "kyouhaame");
    press(&mut e, "s", "Down");
    press(&mut e, "s", "Down");
    press(&mut e, "s", "Space");
    let snap = e.snapshot("s").unwrap();
    assert_eq!(snap.state, StateKind::Converting);
    assert_eq!(snap.preedit.text, "今日は雨");
}

#[test]
fn refreshing_with_different_items_clears_suggest_selection() {
    let mut e = suggest_engine();
    type_with_suggest(&mut e, "kyouhaame");
    press(&mut e, "s", "Down");
    press(&mut e, "s", "Down");
    // 同じ中身の再計算では選択を保つ
    let reading = "きょうはあめ";
    let _ = e.refresh_composing_candidates("s", reading);
    assert_eq!(selected(&e), 1);
    // 文脈が変わって作り直すと、選択は無効
    e.set_context("s", &context_with("前の文"));
    assert_eq!(selected(&e), 0);
}

fn context_with(text: &str) -> SetContextParams {
    SetContextParams {
        session_id: "s".into(),
        app_id: None,
        secure_input: None,
        surrounding_text: Some(SurroundingText {
            text: text.into(),
            cursor: text.encode_utf16().count() as u32,
        }),
    }
}

#[test]
fn tab_and_arrows_keep_old_behavior_without_suggestions() {
    // サジェストが無い（まだ作っていない）: ↓ / ↑ は NoOp で消費のみ、Tab は Predict（候補が無ければ何もしない）
    let mut e = suggest_engine();
    type_str(&mut e, "s", "kyouhaame");
    for key in ["Down", "Up", "Tab"] {
        let r = press(&mut e, "s", key);
        assert!(r.consumed, "{key}");
        let snap = e.snapshot("s").unwrap();
        assert_eq!(snap.state, StateKind::Composing, "{key}");
        assert_eq!(snap.preedit.text, "きょうはあめ", "{key}");
        assert_eq!(snap.candidates.selected, 0);
    }
    // Tab の Predict は予測候補があれば Converting へ入る
    let backend = MockBackend::new().with_predictions("きょ", vec!["今日"]);
    let mut e = Engine::new(Arc::new(backend), EngineConfig::default());
    type_str(&mut e, "s", "kyo");
    press(&mut e, "s", "Tab");
    assert_eq!(e.snapshot("s").unwrap().state, StateKind::Converting);
}

#[test]
fn keymap_override_of_tab_wins_over_suggest_selection() {
    use nagi_engine::{KeyContext, KeyMap};
    let (keymap, warnings) = KeyMap::with_overrides(&[(
        KeyContext::Composing,
        "Tab".to_string(),
        "ToKatakana".to_string(),
    )]);
    assert!(warnings.is_empty());
    let backend = MockBackend::new().with_sentence("きょう", vec![("きょう", vec!["今日", "京"])]);
    let config = EngineConfig {
        keymap,
        ..EngineConfig::default()
    };
    let mut e = Engine::new(Arc::new(backend), config);
    type_with_suggest(&mut e, "kyou");
    press(&mut e, "s", "Tab");
    assert_eq!(e.snapshot("s").unwrap().state, StateKind::Converting);
    assert_eq!(e.snapshot("s").unwrap().preedit.text, "キョウ");
}

// ---- サジェストの取り残し ----

/// サジェスト表示後に `leave` を行うと、同期応答の candidates が非表示になる
fn assert_suggest_hidden_after(
    name: &str,
    leave: impl FnOnce(&mut Engine) -> nagi_protocol::ProcessKeyResult,
) {
    let mut e = suggest_engine();
    type_with_suggest(&mut e, "kyouhaame");
    assert!(e.snapshot("s").unwrap().candidates.visible);
    let r = leave(&mut e);
    let c = r
        .candidates
        .unwrap_or_else(|| panic!("{name}: 候補の差分が返らない"));
    assert!(!c.visible, "{name}");
    assert!(c.items.is_empty(), "{name}");
    assert!(!e.snapshot("s").unwrap().candidates.visible, "{name}");
}

#[test]
fn leaving_composing_always_hides_suggestions() {
    use nagi_protocol::methods::RestoreSessionParams;
    use nagi_protocol::methods::TouchAction;
    assert_suggest_hidden_after("Enter", |e| press(e, "s", "Enter"));
    assert_suggest_hidden_after("Space", |e| press(e, "s", "Space"));
    assert_suggest_hidden_after("Esc", |e| press(e, "s", "Escape"));
    assert_suggest_hidden_after("focus_out", |e| e.focus_out("s"));
    assert_suggest_hidden_after("reset", |e| e.reset("s"));
    assert_suggest_hidden_after("Eisu", |e| press(e, "s", "Eisu"));
    assert_suggest_hidden_after("ToggleMode", |e| press(e, "s", "Zenkaku"));
    assert_suggest_hidden_after("F7", |e| press(e, "s", "F7"));
    assert_suggest_hidden_after("perform Commit", |e| {
        e.perform_action("s", &TouchAction::Commit)
    });
    assert_suggest_hidden_after("restore", |e| {
        e.restore_session(
            "s",
            &RestoreSessionParams {
                session_id: "s".into(),
                segments: Vec::new(),
                cursor: 0,
                focus: None,
                converting: false,
            },
        )
    });
    assert_suggest_hidden_after("reconvert", |e| e.reconvert("s", "今日"));
}

#[test]
fn backspace_to_empty_hides_suggestions() {
    let mut e = suggest_engine();
    type_with_suggest(&mut e, "a");
    let r = press(&mut e, "s", "BackSpace");
    assert_eq!(e.snapshot("s").unwrap().state, StateKind::Direct);
    assert!(!r.candidates.expect("非表示の差分").visible);
}

#[test]
fn undo_commit_does_not_resurrect_stale_suggestions() {
    let mut e = suggest_engine();
    type_with_suggest(&mut e, "kyouhaame");
    press(&mut e, "s", "Enter");
    let r = press(&mut e, "s", "Ctrl+BackSpace");
    assert_eq!(e.snapshot("s").unwrap().state, StateKind::Composing);
    // 取り消した直後はまだ候補を作っていない（サーバーが作り直す）ので、古い候補は出ない
    assert!(!e.snapshot("s").unwrap().candidates.visible);
    assert!(r.candidates.is_none_or(|c| !c.visible));
    assert!(e.composing_candidate_reading("s").is_some());
}

#[test]
fn retyping_the_same_reading_recomputes_suggestions() {
    let mut e = suggest_engine();
    type_with_suggest(&mut e, "kyouhaame");
    press(&mut e, "s", "Escape");
    press(&mut e, "s", "Escape");
    assert_eq!(e.snapshot("s").unwrap().state, StateKind::Direct);
    // 同じ読みを一度に入れ直しても、古い候補は出ず、再計算の対象になる
    e.insert_reading(
        "s",
        &nagi_protocol::methods::ReadingInput::Text("きょうはあめ".into()),
    );
    assert!(!e.snapshot("s").unwrap().candidates.visible);
    assert_eq!(
        e.composing_candidate_reading("s").as_deref(),
        Some("きょうはあめ")
    );
}

#[test]
fn context_change_invalidates_suggestions_and_requests_recompute() {
    let mut e = suggest_engine();
    type_with_suggest(&mut e, "kyouhaame");
    assert!(e.composing_candidate_reading("s").is_none());
    // 同じ文脈の再通知では何も起きない
    assert!(e.set_context("s", &context_with("")).is_none());
    assert!(e.snapshot("s").unwrap().candidates.visible);
    // 文脈が変わると、サジェストを消す差分が返り、作り直しの対象になる
    let r = e
        .set_context("s", &context_with("昨日"))
        .expect("非表示の差分");
    assert!(!r.candidates.unwrap().visible);
    assert!(e.composing_candidate_reading("s").is_some());
    // 同じ読みでも文脈が変わったら作り直せる
    let r = e.refresh_composing_candidates("s", "きょうはあめ").unwrap();
    assert!(r.candidates.unwrap().visible);
    assert!(e.composing_candidate_reading("s").is_none());
}

#[test]
fn stale_async_refresh_never_shows_outside_composing_or_for_other_reading() {
    let mut e = suggest_engine();
    type_str(&mut e, "s", "kyouhaame");
    let reading = e.composing_candidate_reading("s").unwrap();
    press(&mut e, "s", "Enter");
    assert!(e.refresh_composing_candidates("s", &reading).is_none());
    assert!(!e.snapshot("s").unwrap().candidates.visible);
    type_str(&mut e, "s", "kyou");
    assert!(e.refresh_composing_candidates("s", &reading).is_none());
}
