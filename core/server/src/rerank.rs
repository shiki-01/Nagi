//! 候補の再ランク器（設定 `[rerank]` に従う [`CandidateReranker`]）。
//!
//! 推論は `nagi_infer` の `LlamaReranker`（feature `llama`）。feature が無いビルド、またはモデル未設定・
//! 無効のときは未準備（`is_ready() == false`）で、パイプラインは元の順位のままにする。
//! 設定の再読み込みで [`ConfiguredReranker::update`] する。

use nagi_config::RerankSection;
use nagi_infer::{CandidateReranker, InferError, RerankRequest};
#[cfg(any(feature = "llama", test))]
use std::path::PathBuf;
use std::sync::RwLock;

/// 設定から作る再ランク器
pub struct ConfiguredReranker {
    state: RwLock<State>,
}

struct State {
    section: RerankSection,
    #[cfg(feature = "llama")]
    llama: Option<std::sync::Arc<nagi_infer::rerank::LlamaReranker>>,
}

/// `~` / `~/…` をホームディレクトリへ展開する（`HOME`、無ければ `USERPROFILE`）
#[cfg(any(feature = "llama", test))]
fn expand_home(path: &str) -> PathBuf {
    let rest = match path {
        "~" => Some(""),
        _ => path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\")),
    };
    match (
        rest,
        std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")),
    ) {
        (Some(rest), Some(home)) => PathBuf::from(home).join(rest),
        _ => PathBuf::from(path),
    }
}

impl State {
    fn new(section: &RerankSection) -> Self {
        State {
            section: section.clone(),
            #[cfg(feature = "llama")]
            llama: Self::make_llama(section),
        }
    }

    #[cfg(feature = "llama")]
    fn make_llama(
        section: &RerankSection,
    ) -> Option<std::sync::Arc<nagi_infer::rerank::LlamaReranker>> {
        if !section.enabled || section.model_path.trim().is_empty() {
            return None;
        }
        let kind =
            nagi_infer::RerankPromptKind::parse(section.prompt_format.as_str()).unwrap_or_default();
        Some(std::sync::Arc::new(nagi_infer::rerank::LlamaReranker::new(
            expand_home(section.model_path.trim()),
            kind,
            section.gpu_layers,
            std::time::Duration::from_secs(section.unload_after_sec),
        )))
    }
}

/// モデルの作り直しが要る変更か（読み込みに関わる項目だけを比べる）
fn needs_rebuild(old: &RerankSection, new: &RerankSection) -> bool {
    old.enabled != new.enabled
        || old.model_path != new.model_path
        || old.prompt_format != new.prompt_format
        || old.gpu_layers != new.gpu_layers
        || old.unload_after_sec != new.unload_after_sec
}

impl ConfiguredReranker {
    /// 設定 `section` に従う再ランク器を作る（モデルは最初の採点で読み込む）
    pub fn new(section: &RerankSection) -> Self {
        Self {
            state: RwLock::new(State::new(section)),
        }
    }

    /// 設定の再読み込み。モデル関連の項目が変わったときだけ再構築する（旧モデルは解放される）
    pub fn update(&self, section: &RerankSection) {
        let mut state = self
            .state
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if needs_rebuild(&state.section, section) {
            *state = State::new(section);
        } else {
            // weight / max_candidates はパイプライン側（Tunables）の値なので、モデルは触らない
            state.section = section.clone();
        }
    }
}

impl CandidateReranker for ConfiguredReranker {
    #[cfg(feature = "llama")]
    fn score_candidates(&self, req: &RerankRequest) -> Result<Vec<f32>, InferError> {
        let llama = self
            .state
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .llama
            .clone();
        match llama {
            Some(l) => l.score_candidates(req),
            None => Err(InferError::Unsupported("rerank".to_string())),
        }
    }

    #[cfg(not(feature = "llama"))]
    fn score_candidates(&self, _req: &RerankRequest) -> Result<Vec<f32>, InferError> {
        Err(InferError::Unsupported("rerank".to_string()))
    }

    #[cfg(feature = "llama")]
    fn is_ready(&self) -> bool {
        self.state
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .llama
            .as_ref()
            .is_some_and(|l| l.is_ready())
    }

    #[cfg(not(feature = "llama"))]
    fn is_ready(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_section_is_not_ready() {
        let r = ConfiguredReranker::new(&RerankSection::default());
        assert!(!r.is_ready());
        assert!(r.score_candidates(&RerankRequest::default()).is_err());
    }

    #[test]
    fn missing_model_file_is_not_ready_and_update_is_idempotent() {
        let section = RerankSection {
            enabled: true,
            model_path: "/nonexistent/nagi-rerank.gguf".into(),
            ..RerankSection::default()
        };
        let r = ConfiguredReranker::new(&section);
        assert!(!r.is_ready());
        r.update(&section);
        r.update(&RerankSection::default());
        assert!(!r.is_ready());
    }

    #[test]
    fn only_load_related_fields_trigger_rebuild() {
        let base = RerankSection::default();
        let with = |f: fn(&mut RerankSection)| {
            let mut s = base.clone();
            f(&mut s);
            s
        };
        assert!(!needs_rebuild(&base, &with(|s| s.weight = 3.0)));
        assert!(!needs_rebuild(&base, &with(|s| s.max_candidates = 4)));
        assert!(needs_rebuild(&base, &with(|s| s.enabled = true)));
        assert!(needs_rebuild(&base, &with(|s| s.model_path = "m".into())));
        assert!(needs_rebuild(&base, &with(|s| s.gpu_layers = 1)));
        assert!(needs_rebuild(&base, &with(|s| s.unload_after_sec = 1)));
        assert!(needs_rebuild(
            &base,
            &with(|s| s.prompt_format = nagi_config::RerankPromptFormat::Zenz)
        ));
        // 重みだけの更新でも、保持する設定は新しい値になる
        let r = ConfiguredReranker::new(&base);
        r.update(&with(|s| s.weight = 3.0));
        assert_eq!(r.state.read().unwrap().section.weight, 3.0);
    }

    #[test]
    fn expand_home_handles_tilde_forms() {
        assert_eq!(expand_home("/abs/m.gguf"), PathBuf::from("/abs/m.gguf"));
        assert_eq!(expand_home("rel/m.gguf"), PathBuf::from("rel/m.gguf"));
        if let Some(home) = std::env::var_os("HOME") {
            assert_eq!(expand_home("~/m.gguf"), PathBuf::from(&home).join("m.gguf"));
            assert_eq!(expand_home("~"), PathBuf::from(home).join(""));
        }
    }
}
