//! エンジンの応答（描画差分）を TSF の編集操作に変換する、OS 非依存の部分。
//!
//! ロジックは持たず変換のみ（CLAUDE.md の分離の原則）。何を確定・表示するかはエンジンが決め、
//! ここは「応答のどのフィールドをどの順で TSF に反映するか」だけを表す。
//! COM を触る側（`edit` モジュール）はこの [`EditPlan`] を実行するだけにして、Linux でもテストできるようにする。

use std::sync::atomic::{AtomicU8, Ordering};

use nagi_protocol::{PreeditView, ProcessKeyResult};
use nagi_windows::preedit_style::{self, AttrRun, UnderlineKind};

/// 通常の文節（ライブ変換・予測を含む）の下線の種類（設定 `windows.preedit_underline`）。
/// プロセス全体で 1 つ（設定の読み直しで更新する。`plan_from_*` の呼び出し元を増やさないため）
static NORMAL_UNDERLINE: AtomicU8 = AtomicU8::new(0);

/// 下線の種類を設定する。次の `plan_from_*` から効く
pub fn set_normal_underline(kind: UnderlineKind) {
    let v = match kind {
        UnderlineKind::Solid => 0,
        UnderlineKind::Dot => 1,
        UnderlineKind::Dash => 2,
    };
    NORMAL_UNDERLINE.store(v, Ordering::Relaxed);
}

fn normal_underline() -> UnderlineKind {
    match NORMAL_UNDERLINE.load(Ordering::Relaxed) {
        1 => UnderlineKind::Dot,
        2 => UnderlineKind::Dash,
        _ => UnderlineKind::Solid,
    }
}

/// 表示中の preedit の更新
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreeditUpdate {
    /// 変化なし（応答に `preedit` が無い）
    Keep,
    /// 空にして変換を終える
    Clear,
    /// この内容に置き換える
    Set {
        /// 表示文字列全体（保留ローマ字を含む）
        text: String,
        /// text 上のカーソル位置（UTF-16 コード単位。text の長さに丸め済み）
        cursor: u32,
        /// 表示属性の描画計画（全文を覆う UTF-16 の区間列。下線の種類・太さ）
        attrs: Vec<AttrRun>,
    },
}

/// 1 回の応答で TSF に行う編集。適用順は「直前の確定の削除 → 確定 → preedit の更新」
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditPlan {
    /// ホストアプリのテキストから削除する直前の確定文字列の長さ（UTF-16）。確定取消
    pub delete_before: Option<u32>,
    /// 確定する文字列。現在の composition があればそれを確定文字列に置き換えて終了する
    pub commit: Option<String>,
    /// preedit の更新
    pub preedit: PreeditUpdate,
}

impl EditPlan {
    /// 何も反映しなくてよいか
    pub fn is_empty(&self) -> bool {
        self.delete_before.is_none()
            && self.commit.as_deref().is_none_or(str::is_empty)
            && self.preedit == PreeditUpdate::Keep
    }
}

/// 文字列の UTF-16 コード単位列
pub fn to_utf16(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

/// 応答から編集計画を作る。`candidates` / `mode` / `reconvert_selection` はここでは扱わない
/// （候補ウィンドウ・言語バー・再変換は `candidate_window` / `langbar` / `ITfFnReconversion` の実装が受け持つ）
pub fn plan_from_result(result: &ProcessKeyResult) -> EditPlan {
    EditPlan {
        delete_before: result.delete_before.filter(|n| *n > 0),
        commit: result.commit.clone().filter(|c| !c.is_empty()),
        preedit: preedit_update(result.preedit.as_ref()),
    }
}

/// 非同期通知 `update_preedit` の preedit だけを反映する計画
pub fn plan_from_preedit(preedit: &PreeditView) -> EditPlan {
    EditPlan {
        delete_before: None,
        commit: None,
        preedit: preedit_update(Some(preedit)),
    }
}

fn preedit_update(preedit: Option<&PreeditView>) -> PreeditUpdate {
    match preedit {
        None => PreeditUpdate::Keep,
        Some(p) if p.text.is_empty() => PreeditUpdate::Clear,
        Some(p) => {
            let len = u32::try_from(p.text.encode_utf16().count()).unwrap_or(u32::MAX);
            PreeditUpdate::Set {
                text: p.text.clone(),
                cursor: p.cursor.min(len),
                attrs: preedit_style::plan_with(p, normal_underline()),
            }
        }
    }
}

/// `OnTestKeyDown` で呼んだエンジンの応答を、直後の `OnKeyDown` に引き渡すための 1 件キャッシュ。
///
/// `process_key` は状態を進めるので、同じキーで 2 回呼べない。TSF は
/// `OnTestKeyDown`（食うか）→ `OnKeyDown`（実行）の順に同じキーで呼ぶため、前者で結果を取って後者で使う。
/// 食い違う（別のキーが来た）場合、古い結果は捨てる。
#[derive(Debug)]
pub struct HandoffCache<T> {
    slot: Option<(u64, T)>,
}

impl<T> Default for HandoffCache<T> {
    fn default() -> Self {
        Self { slot: None }
    }
}

impl<T> HandoffCache<T> {
    /// 空のキャッシュ
    pub fn new() -> Self {
        Self::default()
    }

    /// キー識別子 `id` の結果を保存する（既にあれば置き換える）
    pub fn store(&mut self, id: u64, value: T) {
        self.slot = Some((id, value));
    }

    /// `id` に一致する結果を取り出す。一致しなければ古い結果は捨てて `None`
    pub fn take(&mut self, id: u64) -> Option<T> {
        match self.slot.take() {
            Some((stored, v)) if stored == id => Some(v),
            _ => None,
        }
    }

    /// 破棄する（フォーカス移動・リセット時）
    pub fn clear(&mut self) {
        self.slot = None;
    }
}

/// キー識別子。仮想キーと lParam（リピート回数・スキャンコード・フラグ）から作る
pub fn key_id(vk: u16, lparam: isize) -> u64 {
    // lParam の下位 16bit はリピート回数。OnTestKeyDown と OnKeyDown で値が異なることがある
    // （Windows CI の実測: 0x1E0001 と 0x1E0000）ため、照合に含めない。含めると結果の引き継ぎが
    // 外れ、同じキーをエンジンが 2 回評価してしまう
    // lParam は 32bit の値だけを使う。`isize as u64` は 32bit ビルドで符号拡張されるため、
    // 先に 32bit に切り詰めて 32bit / 64bit で同じ識別子になるようにする
    (u64::from(vk) << 48) ^ u64::from(lparam as u32 & 0xFFFF_0000)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nagi_protocol::{RangeU16, SegmentKind, SegmentView};
    use nagi_windows::preedit_style::MarkStyle;

    fn seg(surface: &str, start: u32) -> SegmentView {
        let end = start + surface.encode_utf16().count() as u32;
        SegmentView {
            surface: surface.into(),
            reading: surface.into(),
            kind: SegmentKind::Japanese,
            range: RangeU16::new(start, end),
        }
    }

    fn preedit(segs: Vec<SegmentView>, cursor: u32, focus: Option<u32>) -> PreeditView {
        PreeditView {
            text: segs.iter().map(|s| s.surface.as_str()).collect(),
            segments: segs,
            cursor,
            focus,
            ..Default::default()
        }
    }

    #[test]
    fn passthrough_is_empty_plan() {
        let plan = plan_from_result(&ProcessKeyResult::passthrough(1));
        assert!(plan.is_empty());
        assert_eq!(plan.preedit, PreeditUpdate::Keep);
    }

    #[test]
    fn commit_only() {
        let r = ProcessKeyResult {
            consumed: true,
            commit: Some("確定".into()),
            ..Default::default()
        };
        let plan = plan_from_result(&r);
        assert_eq!(plan.commit.as_deref(), Some("確定"));
        assert!(!plan.is_empty());
    }

    #[test]
    fn empty_commit_is_ignored() {
        let r = ProcessKeyResult {
            consumed: true,
            commit: Some(String::new()),
            ..Default::default()
        };
        assert!(plan_from_result(&r).is_empty());
    }

    #[test]
    fn empty_preedit_clears() {
        let r = ProcessKeyResult {
            consumed: true,
            preedit: Some(PreeditView::default()),
            ..Default::default()
        };
        assert_eq!(plan_from_result(&r).preedit, PreeditUpdate::Clear);
    }

    #[test]
    fn commit_and_new_preedit_in_one_response() {
        let r = ProcessKeyResult {
            consumed: true,
            commit: Some("今日".into()),
            preedit: Some(preedit(vec![seg("は", 0)], 1, None)),
            ..Default::default()
        };
        let plan = plan_from_result(&r);
        assert_eq!(plan.commit.as_deref(), Some("今日"));
        assert!(
            matches!(plan.preedit, PreeditUpdate::Set { ref text, cursor: 1, .. } if text == "は")
        );
    }

    #[test]
    fn cursor_is_clamped_to_text_length() {
        let r = ProcessKeyResult {
            consumed: true,
            preedit: Some(preedit(vec![seg("あ", 0)], 99, None)),
            ..Default::default()
        };
        let PreeditUpdate::Set { cursor, .. } = plan_from_result(&r).preedit else {
            panic!("Set expected");
        };
        assert_eq!(cursor, 1);
    }

    #[test]
    fn set_carries_attribute_plan_covering_text() {
        let mut p = preedit(vec![seg("今日", 0), seg("は", 2)], 3, Some(1));
        p.text.push('k');
        p.pending = Some(RangeU16::new(3, 4));
        let PreeditUpdate::Set { attrs, .. } = preedit_update(Some(&p)) else {
            panic!("Set expected");
        };
        let got: Vec<_> = attrs.iter().map(|a| (a.start, a.end, a.style)).collect();
        assert_eq!(
            got,
            [
                (0, 2, MarkStyle::Normal),
                (2, 3, MarkStyle::Focused),
                (3, 4, MarkStyle::Pending)
            ]
        );
    }

    #[test]
    fn async_update_plan_only_touches_preedit() {
        let plan = plan_from_preedit(&preedit(vec![seg("あ", 0)], 1, None));
        assert!(plan.commit.is_none() && plan.delete_before.is_none());
        assert!(matches!(plan.preedit, PreeditUpdate::Set { .. }));
    }

    #[test]
    fn delete_before_zero_is_ignored() {
        let r = ProcessKeyResult {
            consumed: true,
            delete_before: Some(0),
            ..Default::default()
        };
        assert!(plan_from_result(&r).is_empty());
        let r = ProcessKeyResult {
            consumed: true,
            delete_before: Some(3),
            ..Default::default()
        };
        assert_eq!(plan_from_result(&r).delete_before, Some(3));
    }

    #[test]
    fn handoff_cache_matches_by_id_and_drops_stale() {
        let mut c = HandoffCache::new();
        c.store(key_id(0x41, 0x1E0001), "a");
        assert_eq!(c.take(key_id(0x41, 0x1E0001)), Some("a"));
        assert_eq!(c.take(key_id(0x41, 0x1E0001)), None);
        c.store(key_id(0x41, 1), "a");
        assert_eq!(c.take(key_id(0x42, 1)), None);
        assert_eq!(c.take(key_id(0x41, 1)), None, "stale entry is dropped");
    }

    #[test]
    fn handoff_survives_repeat_count_difference() {
        // OnTestKeyDown (lParam=0x1E0001) の結果を OnKeyDown (0x1E0000) が受け取れること
        let mut c = HandoffCache::new();
        c.store(key_id(0x41, 0x1E0001), "a");
        assert_eq!(c.take(key_id(0x41, 0x1E0000)), Some("a"));
    }

    #[test]
    fn key_id_distinguishes_vk_and_lparam() {
        assert_ne!(key_id(0x41, 0x1E0001), key_id(0x42, 0x1E0001));
        // スキャンコード（bit16-23）が違えば別のキー
        assert_ne!(key_id(0x41, 0x1E0001), key_id(0x41, 0x300001));
        // リピート回数（下位16bit）の違いは同じキーとして扱う
        assert_eq!(key_id(0x41, 0x1E0001), key_id(0x41, 0x1E0000));
        assert_eq!(key_id(0x41, 0x1E0001), key_id(0x41, 0x1E0002));
    }

    #[test]
    fn key_id_ignores_sign_extension_of_the_transition_bit() {
        // 32bit の lParam は bit31（キーを離した遷移）が立つと isize では負になる。64bit の同じ値と一致させる
        let low = 0xC01E_0001u32;
        assert_eq!(
            key_id(0x41, low as i32 as isize),
            key_id(0x41, i64::from(low) as isize)
        );
        assert_eq!(
            key_id(0x41, low as i32 as isize),
            (0x41u64 << 48) ^ 0xC01E_0000
        );
    }
}
