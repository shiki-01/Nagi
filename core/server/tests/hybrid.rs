//! 変換パイプライン（`Pipeline`）の LLM 経路のテスト。モデルは差し替え可能な偽物を使うので、
//! 推論ライブラリもモデルファイルも要らない。

use nagi_engine::ConversionBackend;
use nagi_learn::{LearnConfig, Learner};
use nagi_profile::SystemInfo;
use nagi_protocol::view::CandidateSource;
use nagi_server::{Pipeline, Runtime, Tunables};
use std::time::{Duration, Instant};

mod common;
use common::{FakeModel, dict};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
fn backend(model: FakeModel, budget_ms: u64) -> Pipeline {
    let runtime = Runtime::new(
        SystemInfo {
            total_memory_mb: 16384,
            cpu_cores: 8,
            has_gpu: false,
        },
        true,
        Tunables {
            sync_budget: Duration::from_millis(budget_ms),
            ..Tunables::default()
        },
        Learner::new(LearnConfig::default()),
        None,
    );
    Pipeline::new(Some(dict()), Some(Box::new(model)), runtime)
}

/// 条件が満たされるまで短い間隔でポーリングする。成功時はすぐ返り、上限は遅い CI ランナーでも
/// 足りるよう十分長く取る（上限まで待つのは失敗時だけ）
const WAIT_LIMIT: Duration = Duration::from_secs(15);

fn wait_until(what: &str, mut cond: impl FnMut() -> bool) {
    let deadline = Instant::now() + WAIT_LIMIT;
    while !cond() {
        assert!(Instant::now() < deadline, "{what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn joined(segs: &[nagi_engine::BackendSegment]) -> Vec<(String, String)> {
    segs.iter()
        .map(|s| (s.reading.clone(), s.surface.clone()))
        .collect()
}

/// `beam_width` を固定した `Pipeline`（プロファイルの自動判定に依存しないテスト用）
fn backend_with_beam_width(model: FakeModel, beam_width: usize) -> Pipeline {
    let runtime = Runtime::new(
        SystemInfo {
            total_memory_mb: 16384,
            cpu_cores: 8,
            has_gpu: false,
        },
        true,
        Tunables {
            sync_budget: Duration::from_millis(1000),
            beam_width_override: Some(beam_width),
            ..Tunables::default()
        },
        Learner::new(LearnConfig::default()),
        None,
    );
    Pipeline::new(Some(dict()), Some(Box::new(model)), runtime)
}

fn full_surface(sentence: &nagi_engine::BackendSentence) -> String {
    sentence
        .segments
        .iter()
        .map(|s| s.surface.as_str())
        .collect()
}

fn full_reading(sentence: &nagi_engine::BackendSentence) -> String {
    sentence
        .segments
        .iter()
        .map(|s| s.reading.as_str())
        .collect()
}

#[test]
fn llm_surface_is_aligned_into_bunsetsu_with_llm_source() {
    let b = backend(
        FakeModel::new(&[("きょうはこうえんにいく", "今日は講演に行く")]),
        1000,
    );
    let segs = b.convert_sentence("きょうはこうえんにいく", "");
    assert_eq!(
        joined(&segs),
        [
            ("きょうは".to_string(), "今日は".to_string()),
            ("こうえんに".to_string(), "講演に".to_string()),
            ("いく".to_string(), "行く".to_string()),
        ]
    );
    assert!(segs.iter().all(|s| s.sources == [CandidateSource::Llm]));
}

#[test]
fn model_errors_fall_back_to_dictionary() {
    let b = backend(FakeModel::new(&[]), 1000);
    let segs = b.convert_sentence("きょうはこうえんにいく", "");
    let surface: String = segs.iter().map(|s| s.surface.as_str()).collect();
    assert_eq!(surface, "今日は公園に行く");
    assert!(
        segs.iter()
            .all(|s| !s.sources.contains(&CandidateSource::Llm))
    );
}

#[test]
fn implausible_llm_output_is_rejected() {
    // 私用領域文字・極端に長い出力は採用しない
    for bad in ["\u{EE01}公園", "公園".repeat(30).as_str(), ""] {
        let b = backend(FakeModel::new(&[("こうえん", bad)]), 1000);
        let segs = b.convert_sentence("こうえん", "");
        assert_eq!(joined(&segs)[0].1, "公園", "{bad:?}");
    }
}

#[test]
fn unalignable_output_becomes_single_segment() {
    // 読みに存在しないひらがなを含む出力: アライメントできないので 1 文節（表記は LLM のまま）
    let b = backend(FakeModel::new(&[("こうえん", "ほげ")]), 1000);
    let segs = b.convert_sentence("こうえん", "");
    assert_eq!(
        joined(&segs),
        [("こうえん".to_string(), "ほげ".to_string())]
    );
    assert_eq!(segs[0].sources, [CandidateSource::Llm]);
}

#[test]
fn slow_model_times_out_then_result_is_cached() {
    // 遅延は予算（30ms）より十分長く、負荷で多少遅れても「予算を超えて待たない」を判定できる値にする
    let mut model = FakeModel::new(&[("こうえん", "講演")]);
    model.delay = Duration::from_millis(1000);
    let converts = model.converts.clone();
    let b = backend(model, 30);

    let started = Instant::now();
    let segs = b.convert_sentence("こうえん", "");
    assert!(
        started.elapsed() < Duration::from_millis(800),
        "予算を超えて（モデルの完了まで）待たない"
    );
    assert_eq!(joined(&segs)[0].1, "公園", "予算超過時は辞書の結果");

    // 推論はバックグラウンドで完了し、キャッシュに入る（完了通知が積まれたらキャッシュ済み）
    let mut completions = Vec::new();
    wait_until("バックグラウンド推論が完了しない", || {
        completions.extend(b.take_completions());
        !completions.is_empty()
    });
    let started = Instant::now();
    let segs = b.convert_sentence("こうえん", "");
    assert_eq!(
        joined(&segs)[0].1,
        "講演",
        "次回はキャッシュから LLM の結果が即座に返る"
    );
    assert!(
        started.elapsed() < Duration::from_millis(500),
        "キャッシュ参照でモデルの完了（1000ms）を待たない"
    );
    assert_eq!(converts.load(Ordering::SeqCst), 1, "再推論しない");
}

#[test]
fn left_context_reaches_the_model_and_keys_the_cache() {
    let model = FakeModel::new(&[("こうえん", "公園")]);
    let contexts = model.last_contexts.clone();
    let b = backend(model, 1000);
    b.convert_sentence("こうえん", "近所の");
    b.convert_sentence("こうえん", "近所の"); // キャッシュ
    b.convert_sentence("こうえん", "大学の先生が"); // 文脈が違えば再推論
    assert_eq!(*contexts.lock().unwrap(), ["近所の", "大学の先生が"]);
}

#[test]
fn candidates_put_llm_first_then_rescored_dictionary_candidates() {
    let b = backend(FakeModel::new(&[("こうえん", "公園")]), 1000);
    // 文脈なし: LLM の 公園 → 再採点で最良の 後援 → 残りは辞書順
    let c = b.segment_candidates("こうえん", "", 10);
    let surf: Vec<_> = c.iter().map(|x| x.surface.as_str()).collect();
    assert_eq!(surf, ["公園", "後援", "講演", "こうえん"]);
    assert!(c[0].sources.contains(&CandidateSource::Llm));
    assert!(
        c[0].sources.contains(&CandidateSource::SystemDict),
        "辞書にもある表記は出所を併記する"
    );
    assert_eq!(c[3].sources, [CandidateSource::Kana]);
    // 文脈が変われば再採点の結果も変わる
    let c = b.segment_candidates("こうえん", "大学の先生が", 10);
    let surf: Vec<_> = c.iter().map(|x| x.surface.as_str()).collect();
    assert_eq!(&surf[..2], ["公園", "講演"]);
    // limit
    assert_eq!(b.segment_candidates("こうえん", "", 2).len(), 2);
    // 表記の重複はない
    let unique: std::collections::HashSet<_> = surf.iter().collect();
    assert_eq!(unique.len(), surf.len());
}

#[test]
fn candidates_fall_back_to_dictionary_order_without_llm_result() {
    let b = backend(FakeModel::new(&[]), 1000);
    let c = b.segment_candidates("こうえん", "", 10);
    let surf: Vec<_> = c.iter().map(|x| x.surface.as_str()).collect();
    assert_eq!(surf[0], "公園");
    assert!(surf.contains(&"講演"));
}

#[test]
fn long_input_is_converted_in_chunks() {
    // 60 文字を超える入力は辞書の文節境界で分け、前のチャンクの結果を左文脈にして順に変換する
    let reading = "きょうはこうえんにいく".repeat(8); // 88 文字
    let model = FakeModel::new(&[]);
    let contexts = model.last_contexts.clone();
    let b = backend(model, 1000);
    let segs = b.convert_sentence(&reading, "");
    assert_eq!(
        segs.iter().map(|s| s.reading.as_str()).collect::<String>(),
        reading
    );
    let calls = contexts.lock().unwrap().len();
    assert!(calls >= 2, "チャンクごとに推論する: {calls}");
    assert!(
        contexts
            .lock()
            .unwrap()
            .iter()
            .skip(1)
            .all(|c| !c.is_empty()),
        "2 つ目以降のチャンクには文脈が渡る"
    );
}

#[test]
fn slow_model_queues_completion_after_timeout() {
    use std::sync::atomic::Ordering;

    let mut model = FakeModel::new(&[("こうえん", "講演")]);
    model.delay = Duration::from_millis(1000);
    let converts = model.converts.clone();
    let b = backend(model, 30);

    // 最初の convert_sentence: 予算超過で辞書の結果
    let started = Instant::now();
    let segs = b.convert_sentence("こうえん", "");
    assert!(
        started.elapsed() < Duration::from_millis(800),
        "予算内に返る"
    );
    assert_eq!(joined(&segs)[0].1, "公園", "予算超過時は辞書の結果");

    // バックグラウンド推論が完了し、完了通知が積まれるまで待つ
    let mut completions = Vec::new();
    wait_until("完了通知が積まれない", || {
        completions.extend(b.take_completions());
        !completions.is_empty()
    });
    assert_eq!(completions[0].reading, "こうえん");
    assert_eq!(completions[0].left_context, "");

    // 次回は キャッシュから即座に LLM の結果が返る
    let started = Instant::now();
    let segs = b.convert_sentence("こうえん", "");
    assert_eq!(
        joined(&segs)[0].1,
        "講演",
        "キャッシュから LLM の結果が即座に返る"
    );
    assert!(
        started.elapsed() < Duration::from_millis(500),
        "キャッシュ参照でモデルの完了（1000ms）を待たない"
    );
    assert_eq!(converts.load(Ordering::SeqCst), 1, "再推論しない");
}

/// 予算超過で辞書の結果を返した後、LLM の完了で `update_preedit` 通知が出て表示が差し替わる
#[test]
fn late_llm_result_is_pushed_as_update_preedit() {
    use nagi_engine::EngineConfig;
    use nagi_server::Server;
    use serde_json::{Value, json};
    use std::sync::Arc;

    let mut model = FakeModel::new(&[("こうえん", "講演")]);
    model.delay = Duration::from_millis(300);
    let mut server = Server::new(
        Arc::new(backend(model, 30)),
        "balanced",
        EngineConfig::default(),
    );
    let mut send = |request: Value| -> Vec<Value> {
        server
            .handle_line(&request.to_string())
            .iter()
            .map(|l| serde_json::from_str(l).expect("JSON"))
            .collect()
    };
    send(
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
        "protocol_version":1,"client_name":"t","client_version":"0","os":"test"}}),
    );
    let mut key = |id: i64, c: char| {
        send(
            json!({"jsonrpc":"2.0","id":id,"method":"process_key","params":{
            "session_id":"s","keysym":c as u32,"keycode":0,"text":c.to_string(),
            "modifiers":{},"kind":"down"}}),
        )
    };
    for (i, c) in "kouenn".chars().enumerate() {
        key(10 + i as i64, c);
    }
    let space = key(99, ' ');
    let response = &space[0]["result"];
    assert_eq!(
        response["preedit"]["text"], "公園",
        "予算超過時は辞書の結果"
    );
    let space_revision = response["revision"].as_u64().unwrap();

    // LLM の完了を待つ（ping の応答のあとに通知が続く）。遅い環境では完了が Space 自身の応答の
    // 直後に付いて来ることもあるので、Space の応答の通知も見る。上限付きでポーリングする
    let mut update = space
        .iter()
        .find(|l| l["method"] == "update_preedit")
        .cloned();
    wait_until("update_preedit が届かない", || {
        if update.is_none() {
            let lines = send(json!({"jsonrpc":"2.0","id":2,"method":"ping"}));
            update = lines.into_iter().find(|l| l["method"] == "update_preedit");
        }
        update.is_some()
    });
    let update = update.unwrap();
    let params = &update["params"];
    assert_eq!(params["session_id"], "s");
    assert_eq!(params["preedit"]["text"], "講演");
    assert!(params["revision"].as_u64().unwrap() > space_revision);
}

/// 自前のループを持つ呼び出し側（C ABI）向け: LLM の完了でコールバックが呼ばれ、
/// 次のリクエストを待たずに `poll_notifications` で `update_preedit` を取り出せる
#[test]
fn wake_callback_and_poll_notifications_deliver_late_llm_result() {
    use nagi_engine::EngineConfig;
    use nagi_server::Server;
    use serde_json::{Value, json};
    use std::sync::{Arc, mpsc};

    let mut model = FakeModel::new(&[("こうえん", "講演")]);
    model.delay = Duration::from_millis(300);
    let mut server = Server::new(
        Arc::new(backend(model, 30)),
        "balanced",
        EngineConfig::default(),
    );
    let (wake_tx, wake_rx) = mpsc::channel::<()>();
    let wake_tx = std::sync::Mutex::new(wake_tx);
    server.set_wake_callback(Arc::new(move || {
        let _ = wake_tx.lock().unwrap().send(());
    }));

    // 初期化前は通知を取り出さない
    assert!(server.poll_notifications().is_empty());

    let send = |server: &mut Server, request: Value| -> Vec<Value> {
        server
            .handle_line(&request.to_string())
            .iter()
            .map(|l| serde_json::from_str(l).expect("JSON"))
            .collect()
    };
    send(
        &mut server,
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
        "protocol_version":1,"client_name":"t","client_version":"0","os":"test"}}),
    );
    let mut last = Vec::new();
    for (i, c) in "kouenn ".chars().enumerate() {
        last = send(
            &mut server,
            json!({"jsonrpc":"2.0","id":10 + i as i64,"method":"process_key","params":{
            "session_id":"s","keysym":c as u32,"keycode":0,"text":c.to_string(),
            "modifiers":{},"kind":"down"}}),
        );
    }
    assert_eq!(
        last[0]["result"]["preedit"]["text"], "公園",
        "予算超過時は辞書の結果"
    );

    // LLM の完了でコールバックが呼ばれる（リクエストは送らない）。遅い環境では完了が最後のキーの
    // 応答の直後に付いて来る（コールバックは呼ばれるが poll では空）こともあるので、その通知も見る。
    // 他の通知（設定再読み込み等）でも起こされうるので、見つかるまで起こされるたびに取り出す
    let mut update = last
        .iter()
        .find(|l| l["method"] == "update_preedit")
        .cloned();
    let deadline = Instant::now() + WAIT_LIMIT;
    while update.is_none() {
        let left = deadline.saturating_duration_since(Instant::now());
        wake_rx
            .recv_timeout(left)
            .expect("コールバックが呼ばれない");
        let lines: Vec<Value> = server
            .poll_notifications()
            .iter()
            .map(|l| serde_json::from_str(l).expect("JSON"))
            .collect();
        update = lines.into_iter().find(|l| l["method"] == "update_preedit");
    }
    let update = update.expect("update_preedit が取り出せる");
    assert_eq!(update["params"]["preedit"]["text"], "講演");
    // 取り出したあとは空
    assert!(server.poll_notifications().is_empty());
}

// ---- 文全体の N-best（sentence_candidates、ビームサーチの Pipeline への統合） ----

#[test]
fn sentence_candidates_are_beam_hypotheses_force_aligned() {
    let model = FakeModel::new(&[("きょうはこうえんにいく", "今日は公園に行く")]).with_beam(
        "きょうはこうえんにいく",
        &[
            ("今日は公園に行く", -0.1),
            ("今日は講演に行く", -1.5),
            ("今日は後援に行く", -2.0),
        ],
    );
    let b = backend_with_beam_width(model, 3);
    let sentences = b.sentence_candidates("きょうはこうえんにいく", "", 10);

    // 先頭3件は実LLMのビームサーチ由来（スコア順のまま強制アライメントされる）。
    // 4件目は辞書のk-best Viterbi（G-30）で件数を補った「こうえん」の未変換（かな）表記
    assert_eq!(sentences.len(), 4, "{sentences:?}");
    let surfaces: Vec<String> = sentences.iter().map(full_surface).collect();
    assert_eq!(
        surfaces,
        [
            "今日は公園に行く",
            "今日は講演に行く",
            "今日は後援に行く",
            "今日はこうえんに行く",
        ],
    );
    for s in sentences.iter().take(3) {
        assert_eq!(
            full_reading(s),
            "きょうはこうえんにいく",
            "reading を連結すると入力に一致すること"
        );
        assert!(
            s.segments
                .iter()
                .all(|seg| seg.sources == [CandidateSource::Llm])
        );
    }
    // それぞれ文節に分かれている（1 文節にまとまっていない）ことも確認する
    assert!(sentences.iter().all(|s| s.segments.len() >= 3));
}

#[test]
fn sentence_candidates_respects_limit() {
    let model = FakeModel::new(&[("こうえん", "公園")]).with_beam(
        "こうえん",
        &[("公園", -0.1), ("講演", -1.0), ("後援", -2.0)],
    );
    let b = backend_with_beam_width(model, 3);
    let sentences = b.sentence_candidates("こうえん", "", 2);
    assert_eq!(sentences.len(), 2);
}

#[test]
fn sentence_candidates_uses_dictionary_alternatives_when_beam_width_is_1() {
    // beam_width <= 1 では実LLMのビームサーチは使わないが、辞書のk-best Viterbi（G-30）が
    // 代わりに代替を補う（LLMが無い環境でもsentenceモードが機能するという設計意図どおり）
    let model = FakeModel::new(&[("こうえん", "公園")])
        .with_beam("こうえん", &[("公園", -0.1), ("講演", -1.0)]);
    let b = backend_with_beam_width(model, 1);
    let sentences = b.sentence_candidates("こうえん", "", 10);
    let surfaces: Vec<String> = sentences.iter().map(full_surface).collect();
    assert_eq!(surfaces, ["公園", "講演", "後援", "こうえん"]);
}

#[test]
fn sentence_candidates_falls_back_to_dictionary_when_hypotheses_collapse_to_one() {
    // ビームサーチが同じ表記ばかり返した場合（重複除去後 1 件）は、辞書のk-best Viterbiで補う
    let model = FakeModel::new(&[("こうえん", "公園")]).with_beam(
        "こうえん",
        &[("公園", -0.1), ("公園", -0.2), ("公園", -0.3)],
    );
    let b = backend_with_beam_width(model, 3);
    let sentences = b.sentence_candidates("こうえん", "", 10);
    let surfaces: Vec<String> = sentences.iter().map(full_surface).collect();
    assert_eq!(surfaces, ["公園", "講演", "後援", "こうえん"]);
}

#[test]
fn sentence_candidates_without_model_falls_back_to_dictionary() {
    let model = FakeModel::new(&[]);
    let b = backend_with_beam_width(model, 3);
    let sentences = b.sentence_candidates("きょうはこうえんにいく", "", 10);
    let surfaces: Vec<String> = sentences.iter().map(full_surface).collect();
    assert_eq!(
        surfaces,
        [
            "今日は公園に行く",
            "今日は講演に行く",
            "今日は後援に行く",
            "今日はこうえんに行く",
        ],
    );
}

/// 取り消し信号が立つまで `convert` を待ち続けるモデル（`Cancelled` で終わる）
struct BlockingModel {
    started: Arc<AtomicBool>,
    cancelled: Arc<AtomicBool>,
}

impl nagi_infer::ConversionModel for BlockingModel {
    fn id(&self) -> &str {
        "blocking"
    }

    fn convert(
        &mut self,
        req: &nagi_infer::ConvertRequest,
    ) -> Result<Vec<nagi_infer::Hypothesis>, nagi_infer::InferError> {
        self.started.store(true, Ordering::SeqCst);
        while !req.is_cancelled() {
            std::thread::sleep(Duration::from_millis(2));
        }
        self.cancelled.store(true, Ordering::SeqCst);
        Err(nagi_infer::InferError::Cancelled)
    }
}

/// 同期予算を超えて走り続ける推論は、`cancel_pending`（Cancel / Reset / FocusOut）で打ち切られる
#[test]
fn cancel_pending_aborts_running_inference() {
    let started = Arc::new(AtomicBool::new(false));
    let cancelled = Arc::new(AtomicBool::new(false));
    let runtime = Runtime::new(
        SystemInfo {
            total_memory_mb: 16384,
            cpu_cores: 8,
            has_gpu: false,
        },
        true,
        Tunables {
            sync_budget: Duration::from_secs(30),
            ..Tunables::default()
        },
        Learner::new(LearnConfig::default()),
        None,
    );
    let pipeline = Arc::new(Pipeline::new(
        Some(dict()),
        Some(Box::new(BlockingModel {
            started: started.clone(),
            cancelled: cancelled.clone(),
        })),
        runtime,
    ));
    let p = pipeline.clone();
    let handle = std::thread::spawn(move || p.convert_sentence("こうえん", ""));
    wait_until("推論が始まる", || started.load(Ordering::SeqCst));
    assert!(!cancelled.load(Ordering::SeqCst));
    pipeline.cancel_pending();
    wait_until("推論が打ち切られる", || {
        cancelled.load(Ordering::SeqCst)
    });
    // 呼び出し側も取り消しを受けて辞書の結果で戻る
    let segs = handle.join().unwrap();
    assert!(!segs.is_empty());
}

/// ドラフト（`draft_surface`）の受け渡しを記録するモデル
struct DraftRecorder {
    drafts: Arc<std::sync::Mutex<Vec<Option<String>>>>,
}

impl nagi_infer::ConversionModel for DraftRecorder {
    fn id(&self) -> &str {
        "draft-recorder"
    }

    fn convert(
        &mut self,
        req: &nagi_infer::ConvertRequest,
    ) -> Result<Vec<nagi_infer::Hypothesis>, nagi_infer::InferError> {
        self.drafts.lock().unwrap().push(req.draft_surface.clone());
        Ok(vec![nagi_infer::Hypothesis {
            surface: "公園".into(),
            score: 0.0,
        }])
    }
}

/// `speculative_decoding` の設定に応じて辞書の 1-best が `draft_surface` に渡る
#[test]
fn speculative_decoding_passes_dict_draft_only_when_enabled() {
    for speculative in [true, false] {
        let drafts = Arc::new(std::sync::Mutex::new(Vec::new()));
        let runtime = Runtime::new(
            SystemInfo {
                total_memory_mb: 16384,
                cpu_cores: 8,
                has_gpu: false,
            },
            true,
            Tunables {
                speculative_decoding: speculative,
                sync_budget: Duration::from_secs(5),
                ..Tunables::default()
            },
            Learner::new(LearnConfig::default()),
            None,
        );
        let pipeline = Pipeline::new(
            Some(dict()),
            Some(Box::new(DraftRecorder {
                drafts: drafts.clone(),
            })),
            runtime,
        );
        let segs = pipeline.convert_sentence("こうえん", "");
        assert_eq!(segs[0].surface, "公園");
        let recorded = drafts.lock().unwrap();
        assert_eq!(
            recorded.as_slice(),
            &[if speculative {
                Some("公園".to_string())
            } else {
                None
            }]
        );
    }
}

/// Engine の Cancel / Reset / FocusOut で実行中のバックエンド推論がキャンセルされる
#[test]
fn engine_cancel_reset_and_focus_out_abort_pending_inference() {
    use nagi_engine::{Engine, EngineConfig, parse_key};
    use nagi_protocol::methods::TouchAction;

    for trigger in ["cancel", "reset", "focus_out"] {
        let started = Arc::new(AtomicBool::new(false));
        let cancelled = Arc::new(AtomicBool::new(false));
        let runtime = Runtime::new(
            SystemInfo {
                total_memory_mb: 16384,
                cpu_cores: 8,
                has_gpu: false,
            },
            true,
            Tunables {
                sync_budget: Duration::from_secs(30),
                ..Tunables::default()
            },
            Learner::new(LearnConfig::default()),
            None,
        );
        let pipeline = Arc::new(Pipeline::new(
            Some(dict()),
            Some(Box::new(BlockingModel {
                started: started.clone(),
                cancelled: cancelled.clone(),
            })),
            runtime,
        ));
        let p = pipeline.clone();
        let handle = std::thread::spawn(move || p.convert_sentence("こうえん", ""));
        wait_until("推論が始まる", || started.load(Ordering::SeqCst));

        let mut engine = Engine::new(pipeline, EngineConfig::default());
        for c in ['k', 'a'] {
            engine.process_key("s", &parse_key(&c.to_string()).unwrap());
        }
        match trigger {
            "cancel" => {
                engine.perform_action("s", &TouchAction::Cancel);
            }
            "reset" => {
                engine.reset("s");
            }
            _ => {
                engine.focus_out("s");
            }
        }
        wait_until("Engine 操作で推論が中断される", || {
            cancelled.load(Ordering::SeqCst)
        });
        let _ = handle.join().unwrap();
    }
}
