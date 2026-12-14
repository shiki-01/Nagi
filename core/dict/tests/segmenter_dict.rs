//! 文節境界表（`segmenter.def`）を辞書に組み込んだときの挙動と、version 2 辞書との後方互換

use nagi_dict::{ConnectionLayout, Dictionary, DictionaryBuilder};

const POS_DEFS: &str = "\
0 BOS/EOS,*,*,*,*,*,*
1 名詞,一般,*,*,*,*,*
2 助詞,係助詞,*,*,*,*,*
3 動詞,自立,*,*,五段・カ行促音便,基本形,行く
";

const WORDS: &str = "\
きょう\t1\t1\t3000\t今日
は\t2\t2\t500\tは
いく\t3\t3\t3000\t行く
";

/// 全連接コスト 0（品詞 ID は 0〜3）。経路は語の並びだけで決まる
fn build(segmenter_def: Option<&str>) -> Dictionary {
    let n = 4;
    let mut lines = vec![n.to_string()];
    lines.extend((0..n * n).map(|_| "0".to_string()));
    let mut b = DictionaryBuilder::new();
    b.add_dictionary_text("inline", WORDS).unwrap();
    b.set_pos_defs_text(POS_DEFS).unwrap();
    b.set_connection_text(&lines.join("\n"), ConnectionLayout::RidMajor)
        .unwrap();
    if let Some(def) = segmenter_def {
        b.set_segmenter_def_text(def).unwrap();
    }
    b.build().unwrap()
}

fn surfaces(d: &Dictionary, reading: &str) -> Vec<String> {
    d.convert(reading).into_iter().map(|s| s.surface).collect()
}

#[test]
fn segmenter_def_overrides_pos_heuristic() {
    // 品詞ヒューリスティックでは付属語（助詞）は前の語に付く
    let heuristic = build(None);
    assert!(!heuristic.has_segmenter());
    assert_eq!(surfaces(&heuristic, "きょうはいく"), ["今日は", "行く"]);

    // 名詞 → 助詞 でも区切る規則なら「今日」「は」「行く」になる（表が優先される）
    let def = "# comment\n\n名詞 助詞 true\n助詞 動詞 true\n* * false\n";
    let d = build(Some(def));
    assert!(d.has_segmenter());
    assert_eq!(surfaces(&d, "きょうはいく"), ["今日", "は", "行く"]);
}

#[test]
fn v3_round_trip_keeps_segmenter() {
    let d = build(Some("名詞 助詞 true\n* * false\n"));
    let bytes = d.to_bytes();
    let loaded = Dictionary::from_bytes(&bytes).unwrap();
    assert!(loaded.has_segmenter());
    assert_eq!(
        surfaces(&loaded, "きょうはいく"),
        surfaces(&d, "きょうはいく")
    );
}

#[test]
fn version2_dictionary_still_loads_without_segmenter() {
    // セグメンタ無しの v3 → 末尾の空セクション（長さ 8 バイト）を落として version を 2 に戻す
    // と、v2 のファイルと同じバイト列になる
    let v3 = build(None).to_bytes();
    assert_eq!(&v3[8..12], &3u32.to_le_bytes());
    let mut v2 = v3[..v3.len() - 8].to_vec();
    v2[8..12].copy_from_slice(&2u32.to_le_bytes());

    let loaded = Dictionary::from_bytes(&v2).unwrap();
    assert!(!loaded.has_segmenter());
    assert_eq!(surfaces(&loaded, "きょうはいく"), ["今日は", "行く"]);

    // ファイル経由（mmap）でも読める
    let path = std::env::temp_dir().join(format!("nagi-dict-v2-{}.bin", std::process::id()));
    std::fs::write(&path, &v2).unwrap();
    let mapped = Dictionary::load(&path);
    let _ = std::fs::remove_file(&path);
    assert!(!mapped.unwrap().has_segmenter());
}

#[test]
fn unsupported_versions_are_rejected() {
    let mut bytes = build(None).to_bytes();
    bytes[8..12].copy_from_slice(&4u32.to_le_bytes());
    assert!(Dictionary::from_bytes(&bytes).is_err());
    bytes[8..12].copy_from_slice(&1u32.to_le_bytes());
    assert!(Dictionary::from_bytes(&bytes).is_err());
}
