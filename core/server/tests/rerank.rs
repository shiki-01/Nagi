//! 候補の再ランク（`[rerank]`）の統合テスト。`MockReranker` を差し込んで、順位の反映・
//! 既定（無効）で何も変わらないこと・secure input での抑止・失敗時のフォールバックを確認する。

use nagi_engine::{CommitContext, ConversionBackend};
use nagi_infer::{CandidateReranker, MockReranker};
use nagi_learn::{LearnConfig, Learner};
use nagi_profile::SystemInfo;
use nagi_server::{Pipeline, Runtime, Tunables};
use std::sync::Arc;

mod common;
use common::dict;

const READING: &str = "こうえん";

fn pipeline(enabled: bool, weight: f64, max_candidates: usize) -> Pipeline {
    let runtime = Runtime::new(
        SystemInfo {
            total_memory_mb: 16384,
            cpu_cores: 8,
            has_gpu: false,
        },
        true,
        Tunables {
            rerank_enabled: enabled,
            rerank_weight: weight,
            rerank_max_candidates: max_candidates,
            ..Tunables::default()
        },
        Learner::new(LearnConfig::default()),
        None,
    );
    Pipeline::new(Some(dict()), None, runtime)
}

fn surfaces(p: &Pipeline) -> Vec<String> {
    p.segment_candidates(READING, "", 10)
        .into_iter()
        .map(|c| c.surface)
        .collect()
}

fn sentences(p: &Pipeline) -> Vec<String> {
    p.sentence_candidates(READING, "", 5)
        .into_iter()
        .map(|s| s.segments.iter().map(|g| g.surface.as_str()).collect())
        .collect()
}

fn favor(surface: &str) -> Arc<MockReranker> {
    Arc::new(MockReranker::new([(surface.to_string(), 0.0)]))
}

#[test]
fn disabled_by_default_leaves_order_and_never_calls_reranker() {
    let baseline = surfaces(&pipeline(false, 1.0, 8));
    assert_eq!(baseline[0], "公園");
    let p = pipeline(false, 1.0, 8);
    let mock = favor("後援");
    p.set_reranker(Some(mock.clone() as Arc<dyn CandidateReranker>));
    assert_eq!(surfaces(&p), baseline);
    assert_eq!(mock.calls(), 0);
}

#[test]
fn enabled_reorders_segment_candidates() {
    let baseline = surfaces(&pipeline(false, 1.0, 8));
    let p = pipeline(true, 1.0, 8);
    let mock = favor("後援");
    p.set_reranker(Some(mock.clone() as Arc<dyn CandidateReranker>));
    let ranked = surfaces(&p);
    assert_eq!(ranked[0], "後援");
    // 並べ替えだけで、候補の集合は変わらない
    let mut a = baseline.clone();
    let mut b = ranked.clone();
    a.sort();
    b.sort();
    assert_eq!(a, b);
    let req = mock.last_request().unwrap();
    assert_eq!(req.reading, READING);
    assert!(req.candidates.len() <= 8);
}

#[test]
fn enabled_reorders_sentence_candidates() {
    let baseline = sentences(&pipeline(false, 1.0, 8));
    assert!(baseline.len() >= 2, "{baseline:?}");
    let target = baseline.last().unwrap().clone();
    let p = pipeline(true, 1.0, 8);
    p.set_reranker(Some(favor(&target) as Arc<dyn CandidateReranker>));
    let ranked = sentences(&p);
    assert_eq!(ranked[0], target);
    assert_eq!(ranked.len(), baseline.len());
}

#[test]
fn weight_zero_and_max_candidates_limit_the_effect() {
    let baseline = surfaces(&pipeline(false, 1.0, 8));
    // 重み 0 は元の順位のまま（再ランク器も呼ばない）
    let p = pipeline(true, 0.0, 8);
    let mock = favor("後援");
    p.set_reranker(Some(mock.clone() as Arc<dyn CandidateReranker>));
    assert_eq!(surfaces(&p), baseline);
    assert_eq!(mock.calls(), 0);
    // 上位 2 件だけが対象なら、3 位の「後援」は 1 位にならない
    let p = pipeline(true, 1.0, 2);
    p.set_reranker(Some(favor("後援") as Arc<dyn CandidateReranker>));
    let ranked = surfaces(&p);
    assert_ne!(ranked[0], "後援");
    assert_eq!(ranked.len(), baseline.len());
}

#[test]
fn secure_input_suppresses_rerank() {
    let baseline = surfaces(&pipeline(false, 1.0, 8));
    let p = pipeline(true, 1.0, 8);
    let mock = favor("後援");
    p.set_reranker(Some(mock.clone() as Arc<dyn CandidateReranker>));
    p.set_session_context(&CommitContext {
        session_id: "s",
        app_id: None,
        secure_input: true,
    });
    assert_eq!(surfaces(&p), baseline);
    assert_eq!(mock.calls(), 0);
    // secure input が解けたら再び効く
    p.set_session_context(&CommitContext {
        session_id: "s",
        app_id: None,
        secure_input: false,
    });
    assert_eq!(surfaces(&p)[0], "後援");
}

#[test]
fn error_not_ready_and_missing_reranker_fall_back_to_original_order() {
    let baseline = surfaces(&pipeline(false, 1.0, 8));
    let p = pipeline(true, 1.0, 8);
    // 差し込み前
    assert_eq!(surfaces(&p), baseline);
    // 採点に失敗
    let failing = Arc::new(MockReranker::failing());
    p.set_reranker(Some(failing.clone() as Arc<dyn CandidateReranker>));
    assert_eq!(surfaces(&p), baseline);
    assert!(failing.calls() >= 1);
    // 未準備
    let not_ready = Arc::new(MockReranker::new([("後援".to_string(), 0.0)]).with_ready(false));
    p.set_reranker(Some(not_ready.clone() as Arc<dyn CandidateReranker>));
    assert_eq!(surfaces(&p), baseline);
    assert_eq!(not_ready.calls(), 0);
    // 取り外し
    p.set_reranker(None);
    assert_eq!(surfaces(&p), baseline);
}

#[test]
fn cancel_pending_discards_nothing_when_idle() {
    // 取り消しは次の再ランクの開始時に下ろされるので、直前の cancel_pending は次回に影響しない
    let p = pipeline(true, 1.0, 8);
    p.set_reranker(Some(favor("後援") as Arc<dyn CandidateReranker>));
    p.cancel_pending();
    assert_eq!(surfaces(&p)[0], "後援");
}

#[test]
fn disabled_app_suppresses_rerank() {
    let runtime = Runtime::new(
        SystemInfo {
            total_memory_mb: 16384,
            cpu_cores: 8,
            has_gpu: false,
        },
        true,
        Tunables {
            rerank_enabled: true,
            rerank_weight: 1.0,
            rerank_max_candidates: 8,
            disabled_apps: vec!["com.example.secret".to_string()],
            ..Tunables::default()
        },
        Learner::new(LearnConfig::default()),
        None,
    );
    let p = Pipeline::new(Some(dict()), None, runtime);
    let mock = favor("後援");
    p.set_reranker(Some(mock.clone() as Arc<dyn CandidateReranker>));
    let ctx = |app: &'static str| CommitContext {
        session_id: "s",
        app_id: Some(app),
        secure_input: false,
    };
    p.set_session_context(&ctx("com.example.secret"));
    assert_eq!(surfaces(&p)[0], "公園");
    assert_eq!(mock.calls(), 0);
    p.set_session_context(&ctx("com.example.other"));
    assert_eq!(surfaces(&p)[0], "後援");
}
