//! グライド入力（`glide_input`）のテスト。認識そのものは `nagi-glide` の仕事なので、ここでは
//! モックのバックエンドが返す読みを使って、状態機械の振る舞い（入力中の読み・候補・確定・学習）を確認する

use nagi_engine::{
    BackendCandidate, BackendSegment, CommitContext, CommitObserver, CommittedSegment,
    ConversionBackend, Engine, EngineConfig, GlideReading, MockBackend, StateKind, parse_key,
};
use nagi_protocol::methods::{
    GlideInputParams, GlidePoint, LayoutKey, ReadingInput, SetContextParams,
    SetLayoutGeometryParams, SurroundingText,
};
use nagi_protocol::view::{CandidateSource, InputMode};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

fn config(enabled: bool) -> EngineConfig {
    EngineConfig {
        glide_input: enabled,
        ..EngineConfig::default()
    }
}

fn backend() -> MockBackend {
    MockBackend::new()
        .with_glide(vec!["かんじ", "かんい", "かんし"])
        .with_sentence("かんじ", vec![("かんじ", vec!["漢字", "感じ", "幹事"])])
        .with_segments("かんい", vec!["簡易", "艦位"])
        .with_segments("かんし", vec!["監視", "冠詞"])
}

/// 26 キーの QWERTY 配置（座標の値は認識に使わない。配置があるかどうかだけが条件）
fn geometry(layout_id: &str) -> SetLayoutGeometryParams {
    let mut keys = Vec::new();
    for (row, letters) in ["qwertyuiop", "asdfghjkl", "zxcvbnm"].iter().enumerate() {
        for (col, c) in letters.chars().enumerate() {
            keys.push(LayoutKey {
                id: c.to_string(),
                label: c.to_string(),
                x: col as f64 * 40.0,
                y: row as f64 * 50.0,
                w: 36.0,
                h: 46.0,
            });
        }
    }
    SetLayoutGeometryParams {
        session_id: None,
        layout_id: layout_id.to_string(),
        mode: "qwerty".to_string(),
        keys,
        width: 400.0,
        height: 150.0,
    }
}

fn stroke(layout_id: Option<&str>) -> GlideInputParams {
    GlideInputParams {
        session_id: "s".to_string(),
        points: (0..10)
            .map(|i| GlidePoint {
                x: i as f64 * 10.0,
                y: 20.0,
                t: i as f64 * 11.0,
            })
            .collect(),
        layout_id: layout_id.map(str::to_string),
    }
}

fn engine(enabled: bool) -> Engine {
    let mut e = Engine::new(Arc::new(backend()), config(enabled));
    e.set_layout_geometry(&geometry("qwerty-1"));
    e
}

#[test]
fn disabled_by_default_and_without_geometry() {
    // 既定は無効
    assert!(!EngineConfig::default().glide_input);
    let mut e = engine(false);
    let r = e.glide_input(&stroke(None));
    assert!(!r.consumed && r.preedit.is_none() && r.candidates.is_none());
    // 配置が無ければ消費しない
    let mut e = Engine::new(Arc::new(backend()), config(true));
    assert!(!e.glide_input(&stroke(None)).consumed);
    assert_eq!(e.snapshot("s").map(|s| s.state), Some(StateKind::Direct));
}

#[test]
fn recognized_reading_becomes_the_composing_text_with_glide_candidates() {
    let mut e = engine(true);
    let r = e.glide_input(&stroke(Some("qwerty-1")));
    assert!(r.consumed);
    assert!(r.commit.is_none());
    assert_eq!(r.preedit.as_ref().unwrap().text, "かんじ");
    assert_eq!(e.snapshot("s").unwrap().state, StateKind::Composing);

    // 同期の応答に、認識した読みの変換結果が出所 Glide の候補として載る
    let c = r.candidates.expect("候補");
    assert!(c.visible);
    let top3: Vec<(&str, Option<&str>)> = c
        .items
        .iter()
        .take(3)
        .map(|i| (i.surface.as_str(), i.reading.as_deref()))
        .collect();
    assert_eq!(
        top3,
        vec![
            ("漢字", Some("かんじ")),
            ("簡易", Some("かんい")),
            ("監視", Some("かんし"))
        ]
    );
    assert!(
        c.items
            .iter()
            .take(3)
            .all(|i| i.sources.first() == Some(&CandidateSource::Glide))
    );
    // 変換結果の出所も併記される（先頭は辞書）
    assert!(c.items[0].sources.contains(&CandidateSource::SystemDict));
    // どの候補も入力全体を置き換える
    assert!(c.items.iter().all(|i| i.covers.is_none()));
}

#[test]
fn background_refresh_keeps_glide_candidates_first_and_adds_the_rest() {
    let mut e = engine(true);
    e.glide_input(&stroke(None));
    // サーバーのデバウンス後の作り直し: 読みは最有力のまま。通常の候補（幹事など）が後ろに足される
    assert_eq!(
        e.composing_candidate_reading("s").as_deref(),
        Some("かんじ")
    );
    let r = e
        .refresh_composing_candidates("s", "かんじ")
        .expect("候補の更新");
    let items = r.candidates.unwrap().items;
    let surfaces: Vec<&str> = items.iter().map(|i| i.surface.as_str()).collect();
    assert_eq!(&surfaces[..3], ["漢字", "簡易", "監視"]);
    assert!(surfaces.contains(&"感じ") && surfaces.contains(&"幹事"));
    assert_eq!(
        surfaces.iter().filter(|s| **s == "漢字").count(),
        1,
        "同じ表記は 1 つにまとまる"
    );
    // 作り直し済みなので、次の作り直しは不要
    assert_eq!(e.composing_candidate_reading("s"), None);
}

#[derive(Default)]
struct Recorder(Mutex<Vec<(String, String)>>);

impl CommitObserver for Recorder {
    fn on_commit(&self, _ctx: &CommitContext<'_>, segments: &[CommittedSegment]) {
        let mut v = self.0.lock().unwrap();
        for s in segments {
            v.push((s.reading.clone(), s.surface.clone()));
        }
    }

    fn on_forget(&self, _: &CommitContext<'_>, _: &str, _: &str) -> bool {
        false
    }
}

#[test]
fn selecting_an_alternative_commits_it_with_its_own_reading() {
    let recorder = Arc::new(Recorder::default());
    let mut e = engine(true);
    e.set_commit_observer(recorder.clone());
    e.glide_input(&stroke(None));
    // 2 番目の候補（かんい → 簡易）を選ぶ
    let r = e.select_candidate("s", 1);
    assert_eq!(r.commit.as_deref(), Some("簡易"));
    assert_eq!(e.snapshot("s").unwrap().state, StateKind::Direct);
    assert_eq!(
        *recorder.0.lock().unwrap(),
        vec![("かんい".to_string(), "簡易".to_string())],
        "選んだ候補の読みで学習する"
    );
}

#[test]
fn space_converts_the_top_reading_like_typed_input() {
    let mut e = engine(true);
    e.glide_input(&stroke(None));
    let r = e.perform_action("s", &nagi_protocol::methods::TouchAction::Space);
    assert!(r.consumed);
    assert_eq!(e.snapshot("s").unwrap().state, StateKind::Converting);
    assert_eq!(r.preedit.unwrap().text, "漢字");
}

#[test]
fn next_glide_commits_the_previous_top_candidate() {
    let recorder = Arc::new(Recorder::default());
    let mut e = engine(true);
    e.set_commit_observer(recorder.clone());
    e.glide_input(&stroke(None));
    let r = e.glide_input(&stroke(None));
    // 1 語目は先頭の候補（漢字）で確定し、2 語目が入力中になる
    assert_eq!(r.commit.as_deref(), Some("漢字"));
    // 2 語目も同じ読みなので、入力中の表示は変わらない（差分なし）
    assert!(r.preedit.is_none());
    assert_eq!(e.snapshot("s").unwrap().preedit.text, "かんじ");
    assert_eq!(e.snapshot("s").unwrap().state, StateKind::Composing);
    assert_eq!(
        *recorder.0.lock().unwrap(),
        vec![("かんじ".to_string(), "漢字".to_string())]
    );
}

#[test]
fn edited_text_is_committed_as_is_before_the_next_glide() {
    let mut e = engine(true);
    e.glide_input(&stroke(None));
    // 1 文字足して読みが変わったら、先頭の候補ではなく見えている文字列を確定する
    e.insert_reading("s", &ReadingInput::Text("あ".into()));
    let r = e.glide_input(&stroke(None));
    assert_eq!(r.commit.as_deref(), Some("かんじあ"));
}

#[test]
fn stale_layout_id_and_non_hiragana_mode_are_ignored() {
    let mut e = engine(true);
    // 配置が切り替わった直後の古い軌跡
    assert!(!e.glide_input(&stroke(Some("other"))).consumed);
    // 英数モードでは認識しない
    e.perform_action(
        "s",
        &nagi_protocol::methods::TouchAction::SetMode(InputMode::Alphanumeric),
    );
    assert!(!e.glide_input(&stroke(None)).consumed);
}

#[test]
fn unrecognized_stroke_leaves_the_composing_text_alone() {
    let mut e = Engine::new(Arc::new(MockBackend::new()), config(true));
    e.set_layout_geometry(&geometry("qwerty-1"));
    e.insert_reading("s", &ReadingInput::Text("あ".into()));
    let r = e.glide_input(&stroke(None));
    assert!(!r.consumed);
    assert!(r.commit.is_none());
    assert_eq!(e.snapshot("s").unwrap().preedit.text, "あ");
}

#[test]
fn glide_candidates_disappear_with_the_composing_text() {
    let mut e = engine(true);
    e.glide_input(&stroke(None));
    let r = e.perform_action("s", &nagi_protocol::methods::TouchAction::Cancel);
    assert!(r.consumed);
    assert_eq!(e.snapshot("s").unwrap().state, StateKind::Direct);
    // 同じ読みを打ち直しても、古い Glide の候補は出ない
    e.insert_reading("s", &ReadingInput::Text("かんじ".into()));
    let items = e
        .refresh_composing_candidates("s", "かんじ")
        .and_then(|r| r.candidates)
        .map(|c| c.items)
        .unwrap_or_default();
    assert!(
        items
            .iter()
            .all(|i| !i.sources.contains(&CandidateSource::Glide))
    );
}

type GlideScorer = Box<dyn Fn(&str, &[String]) -> Option<Vec<f32>> + Send + Sync>;

/// ストロークごとに異なる認識結果と、左文脈スコアを返せるテスト用バックエンド
struct SequencedGlideBackend {
    inner: MockBackend,
    strokes: Vec<Vec<GlideReading>>,
    call: AtomicUsize,
    /// `(left_context, readings) -> Option<scores>`
    scorer: Option<GlideScorer>,
}

impl ConversionBackend for SequencedGlideBackend {
    fn name(&self) -> &str {
        "sequenced-glide"
    }

    fn convert_sentence(&self, reading: &str, left_context: &str) -> Vec<BackendSegment> {
        self.inner.convert_sentence(reading, left_context)
    }

    fn segment_candidates(
        &self,
        reading: &str,
        left_context: &str,
        limit: usize,
    ) -> Vec<BackendCandidate> {
        self.inner.segment_candidates(reading, left_context, limit)
    }

    fn glide_readings(
        &self,
        _points: &[GlidePoint],
        _geometry: &SetLayoutGeometryParams,
        limit: usize,
    ) -> Vec<GlideReading> {
        let i = self.call.fetch_add(1, Ordering::SeqCst);
        self.strokes
            .get(i)
            .or_else(|| self.strokes.last())
            .map(|v| v.iter().take(limit).cloned().collect())
            .unwrap_or_default()
    }

    fn score_glide_readings(&self, readings: &[String], left_context: &str) -> Option<Vec<f32>> {
        self.scorer.as_ref().and_then(|f| f(left_context, readings))
    }
}

#[derive(Default)]
struct SecureAwareRecorder(Mutex<Vec<(bool, String, String)>>);

impl CommitObserver for SecureAwareRecorder {
    fn on_commit(&self, ctx: &CommitContext<'_>, segments: &[CommittedSegment]) {
        let mut v = self.0.lock().unwrap();
        for s in segments {
            v.push((ctx.secure_input, s.reading.clone(), s.surface.clone()));
        }
    }

    fn on_forget(&self, _: &CommitContext<'_>, _: &str, _: &str) -> bool {
        false
    }
}

#[test]
fn left_context_promotes_second_glide_reading_to_first() {
    let inner = MockBackend::new()
        .with_sentence("かんじ", vec![("かんじ", vec!["漢字", "感じ"])])
        .with_sentence("かんい", vec![("かんい", vec!["簡易"])])
        .with_segments("かんじ", vec!["漢字"])
        .with_segments("かんい", vec!["簡易"])
        .with_segments("かんし", vec!["監視"]);
    let b = SequencedGlideBackend {
        inner,
        strokes: vec![vec![
            GlideReading {
                reading: "かんじ".into(),
                score: -1.0,
            },
            GlideReading {
                reading: "かんい".into(),
                score: -1.2,
            },
            GlideReading {
                reading: "かんし".into(),
                score: -2.5,
            },
        ]],
        call: AtomicUsize::new(0),
        scorer: Some(Box::new(|left, readings| {
            // 左文脈「てつづきを」のときは 2 位の「かんい」を強く支持する
            if left.contains("てつづきを") {
                Some(
                    readings
                        .iter()
                        .map(|r| match r.as_str() {
                            "かんい" => -0.5,
                            "かんじ" => -5.0,
                            _ => -8.0,
                        })
                        .collect(),
                )
            } else {
                None
            }
        })),
    };
    let mut e = Engine::new(Arc::new(b), config(true));
    e.set_layout_geometry(&geometry("qwerty-1"));

    // 左文脈なし: 認識順のまま 1 位は「かんじ」
    let r = e.glide_input(&stroke(None));
    assert_eq!(r.preedit.as_ref().unwrap().text, "かんじ");
    assert_eq!(r.candidates.as_ref().unwrap().items[0].surface, "漢字");
    e.perform_action("s", &nagi_protocol::methods::TouchAction::Cancel);

    // 左文脈あり: 2 位の「かんい」が 1 位へ昇格する
    e.set_context(
        "s",
        &SetContextParams {
            session_id: "s".into(),
            surrounding_text: Some(SurroundingText {
                text: "てつづきを".into(),
                cursor: 5,
            }),
            app_id: None,
            secure_input: Some(false),
        },
    );
    let r = e.glide_input(&stroke(None));
    assert_eq!(r.preedit.as_ref().unwrap().text, "かんい");
    assert_eq!(r.candidates.as_ref().unwrap().items[0].surface, "簡易");
}

#[test]
fn glide_continuous_concatenates_two_strokes_while_default_auto_commits() {
    let make = |continuous: bool| {
        let inner = MockBackend::new()
            .with_sentence("がっこう", vec![("がっこう", vec!["学校"])])
            .with_sentence("しんぶん", vec![("しんぶん", vec!["新聞"])])
            .with_sentence(
                "がっこうしんぶん",
                vec![("がっこう", vec!["学校"]), ("しんぶん", vec!["新聞"])],
            )
            .with_segments("がっこうしんぷん", vec!["学校神父ん"]);
        let b = SequencedGlideBackend {
            inner,
            strokes: vec![
                vec![GlideReading {
                    reading: "がっこう".into(),
                    score: -1.0,
                }],
                vec![
                    GlideReading {
                        reading: "しんぶん".into(),
                        score: -1.0,
                    },
                    GlideReading {
                        reading: "しんぷん".into(),
                        score: -1.5,
                    },
                ],
            ],
            call: AtomicUsize::new(0),
            scorer: None,
        };
        let mut e = Engine::new(
            Arc::new(b),
            EngineConfig {
                glide_input: true,
                glide_continuous: continuous,
                ..EngineConfig::default()
            },
        );
        e.set_layout_geometry(&geometry("qwerty-1"));
        e
    };

    // 既定（false）: 2 ストローク目で 1 語目を自動確定する
    assert!(!EngineConfig::default().glide_continuous);
    let mut off = make(false);
    let r1 = off.glide_input(&stroke(None));
    assert!(r1.commit.is_none());
    assert_eq!(r1.preedit.as_ref().unwrap().text, "がっこう");
    let r2 = off.glide_input(&stroke(None));
    assert_eq!(r2.commit.as_deref(), Some("学校"));
    assert_eq!(r2.preedit.as_ref().unwrap().text, "しんぶん");

    // 有効（true）: 2 ストローク目で確定せず連結し、文変換候補を出す
    let recorder = Arc::new(SecureAwareRecorder::default());
    let mut on = make(true);
    on.set_commit_observer(recorder.clone());
    let r1 = on.glide_input(&stroke(None));
    assert!(r1.commit.is_none());
    assert_eq!(r1.preedit.as_ref().unwrap().text, "がっこう");
    let r2 = on.glide_input(&stroke(None));
    assert!(r2.commit.is_none(), "連続なぞりでは自動確定しない");
    assert_eq!(r2.preedit.as_ref().unwrap().text, "がっこうしんぶん");
    assert_eq!(on.snapshot("s").unwrap().state, StateKind::Composing);
    let cands = r2.candidates.expect("連結後の文変換候補");
    assert_eq!(cands.items[0].surface, "学校新聞");
    assert_eq!(cands.items[0].sources[0], CandidateSource::Glide);

    // Space で文変換して Enter 確定すると 2 文節とも学習通知される
    let sp = on.perform_action("s", &nagi_protocol::methods::TouchAction::Space);
    assert_eq!(sp.preedit.as_ref().unwrap().text, "学校新聞");
    let ent = on.process_key("s", &parse_key("Enter").unwrap());
    assert_eq!(ent.commit.as_deref(), Some("学校新聞"));
    assert_eq!(
        *recorder.0.lock().unwrap(),
        vec![
            (false, "がっこう".into(), "学校".into()),
            (false, "しんぶん".into(), "新聞".into()),
        ]
    );
}

#[test]
fn glide_continuous_in_converting_appends_segment_without_committing() {
    let inner = MockBackend::new()
        .with_sentence("がっこう", vec![("がっこう", vec!["学校"])])
        .with_sentence("しんぶん", vec![("しんぶん", vec!["新聞"])])
        .with_segments("しんぶん", vec!["新聞", "新文"]);
    let b = SequencedGlideBackend {
        inner,
        strokes: vec![
            vec![GlideReading {
                reading: "がっこう".into(),
                score: -1.0,
            }],
            vec![GlideReading {
                reading: "しんぶん".into(),
                score: -1.0,
            }],
        ],
        call: AtomicUsize::new(0),
        scorer: None,
    };
    let mut e = Engine::new(
        Arc::new(b),
        EngineConfig {
            glide_input: true,
            glide_continuous: true,
            ..EngineConfig::default()
        },
    );
    e.set_layout_geometry(&geometry("qwerty-1"));

    e.glide_input(&stroke(None));
    e.perform_action("s", &nagi_protocol::methods::TouchAction::Space);
    assert_eq!(e.snapshot("s").unwrap().state, StateKind::Converting);

    let r2 = e.glide_input(&stroke(None));
    assert!(r2.commit.is_none());
    assert_eq!(e.snapshot("s").unwrap().state, StateKind::Converting);
    let preedit = r2.preedit.expect("連結後のプリエディット");
    assert_eq!(preedit.text, "学校新聞");
    assert_eq!(preedit.segments.len(), 2);
    assert_eq!(preedit.focus, Some(1));
    assert!(r2.candidates.as_ref().is_some_and(|c| c.visible));
}

#[test]
fn enter_commit_notifies_observer_for_glide_words_with_secure_flag() {
    let recorder = Arc::new(SecureAwareRecorder::default());
    let mut e = engine(true);
    e.set_commit_observer(recorder.clone());

    // 非セキュア: Enter 確定でグライド入力由来の語が通知される
    e.glide_input(&stroke(None));
    let r = e.process_key("s", &parse_key("Enter").unwrap());
    assert_eq!(r.commit.as_deref(), Some("かんじ"));

    // セキュア: secure_input = true で通知される（LearningObserver 側で除外される）
    e.set_context(
        "s",
        &SetContextParams {
            session_id: "s".into(),
            surrounding_text: None,
            app_id: None,
            secure_input: Some(true),
        },
    );
    e.glide_input(&stroke(None));
    let r = e.process_key("s", &parse_key("Enter").unwrap());
    assert_eq!(r.commit.as_deref(), Some("かんじ"));

    assert_eq!(
        *recorder.0.lock().unwrap(),
        vec![
            (false, "かんじ".into(), "かんじ".into()),
            (true, "かんじ".into(), "かんじ".into()),
        ]
    );
}

#[test]
fn glide_cancels_a_running_style_action() {
    use nagi_engine::KeyMap;
    let bindings = vec![(
        nagi_engine::KeyContext::Composing,
        "Ctrl+t".to_string(),
        "StyleAction(formalize)".to_string(),
    )];
    let (keymap, warnings) = KeyMap::with_preset("standard", &bindings);
    assert!(warnings.is_empty(), "{warnings:?}");
    let config = EngineConfig {
        glide_input: true,
        keymap,
        ..EngineConfig::default()
    };
    let mut e = Engine::new(Arc::new(backend()), config);
    e.set_layout_geometry(&geometry("qwerty-1"));
    e.insert_reading("s", &ReadingInput::Text("あ".into()));
    e.process_key("s", &parse_key("Ctrl+t").unwrap());
    assert_eq!(e.snapshot("s").unwrap().state, StateKind::StyleAction);
    let req = e.take_style_request().expect("要求が積まれる");
    let r = e.glide_input(&stroke(None));
    assert!(r.consumed);
    // 遅れて届いたスタイル変換の結果で、なぞり入力が上書きされない
    assert!(
        e.apply_style_result("s", req.revision, Ok("本日".into()))
            .is_none()
    );
    let snap = e.snapshot("s").unwrap();
    assert_eq!(snap.state, StateKind::Composing);
    assert_eq!(snap.preedit.text, "かんじ");
}
