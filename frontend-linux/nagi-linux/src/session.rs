//! エンジン再起動後の復元用に、セッションごとの最新プリエディットを保持する。
//! （`frontend-windows` の `SessionStore` と同じ規約。reading が真実で、カーソルは reading 側の
//! Unicode スカラー数へ換算して `restore_session` に渡す。）

use std::collections::HashMap;

use nagi_protocol::{PreeditView, RestoreSegment, RestoreSessionParams};

fn scalar_count_in_prefix(s: &str, utf16_offset: u32) -> usize {
    let limit = utf16_offset as usize;
    let mut units = 0;
    let mut count = 0;
    for c in s.chars() {
        let w = c.len_utf16();
        if units + w > limit {
            break;
        }
        units += w;
        count += 1;
    }
    count
}

/// プリエディットから `restore_session` のパラメータを作る
pub fn make_restore_params(
    session_id: &str,
    preedit: &PreeditView,
    converting: bool,
) -> RestoreSessionParams {
    let segments = preedit
        .segments
        .iter()
        .map(|s| RestoreSegment {
            reading: s.reading.clone(),
            surface: s.surface.clone(),
            kind: s.kind,
        })
        .collect();
    let mut scalars = 0usize;
    for seg in &preedit.segments {
        let reading_count = seg.reading.chars().count();
        if preedit.cursor >= seg.range.end {
            scalars += reading_count;
        } else if preedit.cursor > seg.range.start {
            let inner = preedit.cursor - seg.range.start;
            scalars += scalar_count_in_prefix(&seg.surface, inner).min(reading_count);
            break;
        } else {
            break;
        }
    }
    RestoreSessionParams {
        session_id: session_id.to_string(),
        segments,
        cursor: u32::try_from(scalars).unwrap_or(u32::MAX),
        focus: preedit.focus,
        converting,
    }
}

#[derive(Debug, Default)]
pub struct SessionStore {
    preedits: HashMap<String, PreeditView>,
}

impl SessionStore {
    /// 最新のプリエディットを記録する。空・`None` なら削除
    pub fn update(&mut self, session_id: &str, preedit: Option<&PreeditView>) {
        match preedit {
            Some(p) if !p.text.is_empty() => {
                self.preedits.insert(session_id.to_string(), p.clone());
            }
            _ => {
                self.preedits.remove(session_id);
            }
        }
    }

    pub fn preedit(&self, session_id: &str) -> Option<&PreeditView> {
        self.preedits.get(session_id)
    }

    /// 復元対象（セグメントを持つもの。保留ローマ字のみは対象外）を session_id 順で返す
    pub fn restore_params(&self) -> Vec<RestoreSessionParams> {
        let mut out: Vec<_> = self
            .preedits
            .iter()
            .filter(|(_, p)| !p.segments.is_empty())
            .map(|(id, p)| make_restore_params(id, p, p.focus.is_some()))
            .collect();
        out.sort_by(|a, b| a.session_id.cmp(&b.session_id));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nagi_protocol::{RangeU16, SegmentKind, SegmentView};

    pub(crate) fn seg(surface: &str, reading: &str, start: u32) -> SegmentView {
        let len = surface.encode_utf16().count() as u32;
        SegmentView {
            surface: surface.into(),
            reading: reading.into(),
            kind: SegmentKind::Japanese,
            range: RangeU16::new(start, start + len),
        }
    }

    pub(crate) fn preedit(segs: Vec<SegmentView>, cursor: u32, focus: Option<u32>) -> PreeditView {
        let text: String = segs.iter().map(|s| s.surface.as_str()).collect();
        PreeditView {
            text,
            segments: segs,
            cursor,
            focus,
            ..Default::default()
        }
    }

    #[test]
    fn update_and_delete() {
        let mut store = SessionStore::default();
        let p = preedit(vec![seg("かな", "かな", 0)], 2, None);
        store.update("a", Some(&p));
        assert_eq!(store.preedit("a"), Some(&p));
        store.update("a", Some(&PreeditView::default()));
        assert_eq!(store.preedit("a"), None);
        store.update("a", Some(&p));
        store.update("a", None);
        assert_eq!(store.preedit("a"), None);
    }

    #[test]
    fn restore_params_skip_pending_only_and_sort() {
        let mut store = SessionStore::default();
        store.update("b", Some(&preedit(vec![seg("い", "い", 0)], 1, None)));
        store.update("a", Some(&preedit(vec![seg("あ", "あ", 0)], 1, Some(0))));
        store.update(
            "c",
            Some(&PreeditView {
                text: "k".into(),
                ..Default::default()
            }),
        );
        let params = store.restore_params();
        let ids: Vec<_> = params.iter().map(|p| p.session_id.as_str()).collect();
        assert_eq!(ids, ["a", "b"]);
        assert!(params[0].converting);
        assert!(!params[1].converting);
    }

    #[test]
    fn cursor_is_converted_to_reading_scalars() {
        // 「今日」(きょう) の途中・末尾・次の文節の頭
        let p = preedit(
            vec![seg("今日", "きょう", 0), seg("は", "は", 2)],
            2,
            Some(0),
        );
        // 今日(2 単位) の直後 → きょう(3) 分
        assert_eq!(make_restore_params("s", &p, true).cursor, 3);
        let p = preedit(vec![seg("今日", "きょう", 0)], 1, None);
        assert_eq!(make_restore_params("s", &p, false).cursor, 1);
    }
}
