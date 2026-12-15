//! 候補一覧のページ分割。コアは全候補と全体の選択位置・1 ページの件数を返すので、
//! Fcitx5 / IBus の候補ウィンドウには現在ページ分だけを渡す（番号選択は `base + i`）。

use nagi_protocol::CandidatesView;
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Page {
    pub visible: bool,
    /// 現在ページの先頭の全体インデックス（`select_candidate` は `base + i`）
    pub base: usize,
    pub page_index: usize,
    pub page_count: usize,
    pub total: usize,
    /// ページ内の選択位置。未選択は `None`
    pub selected: Option<usize>,
    pub items: Vec<PageItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PageItem {
    pub surface: String,
}

pub fn page_of(view: &CandidatesView) -> Page {
    let total = view.items.len();
    if !view.visible || total == 0 {
        return Page {
            visible: false,
            base: 0,
            page_index: 0,
            page_count: 0,
            total,
            selected: None,
            items: Vec::new(),
        };
    }
    let size = if view.page_size == 0 {
        total
    } else {
        view.page_size as usize
    };
    let page_count = total.div_ceil(size);
    let selected_global = (view.unselected != Some(true))
        .then_some(view.selected as usize)
        .filter(|&s| s < total);
    let page_index = selected_global.map_or(0, |s| s / size);
    let base = page_index * size;
    let end = (base + size).min(total);
    Page {
        visible: true,
        base,
        page_index,
        page_count,
        total,
        selected: selected_global.map(|s| s - base),
        items: view.items[base..end]
            .iter()
            .map(|c| PageItem {
                surface: c.surface.clone(),
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nagi_protocol::CandidateView;

    fn view(n: usize, selected: u32, page_size: u32) -> CandidatesView {
        CandidatesView {
            items: (0..n)
                .map(|i| CandidateView {
                    surface: format!("c{i}"),
                    sources: vec![],
                    covers: None,
                    reading: None,
                })
                .collect(),
            selected,
            page_size,
            visible: true,
            unselected: None,
        }
    }

    #[test]
    fn selection_picks_its_page() {
        let p = page_of(&view(20, 12, 9));
        assert_eq!((p.base, p.page_index, p.page_count), (9, 1, 3));
        assert_eq!(p.selected, Some(3));
        assert_eq!(p.items.len(), 9);
        assert_eq!(p.items[0].surface, "c9");
    }

    #[test]
    fn last_page_is_short() {
        let p = page_of(&view(20, 19, 9));
        assert_eq!((p.base, p.items.len(), p.selected), (18, 2, Some(1)));
    }

    #[test]
    fn unselected_shows_first_page_without_selection() {
        let mut v = view(20, 15, 9);
        v.unselected = Some(true);
        let p = page_of(&v);
        assert_eq!((p.page_index, p.selected), (0, None));
    }

    #[test]
    fn zero_page_size_means_single_page() {
        let p = page_of(&view(5, 2, 0));
        assert_eq!((p.page_count, p.items.len(), p.selected), (1, 5, Some(2)));
    }

    #[test]
    fn hidden_or_empty_is_invisible() {
        let mut v = view(5, 0, 9);
        v.visible = false;
        assert!(!page_of(&v).visible);
        assert!(!page_of(&view(0, 0, 9)).visible);
    }

    #[test]
    fn out_of_range_selection_is_ignored() {
        assert_eq!(page_of(&view(3, 99, 9)).selected, None);
    }
}
