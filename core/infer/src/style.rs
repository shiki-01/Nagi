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

/// モデルの出力を整える（前後の空白を落とす）
pub fn clean_output(raw: &str) -> String {
    raw.trim().to_string()
}

#[cfg(feature = "llama")]
pub use llama::LlamaStyleBackend;

#[cfg(feature = "llama")]
mod llama {
    use super::clean_output;
    use crate::InferError;
    use crate::llama::shared_backend;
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
        pub fn generate(&self, model_path: &Path, prompt: &str) -> Result<String, InferError> {
            if !model_path.is_file() {
                return Err(InferError::ModelLoad(format!(
                    "スタイル変換のモデルが見つかりません: {}",
                    model_path.display()
                )));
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
            let out = run(&loaded.model, prompt, self.inner.max_tokens);
            loaded.last_used = Instant::now();
            drop(guard);
            self.schedule_unload();
            out.map(|s| clean_output(&s))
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
    fn run(model: &LlamaModel, prompt: &str, max_tokens: u32) -> Result<String, InferError> {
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
        let mut batch = LlamaBatch::new(tokens.len().max(1), 1);
        let last = tokens.len() - 1;
        for (i, &t) in tokens.iter().enumerate() {
            batch
                .add(t, i as i32, &[0], i == last)
                .map_err(|e| InferError::Decode(format!("batch 追加失敗: {e}")))?;
        }
        ctx.decode(&mut batch)
            .map_err(|e| InferError::Decode(format!("prefill 失敗: {e}")))?;

        let mut sampler = LlamaSampler::greedy();
        let mut bytes: Vec<u8> = Vec::new();
        let mut pos = tokens.len() as i32;
        let mut idx = batch.n_tokens() - 1;
        for _ in 0..max_tokens {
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
        assert_eq!(clean_output("  \n本日、参ります。 \n"), "本日、参ります。");
    }

    #[cfg(feature = "llama")]
    #[test]
    fn missing_model_is_a_clear_error() {
        let b = LlamaStyleBackend::new(8, std::time::Duration::from_secs(1), 0);
        let e = b
            .generate(std::path::Path::new("/nonexistent.gguf"), "x")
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
}
