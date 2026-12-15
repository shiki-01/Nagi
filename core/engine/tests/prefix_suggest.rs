//! 入力中の候補（サジェスト）の拡充（H-58）: 読み全体 → 接頭辞を 1 文字ずつ短く → 1 文字の順に並ぶこと、
//! 総数が長さに応じて増えること、接頭辞の候補を選ぶと残りの読みが入力中に残ること、
//! 対応を宣言しないクライアントには出ないこと、上限。カタカナ語の原語（件 B）も

use nagi_engine::{
    BackendCandidate, BackendSegment, ConversionBackend, Engine, EngineConfig, KanaBackend,
    MockBackend, SymbolPosition, parse_key,
};
use nagi_protocol::methods::ReadingInput;
use nagi_protocol::view::{CandidateSource, CandidateView};
use std::sync::Arc;

/// どんな読みにも 2 件の候補（`<読み>甲` `<読み>乙`）を返すバックエンド
struct Gen;

impl ConversionBackend for Gen {
    fn name(&self) -> &str {
        "gen"
    }
    fn convert_sentence(&self, reading: &str, left: &str) -> Vec<BackendSegment> {
        KanaBackend.convert_sentence(reading, left)
    }
    fn segment_candidates(&self, reading: &str, _: &str, _: usize) -> Vec<BackendCandidate> {
        ["甲", "乙"]
            .iter()
            .map(|s| BackendCandidate {
                surface: format!("{reading}{s}"),
                sources: vec![CandidateSource::SystemDict],
                reading: None,
            })
            .collect()
    }
}

fn engine(backend: Arc<dyn ConversionBackend>, partial: bool, suggest_max: usize) -> Engine {
    let mut e = Engine::new(
        backend,
        EngineConfig {
            suggest_max,
            ..EngineConfig::default()
        },
    );
    e.set_partial_suggestions(partial);
    e
}

fn type_kana(e: &mut Engine, text: &str) {
    for c in text.chars() {
        e.insert_reading("s", &ReadingInput::Text(c.to_string()));
    }
}

/// 入力中の候補を作って返す（サーバーがデバウンス後にやること）
fn suggestions(e: &mut Engine) -> Vec<CandidateView> {
    let reading = e.composing_candidate_reading("s").expect("対象の読み");
    e.refresh_composing_candidates("s", &reading)
        .and_then(|r| r.candidates)
        .map(|c| c.items)
        .unwrap_or_default()
}

const READING: &str = "きょうはいいてんき";

/// 末尾の「形式の変換」（読み全体のひらがな・カタカナ・半角カタカナ）を除く
fn without_forms(mut items: Vec<CandidateView>) -> Vec<CandidateView> {
    while items
        .last()
        .is_some_and(|i| i.covers.is_none() && i.sources == [CandidateSource::Kana])
    {
        items.pop();
    }
    items
}

#[test]
fn whole_then_shorter_prefixes_then_single_characters() {
    let mut e = engine(Arc::new(Gen), true, 120);
    type_kana(&mut e, READING);
    let items = without_forms(suggestions(&mut e));
    // 読み全体 → 長い接頭辞から短い接頭辞へ（covers は単調に減る）→ 最後は 1 文字
    let covers: Vec<u32> = items
        .iter()
        .map(|i| i.covers.unwrap_or(READING.chars().count() as u32))
        .collect();
    assert!(covers.windows(2).all(|w| w[0] >= w[1]), "{covers:?}");
    assert_eq!(covers.first(), Some(&9));
    assert_eq!(covers.last(), Some(&1));
    for len in 1..=8u32 {
        assert!(covers.contains(&len), "len {len}: {covers:?}");
    }
    // 接頭辞の候補は、その接頭辞の候補
    let prefix8: String = READING.chars().take(8).collect();
    assert!(
        items
            .iter()
            .any(|i| i.covers == Some(8) && i.surface == format!("{prefix8}甲")),
        "{items:?}"
    );
    // 1 文字の読みの候補が末尾（き + 甲）
    assert_eq!(items.last().map(|i| i.surface.as_str()), Some("き乙"));
    // 同じ (表記, covers) は 1 度だけ
    for (i, a) in items.iter().enumerate() {
        assert!(
            items[i + 1..]
                .iter()
                .all(|b| !(a.surface == b.surface && a.covers == b.covers)),
            "重複: {}",
            a.surface
        );
    }
}

#[test]
fn count_grows_with_the_reading_length() {
    let count = |text: &str| {
        let mut e = engine(Arc::new(Gen), true, 120);
        type_kana(&mut e, text);
        suggestions(&mut e).len()
    };
    let (short, mid, long) = (count("きょう"), count("きょうは"), count(READING));
    assert!(short < mid && mid < long, "{short} {mid} {long}");
    // 宣言しないクライアントの候補は長さで増えない（従来どおりの少数）
    let mut legacy = engine(Arc::new(Gen), false, 120);
    type_kana(&mut legacy, READING);
    assert!(suggestions(&mut legacy).len() < long);
}

#[test]
fn clients_that_do_not_declare_support_get_no_prefix_only_candidates() {
    let mut e = engine(Arc::new(Gen), false, 120);
    type_kana(&mut e, READING);
    let items = suggestions(&mut e);
    assert!(!items.is_empty());
    assert!(items.iter().all(|i| i.covers.is_none()), "{items:?}");
}

#[test]
fn suggest_max_caps_the_total_and_keeps_the_single_character_tail() {
    let mut e = engine(Arc::new(Gen), true, 15);
    type_kana(&mut e, READING);
    let items = suggestions(&mut e);
    // 末尾の「形式の変換」（半角カタカナ）は上限の外に置く
    assert!(items.len() <= 16, "{}", items.len());
    // 途中の接頭辞で埋まっても、1 文字の候補は押し出されない
    let tail = items.len() - 1;
    assert_eq!(items[tail - 1].covers, Some(1), "{items:?}");
}

#[test]
fn selecting_a_prefix_candidate_commits_it_and_keeps_the_rest_composing() {
    let mut e = engine(Arc::new(Gen), true, 120);
    type_kana(&mut e, READING);
    let items = suggestions(&mut e);
    let index = items
        .iter()
        .position(|i| i.covers == Some(4))
        .expect("4 文字の接頭辞の候補");
    let surface = items[index].surface.clone();
    let r = e.select_candidate("s", index as u32);
    assert_eq!(r.commit.as_deref(), Some(surface.as_str()));
    // 残りの読みは入力中のまま
    let rest: String = READING.chars().skip(4).collect();
    assert_eq!(e.snapshot("s").unwrap().preedit.text, rest);
    assert_eq!(
        e.snapshot("s").unwrap().state,
        nagi_engine::StateKind::Composing
    );
    // 残りの読みの候補を作り直せる（先頭は残りの読み全体）
    let next = suggestions(&mut e);
    assert!(next.iter().all(|i| i.covers.is_none_or(|c| c < 5)));
    // 続けて 1 文字の候補を選ぶと、さらに 1 文字ぶん確定して残りは減る
    let index = next.iter().position(|i| i.covers == Some(1)).unwrap();
    let r = e.select_candidate("s", index as u32);
    assert!(r.commit.is_some());
    let rest: String = READING.chars().skip(5).collect();
    assert_eq!(e.snapshot("s").unwrap().preedit.text, rest);
}

#[test]
fn selecting_the_whole_candidate_commits_everything() {
    let mut e = engine(Arc::new(Gen), true, 120);
    type_kana(&mut e, "きょうは");
    let items = suggestions(&mut e);
    let index = items
        .iter()
        .position(|i| i.covers.is_none() && i.surface == "きょうは甲")
        .unwrap();
    let r = e.select_candidate("s", index as u32);
    assert_eq!(r.commit.as_deref(), Some("きょうは甲"));
    assert_eq!(
        e.snapshot("s").unwrap().state,
        nagi_engine::StateKind::Direct
    );
}

#[test]
fn a_single_character_reading_has_no_prefix_items() {
    let mut e = engine(Arc::new(Gen), true, 120);
    type_kana(&mut e, "き");
    assert!(suggestions(&mut e).iter().all(|i| i.covers.is_none()));
}

#[test]
fn keys_still_work_with_the_expanded_list() {
    // 同期の応答（process_key）には候補の再計算を載せない（バックグラウンドで作る）
    let mut e = engine(Arc::new(Gen), true, 120);
    let r = e.process_key("s", &parse_key("k").unwrap());
    assert!(r.candidates.is_none());
}

// ---- 件 B: カタカナ語の原語 ----

fn loanword_backend(with_data: bool) -> Arc<dyn ConversionBackend> {
    let mut b =
        MockBackend::new().with_segments("こんぴゅーたー", vec!["コンピューター", "コンピュータ"]);
    if with_data {
        b = b.with_loanwords("コンピューター", vec!["computer"]);
    }
    Arc::new(b)
}

#[test]
fn loanword_spelling_follows_the_katakana_candidate() {
    for partial in [false, true] {
        let mut e = engine(loanword_backend(true), partial, 120);
        type_kana(&mut e, "こんぴゅーたー");
        let items = suggestions(&mut e);
        let surfaces: Vec<&str> = items.iter().map(|i| i.surface.as_str()).collect();
        let kata = surfaces
            .iter()
            .position(|s| *s == "コンピューター")
            .unwrap();
        assert_eq!(surfaces.get(kata + 1), Some(&"computer"), "{surfaces:?}");
        let computer = &items[kata + 1];
        assert_eq!(computer.sources, [CandidateSource::Rewriter]);
        assert_eq!(computer.covers, None, "読み全体を置き換える");
    }
}

#[test]
fn without_loanword_data_nothing_is_added() {
    let mut e = engine(loanword_backend(false), true, 120);
    type_kana(&mut e, "こんぴゅーたー");
    let items = suggestions(&mut e);
    assert!(items.iter().all(|i| i.surface != "computer"), "{items:?}");
    assert!(items.iter().any(|i| i.surface == "コンピューター"));
}

#[test]
fn selecting_the_loanword_candidate_commits_the_spelling() {
    let mut e = engine(loanword_backend(true), false, 120);
    type_kana(&mut e, "こんぴゅーたー");
    let items = suggestions(&mut e);
    let index = items.iter().position(|i| i.surface == "computer").unwrap();
    let r = e.select_candidate("s", index as u32);
    assert_eq!(r.commit.as_deref(), Some("computer"));
    assert_eq!(
        e.snapshot("s").unwrap().state,
        nagi_engine::StateKind::Direct
    );
}

// ---- 記号の読み（H-60） ----

fn symbol_backend() -> Arc<dyn ConversionBackend> {
    Arc::new(
        MockBackend::new()
            .with_rewriter()
            .with_segments("かっこ", vec!["括弧", "格好"])
            .with_segments("かっこいい", vec!["格好いい"]),
    )
}

#[test]
fn symbol_reading_shows_brackets_right_after_the_best_conversion() {
    for partial in [false, true] {
        let mut e = engine(symbol_backend(), partial, 120);
        type_kana(&mut e, "かっ");
        let items = suggestions(&mut e);
        assert!(items.iter().all(|i| i.surface != "「」"), "{items:?}");
        type_kana(&mut e, "こ");
        let items = suggestions(&mut e);
        let all: Vec<&str> = items.iter().map(|i| i.surface.as_str()).collect();
        assert_eq!(all[1], "「」", "{all:?}");
        assert_eq!(all[2], "『』", "{all:?}");
        assert!(all.contains(&"括弧") && all.contains(&"格好"), "{all:?}");
        assert_eq!(items[1].sources, [CandidateSource::Rewriter]);
        assert_eq!(items[1].covers, None, "読み全体を置き換える");
    }
}

#[test]
fn symbol_prefix_is_limited_and_only_for_declared_clients() {
    let word = "かっこいい";
    let mut e = engine(symbol_backend(), true, 120);
    type_kana(&mut e, word);
    let items = suggestions(&mut e);
    let prefix: Vec<&str> = items
        .iter()
        .filter(|i| i.covers == Some(3) && i.sources == [CandidateSource::Rewriter])
        .map(|i| i.surface.as_str())
        .collect();
    // 挟む記号は先頭の候補の直後に最大 3 件（接頭辞の上限が増えると、辞書の通常候補として
    // 続きの記号が出ることはある）
    assert_eq!(&prefix[..3], ["「」", "『』", "（）"], "{items:?}");
    let first = items.iter().position(|i| i.covers == Some(3)).unwrap();
    assert_eq!(items[first + 1].surface, "「」", "{items:?}");
    assert_eq!(items[first + 3].surface, "（）", "{items:?}");
    assert!(items.iter().any(|i| i.surface == "格好いい"));
    let mut e = engine(symbol_backend(), false, 120);
    type_kana(&mut e, word);
    let items = suggestions(&mut e);
    assert!(items.iter().all(|i| i.covers.is_none()), "{items:?}");
}

// ---- 記号の位置の設定（H-63） ----

fn engine_symbol(position: SymbolPosition, partial: bool) -> Engine {
    let mut e = Engine::new(
        symbol_backend(),
        EngineConfig {
            symbol_position: position,
            ..EngineConfig::default()
        },
    );
    e.set_partial_suggestions(partial);
    e
}

fn surfaces_of(
    position: SymbolPosition,
    partial: bool,
    reading: &str,
) -> Vec<(String, Option<u32>)> {
    let mut e = engine_symbol(position, partial);
    type_kana(&mut e, reading);
    suggestions(&mut e)
        .into_iter()
        .map(|i| (i.surface, i.covers))
        .collect()
}

fn index_of(items: &[(String, Option<u32>)], surface: &str, covers: Option<u32>) -> Option<usize> {
    items.iter().position(|(s, c)| s == surface && *c == covers)
}

#[test]
fn symbol_position_default_is_after_best() {
    assert_eq!(
        EngineConfig::default().symbol_position,
        SymbolPosition::AfterBest
    );
}

#[test]
fn symbol_position_first_puts_symbols_before_the_best_conversion() {
    let items = surfaces_of(SymbolPosition::First, false, "かっこ");
    assert_eq!(items[0].0, "「」", "{items:?}");
    assert_eq!(items[1].0, "『』", "{items:?}");
    assert!(index_of(&items, "括弧", None).unwrap() > 1, "{items:?}");
}

#[test]
fn symbol_position_after_best_matches_the_previous_behavior() {
    let items = surfaces_of(SymbolPosition::AfterBest, false, "かっこ");
    assert_eq!(items[1].0, "「」", "{items:?}");
    assert_eq!(items[2].0, "『』", "{items:?}");
}

#[test]
fn symbol_position_last_puts_symbols_at_the_end() {
    for partial in [false, true] {
        let items = surfaces_of(SymbolPosition::Last, partial, "かっこ");
        let symbol = index_of(&items, "「」", None).expect("末尾に出る");
        let kanji = index_of(&items, "括弧", None).unwrap();
        let other = index_of(&items, "格好", None).unwrap();
        assert!(symbol > kanji && symbol > other, "{items:?}");
        // 読み全体の記号は、接頭辞の候補を含めた全体の末尾側（16 件まで）
        let last_symbol = index_of(&items, "『』", None).unwrap();
        assert!(last_symbol > symbol, "{items:?}");
    }
    // 先頭の最良の変換は動かない
    let items = surfaces_of(SymbolPosition::Last, true, "かっこ");
    assert_eq!(items[0].0, "かっこ", "{items:?}");
}

#[test]
fn symbol_position_off_hides_symbols_from_composing_candidates() {
    for partial in [false, true] {
        let items = surfaces_of(SymbolPosition::Off, partial, "かっこ");
        assert!(
            items.iter().all(|(s, _)| s != "「」" && s != "『』"),
            "{items:?}"
        );
        assert!(index_of(&items, "括弧", None).is_some(), "{items:?}");
        let items = surfaces_of(SymbolPosition::Off, partial, "かっこいい");
        assert!(
            items.iter().all(|(s, _)| s != "「」" && s != "『』"),
            "接頭辞の記号も出ない: {items:?}"
        );
    }
}

#[test]
fn symbol_position_applies_to_prefix_symbols() {
    let word = "かっこいい";
    let prefix = |position| -> Vec<(String, Option<u32>)> {
        surfaces_of(position, true, word)
            .into_iter()
            .filter(|(_, c)| *c == Some(3))
            .collect()
    };
    // 接頭辞（かっこ）の候補の並び: 先頭 / 先頭の次 / 末尾
    let first = prefix(SymbolPosition::First);
    assert_eq!(first[0].0, "「」", "{first:?}");
    let after = prefix(SymbolPosition::AfterBest);
    assert_eq!(after[1].0, "「」", "{after:?}");
    let last = prefix(SymbolPosition::Last);
    let n = last.len();
    assert_eq!(
        last[n - 3..]
            .iter()
            .map(|(s, _)| s.as_str())
            .collect::<Vec<_>>(),
        ["「」", "『』", "（）"],
        "{last:?}"
    );
}

#[test]
fn composing_ends_with_the_five_forms_even_when_capped() {
    // ローマ字で打つと打鍵列が分かるので、全角英数・半角英数も末尾に付く
    let mut e = engine(Arc::new(Gen), true, 12);
    for c in "kyouha".chars() {
        e.process_key("s", &parse_key(&c.to_string()).unwrap());
    }
    let items = suggestions(&mut e);
    let surfaces: Vec<&str> = items.iter().map(|i| i.surface.as_str()).collect();
    let n = surfaces.len();
    assert_eq!(
        &surfaces[n - 3..],
        ["ｷｮｳﾊ", "ｋｙｏｕｈａ", "kyouha"],
        "{surfaces:?}"
    );
    // ひらがな・全角カタカナも一覧のどこかに 1 回ずつ出る
    for s in ["きょうは", "キョウハ"] {
        assert_eq!(
            surfaces.iter().filter(|x| **x == s).count(),
            1,
            "{surfaces:?}"
        );
    }
}

#[test]
fn kana_input_without_raw_ends_with_three_forms() {
    let mut e = engine(Arc::new(Gen), true, 200);
    type_kana(&mut e, READING);
    let items = suggestions(&mut e);
    let last = items.last().unwrap();
    assert_eq!(last.surface, "ｷｮｳﾊｲｲﾃﾝｷ", "{items:?}");
}

#[test]
fn staged_prefix_candidates_include_predictions() {
    let backend = MockBackend::new().with_predictions("きょう", vec!["今日は晴れ"]);
    let mut e = engine(Arc::new(backend), true, 200);
    type_kana(&mut e, "きょうは");
    let items = suggestions(&mut e);
    assert!(
        items
            .iter()
            .any(|i| i.surface == "今日は晴れ" && i.covers == Some(3)),
        "{items:?}"
    );
}
