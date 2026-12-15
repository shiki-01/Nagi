//! 候補の再ランク（設計書 §4.5・§4.8）。
//!
//! 変換候補の上位を、左文脈つきの対数尤度（長さ正規化）で小型の言語モデルに再採点させる。
//! モデルの系統（Laya 系・zenz 系・Qwen 系）はプロンプト形式 [`RerankPromptKind`] で吸収する。
//!
//! - [`CandidateReranker`] - 再ランク器のトレイト
//! - [`NoopReranker`] - 何もしない（常に未準備）
//! - [`MockReranker`] - テスト用
//! - `LlamaReranker` - feature `llama` で有効な GGUF 実装

use crate::{CancelFlag, InferError};
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// 再ランクの要求
#[derive(Debug, Clone, Default)]
pub struct RerankRequest {
    /// 左文脈（確定済みの直前テキスト）
    pub left_context: String,
    /// 入力読み（ひらがな）
    pub reading: String,
    /// 採点する候補の表記
    pub candidates: Vec<String>,
    /// 取り消し信号。`true` になったら次の確認点で [`InferError::Cancelled`] を返す
    pub cancel: Option<CancelFlag>,
}

impl RerankRequest {
    /// 取り消し済みか
    pub fn is_cancelled(&self) -> bool {
        self.cancel
            .as_ref()
            .is_some_and(|c| c.load(Ordering::Relaxed))
    }
}

/// 候補の再ランク器。スコアは大きいほど良い（長さ正規化した対数尤度）
pub trait CandidateReranker: Send + Sync {
    /// `req.candidates` と同じ長さ・同じ順序のスコアを返す
    fn score_candidates(&self, req: &RerankRequest) -> Result<Vec<f32>, InferError>;

    /// いま採点できる状態か（モデルが設定済みで読み込める見込みがあるか）
    fn is_ready(&self) -> bool;
}

/// 何もしない再ランク器（常に未準備）
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopReranker;

impl CandidateReranker for NoopReranker {
    fn score_candidates(&self, _req: &RerankRequest) -> Result<Vec<f32>, InferError> {
        Err(InferError::Unsupported("rerank".to_string()))
    }

    fn is_ready(&self) -> bool {
        false
    }
}

/// テスト用の再ランク器。候補の表記ごとに決めたスコアを返す（未登録は `default_score`）
#[derive(Debug)]
pub struct MockReranker {
    scores: HashMap<String, f32>,
    default_score: f32,
    ready: bool,
    fail: bool,
    calls: AtomicUsize,
    last_request: Mutex<Option<RerankRequest>>,
}

impl MockReranker {
    /// 候補の表記 → スコアの表から作る
    pub fn new(scores: impl IntoIterator<Item = (String, f32)>) -> Self {
        Self {
            scores: scores.into_iter().collect(),
            default_score: -100.0,
            ready: true,
            fail: false,
            calls: AtomicUsize::new(0),
            last_request: Mutex::new(None),
        }
    }

    /// 常にエラーを返す再ランク器
    pub fn failing() -> Self {
        Self {
            fail: true,
            ..Self::new([])
        }
    }

    /// `is_ready` の戻り値を変える
    pub fn with_ready(mut self, ready: bool) -> Self {
        self.ready = ready;
        self
    }

    /// `score_candidates` が呼ばれた回数
    pub fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }

    /// 直近の要求
    pub fn last_request(&self) -> Option<RerankRequest> {
        self.last_request
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}

impl CandidateReranker for MockReranker {
    fn score_candidates(&self, req: &RerankRequest) -> Result<Vec<f32>, InferError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        *self
            .last_request
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(req.clone());
        if req.is_cancelled() {
            return Err(InferError::Cancelled);
        }
        if self.fail {
            return Err(InferError::Decode("mock failure".to_string()));
        }
        Ok(req
            .candidates
            .iter()
            .map(|c| self.scores.get(c).copied().unwrap_or(self.default_score))
            .collect())
    }

    fn is_ready(&self) -> bool {
        self.ready
    }
}

/// 再ランクモデルへ文脈と候補を渡す形式
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RerankPromptKind {
    /// 左文脈の続きとして候補を素の文章で与える（Laya 系・一般の因果 LM）
    #[default]
    Plain,
    /// zenz 形式（読み・左文脈を特殊トークンで区切る。`LlamaModel` の採点に委ねる）
    Zenz,
    /// ChatML 形式（Qwen 系。system / user の後ろの assistant 発話として候補を与える）
    ChatMl,
}

impl RerankPromptKind {
    /// 設定の文字列（`plain` / `zenz` / `chatml`）から
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "plain" => Some(Self::Plain),
            "zenz" => Some(Self::Zenz),
            "chatml" => Some(Self::ChatMl),
            _ => None,
        }
    }

    /// ChatML / Plain の、候補の直前までのプロンプト。Zenz は専用の経路なので `None`
    pub fn prefix(self, left_context: &str, reading: &str) -> Option<String> {
        match self {
            Self::Plain => Some(left_context.to_string()),
            Self::ChatMl => Some(format!(
                "<|im_start|>system\nあなたは日本語のかな漢字変換器です。読みに対する最も自然な表記だけを出力します。<|im_end|>\n\
                 <|im_start|>user\n直前の文章: {left_context}\n読み: {reading}<|im_end|>\n\
                 <|im_start|>assistant\n"
            )),
            Self::Zenz => None,
        }
    }
}

/// 1 トークンの対数確率（softmax の正規化込み）。`id` が範囲外なら `-inf`
pub fn token_log_prob(logits: &[f32], id: u32) -> f32 {
    let Some(&target) = logits.get(id as usize) else {
        return f32::NEG_INFINITY;
    };
    let max = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    if !max.is_finite() {
        return f32::NEG_INFINITY;
    }
    let sum: f32 = logits.iter().map(|&l| (l - max).exp()).sum();
    target - max - sum.ln()
}

/// 対数確率の合計を、トークン数（無ければ 1）で割った平均にする
pub fn length_normalize(total: f32, n_tokens: usize) -> f32 {
    total / n_tokens.max(1) as f32
}

#[cfg(feature = "llama")]
pub use llama::LlamaReranker;

#[cfg(feature = "llama")]
mod llama {
    use super::{
        CandidateReranker, RerankPromptKind, RerankRequest, length_normalize, token_log_prob,
    };
    use crate::llama::{LlamaModel as ZenzModel, LlamaOptions, shared_backend};
    use crate::{ConversionModel, ConvertRequest, InferError};
    use llama_cpp_2::context::params::LlamaContextParams;
    use llama_cpp_2::llama_batch::LlamaBatch;
    use llama_cpp_2::model::params::LlamaModelParams;
    use llama_cpp_2::model::{AddBos, LlamaModel};
    use std::num::NonZeroU32;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex, MutexGuard};
    use std::time::{Duration, Instant};

    /// コンテキスト長（プロンプト + 候補）
    const N_CTX: u32 = 2048;
    /// prefill を分けて decode する単位（トークン数。継ぎ目で取り消しを確認する）
    const PREFILL_CHUNK: usize = 256;

    enum Loaded {
        Generic(LlamaModel),
        Zenz(Box<ZenzModel>),
    }

    struct Slot {
        model: Loaded,
        last_used: Instant,
    }

    struct Inner {
        slot: Mutex<Option<Slot>>,
        path: PathBuf,
        kind: RerankPromptKind,
        gpu_layers: u32,
        unload_after: Duration,
        /// 解放の待機スレッドが動いているか（同時に 1 本まで）
        watching: AtomicBool,
    }

    impl Inner {
        fn lock(&self) -> MutexGuard<'_, Option<Slot>> {
            self.slot
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
        }
    }

    /// GGUF 言語モデルによる再ランク器。モデルは最初の採点で読み込み、最後の使用から
    /// `unload_after` 経過したら解放する（0 なら解放しない）。採点は同時に 1 件
    pub struct LlamaReranker {
        inner: Arc<Inner>,
    }

    impl LlamaReranker {
        /// `model_path` の GGUF を `kind` の形式で使う再ランク器を作る（読み込みは最初の採点）
        pub fn new(
            model_path: impl Into<PathBuf>,
            kind: RerankPromptKind,
            gpu_layers: u32,
            unload_after: Duration,
        ) -> Self {
            Self {
                inner: Arc::new(Inner {
                    slot: Mutex::new(None),
                    path: model_path.into(),
                    kind,
                    gpu_layers,
                    unload_after,
                    watching: AtomicBool::new(false),
                }),
            }
        }

        /// モデルが読み込み済みか（テスト・診断用）
        pub fn is_loaded(&self) -> bool {
            self.inner.lock().is_some()
        }

        /// 読み込み済みのモデルを解放する
        pub fn unload(&self) {
            *self.inner.lock() = None;
        }

        fn load(&self) -> Result<Loaded, InferError> {
            let inner = &self.inner;
            match inner.kind {
                RerankPromptKind::Zenz => ZenzModel::load(
                    &inner.path,
                    LlamaOptions {
                        gpu_layers: inner.gpu_layers,
                        ..LlamaOptions::default()
                    },
                )
                .map(|m| Loaded::Zenz(Box::new(m))),
                _ => {
                    let backend = shared_backend()?;
                    let params = LlamaModelParams::default().with_n_gpu_layers(inner.gpu_layers);
                    LlamaModel::load_from_file(&backend, &inner.path, &params)
                        .map(Loaded::Generic)
                        .map_err(|e| InferError::ModelLoad(format!("モデルロード失敗: {e}")))
                }
            }
        }

        /// 最後の使用から `unload_after` 後にモデルを解放する。待機スレッドは同時に 1 本だけで、
        /// 起きたときに最後の使用時刻を見直し、まだ猶予があればその分だけ待ち直す
        fn schedule_unload(&self) {
            if self.inner.unload_after.is_zero()
                || self
                    .inner
                    .watching
                    .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                    .is_err()
            {
                return;
            }
            let inner = Arc::downgrade(&self.inner);
            let wait = self.inner.unload_after;
            std::thread::spawn(move || {
                let mut sleep_for = wait;
                loop {
                    std::thread::sleep(sleep_for);
                    let Some(inner) = inner.upgrade() else { return };
                    let mut guard = inner.lock();
                    let remaining = guard
                        .as_ref()
                        .map(|s| wait.saturating_sub(s.last_used.elapsed()));
                    match remaining {
                        Some(r) if !r.is_zero() => sleep_for = r,
                        other => {
                            if other.is_some() {
                                *guard = None;
                            }
                            // フラグはスロットのロック中に下ろす（直後の採点が新しい待機を立てられる）
                            inner.watching.store(false, Ordering::SeqCst);
                            return;
                        }
                    }
                }
            });
        }
    }

    impl CandidateReranker for LlamaReranker {
        fn score_candidates(&self, req: &RerankRequest) -> Result<Vec<f32>, InferError> {
            if req.candidates.is_empty() {
                return Ok(Vec::new());
            }
            if req.is_cancelled() {
                return Err(InferError::Cancelled);
            }
            if !self.inner.path.is_file() {
                return Err(InferError::ModelLoad(format!(
                    "再ランクのモデルが見つかりません: {}",
                    self.inner.path.display()
                )));
            }
            let mut guard = self.inner.lock();
            if guard.is_none() {
                *guard = Some(Slot {
                    model: self.load()?,
                    last_used: Instant::now(),
                });
            }
            let slot = guard.as_mut().expect("直前に読み込んだ");
            let out = match &mut slot.model {
                Loaded::Generic(model) => score_generic(model, self.inner.kind, req),
                Loaded::Zenz(model) => score_zenz(model, req),
            };
            slot.last_used = Instant::now();
            drop(guard);
            self.schedule_unload();
            out
        }

        fn is_ready(&self) -> bool {
            self.inner.path.is_file()
        }
    }

    /// zenz 形式: `LlamaModel::score`（読み・左文脈つき）の対数尤度を、表記の文字数で正規化する
    fn score_zenz(model: &mut ZenzModel, req: &RerankRequest) -> Result<Vec<f32>, InferError> {
        let convert = ConvertRequest {
            reading: req.reading.clone(),
            left_context: req.left_context.clone(),
            profile: None,
            max_new_tokens: 0,
            beam_width: 1,
            draft_surface: None,
            cancel: req.cancel.clone(),
        };
        let raw = model.score(&convert, &req.candidates)?;
        Ok(raw
            .into_iter()
            .zip(&req.candidates)
            .map(|(s, c)| length_normalize(s, c.chars().count() + 1))
            .collect())
    }

    /// Plain / ChatML 形式: 接頭辞を 1 回 prefill し、候補ごとに続きの対数確率を求める
    fn score_generic(
        model: &LlamaModel,
        kind: RerankPromptKind,
        req: &RerankRequest,
    ) -> Result<Vec<f32>, InferError> {
        let prefix = kind
            .prefix(&req.left_context, &req.reading)
            .ok_or_else(|| InferError::Unsupported("prompt kind".to_string()))?;
        let mut prefix_ids = model
            .str_to_token(&prefix, AddBos::Always)
            .map_err(|e| InferError::Tokenize(format!("トークン化失敗: {e}")))?;
        if prefix_ids.is_empty() {
            // BOS を持たないモデルでは token_bos が負になる。無効なトークンは積まず、改行で代える
            let bos = model.token_bos();
            let fallback = if bos.0 >= 0 { bos } else { model.token_nl() };
            if fallback.0 < 0 {
                return Err(InferError::Tokenize(
                    "プロンプトが空で、BOS・改行トークンもありません".to_string(),
                ));
            }
            prefix_ids.push(fallback);
        }
        if prefix_ids.len() as u32 + 64 > N_CTX {
            return Err(InferError::Tokenize("左文脈が長すぎます".to_string()));
        }
        let backend = shared_backend()?;
        let mut ctx = model
            .new_context(
                &backend,
                LlamaContextParams::default().with_n_ctx(NonZeroU32::new(N_CTX)),
            )
            .map_err(|e| InferError::ModelLoad(format!("コンテキスト作成失敗: {e}")))?;
        let mut batch = LlamaBatch::new(N_CTX as usize, 1);

        // 接頭辞を小分けに prefill し、継ぎ目で取り消しを確認する
        let last = prefix_ids.len() - 1;
        for (c, chunk) in prefix_ids.chunks(PREFILL_CHUNK).enumerate() {
            if req.is_cancelled() {
                return Err(InferError::Cancelled);
            }
            batch.clear();
            for (i, &t) in chunk.iter().enumerate() {
                let pos = c * PREFILL_CHUNK + i;
                batch
                    .add(t, pos as i32, &[0], pos == last)
                    .map_err(|e| InferError::Decode(format!("batch 追加失敗: {e}")))?;
            }
            ctx.decode(&mut batch)
                .map_err(|e| InferError::Decode(format!("prefill 失敗: {e}")))?;
        }
        let first_logits: Vec<f32> = ctx.get_logits_ith(batch.n_tokens() - 1).to_vec();

        let mut scores = Vec::with_capacity(req.candidates.len());
        for cand in &req.candidates {
            if req.is_cancelled() {
                return Err(InferError::Cancelled);
            }
            let ids = model
                .str_to_token(cand, AddBos::Never)
                .map_err(|e| InferError::Tokenize(format!("トークン化失敗: {e}")))?;
            if ids.is_empty() || prefix_ids.len() + ids.len() > N_CTX as usize {
                scores.push(f32::NEG_INFINITY);
                continue;
            }
            let ids: Vec<u32> = ids.iter().map(|t| t.0 as u32).collect();
            batch.clear();
            for (k, &id) in ids.iter().enumerate() {
                batch
                    .add(
                        llama_cpp_2::token::LlamaToken(id as i32),
                        (prefix_ids.len() + k) as i32,
                        &[0],
                        k + 1 < ids.len(),
                    )
                    .map_err(|e| InferError::Decode(format!("batch 追加失敗: {e}")))?;
            }
            // 最後のトークンの出力は不要なので、先頭 n-1 個分だけロジットを得る
            let mut total = token_log_prob(&first_logits, ids[0]);
            if ids.len() > 1 {
                ctx.decode(&mut batch)
                    .map_err(|e| InferError::Decode(format!("候補のデコード失敗: {e}")))?;
                for (k, &id) in ids.iter().enumerate().skip(1) {
                    total += token_log_prob(ctx.get_logits_ith(k as i32 - 1), id);
                }
                ctx.kv_cache_seq_rm(0, Some(prefix_ids.len() as u32), None)
                    .map_err(|e| InferError::Decode(format!("KV キャッシュの巻き戻し失敗: {e}")))?;
            }
            scores.push(length_normalize(total, ids.len()));
        }
        Ok(scores)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(cands: &[&str]) -> RerankRequest {
        RerankRequest {
            left_context: "彼は".into(),
            reading: "はし".into(),
            candidates: cands.iter().map(|s| s.to_string()).collect(),
            cancel: None,
        }
    }

    #[test]
    fn noop_is_never_ready_and_errors() {
        let r = NoopReranker;
        assert!(!r.is_ready());
        assert!(matches!(
            r.score_candidates(&req(&["橋"])),
            Err(InferError::Unsupported(_))
        ));
    }

    #[test]
    fn mock_scores_by_surface_and_records_calls() {
        let r = MockReranker::new([("橋".to_string(), -1.0), ("箸".to_string(), -0.5)]);
        let s = r.score_candidates(&req(&["橋", "箸", "端"])).unwrap();
        assert_eq!(s, vec![-1.0, -0.5, -100.0]);
        assert_eq!(r.calls(), 1);
        assert_eq!(r.last_request().unwrap().reading, "はし");
        assert!(r.is_ready());
        assert!(!MockReranker::new([]).with_ready(false).is_ready());
    }

    #[test]
    fn mock_failure_and_cancel() {
        assert!(matches!(
            MockReranker::failing().score_candidates(&req(&["橋"])),
            Err(InferError::Decode(_))
        ));
        let mut r = req(&["橋"]);
        r.cancel = Some(CancelFlag::new(true.into()));
        assert!(matches!(
            MockReranker::new([]).score_candidates(&r),
            Err(InferError::Cancelled)
        ));
    }

    #[test]
    fn prompt_kind_parse_and_prefix() {
        assert_eq!(
            RerankPromptKind::parse("plain"),
            Some(RerankPromptKind::Plain)
        );
        assert_eq!(
            RerankPromptKind::parse("Zenz"),
            Some(RerankPromptKind::Zenz)
        );
        assert_eq!(
            RerankPromptKind::parse("chatml"),
            Some(RerankPromptKind::ChatMl)
        );
        assert_eq!(RerankPromptKind::parse("x"), None);
        assert_eq!(
            RerankPromptKind::Plain.prefix("彼は", "はし").unwrap(),
            "彼は"
        );
        let chat = RerankPromptKind::ChatMl.prefix("彼は", "はし").unwrap();
        assert!(chat.contains("読み: はし") && chat.ends_with("<|im_start|>assistant\n"));
        assert!(RerankPromptKind::Zenz.prefix("a", "b").is_none());
    }

    #[test]
    fn log_prob_is_normalized() {
        let logits = [0.0_f32, 0.0, 0.0, 0.0];
        let lp = token_log_prob(&logits, 2);
        assert!((lp - (0.25_f32).ln()).abs() < 1e-5);
        assert_eq!(token_log_prob(&logits, 9), f32::NEG_INFINITY);
        // 確率の合計は 1
        let total: f32 = (0..4).map(|i| token_log_prob(&logits, i).exp()).sum();
        assert!((total - 1.0).abs() < 1e-5);
        assert_eq!(length_normalize(-6.0, 3), -2.0);
        assert_eq!(length_normalize(-6.0, 0), -6.0);
        // 1 トークン候補は 0.0 にならず、実際の対数確率のまま複数トークン候補と比べられる
        let single = length_normalize(token_log_prob(&logits, 1), 1);
        assert!(single < 0.0);
        assert!(single < length_normalize(-0.5 + -0.5, 2) || single.is_finite());
        // 範囲外・全 -inf のロジットは最低扱い（不当に勝たない）
        assert_eq!(
            token_log_prob(&[f32::NEG_INFINITY; 3], 0),
            f32::NEG_INFINITY
        );
    }
}
