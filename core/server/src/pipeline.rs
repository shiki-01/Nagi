//! 変換パイプライン（設計書 §4.5）: 学習 → ユーザー辞書 → LLM → システム辞書 → かな → Rewriter。
//!
//! engine の [`ConversionBackend`] の実装。各供給元の結果を、設定の優先順
//! （`ranking.source_order`）で 1 つの候補列に統合する。
//!
//! - **文全体の変換**: 読み全体を LLM（zenz）で変換して表記を得て、辞書の格子で強制アライメント
//!   （[`Dictionary::align_with`]）して文節に分ける。アライメントできなければ 1 文節にする。
//!   その後、優先順で LLM より前にある出所（学習・ユーザー辞書）が文節の読みと完全一致する
//!   結果を持っていれば、その表記に置き換える
//! - **文節の候補**: 各出所の候補を優先順に並べる。LLM の最良変換と、辞書候補の上位を LLM で
//!   文脈込みに再採点した順が `llm` / `system_dict` の位置に入る
//! - **待たせない**: 推論は別スレッドで実行し、予算（`conversion.sync_budget_ms`）を超えたら
//!   辞書の結果で応答する。推論は続行して結果をキャッシュに入れる
//! - **縮退**: モデルが無い・エラー・`minimal` プロファイルでは辞書だけ、辞書も無ければ読みのまま

use crate::fuzzy::{FuzzyEngine, ReadingScorer, Suggestion, auto_apply_pick};
use crate::glide::GlideEngine;
use crate::runtime::{Effective, Event, ModelControl, Runtime};
use nagi_dict::{Dictionary, Overlay};
use nagi_engine::{
    BackendCandidate, BackendSegment, BackendSentence, CommitContext, Completion,
    ConversionBackend, TypingHint,
};
use nagi_infer::{CandidateReranker, ConversionModel, ConvertRequest, RerankRequest};
use nagi_learn::context_hash;
use nagi_protocol::methods::NotifyLevel;
use nagi_protocol::view::CandidateSource;
use nagi_rewriter::{EmojiRewriter, Rewriter, RewriterChain};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};

/// 1 回の LLM 変換に渡す読みの最大文字数。超える場合は文節境界で分けて順に変換する
const MAX_LLM_CHARS: usize = 60;
/// 分割するときの 1 チャンクの目標文字数
const CHUNK_TARGET_CHARS: usize = 30;
/// キャッシュの最大件数
const CACHE_CAPACITY: usize = 512;
/// 学習結果で LLM の変換を置き換える最小スコア（`ln(1+count)` × 減衰。14 日以内の 1 回の確定なら超える）
const LEARN_OVERRIDE_MIN_SCORE: f64 = 0.3;
/// グライド認識で、学習スコア（`ln(1 + 確定回数)` ×減衰）を読みの事前確率の加点へ直す重み
const GLIDE_LEARN_WEIGHT: f32 = 0.5;

/// 文脈のハッシュ（学習の context_hash）に使う左文脈の文字数（engine が渡す上限）
const HASH_CONTEXT_CHARS: usize = 40;
/// キャリブレーション用の変換対象
const CALIBRATION_READING: &str = "きょうはいいてんきです";

type SharedModel = Arc<Mutex<Box<dyn ConversionModel>>>;
type Cache = Arc<Mutex<HashMap<(String, String), String>>>;
/// 曖昧入力の再採点の結果の記憶: (左文脈, 読み, 表記) → 対数確率
type ScoreCache = Arc<Mutex<HashMap<(String, String, String), f32>>>;
/// 再採点の記憶の最大件数（超えたら全部捨てる。入力のたびに同じ組を引くための小さな記憶）
const SCORE_CACHE_MAX: usize = 512;

/// モデルの解放 / 再読み込みの状態。推論スレッドと共有する
#[derive(Default)]
struct LlmState {
    /// 変換モデルを解放している（または解放を始めた）。真の間は推論を始めない
    unloaded: AtomicBool,
    /// 解放・再読み込みのたびに進める世代。推論の開始時と完了時で変わっていたら、その結果は捨てる
    generation: AtomicU64,
    /// LLM 呼び出し要求の通し番号。要求のたびに進める（陳腐化の判定用。G-51）
    requests: AtomicU64,
    /// 実行中（または待機中）の推論の取り消し信号。`cancel_pending` が全部に `true` を書く
    inflight: Mutex<Vec<nagi_infer::CancelFlag>>,
}

/// 呼び出し側が待ちをやめ（`abandoned`）、かつ、より新しい要求が投入済みなら、その要求は陳腐化している。
/// モデルのロックを取れた時点で真なら、推論せずに終わる（打鍵停止後に古い推論が溜まって走り続けるのを防ぐ）
fn is_stale_request(abandoned: bool, my_seq: u64, latest_seq: u64) -> bool {
    abandoned && latest_seq > my_seq
}

impl LlmState {
    /// 新しい推論の取り消し信号を作って記録する（終わって誰も持たなくなったものは掃除する）
    fn register_cancel(&self) -> nagi_infer::CancelFlag {
        let flag: nagi_infer::CancelFlag = Arc::default();
        let mut v = self
            .inflight
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        v.retain(|f| Arc::strong_count(f) > 1);
        v.push(flag.clone());
        flag
    }

    /// 実行中の推論をすべて取り消す
    fn cancel_all(&self) {
        let mut v = self
            .inflight
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for f in v.drain(..) {
            f.store(true, Ordering::SeqCst);
        }
    }

    /// 新しい要求の番号を採る
    fn next_request(&self) -> u64 {
        self.requests.fetch_add(1, Ordering::SeqCst) + 1
    }

    fn latest_request(&self) -> u64 {
        self.requests.load(Ordering::SeqCst)
    }

    fn is_unloaded(&self) -> bool {
        self.unloaded.load(Ordering::SeqCst)
    }

    fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }
}

struct Llm {
    model: SharedModel,
    state: Arc<LlmState>,
    cache: Cache,
    /// 曖昧入力の補正候補の再採点（`ConversionModel::score`）の記憶
    score_cache: ScoreCache,
    /// 直前に `reconcile_active` を呼んだときのプロファイル（変化を検出するため）
    last_profile: Mutex<nagi_profile::Profile>,
}

/// 変換モデル（zenz）の `score` で、曖昧入力の補正候補（読み → 表記）を左文脈つきで評価する。
///
/// 読みごとにプロンプトが違うので 1 件ずつ `score` を呼ぶ（候補 1 つ）。結果は記憶し、同じ入力で
/// 候補の一覧が何度も作り直されても再計算しない。`budget` を超えたら残りを諦めて `None`
/// （そこまでの結果は記憶に残るので、次の呼び出しで続きから進む）
struct LlmReadingScorer<'a> {
    llm: &'a Llm,
    persona: Option<String>,
    n_threads: usize,
}

impl ReadingScorer for LlmReadingScorer<'_> {
    fn score(
        &self,
        left_context: &str,
        items: &[(String, String)],
        budget: Duration,
    ) -> Option<Vec<f32>> {
        let left = tail(left_context, 40);
        let key = |r: &str, s: &str| (left.clone(), r.to_string(), s.to_string());
        let cached: Vec<Option<f32>> = {
            let cache = self.llm.score_cache.lock().ok()?;
            items
                .iter()
                .map(|(r, s)| cache.get(&key(r, s)).copied())
                .collect()
        };
        if cached.iter().all(Option::is_some) {
            return Some(cached.into_iter().flatten().collect());
        }
        let deadline = Instant::now() + budget;
        let (tx, rx) = mpsc::sync_channel::<bool>(1);
        let model = self.llm.model.clone();
        let state = self.llm.state.clone();
        let cache = self.llm.score_cache.clone();
        let todo: Vec<(String, String)> = items
            .iter()
            .zip(&cached)
            .filter(|(_, c)| c.is_none())
            .map(|(it, _)| it.clone())
            .collect();
        let persona = self.persona.clone();
        let n_threads = self.n_threads;
        let thread_left = left.clone();
        std::thread::Builder::new()
            .name("nagi-llm-fuzzy".into())
            .spawn(move || {
                let done = (|| {
                    let mut m = model.lock().ok()?;
                    if state.is_unloaded() {
                        return None;
                    }
                    m.set_n_threads(n_threads);
                    for (reading, surface) in &todo {
                        // 予算を超えたら、モデルのロックを長く握らないよう打ち切る
                        if Instant::now() >= deadline {
                            return Some(false);
                        }
                        let req = Pipeline::request(reading, &thread_left, persona.as_deref());
                        let score = *m.score(&req, std::slice::from_ref(surface)).ok()?.first()?;
                        if let Ok(mut c) = cache.lock() {
                            if c.len() >= SCORE_CACHE_MAX {
                                c.clear();
                            }
                            c.insert(
                                (thread_left.clone(), reading.clone(), surface.clone()),
                                score,
                            );
                        }
                    }
                    Some(true)
                })();
                let _ = tx.send(done.unwrap_or(false));
            })
            .ok()?;
        if !rx.recv_timeout(budget).ok()? {
            return None;
        }
        let cache = self.llm.score_cache.lock().ok()?;
        items
            .iter()
            .map(|(r, s)| cache.get(&key(r, s)).copied())
            .collect()
    }
}

/// LLM の非同期完了通知の置き場
struct Completions {
    queue: Mutex<Vec<Completion>>,
    waker: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
}

impl Completions {
    fn new() -> Self {
        Completions {
            queue: Mutex::new(Vec::new()),
            waker: Mutex::new(None),
        }
    }

    fn push(&self, completion: Completion) {
        if let Ok(mut q) = self.queue.lock() {
            q.push(completion);
        }
        // waker はロックの外で呼ぶ
        let waker = self.waker.lock().ok().and_then(|w| w.clone());
        if let Some(waker) = waker {
            waker();
        }
    }
}

/// 変換パイプライン
pub struct Pipeline {
    dict: Option<Arc<Dictionary>>,
    /// 変換モデル。起動時に無くても、非同期の読み込み完了後に [`Pipeline::attach_model`] で一度だけ入る
    llm: OnceLock<Llm>,
    runtime: Arc<Runtime>,
    completions: Arc<Completions>,
    rewriter: RewriterChain,
    /// 曖昧入力の提案器（隣接表などを最初に使うときに作る。無効な間は作らない）
    fuzzy: OnceLock<FuzzyEngine>,
    /// グライド入力（なぞり入力）の認識器。索引は `data/dict/nagi-glide.bin`、無ければ最初の認識で辞書から作る
    glide: GlideEngine,
    /// 英語の自動判定（語彙は `data/english/words.fst`。無ければ特徴量だけの劣化動作）
    english: nagi_english::Judge,
    /// カタカナ語の原語の候補（索引は `data/loanword/loanword.fst`。無ければ出さない）
    loanword: Option<nagi_loanword::LoanwordRewriter>,
    /// 利用者が登録した抑制語（`<user-dir>/suppressed.tsv`）。候補の統合直後に該当を除く
    suppressions: RwLock<Arc<crate::suppress::Suppressions>>,
    /// 処理中のセッションで学習を使ってよいか（`set_session_context` で engine が毎回伝える。
    /// secure input・停止アプリ・設定で無効なら `false`）。既定は `true`（engine を介さない利用向け）
    learning_scope: AtomicBool,
    /// 処理中のセッションが secure input か（`set_session_context` で記録。再ランクを止める）
    secure_input: AtomicBool,
    /// 候補の再ランク器（`[rerank]` が有効で、モデルが設定されているときだけ入る）
    reranker: RwLock<Option<Arc<dyn CandidateReranker>>>,
    /// 処理中のセッションのアプリが学習停止アプリか（`set_session_context` で記録。再ランクを止める）
    disabled_app: AtomicBool,
    /// 実行中の再ランクの世代と取り消し信号。要求ごとに新しい信号を発行し、`cancel_pending` が
    /// 現在のものを立てる（別の要求が前の要求の取り消しを打ち消さない）
    rerank_cancel: Mutex<(u64, nagi_infer::CancelFlag)>,
    /// 同期の LLM 待ち（`llm_convert`）の試行数と、`sync_budget` 超過で打ち切った数（診断用。
    /// `nagi-eval` 等が `sync_timeout_stats` で読む。実運用の挙動は変えない）
    sync_attempts: AtomicU64,
    sync_timeouts: AtomicU64,
}

/// dict・LLM の有無からバックエンド名を決める（`Pipeline::new` と `name()` の重複を1箇所にまとめる）
pub fn backend_name(has_dict: bool, has_llm: bool) -> &'static str {
    match (has_dict, has_llm) {
        (true, true) => "dict+llm",
        (true, false) => "dict",
        (false, _) => "kana",
    }
}

/// 設定（`convert.calculator` / `convert.date_time`。後者は日付と日付・時刻の両方）で無効にした Rewriter の識別子
fn excluded_rewriters(eff: &Effective) -> Vec<&'static str> {
    let mut excluded = Vec::new();
    if !eff.calculator {
        excluded.push(nagi_rewriter::SIMPLE_CALCULATOR_ID);
    }
    if !eff.date_time {
        excluded.push(nagi_rewriter::DIGITS_TO_DATE_ID);
        excluded.push(nagi_rewriter::DATE_TIME_ID);
    }
    excluded
}

/// LLM の出力として受け入れられるか（空・極端な長さ・私用領域文字・置換文字を弾く）
fn plausible(reading: &str, surface: &str) -> bool {
    let n_reading = reading.chars().count();
    let n_surface = surface.chars().count();
    n_surface > 0
        && n_surface <= n_reading * 3 + 8
        && !surface
            .chars()
            .any(|c| c == '\u{fffd}' || ('\u{e000}'..='\u{f8ff}').contains(&c) || c.is_control())
}

fn tail(s: &str, n: usize) -> String {
    let count = s.chars().count();
    s.chars().skip(count.saturating_sub(n)).collect()
}

fn source_of(surface: &str, reading: &str) -> CandidateSource {
    if surface == reading {
        CandidateSource::Kana
    } else {
        CandidateSource::SystemDict
    }
}

impl Pipeline {
    /// パイプラインを作る。`dict` が無ければ読みをそのまま返す。`model` が無ければ辞書のみ
    pub fn new(
        dict: Option<Arc<Dictionary>>,
        model: Option<Box<dyn ConversionModel>>,
        runtime: Arc<Runtime>,
    ) -> Self {
        let profile = runtime.profile();
        let llm = OnceLock::new();
        if let Some(m) = model {
            let _ = llm.set(Self::make_llm(m, profile));
        }
        let name = backend_name(dict.is_some(), llm.get().is_some());
        runtime.set_backend_name(name);
        // 日付・時刻の Rewriter はシステム時計（UTC）と、Runtime が決める UTC からのずれを使う
        let offset_runtime = runtime.clone();
        let date_time = nagi_rewriter::DateTimeRewriter::system(Arc::new(move || {
            offset_runtime.utc_offset_minutes()
        }));
        Pipeline {
            dict,
            llm,
            runtime,
            completions: Arc::new(Completions::new()),
            rewriter: RewriterChain::default_chain_with(date_time),
            fuzzy: OnceLock::new(),
            glide: GlideEngine::default(),
            english: nagi_english::Judge::standard(None),
            loanword: None,
            suppressions: RwLock::new(Arc::new(crate::suppress::Suppressions::empty())),
            learning_scope: AtomicBool::new(true),
            secure_input: AtomicBool::new(false),
            reranker: RwLock::new(None),
            disabled_app: AtomicBool::new(false),
            rerank_cancel: Mutex::new((0, Arc::new(AtomicBool::new(false)))),
            sync_attempts: AtomicU64::new(0),
            sync_timeouts: AtomicU64::new(0),
        }
    }

    /// 候補の再ランク器を差し込む（`None` で外す）。実際に使うかは `[rerank] enabled` と
    /// [`CandidateReranker::is_ready`] で決まる
    pub fn set_reranker(&self, reranker: Option<Arc<dyn CandidateReranker>>) {
        *self
            .reranker
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = reranker;
    }

    /// 先頭 `max_candidates` 件を再ランクの重み付きスコアで並べ替える。再ランクが無効・未準備・
    /// secure input 中・失敗・取り消しのときは何もしない（元の順位のまま）
    fn rerank_head<T>(
        &self,
        reading: &str,
        left_context: &str,
        items: &mut Vec<T>,
        surface_of: impl Fn(&T) -> String,
    ) {
        let t = self.runtime.tunables();
        if !t.rerank_enabled
            || t.rerank_weight <= 0.0
            || items.len() < 2
            || self.secure_input.load(Ordering::Relaxed)
            || self.disabled_app.load(Ordering::Relaxed)
        {
            return;
        }
        let Some(reranker) = self
            .reranker
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
        else {
            return;
        };
        if !reranker.is_ready() {
            return;
        }
        let n = t.rerank_max_candidates.min(items.len());
        let (generation, cancel) = {
            let mut cur = self
                .rerank_cancel
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            // 前の要求が残っていれば止める
            cur.1.store(true, Ordering::SeqCst);
            *cur = (cur.0 + 1, Arc::new(AtomicBool::new(false)));
            (cur.0, cur.1.clone())
        };
        let req = RerankRequest {
            left_context: left_context.to_string(),
            reading: reading.to_string(),
            candidates: items[..n].iter().map(&surface_of).collect(),
            cancel: Some(cancel.clone()),
        };
        let Ok(scores) = reranker.score_candidates(&req) else {
            return;
        };
        let current = self
            .rerank_cancel
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .0;
        if scores.len() != n || cancel.load(Ordering::SeqCst) || current != generation {
            return;
        }
        let order = rerank_order(&scores, t.rerank_weight);
        let mut head: Vec<Option<T>> = items.drain(..n).map(Some).collect();
        let reordered: Vec<T> = order.iter().filter_map(|&i| head[i].take()).collect();
        items.splice(0..0, reordered);
    }

    /// 学習の参照・記録を許す状況かの判定の入口（`Runtime::learning_allowed` に委ねる）。
    /// 候補生成・順位付け・予測のすべてがこれを通る
    fn learning_ok(&self, ctx: &CommitContext<'_>) -> bool {
        self.runtime.learning_allowed(ctx.secure_input, ctx.app_id)
    }

    /// 処理中のセッションで学習を使ってよいか（`set_session_context` で記録した結果）
    fn learning_in_scope(&self) -> bool {
        self.learning_scope.load(Ordering::Relaxed)
    }

    /// 学習済みの候補（スコア降順）。学習を止める状況では空（順位の押し上げ・学習キャッシュ候補に使わない）
    fn learn_lookup(&self, reading: &str, context_hash: u64) -> Vec<(String, f64)> {
        if !self.learning_in_scope() {
            return Vec::new();
        }
        self.runtime.learn_lookup(reading, context_hash)
    }

    /// 抑制語を差し替える（起動時・ファイルの再読み込み時・登録/解除のあと）
    pub fn set_suppressions(&self, suppressions: Arc<crate::suppress::Suppressions>) {
        *self.suppressions.write().unwrap_or_else(|e| e.into_inner()) = suppressions;
    }

    /// 現在の抑制語
    pub fn suppressions(&self) -> Arc<crate::suppress::Suppressions> {
        self.suppressions
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// 文節の `surface` が、`reading` の抑制語に当たるか。読みそのままの表記は対象外
    fn is_suppressed(&self, reading: &str, surface: &str) -> bool {
        surface != reading && self.suppressions().contains(reading, surface)
    }

    /// 文の中に、抑制語に当たる文節があるか
    fn sentence_has_suppressed(&self, segments: &[BackendSegment]) -> bool {
        let sup = self.suppressions();
        !sup.is_empty()
            && segments
                .iter()
                .any(|s| s.surface != s.reading && sup.contains(&s.reading, &s.surface))
    }

    /// 抑制語に当たる文節の表記を、抑制されていない次点（辞書の候補 → 読みそのまま）に置き換える
    fn replace_suppressed(&self, segments: &mut [BackendSegment], overlay: &Overlay) {
        let sup = self.suppressions();
        if sup.is_empty() {
            return;
        }
        for seg in segments.iter_mut() {
            if seg.surface == seg.reading || !sup.contains(&seg.reading, &seg.surface) {
                continue;
            }
            let next = self.dict.as_ref().and_then(|dict| {
                dict.segment_candidates_with(&seg.reading, 30, Some(overlay))
                    .into_iter()
                    .map(|c| c.surface)
                    .find(|s| *s != seg.reading && !sup.contains(&seg.reading, s))
            });
            seg.surface = next.unwrap_or_else(|| seg.reading.clone());
            seg.sources = vec![source_of(&seg.surface, &seg.reading)];
        }
    }

    /// グライド入力の索引（`nagi-glide.bin`）を取り付ける。`None` なら最初の認識で辞書から作る
    pub fn set_glide_index(&mut self, index: Option<Arc<nagi_glide::GlideIndex>>) {
        self.glide.set_index(index);
    }

    /// グライド入力の索引をファイル専用にする（無ければグライド利用不可。辞書からメモリ上に作らない）。
    /// `path` は索引ファイルの場所（`None` なら常に利用不可）
    pub fn set_glide_file_only(&mut self, path: Option<std::path::PathBuf>) {
        self.glide.set_file_only(path);
    }

    /// 英単語の語彙を取り付ける（英語の自動判定）。`None` なら特徴量だけで判定する（劣化動作）
    pub fn set_english_lexicon(&mut self, lexicon: Option<Arc<nagi_english::Lexicon>>) {
        self.english = nagi_english::Judge::standard(lexicon);
    }

    /// カタカナ語の原語の索引を取り付ける。`None` なら原語の候補を出さない
    pub fn set_loanword_index(&mut self, index: Option<Arc<nagi_loanword::LoanwordIndex>>) {
        self.loanword = index.map(nagi_loanword::LoanwordRewriter::new);
    }

    /// 英語の語彙を取り付けているか
    pub fn has_english_lexicon(&self) -> bool {
        self.english.has_lexicon()
    }

    /// 読みが日本語として単語に引けるか（システム辞書・ユーザー辞書・スニペット・学習）。
    /// 英語の自動判定で、日本語として尤もらしい読み（`sense` → せんせ など）を優先するために使う
    fn reading_is_known(&self, reading: &str) -> bool {
        if self
            .dict
            .as_ref()
            .is_some_and(|d| !d.lookup(reading).is_empty())
        {
            return true;
        }
        let overlay = self.runtime.overlay();
        !overlay.lookup(reading).is_empty()
            || !overlay.snippets(reading).is_empty()
            || self
                .learn_lookup(reading, context_hash(""))
                .iter()
                .any(|(_, score)| *score > 0.0)
    }

    fn make_llm(model: Box<dyn ConversionModel>, profile: nagi_profile::Profile) -> Llm {
        Llm {
            model: Arc::new(Mutex::new(model)),
            state: Arc::new(LlmState::default()),
            cache: Arc::new(Mutex::new(HashMap::new())),
            score_cache: Arc::new(Mutex::new(HashMap::new())),
            last_profile: Mutex::new(profile),
        }
    }

    /// 読み込みが済んだ変換モデルを後から取り付ける（起動を待たせないための非同期読み込み用）。
    /// 取り付けたあと、実行時状態に LLM ありを伝えて環境プロファイルを判定し直し（`profile_changed`
    /// 通知）、続けてウォームアップ / キャリブレーションを別スレッドで始める。
    /// 取り付け前の変換は辞書だけで応答する。すでに取り付け済みなら何もしない
    pub fn attach_model(&self, model: Box<dyn ConversionModel>) {
        // 先に llm を入れてから runtime に知らせる（use_llm が true になった時点で llm が必ずある）
        if self
            .llm
            .set(Self::make_llm(model, self.runtime.profile()))
            .is_err()
        {
            return;
        }
        self.runtime
            .set_backend_name(backend_name(self.dict.is_some(), true));
        // 解放・再読み込みの判定（Runtime::evaluate_model）と直列化して、判定と取り付けの間に
        // 入った解放要求を取りこぼさない
        let unloaded = self.runtime.serialize_model_changes(|| {
            if self.runtime.model_unloaded()
                && let Some(llm) = self.llm.get()
            {
                // 読み込み中にメモリ逼迫などで解放が要求された: 取り付けた直後に重みを手放す
                // （再読み込みが要求されるまで辞書のみ）
                llm.state.unloaded.store(true, Ordering::SeqCst);
                let generation = llm.state.generation.fetch_add(1, Ordering::SeqCst) + 1;
                Self::spawn_set_active(llm.model.clone(), llm.state.clone(), generation, false);
                true
            } else {
                self.runtime.set_llm_loaded(true);
                false
            }
        });
        if !unloaded {
            self.warm_up();
        }
    }

    /// 別スレッドでモデルの重みを解放 / 再読み込みする（呼び出し側を待たせない。実行中の推論があれば
    /// それが終わってから）。実行時に世代が `generation` から進んでいる（その後に解放・再読み込みが
    /// 要求された）要求は捨てる
    fn spawn_set_active(model: SharedModel, state: Arc<LlmState>, generation: u64, active: bool) {
        let _ = std::thread::Builder::new()
            .name("nagi-llm-active".into())
            .spawn(move || {
                if let Ok(mut m) = model.lock() {
                    if state.generation() != generation {
                        return;
                    }
                    let _ = m.set_active(active);
                }
            });
    }

    /// プロファイルの変化を見て、LLM をアクティブ / 非アクティブに切り替え、辞書の逆引き索引
    /// （`reconvert` 用。実データで約300MB規模。G-29 追記）を解放する（`Minimal` になったら
    /// 解放、そこから戻ったら次回使うときに再構築・再読み込み）。LLM の切り替えは別スレッドで
    /// 行うので待たせない
    fn reconcile_active(&self) {
        let current = self.runtime.profile();

        if let Some(llm) = self.llm.get()
            && let Ok(mut last) = llm.last_profile.lock()
            && *last != current
        {
            *last = current;
            drop(last);
            // 明示的に解放している間は、プロファイルが上がっても再読み込みしない（reload_model の仕事）
            let should_be_active =
                current != nagi_profile::Profile::Minimal && !llm.state.is_unloaded();
            Self::spawn_set_active(
                llm.model.clone(),
                llm.state.clone(),
                llm.state.generation(),
                should_be_active,
            );
        }

        if matches!(
            current,
            nagi_profile::Profile::Minimal | nagi_profile::Profile::Light
        ) && let Some(dict) = &self.dict
        {
            dict.release_reverse_index();
        }
    }

    /// 起動直後の最初の推論が遅くならないよう、別スレッドでモデルを温め、続けてキャリブレーション
    /// 推論（短い変換 3 回の中央値）を行って環境プロファイルの初回判定に使う
    pub fn warm_up(&self) {
        let Some(llm) = self.llm.get() else {
            return;
        };
        let model = llm.model.clone();
        let state = llm.state.clone();
        let runtime = self.runtime.clone();
        let _ = std::thread::Builder::new()
            .name("nagi-llm-warmup".into())
            .spawn(move || {
                let started_at = Instant::now();
                let req = Self::request(CALIBRATION_READING, "", None);
                let mut samples = Vec::new();
                if let Ok(mut m) = model.lock() {
                    if state.is_unloaded() {
                        return;
                    }
                    m.set_n_threads(runtime.effective().n_threads);
                    let _ = m.convert(&req); // ページイン
                    for _ in 0..3 {
                        let started = Instant::now();
                        if m.convert(&req).is_err() {
                            return;
                        }
                        samples.push(started.elapsed());
                    }
                }
                if let Some(ms) = nagi_profile::median_ms(&samples) {
                    runtime.finish_calibration(ms);
                }
                crate::elog!(
                    "imserver: ウォームアップ/キャリブレーション完了 ({} ms)",
                    started_at.elapsed().as_millis()
                );
            });
    }

    fn request(reading: &str, left: &str, persona: Option<&str>) -> ConvertRequest {
        ConvertRequest {
            reading: reading.to_string(),
            left_context: tail(left, 40),
            profile: persona.map(str::to_string),
            max_new_tokens: reading.chars().count() * 3 + 8,
            // 文全体の N-best（候補ウィンドウの sentence モード）は次段で追加する。
            // ここではまだ既存の貪欲デコードと同じ動作にする
            beam_width: 1,
            draft_surface: None,
            cancel: None,
        }
    }

    /// LLM の最良変換（貪欲デコード）。予算内に終わらない・失敗・不正な出力なら `None`
    /// outer が Some ならバックグラウンド完了時に通知を積む
    fn llm_convert(
        &self,
        reading: &str,
        left: &str,
        eff: &Effective,
        outer: Option<&Completion>,
        draft: Option<String>,
    ) -> Option<String> {
        let llm = self.llm.get()?;
        let key = (
            format!(
                "{}\u{1}{}",
                tail(left, 40),
                eff.persona.as_deref().unwrap_or("")
            ),
            reading.to_string(),
        );
        if let Some(hit) = llm.cache.lock().ok()?.get(&key) {
            return Some(hit.clone());
        }

        // スロット: タイムアウト時に状態を判定して、Abandoned ならキャッシュに入れて通知を積む
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        enum Slot {
            Waiting,
            Abandoned,
            Done,
        }
        let slot = Arc::new(Mutex::new(Slot::Waiting));

        let (tx, rx) = mpsc::sync_channel::<Option<String>>(1);
        let (model, cache, runtime) = (llm.model.clone(), llm.cache.clone(), self.runtime.clone());
        let state = llm.state.clone();
        let generation = state.generation();
        let my_seq = state.next_request();
        let completions = self.completions.clone();
        let mut req = Self::request(reading, left, eff.persona.as_deref());
        req.draft_surface = draft.filter(|_| eff.speculative);
        let cancel = state.register_cancel();
        req.cancel = Some(cancel.clone());
        let slot_bg = slot.clone();
        let slot_stale = slot.clone();
        let key_bg = key.clone();
        let outer_bg = outer.cloned();
        let outer_stale_free = outer.is_none();
        let n_threads = eff.n_threads;
        std::thread::Builder::new()
            .name("nagi-llm-convert".into())
            .spawn(move || {
                let result = model.lock().ok().and_then(|mut m| {
                    // 待っている間に解放されたら、推論せず（重みを読み直さず）捨てる
                    if state.is_unloaded() || state.generation() != generation {
                        return None;
                    }
                    // 呼び出し側が諦め、完了通知も要らず（outer なし）、より新しい要求がある: 推論しない。
                    // 通知を伴う要求は、遅れて届く結果に価値があるので陳腐化とは見なさない
                    let abandoned = slot_stale.lock().is_ok_and(|s| *s == Slot::Abandoned);
                    if outer_stale_free
                        && is_stale_request(abandoned, my_seq, state.latest_request())
                    {
                        return None;
                    }
                    m.set_n_threads(n_threads);
                    let started = Instant::now();
                    let out = m.convert(&req);
                    if !matches!(out, Err(nagi_infer::InferError::Cancelled)) {
                        runtime.note_latency(started.elapsed().as_secs_f64() * 1000.0);
                    }
                    out.ok()
                });
                let result = result
                    .and_then(|h| h.into_iter().next())
                    .map(|h| h.surface)
                    .filter(|s| plausible(&req.reading, s));
                // 推論中に解放・再読み込みされていたら、結果はキャッシュにも通知にも使わない
                let result = result.filter(|_| state.generation() == generation);
                if let (Some(surface), Ok(mut cache)) = (&result, cache.lock()) {
                    if cache.len() >= CACHE_CAPACITY {
                        cache.clear();
                    }
                    cache.insert(key_bg.clone(), surface.clone());
                }

                // 呼び出し側が待ちをやめていたら、完了を通知として積む。そうでなければ結果を渡す
                let abandoned = slot_bg.lock().is_ok_and(|mut s| {
                    let abandoned = *s == Slot::Abandoned;
                    if !abandoned {
                        *s = Slot::Done;
                    }
                    abandoned
                });
                if abandoned {
                    if let Some(c) = outer_bg
                        && result.is_some()
                    {
                        completions.push(c);
                    }
                } else {
                    let _ = tx.send(result);
                }
            })
            .ok()?;

        self.sync_attempts.fetch_add(1, Ordering::Relaxed);
        match rx.recv_timeout(eff.sync_budget) {
            Ok(result) => result,
            Err(_) => {
                self.sync_timeouts.fetch_add(1, Ordering::Relaxed);
                // タイムアウト。ただし直前に結果が届いていれば（Done）それを使う
                let done = slot.lock().is_ok_and(|mut s| {
                    let done = *s == Slot::Done;
                    if !done {
                        *s = Slot::Abandoned;
                    }
                    done
                });
                if done {
                    rx.try_recv().ok().flatten()
                } else {
                    // 通知を伴わない要求は、結果が誰にも使われない: 推論を打ち切る
                    if outer.is_none() {
                        cancel.store(true, Ordering::SeqCst);
                    }
                    None
                }
            }
        }
    }

    /// 文全体の N-best（ビームサーチ）。予算内に終わらない・失敗・モデルなしなら空を返す
    /// （呼び出し側が最良の 1 案に縮退する）。文節候補の再採点（[`Self::llm_scores`]）と同様、
    /// 候補ウィンドウを開いたときだけの呼び出しなので、非同期の完了通知は行わない
    fn llm_beam_convert(
        &self,
        reading: &str,
        left: &str,
        eff: &Effective,
        width: usize,
    ) -> Vec<String> {
        let Some(llm) = self.llm.get() else {
            return Vec::new();
        };
        let (tx, rx) = mpsc::sync_channel::<Vec<String>>(1);
        let model = llm.model.clone();
        let state = llm.state.clone();
        let my_seq = state.next_request();
        let abandoned = Arc::new(AtomicBool::new(false));
        let abandoned_bg = abandoned.clone();
        let mut req = Self::request(reading, left, eff.persona.as_deref());
        req.beam_width = width;
        let cancel = state.register_cancel();
        req.cancel = Some(cancel.clone());
        let reading_owned = reading.to_string();
        let spawned = std::thread::Builder::new()
            .name("nagi-llm-beam".into())
            .spawn(move || {
                let hyps = model
                    .lock()
                    .ok()
                    .filter(|_| !state.is_unloaded())
                    .filter(|_| {
                        !is_stale_request(
                            abandoned_bg.load(Ordering::SeqCst),
                            my_seq,
                            state.latest_request(),
                        )
                    })
                    .and_then(|mut m| m.convert(&req).ok())
                    .unwrap_or_default();
                let surfaces: Vec<String> = hyps
                    .into_iter()
                    .map(|h| h.surface)
                    .filter(|s| plausible(&reading_owned, s))
                    .collect();
                let _ = tx.send(surfaces);
            });
        if spawned.is_err() {
            return Vec::new();
        }
        rx.recv_timeout(eff.sync_budget).unwrap_or_else(|_| {
            abandoned.store(true, Ordering::SeqCst);
            cancel.store(true, Ordering::SeqCst);
            Vec::new()
        })
    }

    /// 候補の対数確率スコア（予算内に終わらなければ `None`）
    fn llm_scores(
        &self,
        reading: &str,
        left: &str,
        candidates: Vec<String>,
        eff: &Effective,
    ) -> Option<Vec<f32>> {
        let llm = self.llm.get()?;
        let (tx, rx) = mpsc::sync_channel::<Option<Vec<f32>>>(1);
        let model = llm.model.clone();
        let state = llm.state.clone();
        let my_seq = state.next_request();
        let abandoned = Arc::new(AtomicBool::new(false));
        let abandoned_bg = abandoned.clone();
        let mut req = Self::request(reading, left, eff.persona.as_deref());
        let cancel = state.register_cancel();
        req.cancel = Some(cancel.clone());
        let n_threads = eff.n_threads;
        std::thread::Builder::new()
            .name("nagi-llm-score".into())
            .spawn(move || {
                let scores = model.lock().ok().and_then(|mut m| {
                    if state.is_unloaded()
                        || is_stale_request(
                            abandoned_bg.load(Ordering::SeqCst),
                            my_seq,
                            state.latest_request(),
                        )
                    {
                        return None;
                    }
                    m.set_n_threads(n_threads);
                    m.score(&req, &candidates).ok()
                });
                let _ = tx.send(scores);
            })
            .ok()?;
        let scores = rx.recv_timeout(eff.sync_budget).ok().flatten();
        if scores.is_none() {
            abandoned.store(true, Ordering::SeqCst);
            cancel.store(true, Ordering::SeqCst);
        }
        scores
    }

    fn dict_segments(
        &self,
        dict: &Dictionary,
        reading: &str,
        overlay: &Overlay,
    ) -> Vec<BackendSegment> {
        dict.convert_with(reading, Some(overlay))
            .into_iter()
            .map(|s| BackendSegment {
                sources: vec![source_of(&s.surface, &s.reading)],
                reading: s.reading,
                surface: s.surface,
            })
            .collect()
    }

    /// 1 チャンク（読みが `MAX_LLM_CHARS` 以下）を LLM で変換して文節に分ける
    fn convert_chunk(
        &self,
        dict: &Dictionary,
        reading: &str,
        left: &str,
        eff: &Effective,
        overlay: &Overlay,
        outer: Option<&Completion>,
    ) -> Vec<BackendSegment> {
        let draft = eff.speculative.then(|| {
            dict.convert_with(reading, Some(overlay))
                .iter()
                .map(|s| s.surface.as_str())
                .collect::<String>()
        });
        let Some(surface) = self.llm_convert(reading, left, eff, outer, draft) else {
            return self.dict_segments(dict, reading, overlay);
        };
        match dict.align_with(reading, &surface, Some(overlay)) {
            Some(segments) => segments
                .into_iter()
                .map(|s| BackendSegment {
                    sources: vec![CandidateSource::Llm],
                    reading: s.reading,
                    surface: s.surface,
                })
                .collect(),
            None => vec![BackendSegment {
                sources: vec![CandidateSource::Llm],
                reading: reading.to_string(),
                surface,
            }],
        }
    }

    fn convert_with_llm(
        &self,
        dict: &Dictionary,
        reading: &str,
        left: &str,
        eff: &Effective,
        overlay: &Overlay,
        outer: Option<&Completion>,
    ) -> Vec<BackendSegment> {
        if reading.chars().count() <= MAX_LLM_CHARS {
            return self.convert_chunk(dict, reading, left, eff, overlay, outer);
        }
        // 長い入力: 辞書の文節境界で 30 文字前後のチャンクに分け、前のチャンクの結果を左文脈にして順に変換する
        let mut out: Vec<BackendSegment> = Vec::new();
        let mut chunk = String::new();
        let mut context = left.to_string();
        let flush = |chunk: &mut String, out: &mut Vec<BackendSegment>, context: &mut String| {
            if chunk.is_empty() {
                return;
            }
            for seg in self.convert_chunk(dict, chunk, context, eff, overlay, outer) {
                context.push_str(&seg.surface);
                out.push(seg);
            }
            chunk.clear();
        };
        for seg in dict.convert_with(reading, Some(overlay)) {
            chunk.push_str(&seg.reading);
            if chunk.chars().count() >= CHUNK_TARGET_CHARS {
                flush(&mut chunk, &mut out, &mut context);
            }
        }
        flush(&mut chunk, &mut out, &mut context);
        out
    }

    /// 学習（文脈つき）・ユーザー辞書・スニペットに読みがあるか（意図した入力とみなして補正しない）
    fn fuzzy_reading_is_known(&self, reading: &str, left_context: &str, overlay: &Overlay) -> bool {
        let hash = context_hash(&tail(left_context, HASH_CONTEXT_CHARS));
        self.learn_lookup(reading, hash)
            .iter()
            .any(|(_, score)| *score > 0.0)
            || !overlay.lookup(reading).is_empty()
            || !overlay.snippets(reading).is_empty()
    }

    /// 曖昧入力の誤り辞書を差し替える（起動時と、追記ファイルの再読み込み時）
    pub fn set_misspellings(&self, misspellings: Arc<crate::misspell::Misspellings>) {
        self.fuzzy_engine().set_misspellings(misspellings);
    }

    /// 曖昧入力の提案器（初回に作る。採用状況の統計は Runtime のものを共有する）
    fn fuzzy_engine(&self) -> &FuzzyEngine {
        self.fuzzy.get_or_init(|| {
            let engine = FuzzyEngine::new();
            engine.set_stats(self.runtime.fuzzy_stats());
            engine
        })
    }

    /// 曖昧入力の補正候補（「もしかして」）。無効・辞書なし・読みが既知（学習・ユーザー辞書・辞書語）なら空。
    /// 展開は `EXPANSION_BUDGET_MS` と同期予算のうち短い方で打ち切る。
    /// `input.fuzzy.rescore` が有効、かつ変換モデルがあれば、左文脈 `left` つきで
    /// モデルに再採点させる（同期予算内に終わらなければ辞書のスコアのまま）
    fn fuzzy_suggestions(
        &self,
        reading: &str,
        eff: &Effective,
        overlay: &Overlay,
        known: bool,
        typing: &TypingHint<'_>,
        left: &str,
    ) -> Vec<Suggestion> {
        let Some(dict) = &self.dict else {
            return Vec::new();
        };
        if !eff.fuzzy.enabled {
            return Vec::new();
        }
        let scorer = self
            .llm
            .get()
            .filter(|_| eff.fuzzy.rescore && eff.use_llm)
            .map(|llm| LlmReadingScorer {
                llm,
                persona: eff.persona.clone(),
                n_threads: eff.n_threads,
            });
        self.fuzzy_engine().suggest_with(
            dict,
            overlay,
            reading,
            typing,
            &eff.fuzzy,
            known,
            eff.sync_budget,
            scorer.as_ref().map(|s| (s as &dyn ReadingScorer, left)),
        )
    }

    /// 優先順で LLM より前にある出所（学習・ユーザー辞書）の結果で、文節の表記を置き換える
    fn apply_preferences(
        &self,
        segments: &mut [BackendSegment],
        left_full: &str,
        eff: &Effective,
        overlay: &Overlay,
    ) {
        let mut left = left_full.to_string();
        for seg in segments.iter_mut() {
            let hash = context_hash(&tail(&left, HASH_CONTEXT_CHARS));
            for source in &eff.ranking {
                let chosen = match source {
                    CandidateSource::Learned => self
                        .learn_lookup(&seg.reading, hash)
                        .into_iter()
                        .find(|(_, score)| *score >= LEARN_OVERRIDE_MIN_SCORE)
                        .map(|(surface, _)| surface),
                    CandidateSource::UserDict => overlay
                        .lookup(&seg.reading)
                        .first()
                        .map(|e| e.surface.clone()),
                    // LLM・システム辞書より後ろの出所は、変換結果を置き換えない
                    _ => break,
                };
                if let Some(surface) = chosen {
                    seg.surface = surface;
                    seg.sources = vec![*source];
                    break;
                }
            }
            left.push_str(&seg.surface);
        }
    }
}

/// 出所ごとの候補を、優先順に 1 つの列へ統合する（同じ表記は出所を併記）。
/// 優先順に無い出所は、既定の順で最後に付ける
fn merge_by_order(
    order: &[CandidateSource],
    mut groups: Vec<(CandidateSource, Vec<String>)>,
) -> Vec<BackendCandidate> {
    let default_order = [
        CandidateSource::Learned,
        CandidateSource::UserDict,
        CandidateSource::Llm,
        CandidateSource::SystemDict,
        CandidateSource::Kana,
        CandidateSource::Rewriter,
        CandidateSource::Fuzzy,
    ];
    let mut out: Vec<BackendCandidate> = Vec::new();
    for source in order.iter().chain(default_order.iter()) {
        // 同じ出所のグループはまとめて 1 回だけ処理する
        for (_, items) in groups.iter_mut().filter(|(s, _)| s == source) {
            for surface in std::mem::take(items) {
                match out.iter_mut().find(|c| c.surface == surface) {
                    Some(existing) => {
                        if !existing.sources.contains(source) {
                            existing.sources.push(*source);
                        }
                    }
                    None => out.push(BackendCandidate {
                        surface,
                        sources: vec![*source],
                        reading: None,
                    }),
                }
            }
        }
    }
    out
}

/// 候補を `limit` 件に切り詰める。曖昧入力の候補（出所が `Fuzzy` だけ）は、通常の候補が多くても
/// 押し出されないよう、通常の候補の方を切る（並びは変えない）
fn truncate_keeping_fuzzy(out: &mut Vec<BackendCandidate>, limit: usize) {
    let is_fuzzy = |c: &BackendCandidate| c.sources == [CandidateSource::Fuzzy];
    let n_fuzzy = out.iter().filter(|c| is_fuzzy(c)).count().min(limit);
    let mut keep_normal = limit - n_fuzzy;
    let mut keep_fuzzy = n_fuzzy;
    out.retain(|c| {
        let slot = if is_fuzzy(c) {
            &mut keep_fuzzy
        } else {
            &mut keep_normal
        };
        let keep = *slot > 0;
        *slot = slot.saturating_sub(1);
        keep
    });
}

impl ModelControl for Pipeline {
    fn unload_model(&self) {
        let Some(llm) = self.llm.get() else {
            // まだ取り付け前: 取り付け（attach_model）が Runtime の状態を見て解放する
            return;
        };
        // 先に印を付けて、待機中・これから始まる推論が重みに触らないようにする。実行中の推論は
        // 待たず、世代を進めて結果を捨てる
        llm.state.unloaded.store(true, Ordering::SeqCst);
        let generation = llm.state.generation.fetch_add(1, Ordering::SeqCst) + 1;
        if let Ok(mut cache) = llm.cache.lock() {
            cache.clear();
        }
        self.runtime.set_llm_loaded(false);
        Self::spawn_set_active(llm.model.clone(), llm.state.clone(), generation, false);
        self.runtime.push_event(Event {
            level: NotifyLevel::Info,
            code: "llm_unloaded",
            message: "変換モデルを解放しました（辞書のみで動作します）".to_string(),
        });
    }

    fn reload_model(&self) {
        let Some(llm) = self.llm.get() else {
            return;
        };
        if !llm.state.is_unloaded() {
            return;
        }
        // 以前の再読み込み・解放の要求を無効にする
        let generation = llm.state.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let (model, state, runtime) = (llm.model.clone(), llm.state.clone(), self.runtime.clone());
        let spawned = std::thread::Builder::new()
            .name("nagi-llm-reload".into())
            .spawn(move || {
                let Ok(mut m) = model.lock() else {
                    return;
                };
                if state.generation() != generation {
                    // 待っている間に解放などが要求された。重みは手放したままにする
                    return;
                }
                match m.set_active(true) {
                    Ok(()) => {
                        // 読み込み中に解放が要求された（モデルのロックを握ったまま再確認する）:
                        // 重みを戻し、unloaded は true のまま通知も出さない
                        if state.generation() != generation {
                            let _ = m.set_active(false);
                            return;
                        }
                        state.unloaded.store(false, Ordering::SeqCst);
                        runtime.set_llm_loaded(true);
                        // 上の確認と状態反映の間に解放が割り込んだ場合（解放側は世代を先に進める）は戻す
                        if state.generation() != generation {
                            let _ = m.set_active(false);
                            state.unloaded.store(true, Ordering::SeqCst);
                            runtime.set_llm_loaded(false);
                            return;
                        }
                        // 読み込み済みなので、ページインを兼ねて 1 回だけ推論しておく（結果は使わない）
                        let _ = m.convert(&Self::request(CALIBRATION_READING, "", None));
                        drop(m);
                        runtime.push_event(Event {
                            level: NotifyLevel::Info,
                            code: "llm_reloaded",
                            message: "変換モデルを再び読み込みました".to_string(),
                        });
                    }
                    Err(_) => {
                        let _ = m.set_active(false);
                        drop(m);
                        if state.generation() != generation {
                            // 失敗を待つ間に解放などが要求された: その要求の状態を優先する
                            return;
                        }
                        runtime.model_reload_failed();
                        runtime.push_event(Event {
                            level: NotifyLevel::Warning,
                            code: "llm_reload_failed",
                            message:
                                "変換モデルを再読み込みできませんでした（辞書のみで動作を続けます）"
                                    .to_string(),
                        });
                    }
                }
            });
        if spawned.is_err() {
            self.runtime.model_reload_failed();
        }
    }
}

impl Pipeline {
    /// `segment_candidates` の本体。`light` なら LLM 推論と曖昧入力の補正を使わない
    fn segment_candidates_inner(
        &self,
        reading: &str,
        left_context: &str,
        limit: usize,
        light: bool,
    ) -> Vec<BackendCandidate> {
        self.reconcile_active();
        let eff = self.runtime.effective();
        let overlay = self.runtime.overlay();
        let left_llm = tail(left_context, eff.max_context_chars);
        let mut groups: Vec<(CandidateSource, Vec<String>)> = Vec::new();

        // 学習
        let hash = context_hash(&tail(left_context, HASH_CONTEXT_CHARS));
        let learned: Vec<String> = self
            .learn_lookup(reading, hash)
            .into_iter()
            .filter(|(_, score)| *score > 0.0)
            .map(|(s, _)| s)
            .collect();
        groups.push((CandidateSource::Learned, learned));
        // ユーザー辞書（語 → スニペットの順）
        let mut user: Vec<String> = overlay
            .lookup(reading)
            .iter()
            .map(|e| e.surface.clone())
            .collect();
        user.extend(overlay.snippets(reading).iter().cloned());
        groups.push((CandidateSource::UserDict, user));
        // 学習・ユーザー辞書に読みがあるときは、意図した入力とみなして補正候補を出さない
        let known = groups.iter().any(|(_, items)| !items.is_empty());

        // LLM とシステム辞書
        if let Some(dict) = &self.dict {
            let dict_candidates: Vec<String> = dict
                .segment_candidates_with(reading, limit.max(30), Some(&overlay))
                .into_iter()
                .map(|c| c.surface)
                .collect();
            let llm_top = if !light && eff.use_llm && reading.chars().count() <= MAX_LLM_CHARS {
                let draft = eff.speculative.then(|| {
                    dict.convert_with(reading, Some(&overlay))
                        .iter()
                        .map(|s| s.surface.as_str())
                        .collect::<String>()
                });
                self.llm_convert(reading, &left_llm, &eff, None, draft)
            } else {
                None
            };
            let mut system: Vec<String> = dict_candidates.clone();
            if let Some(top) = &llm_top {
                groups.push((CandidateSource::Llm, vec![top.clone()]));
                // 辞書候補の上位を LLM で再採点して並べ替える
                let n_head = eff.rescore_top.min(dict_candidates.len());
                let head: Vec<String> = dict_candidates[..n_head]
                    .iter()
                    .filter(|s| *s != top)
                    .cloned()
                    .collect();
                if !head.is_empty()
                    && let Some(scores) = self.llm_scores(reading, &left_llm, head.clone(), &eff)
                    && scores.len() == head.len()
                {
                    let mut ranked: Vec<(String, f32)> = head.into_iter().zip(scores).collect();
                    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
                    let mut reordered: Vec<String> = ranked.into_iter().map(|(s, _)| s).collect();
                    reordered.extend(dict_candidates.iter().skip(n_head).cloned());
                    // LLM の最良変換自体は llm グループにあるので、system 側にも残して出所を併記させる
                    if dict_candidates.contains(top) {
                        reordered.push(top.clone());
                    }
                    system = reordered;
                }
            }
            // システム辞書の候補は、読みと同じ表記だけ出所を kana にする
            let (kana, system): (Vec<String>, Vec<String>) = system
                .into_iter()
                .partition(|s| source_of(s, reading) == CandidateSource::Kana);
            groups.push((CandidateSource::SystemDict, system));
            groups.push((CandidateSource::Kana, kana));
        }
        let excluded = excluded_rewriters(&eff);
        let mut rewriter_candidates = self.rewriter.candidates_excluding(reading, &excluded);
        // カタカナ語の原語: 記号などの Rewriter の候補の後ろ・絵文字の前（形式の変換は engine が末尾に足す）
        if eff.loanword
            && let Some(loanword) = &self.loanword
        {
            let surfaces = groups
                .iter()
                .flat_map(|(_, items)| items.iter().map(String::as_str));
            for spelling in loanword.candidates(surfaces, reading) {
                if !rewriter_candidates.contains(&spelling) {
                    rewriter_candidates.push(spelling);
                }
            }
        }
        // 絵文字・顔文字は Rewriter の末尾（読みが表に完全一致するときだけ）
        rewriter_candidates.extend(
            EmojiRewriter {
                emoji: eff.emoji,
                kaomoji: eff.kaomoji,
            }
            .rewrite(reading),
        );
        groups.push((CandidateSource::Rewriter, rewriter_candidates));

        // 曖昧入力: 通常の候補にすでにある表記は重ねない
        // 文節の候補には実際の打鍵列を対応づけられないので、読みからの復元で推定する
        let fuzzy: Vec<Suggestion> = if light {
            Vec::new()
        } else {
            self.fuzzy_suggestions(
                reading,
                &eff,
                &overlay,
                known,
                &TypingHint::default(),
                &left_llm,
            )
            .into_iter()
            .filter(|f| !groups.iter().any(|(_, items)| items.contains(&f.surface)))
            .collect()
        };
        groups.push((
            CandidateSource::Fuzzy,
            fuzzy.iter().map(|f| f.surface.clone()).collect(),
        ));

        let mut out = merge_by_order(&eff.ranking, groups);
        for c in &mut out {
            if c.sources == [CandidateSource::Fuzzy] {
                c.reading = fuzzy
                    .iter()
                    .find(|f| f.surface == c.surface)
                    .map(|f| f.reading.clone());
            }
        }
        // 抑制語を除く（切り詰めの前。読みそのままは空にならないよう残す）
        let sup = self.suppressions();
        if !sup.is_empty() {
            out.retain(|c| {
                c.surface == reading
                    || !(sup.contains(reading, &c.surface)
                        || c.reading
                            .as_deref()
                            .is_some_and(|r| sup.contains(r, &c.surface)))
            });
        }
        // 文脈つきの再ランク（入力中の軽い経路では使わない）
        if !light {
            self.rerank_head(reading, left_context, &mut out, |c| c.surface.clone());
        }
        truncate_keeping_fuzzy(&mut out, limit);
        out
    }

    fn predict_next_inner(
        &self,
        ctx: &CommitContext<'_>,
        prev: &str,
        left_context: &str,
        limit: usize,
    ) -> Vec<BackendCandidate> {
        // 学習を止める状況（設定・secure input・停止アプリ）では出さない
        if prev.is_empty() || limit == 0 || !self.learning_ok(ctx) {
            return Vec::new();
        }
        // 次の語の読みは分からないので、抑制語は表記だけで照合する
        let sup = self.suppressions();
        let mut out: Vec<BackendCandidate> = Vec::new();
        let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
        for (surface, _) in self.runtime.next_word_lookup(prev, limit) {
            if !sup.contains_surface(&surface) && seen.insert(surface.clone()) {
                out.push(BackendCandidate {
                    surface,
                    sources: vec![CandidateSource::Learned],
                    reading: None,
                });
                if out.len() >= limit {
                    return out;
                }
            }
        }
        let tunables = self.runtime.tunables();
        if tunables.next_word_enabled && tunables.next_word_llm && out.len() < limit {
            let eff = self.runtime.effective();
            if eff.use_llm
                && let Some(llm) = self.llm.get()
                && !llm.state.is_unloaded()
                && let Ok(mut model) = llm.model.try_lock()
                && !llm.state.is_unloaded()
            {
                model.set_n_threads(eff.n_threads);
                let context = if left_context.is_empty() {
                    prev
                } else {
                    left_context
                };
                for surface in model.predict_next_words(context, limit) {
                    if !surface.trim().is_empty()
                        && !sup.contains_surface(&surface)
                        && seen.insert(surface.clone())
                    {
                        out.push(BackendCandidate {
                            surface,
                            sources: vec![CandidateSource::Llm],
                            reading: None,
                        });
                        if out.len() >= limit {
                            break;
                        }
                    }
                }
            }
        }
        out
    }
}

impl ConversionBackend for Pipeline {
    fn cancel_pending(&self) {
        self.rerank_cancel
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .1
            .store(true, Ordering::SeqCst);
        if let Some(llm) = self.llm.get() {
            llm.state.cancel_all();
        }
    }

    fn name(&self) -> &str {
        backend_name(self.dict.is_some(), self.llm.get().is_some())
    }

    fn set_session_context(&self, ctx: &CommitContext<'_>) {
        self.learning_scope
            .store(self.learning_ok(ctx), Ordering::Relaxed);
        self.secure_input.store(ctx.secure_input, Ordering::Relaxed);
        let disabled = ctx
            .app_id
            .is_some_and(|a| self.runtime.tunables().disabled_apps.iter().any(|d| d == a));
        self.disabled_app.store(disabled, Ordering::Relaxed);
    }

    fn take_completions(&self) -> Vec<Completion> {
        if let Ok(mut q) = self.completions.queue.lock() {
            let mut out = std::mem::take(&mut *q);
            // 重複を除く
            out.sort_by(|a, b| {
                (a.reading.as_str(), a.left_context.as_str())
                    .cmp(&(b.reading.as_str(), b.left_context.as_str()))
            });
            out.dedup();
            out
        } else {
            Vec::new()
        }
    }

    fn set_waker(&self, waker: Arc<dyn Fn() + Send + Sync>) {
        if let Ok(mut w) = self.completions.waker.lock() {
            *w = Some(waker);
        }
    }

    fn sync_timeout_stats(&self) -> (u64, u64) {
        (
            self.sync_attempts.load(Ordering::Relaxed),
            self.sync_timeouts.load(Ordering::Relaxed),
        )
    }

    fn convert_sentence(&self, reading: &str, left_context: &str) -> Vec<BackendSegment> {
        self.runtime.tick();
        self.reconcile_active();
        let eff = self.runtime.effective();
        let overlay = self.runtime.overlay();
        let left_llm = tail(left_context, eff.max_context_chars);

        // 予算超過で LLM の結果を待てなかったとき、完了後に engine へ知らせるためのキー
        let outer = Completion {
            reading: reading.to_string(),
            left_context: left_context.to_string(),
        };

        let mut segments = match &self.dict {
            None => vec![BackendSegment {
                reading: reading.to_string(),
                surface: reading.to_string(),
                sources: vec![CandidateSource::Kana],
            }],
            Some(dict) if eff.use_llm && self.llm.get().is_some() => {
                self.convert_with_llm(dict, reading, &left_llm, &eff, &overlay, Some(&outer))
            }
            Some(dict) => self.dict_segments(dict, reading, &overlay),
        };
        self.apply_preferences(&mut segments, left_context, &eff, &overlay);
        self.replace_suppressed(&mut segments, &overlay);
        segments
    }

    fn segment_candidates(
        &self,
        reading: &str,
        left_context: &str,
        limit: usize,
    ) -> Vec<BackendCandidate> {
        self.segment_candidates_inner(reading, left_context, limit, false)
    }

    /// 入力中の候補の接頭辞用: LLM 推論と曖昧入力の補正を使わない（辞書・学習・ユーザー辞書・Rewriter のみ）
    fn prefix_candidates(
        &self,
        reading: &str,
        left_context: &str,
        limit: usize,
    ) -> Vec<BackendCandidate> {
        self.segment_candidates_inner(reading, left_context, limit, true)
    }

    fn symbol_candidates(&self, reading: &str) -> Vec<String> {
        self.rewriter
            .candidates_of(nagi_rewriter::SYMBOL_REWRITER_ID, reading)
    }

    fn loanword_candidates(&self, surfaces: &[&str], reading: &str) -> Vec<String> {
        if !self.runtime.effective().loanword {
            return Vec::new();
        }
        match &self.loanword {
            Some(loanword) => loanword.candidates(surfaces.iter().copied(), reading),
            None => Vec::new(),
        }
    }

    fn literal_candidates(&self, text: &str, limit: usize) -> Vec<BackendCandidate> {
        let eff = self.runtime.effective();
        let excluded = excluded_rewriters(&eff);
        let mut out: Vec<BackendCandidate> = Vec::new();
        // 英字だけの語の綴りの訂正候補（`input.english.literal_correction`。H-146）。先頭（元の表記）は
        // engine が置くので、訂正はその次から。自動では置き換えない
        if nagi_english::assist::is_word(text) && self.runtime.english_literal_correction() {
            for item in self.runtime.english_suggest(text, 6, None).items {
                if item.kind == nagi_english::ItemKind::Correction && item.text != text {
                    out.push(BackendCandidate {
                        surface: item.text,
                        sources: vec![CandidateSource::Fuzzy],
                        reading: None,
                    });
                }
            }
        }
        // 全角/半角の「形式の変換」は末尾。辞書・LLM・学習は通さない（Literal に漢字が混ざらないように）
        for surface in self.rewriter.candidates_forms_last(text, &excluded) {
            if !out.iter().any(|c| c.surface == surface) {
                out.push(BackendCandidate {
                    surface,
                    sources: vec![CandidateSource::Rewriter],
                    reading: None,
                });
            }
        }
        out.truncate(limit);
        out
    }

    fn english_level(&self, raw: &str, reading: &str) -> nagi_english::Level {
        if !raw.bytes().all(|b| b.is_ascii_lowercase()) {
            return nagi_english::Level::None;
        }
        // 辞書を引くのは、判定の対象になりうる打鍵列（小文字の英字だけ）のときだけ
        let known = self.reading_is_known(reading);
        let pref = self
            .learning_in_scope()
            .then(|| self.runtime.auto_english_preference(raw))
            .flatten();
        self.english.judge_with_learning(raw, known, pref).level
    }

    fn english_spellings(&self, raw: &str, reading: &str, limit: usize) -> Vec<String> {
        if !self.english.has_lexicon() || !raw.bytes().all(|b| b.is_ascii_lowercase()) {
            return Vec::new();
        }
        let known = self.reading_is_known(reading);
        let costs = nagi_english::SpellCosts {
            substitute: &qwerty_substitute,
            ..nagi_english::SpellCosts::default()
        };
        self.english
            .spellings(raw, known, &costs, limit)
            .into_iter()
            .map(|s| s.word)
            .collect()
    }

    fn glide_readings(
        &self,
        points: &[nagi_protocol::methods::GlidePoint],
        geometry: &nagi_protocol::methods::SetLayoutGeometryParams,
        limit: usize,
    ) -> Vec<nagi_engine::GlideReading> {
        match &self.dict {
            Some(dict) => {
                // 学習済みの読みの事前確率加点。学習を止める状況（secure input・停止アプリ）では加点しない。
                // 候補ごとにロックして全行を走査しないよう、認識の前に 1 回だけスナップショットを作る
                let scores = if self.learning_in_scope() {
                    self.runtime.learn_best_scores()
                } else {
                    Default::default()
                };
                let boost = |reading: &str| {
                    scores
                        .get(reading)
                        .map_or(0.0, |s| (*s as f32).max(0.0) * GLIDE_LEARN_WEIGHT)
                };
                self.glide.readings(dict, points, geometry, limit, &boost)
            }
            None => Vec::new(),
        }
    }

    fn score_glide_readings(&self, readings: &[String], left_context: &str) -> Option<Vec<f32>> {
        let eff = self.runtime.effective();
        let llm = self.llm.get().filter(|_| eff.use_llm)?;
        let scorer = LlmReadingScorer {
            llm,
            persona: eff.persona.clone(),
            n_threads: eff.n_threads,
        };
        // 各読みの最良の表記（辞書・学習。LLM を通さない軽い経路）を、左文脈つきで採点する
        let items: Vec<(String, String)> = readings
            .iter()
            .map(|r| {
                let surface = self
                    .segment_candidates_inner(r, left_context, 1, true)
                    .into_iter()
                    .next()
                    .map_or_else(|| r.clone(), |c| c.surface);
                (r.clone(), surface)
            })
            .collect();
        scorer.score(left_context, &items, eff.sync_budget)
    }

    fn fuzzy_candidates(
        &self,
        reading: &str,
        typing: &TypingHint<'_>,
        left_context: &str,
        limit: usize,
    ) -> Vec<BackendCandidate> {
        let eff = self.runtime.effective();
        if !eff.fuzzy.enabled || self.dict.is_none() {
            return Vec::new();
        }
        let overlay = self.runtime.overlay();
        let known = self.fuzzy_reading_is_known(reading, left_context, &overlay);
        let left = tail(left_context, eff.max_context_chars);
        self.fuzzy_suggestions(reading, &eff, &overlay, known, typing, &left)
            .into_iter()
            .take(limit)
            .map(|s| BackendCandidate {
                surface: s.surface,
                sources: vec![CandidateSource::Fuzzy],
                reading: Some(s.reading),
            })
            .collect()
    }

    fn retro_candidates(
        &self,
        prev_reading: &str,
        prev_surface: &str,
        next_reading: &str,
        _left_context: &str,
        limit: usize,
    ) -> Vec<BackendCandidate> {
        let eff = self.runtime.effective();
        let Some(dict) = &self.dict else {
            return Vec::new();
        };
        if !eff.fuzzy.enabled || !eff.fuzzy.retro_review {
            return Vec::new();
        }
        let overlay = self.runtime.overlay();
        // 直前の確定自身が学習に 1 回記録されているので、それを除いて既知かを見る
        // （別の表記で学習済み、または同じ表記を過去にも確定している、またはユーザー辞書・スニペット）
        let known = !overlay.lookup(prev_reading).is_empty()
            || !overlay.snippets(prev_reading).is_empty()
            || (self.learning_in_scope()
                && self
                    .runtime
                    .learn_counts(prev_reading)
                    .iter()
                    .any(|(surface, count)| {
                        if surface == prev_surface {
                            *count >= 2
                        } else {
                            *count >= 1
                        }
                    }));
        self.fuzzy_engine()
            .retro_review(
                dict,
                &overlay,
                prev_reading,
                prev_surface,
                next_reading,
                &eff.fuzzy,
                known,
                eff.sync_budget,
            )
            .into_iter()
            .take(limit)
            .map(|s| BackendCandidate {
                surface: s.surface,
                sources: vec![CandidateSource::Fuzzy],
                reading: Some(s.reading),
            })
            .collect()
    }

    fn fuzzy_auto_apply(
        &self,
        reading: &str,
        typing: &TypingHint<'_>,
        left_context: &str,
    ) -> Option<BackendCandidate> {
        let eff = self.runtime.effective();
        // 自動採用は再採点の結果（モデルが予算内に答えたとき）がなければ判断できない
        if !eff.fuzzy.enabled || !eff.fuzzy.auto_apply || !eff.fuzzy.rescore || self.dict.is_none()
        {
            return None;
        }
        let overlay = self.runtime.overlay();
        let known = self.fuzzy_reading_is_known(reading, left_context, &overlay);
        let left = tail(left_context, eff.max_context_chars);
        let suggestions = self.fuzzy_suggestions(reading, &eff, &overlay, known, typing, &left);
        auto_apply_pick(&suggestions, &eff.fuzzy).map(|s| BackendCandidate {
            surface: s.surface.clone(),
            sources: vec![CandidateSource::Fuzzy],
            reading: Some(s.reading.clone()),
        })
    }

    fn predict_next(
        &self,
        ctx: &CommitContext<'_>,
        prev: &str,
        limit: usize,
    ) -> Vec<BackendCandidate> {
        self.predict_next_inner(ctx, prev, prev, limit)
    }

    fn predict_next_with_context(
        &self,
        ctx: &CommitContext<'_>,
        prev: &str,
        left_context: &str,
        limit: usize,
    ) -> Vec<BackendCandidate> {
        self.predict_next_inner(ctx, prev, left_context, limit)
    }

    fn predict(
        &self,
        ctx: &CommitContext<'_>,
        prefix: &str,
        left_context: &str,
        limit: usize,
    ) -> Vec<BackendCandidate> {
        if prefix.is_empty() {
            return Vec::new();
        }
        // 学習キャッシュ由来の候補は、学習を止める状況（設定・secure input・停止アプリ）では出さない
        let learning_allowed = self.learning_ok(ctx);
        let overlay = self.runtime.overlay();
        let hash = context_hash(&tail(left_context, HASH_CONTEXT_CHARS));
        let mut out: Vec<BackendCandidate> = Vec::new();
        let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();

        let sup = self.suppressions();
        let learned = if learning_allowed {
            self.runtime.learn_predict(prefix, hash, limit)
        } else {
            Vec::new()
        };
        for (surface, _score) in learned {
            // 学習の予測は読みが分からないので、抑制語は表記だけで照合する
            if !sup.contains_surface(&surface) && seen.insert(surface.clone()) {
                out.push(BackendCandidate {
                    surface,
                    sources: vec![CandidateSource::Learned],
                    reading: None,
                });
            }
        }
        for (reading, entry) in overlay.lookup_prefix(prefix, limit) {
            if !self.is_suppressed(reading, &entry.surface) && seen.insert(entry.surface.clone()) {
                out.push(BackendCandidate {
                    surface: entry.surface.clone(),
                    sources: vec![CandidateSource::UserDict],
                    reading: None,
                });
            }
        }
        out.truncate(limit);
        out
    }

    fn reconvert(&self, surface: &str) -> Vec<BackendSegment> {
        self.reconcile_active();
        let Some(dict) = &self.dict else {
            return Vec::new();
        };
        let result = dict
            .reverse_convert(surface)
            .into_iter()
            .map(|s| BackendSegment {
                reading: s.reading,
                surface: s.surface,
                sources: vec![CandidateSource::SystemDict],
            })
            .collect();
        // `minimal`/`light` では速度よりメモリを優先する方針（G-13）に合わせ、使い終えたら
        // 都度手放す（実データで約270MB規模になる。次回 reconvert 時に作り直すコストを払う。
        // G-29 追記。圧縮しても大きく減らなかった経緯も参照）
        if matches!(
            self.runtime.profile(),
            nagi_profile::Profile::Minimal | nagi_profile::Profile::Light
        ) {
            dict.release_reverse_index();
        }
        result
    }

    /// 文全体の N-best（`conversion.initial_view = "sentence"` 用）。
    ///
    /// 1件目は必ず `convert_sentence`（LLMが使えるなら再採点済みの1-best）と同じ結果にする。
    /// コスト順・ビームサーチのスコア順だけで並べると、LLM再採点で選ばれるはずの表記が後ろに
    /// 回って変換品質が落ちるため（G-30の訂正と同じ理由）。
    ///
    /// 2件目以降は、実LLMのビームサーチ（G-33・G-34。真のモデル確率順）が使えればそちらを
    /// 優先し、使えない・件数が足りない場合は辞書ベースの k-best Viterbi（G-30）で補う
    fn sentence_candidates(
        &self,
        reading: &str,
        left_context: &str,
        limit: usize,
    ) -> Vec<BackendSentence> {
        self.runtime.tick();
        self.reconcile_active();
        let Some(dict) = &self.dict else {
            return Vec::new();
        };
        if limit == 0 {
            return Vec::new();
        }
        let eff = self.runtime.effective();
        let overlay = self.runtime.overlay();
        let left_llm = tail(left_context, eff.max_context_chars);

        let best = self.convert_sentence(reading, left_context);
        let best_surface: String = best.iter().map(|s| s.surface.as_str()).collect();
        let mut out: Vec<BackendSentence> = vec![BackendSentence { segments: best }];
        let mut seen: Vec<String> = vec![best_surface];

        if eff.use_llm
            && self.llm.get().is_some()
            && eff.beam_width > 1
            && reading.chars().count() <= MAX_LLM_CHARS
        {
            let width = eff.beam_width.min(limit.max(1));
            for surface in self.llm_beam_convert(reading, &left_llm, &eff, width) {
                if out.len() >= limit || seen.contains(&surface) {
                    continue;
                }
                let mut segments = match dict.align_with(reading, &surface, Some(&overlay)) {
                    Some(segs) => segs
                        .into_iter()
                        .map(|s| BackendSegment {
                            sources: vec![CandidateSource::Llm],
                            reading: s.reading,
                            surface: s.surface,
                        })
                        .collect(),
                    None => vec![BackendSegment {
                        sources: vec![CandidateSource::Llm],
                        reading: reading.to_string(),
                        surface,
                    }],
                };
                self.apply_preferences(&mut segments, left_context, &eff, &overlay);
                if self.sentence_has_suppressed(&segments) {
                    continue;
                }
                // 学習・ユーザー辞書の置換後の最終表記で重複を除く
                push_if_new(&mut out, &mut seen, segments);
            }
        }

        if out.len() < limit {
            for c in dict.convert_n_best(reading, limit, Some(&overlay)) {
                if out.len() >= limit {
                    break;
                }
                let surface: String = c.segments.iter().map(|s| s.surface.as_str()).collect();
                if seen.contains(&surface) {
                    continue;
                }
                let segments: Vec<BackendSegment> = c
                    .segments
                    .into_iter()
                    .map(|s| BackendSegment {
                        reading: s.reading,
                        surface: s.surface,
                        sources: vec![CandidateSource::SystemDict],
                    })
                    .collect();
                if self.sentence_has_suppressed(&segments) {
                    continue;
                }
                push_if_new(&mut out, &mut seen, segments);
            }
        }

        self.rerank_head(reading, left_context, &mut out, |s| {
            s.segments.iter().map(|g| g.surface.as_str()).collect()
        });
        out
    }
}

/// 順位ペナルティ（1 位置あたりの対数尤度換算）。再ランクのスコア差がこれより小さいときは元の順位を保つ
const RERANK_RANK_PRIOR: f64 = 0.1;

/// 再ランクのスコア（大きいほど良い）と元の順位から、並べ替え後の元インデックス列を返す。
/// `weight * score - 元の順位 * RERANK_RANK_PRIOR` の降順（同点は元の順位）。有限でないスコアは最低扱い
fn rerank_order(scores: &[f32], weight: f64) -> Vec<usize> {
    let key = |i: usize| {
        let s = f64::from(scores[i]);
        let s = if s.is_finite() { s } else { -1.0e3 };
        weight * s - RERANK_RANK_PRIOR * i as f64
    };
    let mut order: Vec<usize> = (0..scores.len()).collect();
    order.sort_by(|&a, &b| key(b).total_cmp(&key(a)));
    order
}

/// 文全体の候補を、最終表記（文節の表記の連結）が未出のときだけ `out` に足す。
/// 学習などによる置換は表記を書き換えるため、重複の判定は置換後の表記で行う
fn push_if_new(
    out: &mut Vec<BackendSentence>,
    seen: &mut Vec<String>,
    segments: Vec<BackendSegment>,
) -> bool {
    let surface: String = segments.iter().map(|s| s.surface.as_str()).collect();
    if seen.contains(&surface) {
        return false;
    }
    seen.push(surface);
    out.push(BackendSentence { segments });
    true
}

/// 使い方の確認用に、設定なしの既定の待ち時間を返す
pub fn default_sync_budget() -> Duration {
    Duration::from_millis(150)
}

/// 綴りの「もしかして」の置換の重み: QWERTY で隣り合うキーは打ち間違えやすいので安くする
pub(crate) fn qwerty_substitute(typed: u8, intended: u8) -> f32 {
    static ADJACENCY: std::sync::OnceLock<nagi_fuzzy::Adjacency> = std::sync::OnceLock::new();
    let adjacency = ADJACENCY.get_or_init(nagi_fuzzy::Adjacency::qwerty);
    if adjacency.is_adjacent(char::from(typed), char::from(intended)) {
        0.6
    } else {
        1.0
    }
}

#[cfg(test)]
mod push_if_new_tests {
    use super::*;

    fn seg(surface: &str) -> Vec<BackendSegment> {
        vec![BackendSegment {
            reading: "だいたい".into(),
            surface: surface.into(),
            sources: vec![CandidateSource::Llm],
        }]
    }

    #[test]
    fn skips_sentences_whose_final_surface_is_already_seen() {
        let mut out = Vec::new();
        let mut seen = Vec::new();
        assert!(push_if_new(&mut out, &mut seen, seg("代替")));
        // 学習の置換で同じ表記になった候補は足さない
        assert!(!push_if_new(&mut out, &mut seen, seg("代替")));
        assert!(push_if_new(&mut out, &mut seen, seg("大体")));
        assert_eq!(out.len(), 2);
    }
}

#[cfg(test)]
mod stale_tests {
    use super::*;

    #[test]
    fn stale_only_when_abandoned_and_newer_exists() {
        assert!(is_stale_request(true, 1, 2));
        assert!(!is_stale_request(false, 1, 2), "待っている要求は捨てない");
        assert!(!is_stale_request(true, 2, 2), "最新の要求は捨てない");
    }

    #[test]
    fn request_numbers_increase() {
        let s = LlmState::default();
        let a = s.next_request();
        let b = s.next_request();
        assert!(b > a);
        assert_eq!(s.latest_request(), b);
    }
}

#[cfg(test)]
mod rerank_order_tests {
    use super::*;

    #[test]
    fn keeps_order_when_scores_are_close_or_weight_small() {
        // 差が順位ペナルティ（0.1/位）より小さければ元の順位
        assert_eq!(rerank_order(&[-1.00, -1.05, -1.02], 1.0), vec![0, 1, 2]);
        assert_eq!(rerank_order(&[-5.0, -1.0, -3.0], 0.01), vec![0, 1, 2]);
    }

    #[test]
    fn large_gap_overrides_the_prior_and_weight_scales_it() {
        assert_eq!(rerank_order(&[-5.0, -1.0, -3.0], 1.0), vec![1, 2, 0]);
        // 重みが大きいほどスコア差が効く
        assert_eq!(rerank_order(&[-1.0, -1.2], 1.0), vec![0, 1]);
        assert_eq!(rerank_order(&[-1.0, -1.2], 10.0), vec![0, 1]);
        assert_eq!(rerank_order(&[-1.2, -1.0], 1.0), vec![1, 0]);
    }

    #[test]
    fn non_finite_scores_sink_but_stay_stable() {
        assert_eq!(
            rerank_order(&[f32::NEG_INFINITY, -2.0, f32::NAN], 1.0),
            vec![1, 0, 2]
        );
    }
}
