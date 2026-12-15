//! スタイル変換（範囲 × LLM アクション。設計書 §4.9・§4.12）の、エンジンとバックエンドの境界。
//!
//! エンジンは `Action::StyleAction(id)` を受けると [`StyleRequest`] を積み（[`crate::Engine::take_style_request`]）、
//! 呼び出し側（サーバー）が [`StyleBackend::transform`] をバックグラウンドで実行して、結果を
//! [`crate::Engine::apply_style_result`] へ返す。推論はエンジンの外にあるので、キー入力は待たされない。

/// スタイル変換の取り消し信号。エンジンは、その実行が取り消された・捨てられたとき
/// （Esc・リセット・フォーカス喪失・入力の変化・完了）に立てる。バックエンドは推論の途中で
/// [`CancelToken::is_cancelled`] を確認して打ち切ってよい
#[derive(Debug, Clone, Default)]
pub struct CancelToken(std::sync::Arc<std::sync::atomic::AtomicBool>);

impl CancelToken {
    /// 取り消し済みか
    pub fn is_cancelled(&self) -> bool {
        self.0.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// 取り消す
    pub fn cancel(&self) {
        self.0.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    /// 内部のフラグ（推論層の取り消し信号として渡す）
    pub fn flag(&self) -> std::sync::Arc<std::sync::atomic::AtomicBool> {
        self.0.clone()
    }
}

impl PartialEq for CancelToken {
    fn eq(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for CancelToken {}

/// スタイル変換 1 回の要求（エンジンが作り、バックエンドが [`StyleBackend::transform`] で処理する）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StyleRequest {
    /// 要求元のセッション
    pub session_id: String,
    /// 結果を `apply_style_result` へ返すときの照合用。セッションごとの実行ごとに増える
    pub revision: u64,
    /// `[[style.actions]]` の `id`
    pub style_id: String,
    /// 変換対象のテキスト（表記の連結）
    pub text: String,
    /// `{persona}` に展開する人物像（`profile.persona`）
    pub persona: Option<String>,
    /// secure input / 手動シークレット中か（バックエンドはログ・キャッシュに入力内容を残さない）
    pub secure_input: bool,
    /// 取り消し信号（実行が取り消されたら立つ）
    pub cancel: CancelToken,
}

/// スタイル変換のバックエンド（LLM。テストではモックに差し替える）
pub trait StyleBackend: Send + Sync + std::panic::RefUnwindSafe {
    /// 定義済みのスタイルアクションの `id`（モデルの有無は問わない）
    fn style_ids(&self) -> Vec<String>;
    /// `style_id` がいま実行できるか（定義があり、モデルが置かれている）
    fn is_available(&self, style_id: &str) -> bool;
    /// テキストを変換する。失敗の文言は利用者向けの通知にそのまま出る（入力内容を含めない）
    ///
    /// `req.cancel` が立ったら、できるだけ早く打ち切って `Err` を返してよい（結果はエンジンが
    /// 捨てるので、文言は使われない）
    fn transform(&self, req: &StyleRequest) -> Result<String, String>;
}

/// `apply_style_result` の結果
#[derive(Debug)]
pub struct StyleApplyOutcome {
    /// プリエディットの差分（`update_preedit` として届ける）
    pub result: nagi_protocol::methods::ProcessKeyResult,
    /// 失敗したときの通知文言（元のテキストへ戻してある）
    pub error: Option<String>,
}
