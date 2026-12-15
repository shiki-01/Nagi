//! プリエディットの描画用変換。プロトコルの文字位置は UTF-16 コード単位だが、
//! Fcitx5 / IBus のプリエディットは UTF-8 バイト位置なのでここで換算する。

use nagi_protocol::PreeditView;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SpanStyle {
    /// 通常の未確定文字列（下線）
    Normal,
    /// 変換中の注目文節（強調）
    Focus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Span {
    /// UTF-8 バイト位置 `[start, end)`
    pub start: usize,
    pub end: usize,
    pub style: SpanStyle,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PreeditOut {
    pub text: String,
    /// カーソルの UTF-8 バイト位置
    pub cursor: usize,
    pub spans: Vec<Span>,
}

/// UTF-16 位置 → UTF-8 バイト位置（サロゲートペアの途中は直前の文字境界へ丸める）
pub fn utf16_to_byte(text: &str, utf16: u32) -> usize {
    let limit = utf16 as usize;
    let mut units = 0;
    for (byte, c) in text.char_indices() {
        if units + c.len_utf16() > limit {
            return byte;
        }
        units += c.len_utf16();
    }
    text.len()
}

/// Unicode スカラー位置（Fcitx5 の文字単位）→ UTF-16 コード単位
pub fn scalar_to_utf16(text: &str, scalar: u32) -> u32 {
    let units: usize = text
        .chars()
        .take(scalar as usize)
        .map(char::len_utf16)
        .sum();
    u32::try_from(units).unwrap_or(u32::MAX)
}

pub fn preedit_out(p: &PreeditView) -> PreeditOut {
    let spans = if p.segments.is_empty() {
        vec![Span {
            start: 0,
            end: p.text.len(),
            style: SpanStyle::Normal,
        }]
    } else {
        p.segments
            .iter()
            .enumerate()
            .map(|(i, s)| Span {
                start: utf16_to_byte(&p.text, s.range.start),
                end: utf16_to_byte(&p.text, s.range.end),
                style: if p.focus == Some(i as u32) {
                    SpanStyle::Focus
                } else {
                    SpanStyle::Normal
                },
            })
            .filter(|s| s.start < s.end)
            .collect()
    };
    PreeditOut {
        text: p.text.clone(),
        cursor: utf16_to_byte(&p.text, p.cursor),
        spans,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nagi_protocol::{RangeU16, SegmentKind, SegmentView};

    fn seg(surface: &str, start: u32) -> SegmentView {
        SegmentView {
            surface: surface.into(),
            reading: surface.into(),
            kind: SegmentKind::Japanese,
            range: RangeU16::new(start, start + surface.encode_utf16().count() as u32),
        }
    }

    #[test]
    fn utf16_offsets_become_byte_offsets() {
        assert_eq!(utf16_to_byte("aあ😀b", 0), 0);
        assert_eq!(utf16_to_byte("aあ😀b", 2), 4);
        assert_eq!(utf16_to_byte("aあ😀b", 3), 4); // サロゲートペアの途中
        assert_eq!(utf16_to_byte("aあ😀b", 4), 8);
        assert_eq!(utf16_to_byte("aあ😀b", 99), 9);
    }

    #[test]
    fn scalar_positions_become_utf16_units() {
        assert_eq!(scalar_to_utf16("a😀あ", 0), 0);
        assert_eq!(scalar_to_utf16("a😀あ", 2), 3);
        assert_eq!(scalar_to_utf16("a😀あ", 99), 4);
    }

    #[test]
    fn focus_segment_is_highlighted_with_byte_spans() {
        let p = PreeditView {
            text: "今日は".into(),
            segments: vec![seg("今日", 0), seg("は", 2)],
            cursor: 2,
            focus: Some(1),
            ..Default::default()
        };
        let o = preedit_out(&p);
        assert_eq!(o.cursor, 6);
        assert_eq!(
            o.spans,
            vec![
                Span {
                    start: 0,
                    end: 6,
                    style: SpanStyle::Normal
                },
                Span {
                    start: 6,
                    end: 9,
                    style: SpanStyle::Focus
                },
            ]
        );
    }

    #[test]
    fn pending_only_preedit_is_one_normal_span() {
        let p = PreeditView {
            text: "k".into(),
            cursor: 1,
            ..Default::default()
        };
        let o = preedit_out(&p);
        assert_eq!(o.spans.len(), 1);
        assert_eq!((o.cursor, o.spans[0].end), (1, 1));
    }
}
