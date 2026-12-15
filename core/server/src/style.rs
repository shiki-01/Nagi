//! スタイル変換のバックエンド（設定 `[style]` に従う [`StyleBackend`]）。
//!
//! 指示文の展開は `nagi_infer::style`、推論は feature `llama` の `LlamaStyleBackend`。
//! 入力内容（`StyleRequest::text`）はログにもエラー文言にも出さない。

use nagi_config::{StyleActionDef, StyleSection};
use nagi_engine::{StyleBackend, StyleRequest};
use std::path::PathBuf;
use std::sync::RwLock;

/// 設定から作るスタイル変換バックエンド。設定の再読み込みで [`Self::update`] する
pub struct ConfiguredStyleBackend {
    section: RwLock<StyleSection>,
    #[cfg(feature = "llama")]
    llama: RwLock<std::sync::Arc<nagi_infer::style::LlamaStyleBackend>>,
}

impl ConfiguredStyleBackend {
    /// 設定 `section` に従うバックエンドを作る（モデルは最初の変換で読み込む）
    pub fn new(section: &StyleSection) -> Self {
        Self {
            section: RwLock::new(section.clone()),
            #[cfg(feature = "llama")]
            llama: RwLock::new(Self::make_llama(section)),
        }
    }

    #[cfg(feature = "llama")]
    fn make_llama(section: &StyleSection) -> std::sync::Arc<nagi_infer::style::LlamaStyleBackend> {
        std::sync::Arc::new(nagi_infer::style::LlamaStyleBackend::new(
            section.max_tokens,
            std::time::Duration::from_secs(section.unload_after_sec),
            section.gpu_layers,
        ))
    }

    /// 設定の再読み込み。生成の設定（最大トークン数・解放までの秒数・GPU オフロード層数）が変わったら、読み込み済みの
    /// モデルは解放して作り直す
    pub fn update(&self, section: &StyleSection) {
        #[cfg(feature = "llama")]
        {
            let old = self.read_section();
            if old.max_tokens != section.max_tokens
                || old.unload_after_sec != section.unload_after_sec
                || old.gpu_layers != section.gpu_layers
            {
                *self
                    .llama
                    .write()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = Self::make_llama(section);
            }
        }
        *self
            .section
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = section.clone();
    }

    fn read_section(&self) -> StyleSection {
        self.section
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// アクションの定義と、使うモデルのパス（未設定なら `None`）
    fn resolve(&self, style_id: &str) -> Option<(StyleActionDef, Option<PathBuf>)> {
        let section = self.read_section();
        let def = section.actions.iter().find(|a| a.id == style_id)?.clone();
        let path = match def.model.as_deref() {
            None | Some("style") => section.model_path.clone(),
            Some(other) => Some(other.to_string()),
        }
        .filter(|p| !p.trim().is_empty())
        .map(PathBuf::from);
        Some((def, path))
    }
}

impl StyleBackend for ConfiguredStyleBackend {
    fn style_ids(&self) -> Vec<String> {
        self.read_section()
            .actions
            .into_iter()
            .map(|a| a.id)
            .collect()
    }

    fn is_available(&self, style_id: &str) -> bool {
        cfg!(feature = "llama")
            && self
                .resolve(style_id)
                .and_then(|(_, path)| path)
                .is_some_and(|p| p.is_file())
    }

    fn transform(&self, req: &StyleRequest) -> Result<String, String> {
        let Some((def, path)) = self.resolve(&req.style_id) else {
            return Err(format!(
                "スタイル変換 '{}' は定義されていません",
                req.style_id
            ));
        };
        let Some(path) = path else {
            return Err(
                "スタイル変換のモデルが設定されていません（[style] model_path）".to_string(),
            );
        };
        #[cfg(feature = "llama")]
        {
            let prompt =
                nagi_infer::style::render_prompt(&def.prompt, &req.text, req.persona.as_deref());
            let llama = self
                .llama
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone();
            llama
                .generate(&path, &prompt, &req.text, Some(&req.cancel.flag()))
                .map_err(|e| match e {
                    nagi_infer::InferError::Cancelled => "スタイル変換を取り消しました".to_string(),
                    e => format!("スタイル変換に失敗しました（{e}）"),
                })
        }
        #[cfg(not(feature = "llama"))]
        {
            let _ = (def, path);
            Err("このビルドは LLM 推論に対応していません（feature llama）".to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn section(model: Option<&str>) -> StyleSection {
        StyleSection {
            model_path: model.map(String::from),
            actions: vec![StyleActionDef {
                id: "formalize".into(),
                name: "敬語化".into(),
                prompt: "{text}".into(),
                ..StyleActionDef::default()
            }],
            ..StyleSection::default()
        }
    }

    fn req(id: &str) -> StyleRequest {
        StyleRequest {
            session_id: "s".into(),
            revision: 1,
            style_id: id.into(),
            text: "機密".into(),
            persona: None,
            secure_input: true,
            cancel: Default::default(),
        }
    }

    #[test]
    fn unavailable_without_model_and_errors_do_not_leak_text() {
        let b = ConfiguredStyleBackend::new(&section(None));
        assert_eq!(b.style_ids(), ["formalize"]);
        assert!(!b.is_available("formalize"));
        let e = b.transform(&req("formalize")).unwrap_err();
        assert!(e.contains("model_path") && !e.contains("機密"), "{e}");
        assert!(
            b.transform(&req("nope"))
                .unwrap_err()
                .contains("定義されていません")
        );
    }

    #[test]
    fn missing_model_file_is_unavailable() {
        let b = ConfiguredStyleBackend::new(&section(Some("/nonexistent/m.gguf")));
        assert!(!b.is_available("formalize"));
        b.update(&StyleSection::default());
        assert!(b.style_ids().is_empty());
    }

    #[test]
    fn update_applies_gpu_layers() {
        let mut sec = section(None);
        let b = ConfiguredStyleBackend::new(&sec);
        sec.gpu_layers = 99;
        b.update(&sec);
        assert_eq!(b.read_section().gpu_layers, 99);
        #[cfg(feature = "llama")]
        {
            let llama = b.llama.read().unwrap().clone();
            assert_eq!(llama.gpu_layers(), 99);
            // 変わらない更新では作り直さない
            b.update(&sec);
            assert!(std::sync::Arc::ptr_eq(&llama, &b.llama.read().unwrap()));
        }
    }
}
