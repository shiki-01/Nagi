//! スタイル変換（指示追従 GGUF による範囲のリライト。設計書 §4.12）の推論側。
//!
//! プロンプトの組み立てと出力の整形は純粋関数（feature に依らずテストできる）。モデルを読み込んで
//! 生成する [`llama::LlamaStyleBackend`] は feature `llama`。

/// `prompt` の `{text}` と `{persona}` を展開する。`persona` が無ければ `{persona}` は空にする
pub fn render_prompt(prompt: &str, text: &str, persona: Option<&str>) -> String {
    // `text` に `{persona}` が含まれていても展開しないよう、persona を先に埋める
    prompt
        .replace("{persona}", persona.unwrap_or(""))
        .replace("{text}", text)
}

/// 前置き行とみなす先頭語（「書き換え結果：」「以下に修正します：」など）
const PREFACE_HEADS: [&str; 13] = [
    "書き換え",
    "変換",
    "修正",
    "校正",
    "結果",
    "出力",
    "以下",
    "敬語",
    "丁寧",
    "カジュアル",
    "簡潔",
    "回答",
    "答え",
];

/// 本文を囲む引用符・括弧の組（開き, 閉じ）
const WRAPPERS: [(char, char); 6] = [
    ('「', '」'),
    ('『', '』'),
    ('"', '"'),
    ('“', '”'),
    ('\'', '\''),
    ('‘', '’'),
];

fn is_preface_line(line: &str) -> bool {
    let l = line.trim();
    let lower = l.to_ascii_lowercase();
    let colon_end = l.ends_with(['：', ':']);
    colon_end
        && l.chars().count() <= 40
        && (PREFACE_HEADS.iter().any(|h| l.starts_with(h))
            || lower.starts_with("sure")
            || lower.starts_with("here"))
}

/// 末尾の注釈行（「（※…）」「(注: …)」）か
fn is_trailing_note(line: &str) -> bool {
    let l = line.trim();
    let inner = l
        .strip_prefix('（')
        .and_then(|r| r.strip_suffix('）'))
        .or_else(|| l.strip_prefix('(').and_then(|r| r.strip_suffix(')')));
    inner.is_some_and(|i| {
        let i = i.trim_start();
        i.starts_with(['※', '注']) || i.starts_with("Note") || i.starts_with("note")
    })
}

/// モデルの出力を整える。`source`（変換前のテキスト）は、本文を囲む引用符を外してよいかの判断にだけ使う。
///
/// 安全のため、取り除くのは次の「明らかな装飾」だけで、本文は書き換えない:
/// - 前後の空白・全体を囲むコードフェンス
/// - 先頭の前置き行（「書き換え結果：」など。短く、`：` で終わるもの。本文が残る場合のみ）
/// - 末尾の注釈行（「（※…）」。本文が残る場合のみ）
/// - 全体を囲む 1 組の引用符・かぎ括弧（`source` 自体が同じ記号で始まる場合は外さない）
///
/// 取り除いた結果が空になる場合は、元の出力（前後の空白だけ除く）を返す。
pub fn clean_output(raw: &str, source: &str) -> String {
    let trimmed = raw.trim();
    let mut text = trimmed;
    if let Some(inner) = text
        .strip_prefix("```")
        .and_then(|r| r.strip_suffix("```"))
        .filter(|r| !r.contains("```"))
    {
        // 先頭行は言語名（```text など）
        text = inner
            .split_once('\n')
            .map_or(inner, |(first, rest)| {
                if first.chars().all(|c| c.is_ascii_alphanumeric()) {
                    rest
                } else {
                    inner
                }
            })
            .trim();
    }
    let mut lines: Vec<&str> = text.lines().collect();
    if lines.len() > 1 && is_preface_line(lines[0]) {
        lines.remove(0);
    }
    while lines.len() > 1 && lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }
    if lines.len() > 1 && lines.last().is_some_and(|l| is_trailing_note(l)) {
        lines.pop();
    }
    let joined = lines.join("\n");
    let mut out = joined.trim();
    if let Some(&(open, close)) = WRAPPERS.iter().find(|(o, c)| {
        out.starts_with(*o)
            && out.ends_with(*c)
            && out.chars().count() >= 2
            && !source.trim_start().starts_with(*o)
            && !out[o.len_utf8()..out.len() - c.len_utf8()].contains([*o, *c])
    }) {
        out = out[open.len_utf8()..out.len() - close.len_utf8()].trim();
    }
    if out.is_empty() {
        trimmed.to_string()
    } else {
        out.to_string()
    }
}

#[cfg(feature = "llama")]
pub use llama::LlamaStyleBackend;

#[cfg(feature = "llama")]
mod llama {
    use super::clean_output;
    use crate::llama::shared_backend;
    use crate::{CancelFlag, InferError};
    use llama_cpp_2::context::params::LlamaContextParams;
    use llama_cpp_2::llama_batch::LlamaBatch;
    use llama_cpp_2::model::params::LlamaModelParams;
    use llama_cpp_2::model::{AddBos, LlamaChatMessage, LlamaModel};
    use llama_cpp_2::sampling::LlamaSampler;
    use std::num::NonZeroU32;
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex, MutexGuard};
    use std::time::{Duration, Instant};

    /// コンテキスト長（プロンプト + 生成）
    const N_CTX: u32 = 2048;
    /// prefill を分けて decode する単位（トークン数。継ぎ目で取り消しを確認する）
    const PREFILL_CHUNK: usize = 128;

    struct Loaded {
        path: PathBuf,
        model: LlamaModel,
        last_used: Instant,
    }

    struct Inner {
        slot: Mutex<Option<Loaded>>,
        max_tokens: u32,
        unload_after: Duration,
        gpu_layers: u32,
    }

    impl Inner {
        fn lock(&self) -> MutexGuard<'_, Option<Loaded>> {
            self.slot
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
        }
    }

    /// 指示追従 GGUF モデルによるスタイル変換。モデルは最初の生成で読み込み、最後の使用から
    /// `unload_after` 経過したら解放する（`unload_after` が 0 なら解放しない）。
    /// 生成は同時に 1 件（呼び出し側のスレッドで直列化する）
    pub struct LlamaStyleBackend {
        inner: Arc<Inner>,
    }

    impl LlamaStyleBackend {
        /// 生成の最大トークン数、最後の使用からモデルを解放するまでの時間（0 なら解放しない）、
        /// GPU へオフロードする層数（0 なら CPU のみ）
        pub fn new(max_tokens: u32, unload_after: Duration, gpu_layers: u32) -> Self {
            Self {
                inner: Arc::new(Inner {
                    slot: Mutex::new(None),
                    max_tokens: max_tokens.max(1),
                    unload_after,
                    gpu_layers,
                }),
            }
        }

        /// GPU へオフロードする層数（テスト・診断用）
        pub fn gpu_layers(&self) -> u32 {
            self.inner.gpu_layers
        }

        /// モデルが読み込み済みか（テスト・診断用）
        pub fn is_loaded(&self) -> bool {
            self.inner.lock().is_some()
        }

        /// `prompt`（展開済みの指示文）を指示追従モデル `model_path` に与えて、出力を返す
        ///
        /// `source` は変換前のテキスト（出力の整形でのみ使う）。`cancel` が `true` になったら
        /// 生成を中断して [`InferError::Cancelled`] を返す
        pub fn generate(
            &self,
            model_path: &Path,
            prompt: &str,
            source: &str,
            cancel: Option<&CancelFlag>,
        ) -> Result<String, InferError> {
            if !model_path.is_file() {
                return Err(InferError::ModelLoad(format!(
                    "スタイル変換のモデルが見つかりません: {}",
                    model_path.display()
                )));
            }
            if cancel.is_some_and(|c| c.load(std::sync::atomic::Ordering::Relaxed)) {
                return Err(InferError::Cancelled);
            }
            let mut guard = self.inner.lock();
            if guard.as_ref().is_none_or(|l| l.path != model_path) {
                // 別のモデルへ切り替えるときは、先に古い方を解放してからメモリを確保する
                *guard = None;
                let backend = shared_backend()?;
                let params = LlamaModelParams::default().with_n_gpu_layers(self.inner.gpu_layers);
                let model = LlamaModel::load_from_file(&backend, model_path, &params)
                    .map_err(|e| InferError::ModelLoad(format!("モデルロード失敗: {e}")))?;
                *guard = Some(Loaded {
                    path: model_path.to_path_buf(),
                    model,
                    last_used: Instant::now(),
                });
            }
            let loaded = guard.as_mut().expect("直前に読み込んだ");
            let out = run(&loaded.model, prompt, self.inner.max_tokens, cancel);
            loaded.last_used = Instant::now();
            drop(guard);
            self.schedule_unload();
            out.map(|s| clean_output(&s, source))
        }

        /// `unload_after` 後に、その間使われていなければモデルを解放する
        fn schedule_unload(&self) {
            if self.inner.unload_after.is_zero() {
                return;
            }
            let inner = Arc::downgrade(&self.inner);
            let wait = self.inner.unload_after;
            std::thread::spawn(move || {
                std::thread::sleep(wait);
                let Some(inner) = inner.upgrade() else { return };
                let mut guard = inner.lock();
                if guard
                    .as_ref()
                    .is_some_and(|l| l.last_used.elapsed() >= wait)
                {
                    *guard = None;
                }
            });
        }
    }

    /// チャットテンプレート（あれば）でプロンプトを包み、貪欲デコードで最大 `max_tokens` 生成する
    fn run(
        model: &LlamaModel,
        prompt: &str,
        max_tokens: u32,
        cancel: Option<&CancelFlag>,
    ) -> Result<String, InferError> {
        let is_cancelled = || cancel.is_some_and(|c| c.load(std::sync::atomic::Ordering::Relaxed));
        if is_cancelled() {
            return Err(InferError::Cancelled);
        }
        let formatted = match model.chat_template(None) {
            Ok(tmpl) => {
                let msg = LlamaChatMessage::new("user".into(), prompt.into())
                    .map_err(|e| InferError::Tokenize(format!("プロンプトが不正です: {e}")))?;
                model
                    .apply_chat_template(&tmpl, &[msg], true)
                    .map_err(|e| {
                        InferError::Tokenize(format!("チャットテンプレート適用失敗: {e}"))
                    })?
            }
            Err(_) => prompt.to_string(),
        };
        let tokens = model
            .str_to_token(&formatted, AddBos::Always)
            .map_err(|e| InferError::Tokenize(format!("トークン化失敗: {e}")))?;
        if tokens.is_empty() || tokens.len() as u32 + max_tokens > N_CTX {
            return Err(InferError::Tokenize(
                "対象のテキストが長すぎます".to_string(),
            ));
        }
        let backend = shared_backend()?;
        let ctx_params = LlamaContextParams::default().with_n_ctx(NonZeroU32::new(N_CTX));
        let mut ctx = model
            .new_context(&backend, ctx_params)
            .map_err(|e| InferError::ModelLoad(format!("コンテキスト作成失敗: {e}")))?;
        // プロンプトは小分けに decode し、継ぎ目で取り消しを確認する
        let mut batch = LlamaBatch::new(PREFILL_CHUNK, 1);
        let last = tokens.len() - 1;
        for (c, chunk) in tokens.chunks(PREFILL_CHUNK).enumerate() {
            if is_cancelled() {
                return Err(InferError::Cancelled);
            }
            batch.clear();
            for (j, &t) in chunk.iter().enumerate() {
                let i = c * PREFILL_CHUNK + j;
                batch
                    .add(t, i as i32, &[0], i == last)
                    .map_err(|e| InferError::Decode(format!("batch 追加失敗: {e}")))?;
            }
            ctx.decode(&mut batch)
                .map_err(|e| InferError::Decode(format!("prefill 失敗: {e}")))?;
        }

        let mut sampler = LlamaSampler::greedy();
        let mut bytes: Vec<u8> = Vec::new();
        let mut pos = tokens.len() as i32;
        let mut idx = batch.n_tokens() - 1;
        for _ in 0..max_tokens {
            if is_cancelled() {
                return Err(InferError::Cancelled);
            }
            let token = sampler.sample(&ctx, idx);
            sampler.accept(token);
            if model.is_eog_token(token) {
                break;
            }
            let piece = model
                .token_to_piece_bytes(token, 32, false, None)
                .map_err(|e| InferError::Decode(format!("トークンの文字列化失敗: {e}")))?;
            bytes.extend_from_slice(&piece);
            batch.clear();
            batch
                .add(token, pos, &[0], true)
                .map_err(|e| InferError::Decode(format!("batch 追加失敗: {e}")))?;
            ctx.decode(&mut batch)
                .map_err(|e| InferError::Decode(format!("デコード失敗: {e}")))?;
            pos += 1;
            idx = 0;
        }
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_prompt_expands_text_and_persona() {
        assert_eq!(
            render_prompt("{persona}次を敬語に: {text}", "今日行く", Some("丁寧に。")),
            "丁寧に。次を敬語に: 今日行く"
        );
        assert_eq!(render_prompt("{text}/{persona}", "a", None), "a/");
        // テキスト中の {persona} は展開しない
        assert_eq!(render_prompt("{text}", "{persona}", Some("P")), "{persona}");
    }

    #[test]
    fn clean_output_trims() {
        assert_eq!(
            clean_output("  \n本日、参ります。 \n", "行く"),
            "本日、参ります。"
        );
    }

    #[cfg(feature = "llama")]
    #[test]
    fn missing_model_is_a_clear_error() {
        let b = LlamaStyleBackend::new(8, std::time::Duration::from_secs(1), 0);
        let e = b
            .generate(std::path::Path::new("/nonexistent.gguf"), "x", "x", None)
            .unwrap_err();
        assert!(e.to_string().contains("見つかりません"), "{e}");
        assert!(!b.is_loaded());
    }

    #[cfg(feature = "llama")]
    #[test]
    fn gpu_layers_is_kept() {
        let b = LlamaStyleBackend::new(8, std::time::Duration::ZERO, 99);
        assert_eq!(b.gpu_layers(), 99);
    }

    #[cfg(feature = "llama")]
    #[test]
    fn generate_respects_cancel_flag() {
        let model_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../data/models/qwen2.5-0.5b-instruct-q4_k_m.gguf");
        if !model_path.exists() {
            eprintln!("skip: スタイル変換モデル未取得");
            return;
        }
        let b = LlamaStyleBackend::new(8, std::time::Duration::ZERO, 0);
        let flag: crate::CancelFlag = Default::default();
        flag.store(true, std::sync::atomic::Ordering::SeqCst);
        let err = b
            .generate(&model_path, "テスト", "テスト", Some(&flag))
            .unwrap_err();
        assert!(matches!(err, crate::InferError::Cancelled), "{err}");
    }

    #[test]
    fn clean_output_strips_obvious_decoration_only() {
        // 前置き行・かぎ括弧・注釈行
        assert_eq!(
            clean_output(
                "書き換え結果：\n「明日伺います。」\n（※丁寧語にしました）",
                "明日行く"
            ),
            "明日伺います。"
        );
        // コードフェンス
        assert_eq!(
            clean_output("```text\nこんにちは\n```", "やあ"),
            "こんにちは"
        );
        // 元の文が同じ括弧で始まるなら外さない
        assert_eq!(
            clean_output("「行く」と言った", "「行く」と言った"),
            "「行く」と言った"
        );
        assert_eq!(
            clean_output("「行く」と言った", "行くと言った"),
            "「行く」と言った"
        );
        // 途中に閉じ括弧がある・複数文は外さない
        assert_eq!(clean_output("「A」と「B」", "AとB"), "「A」と「B」");
        // 本文が前置きに似ていても 1 行だけなら消さない
        assert_eq!(clean_output("変換結果：良好", "x"), "変換結果：良好");
        // 英語の前置きと末尾注釈、二重引用符
        assert_eq!(
            clean_output(
                "Here is the rewritten text:\n\"Hello there.\"\n(Note: kept concise)",
                "hello"
            ),
            "Hello there."
        );
        // 空になるなら元のまま
        assert_eq!(clean_output("「」", "x"), "「」");
        assert_eq!(clean_output("   ", "x"), "");
    }
}
