//! スタイル変換（`Action::StyleAction`）の状態遷移（設計書 §4.3・§4.12）。
//!
//! 実行中は `Session::style_run` が `Some` で、`StateKind::StyleAction` として見える。`Session::state`
//! 自体は実行前の Composing / Converting のまま動かさない（推論はエンジンの外で走り、結果が来るまで
//! プリエディットは元のまま）。そのためキャンセル・失敗・古い結果の破棄は `style_run` を捨てるだけで
//! 元のセグメント列へ完全に戻り、入力を失わない。
//!
//! - 対象範囲: `RangeSelecting`（複数文節選択中）は選択範囲。`Composing` と単一注目の `Converting` は
//!   未確定の全文（§4.12「範囲テキスト（または確定直前の全文）」）。
//! - 未確定のローマ字（`k` だけなど）が残っている間は始めない（キーは消費するだけ）。
//! - 実行中のキー: `Cancel`（Esc）は実行を取り消す。それ以外はキーを消費して無視する
//!   （実行中に入力が変わると結果の置換先がずれるため。入力は失われない）。
//! - 成功: 対象範囲を `SegmentKind::Styled` の 1 文節（`reading` は空、`original` に元の文節列）へ
//!   置き換えて `Converting` にする。`Styled` に注目して Backspace / Esc で `original` へ戻せる（Undo）。

use super::*;
use crate::style::{CancelToken, StyleApplyOutcome, StyleRequest};
use std::ops::Range;

/// 実行中のスタイル変換
#[derive(Debug)]
pub(super) struct StyleRun {
    /// 結果の照合用（セッションごとに増える）
    revision: u64,
    /// 実行前の全セグメント（Composing ではプリエディットの文節列）
    segments: Vec<Segment>,
    /// `segments` のうち変換対象の範囲
    range: Range<usize>,
    /// Composing から始めたか
    from_composing: bool,
    /// 取り消し信号。実行が捨てられる（Esc・リセット・フォーカス喪失・完了）と立つ
    cancel: CancelToken,
}

impl Drop for StyleRun {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

impl Engine {
    /// 積まれたスタイル変換の要求を 1 件取り出す（呼び出し側がバックグラウンドで実行する）
    pub fn take_style_request(&mut self) -> Option<StyleRequest> {
        self.sessions
            .values_mut()
            .find_map(|s| s.style_request.take())
    }

    /// `apply_style_result`: スタイル変換の結果を反映する。実行が取り消された・古い（`revision` が
    /// 一致しない）結果は無視して `None`。失敗（`Err`）・空の結果は元のまま、通知文言を返す
    pub fn apply_style_result(
        &mut self,
        session_id: &str,
        revision: u64,
        result: Result<String, String>,
    ) -> Option<StyleApplyOutcome> {
        let current = self.sessions.get(session_id)?.style_run.as_ref()?;
        if current.revision != revision {
            return None;
        }
        let mut sess = self.take_session(session_id);
        let run = sess.style_run.take()?;
        let styled = match result {
            Ok(text) if text.trim().is_empty() => Err("スタイル変換の結果が空でした".to_string()),
            other => other.map(|t| t.trim().to_string()),
        };
        let error = match styled {
            Ok(text) if self.style_run_matches(&sess, &run) => {
                Self::install_styled(&mut sess, run, text);
                None
            }
            Ok(_) => Some("入力が変わったため、スタイル変換を取り消しました".to_string()),
            Err(message) => Some(message),
        };
        let result = self.finish(&mut sess, true, String::new());
        self.sessions.insert(session_id.to_string(), sess);
        Some(StyleApplyOutcome { result, error })
    }

    /// 実行中に状態が変わっていないか（キーは無視するので、通常は常に真。防御的な確認）
    fn style_run_matches(&self, sess: &Session, run: &StyleRun) -> bool {
        match &sess.state {
            State::Composing => run.from_composing,
            State::Converting(conv) => {
                !run.from_composing && conv.segments.len() == run.segments.len()
            }
            State::Direct => false,
        }
    }

    /// 対象範囲を `Styled` の 1 文節に置き換えて、その文節に注目した変換中にする
    fn install_styled(sess: &mut Session, mut run: StyleRun, text: String) {
        let mut segments = std::mem::take(&mut run.segments);
        let range = run.range.clone();
        let start = range.start;
        let original: Vec<Segment> = segments.drain(range).collect();
        let mut styled = Segment::plain(&text, SegmentKind::Styled, start as u32);
        styled.reading = String::new();
        styled.original = Some(original);
        segments.insert(start, styled);
        sess.origins.clear();
        sess.live_conversion = None;
        sess.state = State::Converting(Conv {
            segments,
            focus: start,
            visible: false,
            range_anchor: None,
            sentence_alternatives: None,
        });
    }

    /// 実行中のスタイル変換を取り消す。すでに `take_style_request` で取り出されて走っている
    /// ジョブだった場合は `style_cancelled` を立て、`take_style_cancellations` で通知へ繋げる
    pub(super) fn cancel_style_run(sess: &mut Session) {
        let pending_was_taken = sess.style_request.take().is_none();
        if sess.style_run.take().is_some() && pending_was_taken {
            sess.style_cancelled = true;
        }
    }

    /// 取り消された進行中スタイル変換の件数を取り出す（サーバーが `style_done` 通知を送るために使う）
    pub fn take_style_cancellations(&mut self) -> usize {
        let mut count = std::mem::take(&mut self.style_cancellations);
        for s in self.sessions.values_mut() {
            if std::mem::take(&mut s.style_cancelled) {
                count += 1;
            }
        }
        count
    }

    /// `Action::StyleAction(id)`。キーを消費したか（Direct は消費しない）を返す
    pub(super) fn start_style(&self, sess: &mut Session, style_id: String) -> bool {
        let (segments, range, from_composing) = match &mut sess.state {
            State::Direct => return false,
            State::Composing => {
                // 未確定のローマ字が残っていると、結果の置換で入力を失う
                if sess.composer.has_pending() {
                    return true;
                }
                let segments = self.build_preedit(sess).segments;
                let range = 0..segments.len();
                (segments, range, true)
            }
            State::Converting(conv) => {
                self.ensure_segmented(conv);
                let range = Self::selection_range(conv).unwrap_or(0..conv.segments.len());
                (conv.segments.clone(), range, false)
            }
        };
        let text: String = segments[range.clone()]
            .iter()
            .map(|s| s.surface.as_str())
            .collect();
        if text.is_empty() {
            return true;
        }
        sess.style_seq += 1;
        let cancel = CancelToken::default();
        sess.style_run = Some(StyleRun {
            revision: sess.style_seq,
            segments,
            range,
            from_composing,
            cancel: cancel.clone(),
        });
        sess.style_request = Some(StyleRequest {
            session_id: sess.id.clone(),
            revision: sess.style_seq,
            style_id,
            text,
            persona: self.config.persona.clone(),
            secure_input: sess.effective_secure_input(),
            cancel,
        });
        true
    }

    /// 実行中のキー: `Cancel` は実行を取り消し、それ以外は消費して無視する
    pub(super) fn style_busy_key(sess: &mut Session, action: Option<&Action>) {
        if matches!(action, Some(Action::Cancel)) {
            Self::cancel_style_run(sess);
        }
    }

    /// `Styled` に注目して Backspace / Esc: 元のセグメント列へ戻す（Undo）。戻したら `true`
    pub(super) fn undo_styled(sess: &mut Session) -> bool {
        let State::Converting(conv) = &mut sess.state else {
            return false;
        };
        let f = conv.focus;
        if conv.segments[f].kind != SegmentKind::Styled {
            return false;
        }
        let Some(original) = conv.segments[f].original.take() else {
            return false;
        };
        let end = f + original.len();
        conv.segments.splice(f..=f, original);
        conv.focus = f.min(end.saturating_sub(1));
        conv.range_anchor = None;
        conv.sentence_alternatives = None;
        true
    }

    /// Styled を元の文節列に展開する（変換の取り消しでひらがなへ戻すとき、Styled の文字を失わない）
    pub(super) fn expand_styled(segments: &[Segment]) -> Vec<Segment> {
        segments
            .iter()
            .flat_map(|s| match (&s.kind, &s.original) {
                (SegmentKind::Styled, Some(orig)) => Self::expand_styled(orig),
                _ => vec![s.clone()],
            })
            .collect()
    }
}
