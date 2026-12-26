//! 変換バックエンド: engine が変換を依頼する相手（辞書 + Viterbi、LLM など）の抽象。
//!
//! 候補の供給元を差し替えられるように、状態機械は [`ConversionBackend`] だけを見る。
//! 辞書との接続は `nagi-server` 側の実装が行う。

use crate::kana::to_katakana;
use crate::observer::CommitContext;
use nagi_protocol::view::CandidateSource;
use nagi_protocol::{GlidePoint, SetLayoutGeometryParams};
use nagi_romaji::Stroke;
use std::collections::HashMap;
use std::sync::Arc;

/// [`ConversionBackend::convert_sentence`] が返す 1 文節
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackendSegment {
    /// ひらがなの読み
    pub reading: String,
    /// 変換結果の表記（最良の 1 案）
    pub surface: String,
    /// 出所
    pub sources: Vec<CandidateSource>,
}

/// [`ConversionBackend::sentence_candidates`] が返す、文全体の N-best の 1 つの切り方。
/// 文節列。reading を連結すると入力の reading に一致すること（`convert_sentence` と同じ制約）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackendSentence {
    /// 文節に区切られたセグメント列
    pub segments: Vec<BackendSegment>,
}

/// 1 文節分の候補
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackendCandidate {
    /// 表記
    pub surface: String,
    /// 出所
    pub sources: Vec<CandidateSource>,
    /// 曖昧入力（出所 `Fuzzy`）の候補の、補正後の読み。補正でなければ `None`
    pub reading: Option<String>,
}

/// [`ConversionBackend::glide_readings`] が返す、グライド入力（なぞり軌跡）から求めた読みの候補
#[derive(Debug, Clone, PartialEq)]
pub struct GlideReading {
    /// ひらがなの読み
    pub reading: String,
    /// 認識のスコア（大きいほど良い。比較にだけ使う）
    pub score: f32,
}

/// 曖昧入力の追加情報（実際の打鍵列とキー配置）。どちらも任意で、無ければ読みからの復元・内蔵の QWERTY
#[derive(Debug, Clone, Copy, Default)]
pub struct TypingHint<'a> {
    /// 入力中の読みの元になった実際の打鍵列（タッチ座標つきでもよい）。読みを再現しなければ使われない
    pub strokes: Option<&'a [Stroke]>,
    /// 読みの各文字を出したかな 12 キーのフリック（角度[度]、距離）。読みと同じ長さのときだけ使われる
    pub flicks: Option<&'a [Option<(f32, f32)>]>,
    /// フロントが渡したキー矩形（`set_layout_geometry`）
    pub geometry: Option<&'a SetLayoutGeometryParams>,
}

/// バックエンドの非同期処理が完了したことの通知。`convert_sentence` に渡された引数と同じ値を持つ
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Completion {
    /// ひらがなの読み
    pub reading: String,
    /// 左文脈
    pub left_context: String,
}

/// 語彙を持たない英語の判定器（`english_level` の既定実装用。ローマ字テーブルの構築は 1 回だけ）
fn default_english_judge() -> &'static nagi_english::Judge {
    static JUDGE: std::sync::OnceLock<nagi_english::Judge> = std::sync::OnceLock::new();
    JUDGE.get_or_init(|| nagi_english::Judge::standard(None))
}

/// 変換バックエンド
pub trait ConversionBackend: Send + Sync {
    /// バックエンド名（診断用。入力内容は含めない）
    fn name(&self) -> &str;

    /// ひらがなだけから成る読みを文節に区切り、最良の変換を返す。
    ///
    /// `left_context` は直前の確定済み・Literal の表記（推論の文脈用。辞書だけなら無視してよい）。
    /// 返す文節の reading を連結すると入力の reading に一致すること。
    fn convert_sentence(&self, reading: &str, left_context: &str) -> Vec<BackendSegment>;

    /// 文節 1 つ分の候補（良い順、最大 `limit` 件）。ひらがな・カタカナの補完は engine 側で行う
    fn segment_candidates(
        &self,
        reading: &str,
        left_context: &str,
        limit: usize,
    ) -> Vec<BackendCandidate>;

    /// 入力中の候補（サジェスト）で、読みの接頭辞に対して並べる候補（良い順、最大 `limit` 件）。
    /// 読みの末尾を削った接頭辞を何十回も引くので、`segment_candidates` より軽くすること
    /// （LLM 推論・曖昧入力の補正は使わない。辞書・学習・ユーザー辞書・Rewriter のみ）。
    /// 既定実装は `segment_candidates`（辞書だけの軽いバックエンド向け）
    fn prefix_candidates(
        &self,
        reading: &str,
        left_context: &str,
        limit: usize,
    ) -> Vec<BackendCandidate> {
        self.segment_candidates(reading, left_context, limit)
    }

    /// カタカナ語の原語の綴り（`コンピューター` → `computer`。良い順、重複なし、少数）。
    /// `surfaces` は読み全体の候補の表記、`reading` はその読み。和製英語・複合語は出さない。
    /// データが無い・非対応・設定で無効なら空（既定実装は非対応）
    fn loanword_candidates(&self, surfaces: &[&str], reading: &str) -> Vec<String> {
        let _ = (surfaces, reading);
        Vec::new()
    }

    /// 読み `reading` 全体が記号の読み（`かっこ` → `「」` `『』` …）に一致するときの記号の候補
    /// （良い順、重複なし）。入力中の候補（サジェスト）で、辞書の候補の近くに目立たせるために使う。
    /// 一致しない・非対応なら空（既定実装は非対応）
    fn symbol_candidates(&self, reading: &str) -> Vec<String> {
        let _ = reading;
        Vec::new()
    }

    /// 打鍵列 `raw`（小文字のローマ字）が英語である確からしさの段階（英語の自動判定。
    /// `docs/plan-auto-english.md`）。`reading` は同じ打鍵列を日本語として読んだかな（辞書で単語として
    /// 引けるなら日本語を優先するために使う）。既定実装は英語の語彙を持たない特徴量だけの判定
    /// （劣化動作）。語彙・辞書・学習を持つバックエンドは上書きする
    fn english_level(&self, raw: &str, reading: &str) -> nagi_english::Level {
        let _ = reading;
        default_english_judge().judge(raw, false).level
    }

    /// 英語の綴りの「もしかして」（`docs/plan-next-features.md` C）: 打鍵列 `raw`（小文字のローマ字）に
    /// 近い英単語（良い順、最大 `limit` 件。`typscript` → `typescript`）。`reading` は同じ打鍵列を日本語
    /// として読んだかな（辞書で引けるなら出さない）。語彙を持たない・非対応なら空（既定実装は非対応）
    fn english_spellings(&self, raw: &str, reading: &str, limit: usize) -> Vec<String> {
        let _ = (raw, reading, limit);
        Vec::new()
    }

    /// 曖昧入力（タイプミス補正）の「もしかして」候補（良い順、最大 `limit` 件。出所は
    /// [`CandidateSource::Fuzzy`]）。`reading` は入力中の読み全体で、辞書でそのまま意味を持つなら
    /// 出さない。`typing` は実際の打鍵列とキー配置（任意）。無効・非対応なら空（既定実装は非対応）。`segment_candidates` も文節の読みに対して
    /// 同じ候補を含みうるが、こちらは文節に分かれる前の読み全体用
    fn fuzzy_candidates(
        &self,
        reading: &str,
        typing: &TypingHint<'_>,
        left_context: &str,
        limit: usize,
    ) -> Vec<BackendCandidate> {
        let _ = (reading, typing, left_context, limit);
        Vec::new()
    }

    /// 曖昧入力の自動採用（`input.fuzzy.auto_apply`）: 入力そのままの読みより明らかに尤もらしい補正が
    /// あれば、その候補（出所 [`CandidateSource::Fuzzy`]、`reading` は補正後の読み）を 1 件返す。
    /// 確信が足りない・無効・再採点できない（モデルなし・予算超過）ときは `None`（既定実装は非対応）。
    /// Space 変換の開始時だけ呼ばれ、採用しても元の読みの候補は一覧に残る
    fn fuzzy_auto_apply(
        &self,
        reading: &str,
        typing: &TypingHint<'_>,
        left_context: &str,
    ) -> Option<BackendCandidate> {
        let _ = (reading, typing, left_context);
        None
    }

    /// 確定後の遡及再評価（`input.fuzzy.retro_review`）: 直前に確定した文節（読み `prev_reading`、
    /// 表記 `prev_surface`）が打ち間違いだった可能性を、続きの読み `next_reading` との結合で見直し、
    /// 修正候補（出所 [`CandidateSource::Fuzzy`]、`reading` は補正後の読み、`surface` は補正後の表記。
    /// 良い順、最大 `limit` 件）を返す。`left_context` は確定時点の左文脈。無効・既知の語・
    /// 根拠が弱いときは空（既定実装は非対応）
    fn retro_candidates(
        &self,
        prev_reading: &str,
        prev_surface: &str,
        next_reading: &str,
        left_context: &str,
        limit: usize,
    ) -> Vec<BackendCandidate> {
        let _ = (
            prev_reading,
            prev_surface,
            next_reading,
            left_context,
            limit,
        );
        Vec::new()
    }

    /// グライド入力: QWERTY 上のなぞり軌跡 `points`（`geometry` のキー矩形と同じ座標系）から、
    /// 読み（ひらがな）の候補を良い順に最大 `limit` 件。表記への変換は呼び出し側（engine）が
    /// `convert_sentence` などで行う。認識できない・非対応なら空（既定実装は非対応）
    fn glide_readings(
        &self,
        points: &[GlidePoint],
        geometry: &SetLayoutGeometryParams,
        limit: usize,
    ) -> Vec<GlideReading> {
        let _ = (points, geometry, limit);
        Vec::new()
    }

    /// グライド入力: 認識した読みの候補 `readings` を、左文脈 `left_context` のもとでの尤もらしさ
    /// （対数確率。大きいほど良い。`readings` と同じ順・同じ長さ）で採点する。engine は認識のスコアに
    /// 重みをつけて足し、上位の読みを並べ直す。モデルが無い・時間内に求められない・非対応なら `None`
    /// （認識の順位のまま。既定実装は非対応）
    fn score_glide_readings(&self, readings: &[String], left_context: &str) -> Option<Vec<f32>> {
        let _ = (readings, left_context);
        None
    }

    /// 予測変換の候補（学習キャッシュ・ユーザー辞書の前方一致。良い順、最大 `limit` 件）。
    /// `prefix` は入力中の読み（ひらがな）。`ctx` は secure input・アプリの学習停止を判断するための状況で、
    /// 学習を止める状況では、学習キャッシュ由来の候補を出さないこと（ユーザー辞書は利用者が登録したものなので出してよい）。
    /// 既定実装は非対応（空を返す）
    fn predict(
        &self,
        ctx: &CommitContext<'_>,
        prefix: &str,
        left_context: &str,
        limit: usize,
    ) -> Vec<BackendCandidate> {
        let _ = (ctx, prefix, left_context, limit);
        Vec::new()
    }

    /// 確定直後の次語予測（`predict.next_word`）: 直前に確定した語 `prev`（表記）の次に来そうな語
    /// （良い順、最大 `limit` 件）。`ctx` は secure input・アプリの学習停止を判断するための状況で、
    /// 学習を止める状況では空を返すこと。LLM による文脈予測もこの境界の裏に置ける。
    /// 既定実装は非対応（空を返す）
    fn predict_next(
        &self,
        ctx: &CommitContext<'_>,
        prev: &str,
        limit: usize,
    ) -> Vec<BackendCandidate> {
        let _ = (ctx, prev, limit);
        Vec::new()
    }

    /// 確定直後の次語予測（直前文脈 `left_context` 付き）。
    /// `left_context` には直前確定語 `prev` 以前の文脈が含まれる（既定実装は [`Self::predict_next`] へ委譲）
    fn predict_next_with_context(
        &self,
        ctx: &CommitContext<'_>,
        prev: &str,
        left_context: &str,
        limit: usize,
    ) -> Vec<BackendCandidate> {
        let _ = left_context;
        self.predict_next(ctx, prev, limit)
    }

    /// 確定済みの表記（surface）から読みを推定し、文節に区切る（`reconvert` 用）。
    /// 辞書を持たないバックエンドは非対応でよい（既定実装は非対応。空を返す）
    fn reconvert(&self, surface: &str) -> Vec<BackendSegment> {
        let _ = surface;
        Vec::new()
    }

    /// 文全体の N-best（別の切り方・変換の候補列。辞書ベースの k-best、実LLMのビームサーチなど
    /// 供給元はバックエンド次第）。良い順、最大 `limit` 件。
    ///
    /// 候補ウィンドウの `sentence` モード（設計書 §4.4・`conversion.initial_view = sentence`）用。
    /// 既定実装は非対応で空を返す（呼び出し側は `convert_sentence`（1-best）のみのフォールバック
    /// として扱う。2 件未満なら sentence モードには入らない）
    fn sentence_candidates(
        &self,
        reading: &str,
        left_context: &str,
        limit: usize,
    ) -> Vec<BackendSentence> {
        let _ = (reading, left_context, limit);
        Vec::new()
    }

    /// Literal（数字・英字・記号だけの文節）に対する Rewriter だけの候補（良い順、最大 `limit` 件。
    /// 出所は [`CandidateSource::Rewriter`]）。電卓・日付・漢数字・記号の装飾などを先に、
    /// 全角/半角の「形式の変換」を末尾に並べる。`text` 自身は含めなくてよい（呼び出し側が先頭に置く）。
    /// 辞書・LLM 経由の候補（Literal に漢字が混ざる）は出さない。既定実装は非対応（空を返す）
    fn literal_candidates(&self, text: &str, limit: usize) -> Vec<BackendCandidate> {
        let _ = (text, limit);
        Vec::new()
    }

    /// これから処理するセッションの状況（secure input・アプリ）を伝える。エンジンはセッションを触る
    /// たびに、変換・候補生成・予測の前にこれを呼ぶ。学習を止める状況（設定・secure input・停止アプリ）
    /// では、学習による順位の押し上げと学習キャッシュ由来の候補を使わないこと（ユーザー辞書・システム辞書・
    /// スニペットは対象外）。既定実装は何もしない（学習を持たないバックエンド向け）
    fn set_session_context(&self, ctx: &CommitContext<'_>) {
        let _ = ctx;
    }

    /// 実行中の（まだ結果が要る見込みのない）推論を取り消す。エンジンが `Cancel`・`reset`・
    /// `focus_out` のときに呼ぶ。既定実装は何もしない（推論を持たないバックエンド向け）
    fn cancel_pending(&self) {}

    /// 溜まった完了通知を取り出す（取り出すと空になる）
    fn take_completions(&self) -> Vec<Completion> {
        Vec::new()
    }

    /// 完了通知が積まれたときに呼ぶ関数を登録する
    fn set_waker(&self, _waker: Arc<dyn Fn() + Send + Sync>) {}

    /// 診断用: 同期の LLM 待ち（`convert_sentence` 内の貪欲デコード）の (試行数, `sync_budget`
    /// 超過で打ち切った数) の累計。`nagi-eval` 等が打ち切り率を見るためのもので、挙動には影響しない。
    /// 既定実装は非対応（`(0, 0)`）
    fn sync_timeout_stats(&self) -> (u64, u64) {
        (0, 0)
    }
}

/// 辞書もモデルも使わないバックエンド（読みをそのまま返す）
#[derive(Debug, Clone, Copy, Default)]
pub struct KanaBackend;

impl ConversionBackend for KanaBackend {
    fn name(&self) -> &str {
        "kana"
    }

    fn convert_sentence(&self, reading: &str, _left_context: &str) -> Vec<BackendSegment> {
        vec![BackendSegment {
            reading: reading.to_string(),
            surface: reading.to_string(),
            sources: vec![CandidateSource::Kana],
        }]
    }

    fn segment_candidates(&self, _: &str, _: &str, _: usize) -> Vec<BackendCandidate> {
        Vec::new()
    }
}

/// テスト用に変換結果を登録できるバックエンド
#[derive(Debug, Clone, Default)]
pub struct MockBackend {
    sentences: HashMap<String, Vec<(String, Vec<String>)>>,
    segments: HashMap<String, Vec<String>>,
    predictions: HashMap<String, Vec<String>>,
    next_words: HashMap<String, Vec<String>>,
    /// カタカナ語 → 原語の綴り（テスト用。`loanword_candidates`）
    loanwords: HashMap<String, Vec<String>>,
    /// Rewriter（既定チェーン）の候補を `segment_candidates` の末尾と `literal_candidates` に出すか
    rewriter: bool,
    /// グライド入力の認識結果（どの軌跡にも同じ読みを返す。テスト用）
    glide: Vec<GlideReading>,
}

impl MockBackend {
    /// 空のバックエンド
    pub fn new() -> Self {
        Self::default()
    }

    /// 文の変換結果を登録する: 読み全体 → 文節ごとの (読み, 候補一覧)。`convert_sentence` は
    /// 各文節の先頭候補を表記として返す
    pub fn with_sentence(mut self, reading: &str, segments: Vec<(&str, Vec<&str>)>) -> Self {
        self.sentences.insert(
            reading.to_string(),
            segments
                .into_iter()
                .map(|(r, c)| (r.to_string(), c.into_iter().map(str::to_string).collect()))
                .collect(),
        );
        self
    }

    /// 文節単独の候補を登録する（`with_sentence` の文節より優先）
    pub fn with_segments(mut self, reading: &str, candidates: Vec<&str>) -> Self {
        self.segments.insert(
            reading.to_string(),
            candidates.into_iter().map(str::to_string).collect(),
        );
        self
    }

    /// Rewriter（`nagi_rewriter` の既定チェーン。電卓・記号・全角/半角など）の候補を有効にする
    /// （既定は無効。サーバーの `Pipeline` と同じく、文節の候補では登録済みの候補の後ろに付ける）
    pub fn with_rewriter(mut self) -> Self {
        self.rewriter = true;
        self
    }

    /// グライド入力の認識結果を登録する（どの軌跡にも、良い順のこの読みを返す。テスト用）
    pub fn with_glide(mut self, readings: Vec<&str>) -> Self {
        self.glide = readings
            .into_iter()
            .enumerate()
            .map(|(i, r)| GlideReading {
                reading: r.to_string(),
                score: -(i as f32),
            })
            .collect();
        self
    }

    /// 次語予測の候補を登録する: 直前の語 → 次の語（テスト用）
    pub fn with_next_words(mut self, prev: &str, candidates: Vec<&str>) -> Self {
        self.next_words.insert(
            prev.to_string(),
            candidates.into_iter().map(str::to_string).collect(),
        );
        self
    }

    /// カタカナ語の原語を登録する: カタカナ表記 → 綴り（テスト用）
    pub fn with_loanwords(mut self, katakana: &str, spellings: Vec<&str>) -> Self {
        self.loanwords.insert(
            katakana.to_string(),
            spellings.into_iter().map(str::to_string).collect(),
        );
        self
    }

    /// 予測変換の候補を登録する（読みの前方一致で使われる。テスト用）
    pub fn with_predictions(mut self, prefix: &str, candidates: Vec<&str>) -> Self {
        self.predictions.insert(
            prefix.to_string(),
            candidates.into_iter().map(str::to_string).collect(),
        );
        self
    }
}

impl ConversionBackend for MockBackend {
    fn name(&self) -> &str {
        "mock"
    }

    fn glide_readings(
        &self,
        _points: &[GlidePoint],
        _geometry: &SetLayoutGeometryParams,
        limit: usize,
    ) -> Vec<GlideReading> {
        self.glide.iter().take(limit).cloned().collect()
    }

    fn symbol_candidates(&self, reading: &str) -> Vec<String> {
        if self.rewriter {
            nagi_rewriter::RewriterChain::default_chain()
                .candidates_of(nagi_rewriter::SYMBOL_REWRITER_ID, reading)
        } else {
            Vec::new()
        }
    }

    fn loanword_candidates(&self, surfaces: &[&str], reading: &str) -> Vec<String> {
        let kana = to_katakana(reading);
        let mut out: Vec<String> = Vec::new();
        for key in surfaces
            .iter()
            .copied()
            .chain(std::iter::once(kana.as_str()))
        {
            for s in self.loanwords.get(key).into_iter().flatten() {
                if !out.contains(s) {
                    out.push(s.clone());
                }
            }
        }
        out
    }

    fn convert_sentence(&self, reading: &str, left_context: &str) -> Vec<BackendSegment> {
        match self.sentences.get(reading) {
            Some(segments) => segments
                .iter()
                .map(|(r, c)| BackendSegment {
                    reading: r.clone(),
                    surface: c.first().cloned().unwrap_or_else(|| r.clone()),
                    sources: vec![CandidateSource::SystemDict],
                })
                .collect(),
            None => KanaBackend.convert_sentence(reading, left_context),
        }
    }

    fn segment_candidates(
        &self,
        reading: &str,
        _left_context: &str,
        limit: usize,
    ) -> Vec<BackendCandidate> {
        let found = self.segments.get(reading).cloned().or_else(|| {
            self.sentences
                .values()
                .flatten()
                .find(|(r, _)| r == reading)
                .map(|(_, c)| c.clone())
        });
        let mut out: Vec<BackendCandidate> = found
            .unwrap_or_default()
            .into_iter()
            .take(limit)
            .map(|surface| BackendCandidate {
                surface,
                sources: vec![CandidateSource::SystemDict],
                reading: None,
            })
            .collect();
        if self.rewriter {
            for surface in nagi_rewriter::RewriterChain::default_chain().candidates(reading) {
                if !out.iter().any(|c| c.surface == surface) {
                    out.push(BackendCandidate {
                        surface,
                        sources: vec![CandidateSource::Rewriter],
                        reading: None,
                    });
                }
            }
            out.truncate(limit);
        }
        out
    }

    fn literal_candidates(&self, text: &str, limit: usize) -> Vec<BackendCandidate> {
        if !self.rewriter {
            return Vec::new();
        }
        nagi_rewriter::RewriterChain::default_chain()
            .candidates_forms_last(text, &[])
            .into_iter()
            .take(limit)
            .map(|surface| BackendCandidate {
                surface,
                sources: vec![CandidateSource::Rewriter],
                reading: None,
            })
            .collect()
    }

    fn predict_next(
        &self,
        ctx: &CommitContext<'_>,
        prev: &str,
        limit: usize,
    ) -> Vec<BackendCandidate> {
        if ctx.secure_input {
            return Vec::new();
        }
        self.next_words
            .get(prev)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .take(limit)
            .map(|surface| BackendCandidate {
                surface,
                sources: vec![CandidateSource::Learned],
                reading: None,
            })
            .collect()
    }

    fn predict(
        &self,
        ctx: &CommitContext<'_>,
        prefix: &str,
        _left_context: &str,
        limit: usize,
    ) -> Vec<BackendCandidate> {
        // 予測は学習キャッシュ相当のものなので、secure input 中は出さない
        if ctx.secure_input {
            return Vec::new();
        }
        self.predictions
            .get(prefix)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .take(limit)
            .map(|surface| BackendCandidate {
                surface,
                sources: vec![CandidateSource::Learned],
                reading: None,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kana_backend_returns_reading() {
        let b = KanaBackend;
        let segs = b.convert_sentence("きょう", "");
        assert_eq!(segs.len(), 1);
        assert_eq!(segs[0].surface, "きょう");
        assert!(b.segment_candidates("きょう", "", 5).is_empty());
    }

    #[test]
    fn mock_backend_sentence_and_segments() {
        let b = MockBackend::new()
            .with_sentence(
                "きょうは",
                vec![("きょう", vec!["今日", "京"]), ("は", vec!["は"])],
            )
            .with_segments("いい", vec!["良い", "いい"]);
        let segs = b.convert_sentence("きょうは", "");
        assert_eq!(
            segs.iter().map(|s| s.surface.as_str()).collect::<Vec<_>>(),
            ["今日", "は"]
        );
        // 未登録は読みそのまま
        assert_eq!(b.convert_sentence("あ", "")[0].surface, "あ");
        // 文の文節からの候補、単独登録、limit、未登録
        let c = b.segment_candidates("きょう", "", 5);
        assert_eq!(
            c.iter().map(|x| x.surface.as_str()).collect::<Vec<_>>(),
            ["今日", "京"]
        );
        assert_eq!(b.segment_candidates("いい", "", 1).len(), 1);
        assert!(b.segment_candidates("ぬ", "", 5).is_empty());
    }
}
