//! C++ アドオン（Fcitx5）⇔ `nagi-linux-bridge` の改行区切り JSON。
//!
//! 要求は `{"id":N,"cmd":"..."...}`、応答は `{"event":"result","id":N,...}`。
//! 非同期通知は `id` を持たない `event`（`preedit` / `candidates` / `retro_review` / `notify` / `status`）。

use nagi_protocol::methods::{NotifyLevel, RetroReviewCandidate};
use nagi_protocol::{InputMode, TouchAction};
use serde::{Deserialize, Serialize};

use crate::paging::Page;
use crate::view::PreeditOut;

#[derive(Debug, Deserialize)]
pub struct Request {
    pub id: u64,
    #[serde(flatten)]
    pub cmd: Command,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Command {
    FocusIn {
        session: String,
    },
    FocusOut {
        session: String,
    },
    Reset {
        session: String,
    },
    SetContext {
        session: String,
        #[serde(default)]
        text: Option<String>,
        /// `text` 内のカーソル位置（Unicode スカラー単位。Fcitx5 の `SurroundingText::cursor`）
        #[serde(default)]
        cursor: Option<u32>,
        #[serde(default)]
        app_id: Option<String>,
        #[serde(default)]
        secure_input: Option<bool>,
    },
    Key {
        session: String,
        keysym: u32,
        #[serde(default)]
        keycode: u32,
        /// 修飾キー状態（`keys::state`）
        #[serde(default)]
        state: u32,
        #[serde(default)]
        release: bool,
    },
    SelectCandidate {
        session: String,
        /// 全体インデックス（`candidates` イベントの `base` + ページ内位置）
        index: u32,
    },
    Action {
        session: String,
        action: TouchAction,
    },
    AcceptRetroReview {
        session: String,
        index: u32,
    },
    Shutdown,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    /// 要求への応答（描画差分）
    Result {
        id: u64,
        session: String,
        consumed: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        commit: Option<String>,
        /// ホストのテキストから直前に削除する長さ（確定取消・遡及修正。UTF-16 単位）
        #[serde(skip_serializing_if = "Option::is_none")]
        delete_before: Option<u32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        preedit: Option<PreeditOut>,
        #[serde(skip_serializing_if = "Option::is_none")]
        candidates: Option<Page>,
        #[serde(skip_serializing_if = "Option::is_none")]
        mode: Option<InputMode>,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        reconvert_selection: bool,
    },
    /// ライブ変換などの非同期プリエディット更新
    Preedit {
        session: String,
        preedit: PreeditOut,
    },
    Candidates {
        session: String,
        candidates: Page,
    },
    RetroReview {
        session: String,
        original_surface: String,
        replace_len_utf16: u32,
        candidates: Vec<RetroReviewCandidateOut>,
    },
    /// `style_pending` / `style_done` / `style_error` / 更新通知など
    Notify {
        level: NotifyLevel,
        #[serde(skip_serializing_if = "Option::is_none")]
        code: Option<String>,
        message: String,
    },
    /// エンジンとの接続状態
    Status {
        connected: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RetroReviewCandidateOut {
    pub reading: String,
    pub surface: String,
}

impl From<RetroReviewCandidate> for RetroReviewCandidateOut {
    fn from(c: RetroReviewCandidate) -> Self {
        Self {
            reading: c.reading,
            surface: c.surface,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_key_request_with_defaults() {
        let r: Request =
            serde_json::from_str(r#"{"id":7,"cmd":"key","session":"s","keysym":97}"#).unwrap();
        assert_eq!(r.id, 7);
        assert!(matches!(
            r.cmd,
            Command::Key {
                keysym: 97,
                keycode: 0,
                state: 0,
                release: false,
                ..
            }
        ));
    }

    #[test]
    fn parses_action_and_context() {
        let r: Request = serde_json::from_str(
            r#"{"id":1,"cmd":"action","session":"s","action":{"type":"space"}}"#,
        )
        .unwrap();
        assert!(matches!(
            r.cmd,
            Command::Action {
                action: TouchAction::Space,
                ..
            }
        ));
        let r: Request = serde_json::from_str(
            r#"{"id":2,"cmd":"set_context","session":"s","secure_input":true}"#,
        )
        .unwrap();
        assert!(matches!(
            r.cmd,
            Command::SetContext {
                secure_input: Some(true),
                text: None,
                ..
            }
        ));
    }

    #[test]
    fn rejects_unknown_command() {
        assert!(serde_json::from_str::<Request>(r#"{"id":1,"cmd":"nope"}"#).is_err());
    }

    #[test]
    fn result_event_omits_empty_fields() {
        let e = Event::Result {
            id: 3,
            session: "s".into(),
            consumed: false,
            commit: None,
            delete_before: None,
            preedit: None,
            candidates: None,
            mode: None,
            reconvert_selection: false,
        };
        assert_eq!(
            serde_json::to_string(&e).unwrap(),
            r#"{"event":"result","id":3,"session":"s","consumed":false}"#
        );
    }
}
