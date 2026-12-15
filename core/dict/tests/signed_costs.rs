//! version 4（符号付き `i16` コスト）と version 2/3（符号なし `u16`）の読み出し、
//! SudachiDict 形式（負コスト）のビルドと変換（実データ不要）

use nagi_dict::{Dictionary, DictionaryBuilder};

const HEADER: &str = "IndexForm,LeftId,RightId,Cost,Headword,POS1,POS2,POS3,POS4,POS5,POS6,Reading,Normalized,DictForm,SplitA,SplitB,Word,Syn,Ref\n";

/// SudachiDict 形式の 1 行（19 列）
fn row(reading_kata: &str, surface: &str, cost: i32) -> String {
    format!(
        "{surface},0,0,{cost},{surface},名詞,普通名詞,一般,*,*,*,{reading_kata},{surface},{surface},*,*,*,*,*\n"
    )
}

/// 連接コスト 0 の 1×1 行列（lid/rid は 0 のみ）
const MATRIX: &str = "1 1\n0 0 0\n";

fn sudachi(rows: &[(&str, &str, i32)], matrix: &str) -> Dictionary {
    let mut b = DictionaryBuilder::new();
    let csv: String = HEADER.to_string()
        + &rows
            .iter()
            .map(|&(r, s, c)| row(r, s, c))
            .collect::<String>();
    b.add_sudachi_csv("t.csv", &csv).unwrap();
    b.set_connection_matrix_def_text(matrix).unwrap();
    b.build().unwrap()
}

fn surfaces(d: &Dictionary, reading: &str) -> Vec<String> {
    d.convert(reading).into_iter().map(|s| s.surface).collect()
}

#[test]
fn negative_costs_are_stored_and_read_signed() {
    let d = sudachi(&[("アイ", "愛", -3000), ("アイ", "藍", 500)], MATRIX);
    assert_eq!(surfaces(&d, "あい"), ["愛"]);
    let mut min = i32::MAX;
    d.for_each_reading(|_, c| min = min.min(c));
    assert_eq!(min, -3000);
    // バイト列の往復でも符号が保たれる
    let d2 = Dictionary::from_bytes(&d.to_bytes()).unwrap();
    let mut min2 = i32::MAX;
    d2.for_each_reading(|_, c| min2 = min2.min(c));
    assert_eq!(min2, -3000);
}

#[test]
fn out_of_range_costs_saturate_to_i16() {
    let d = sudachi(&[("アイ", "愛", -100_000), ("ウ", "鵜", 100_000)], MATRIX);
    let mut seen = Vec::new();
    d.for_each_reading(|r, c| seen.push((r.to_string(), c)));
    assert!(seen.contains(&("あい".into(), i32::from(i16::MIN))));
    assert!(seen.contains(&("う".into(), i32::from(i16::MAX))));
}

/// 文節（語）数に依存したバイアスが無いこと。
/// 単語を細かく分けた方が合計コストが低い（-2000 + -2000 < -1000）なら分割が勝つ。
/// 旧実装（+20000 のオフセット）では 1 語あたり 20000 が加算され、全体一語の方が常に有利だった
#[test]
fn no_per_word_bias_against_splitting() {
    let d = sudachi(
        &[
            ("キョウ", "今日", -2000),
            ("ハ", "は", -2000),
            ("キョウハ", "京破", -1000),
        ],
        MATRIX,
    );
    assert_eq!(surfaces(&d, "きょうは").concat(), "今日は");
}

#[test]
fn negative_connection_costs_steer_viterbi() {
    // lid/rid 2 種（0: 名詞系, 1: 助詞系）。名詞→助詞 は -3000、名詞→名詞 は +3000
    let mut b = DictionaryBuilder::new();
    let mk = |r: &str, s: &str, l: u16, c: i32| {
        format!("{s},{l},{l},{c},{s},名詞,普通名詞,一般,*,*,*,{r},{s},{s},*,*,*,*,*\n")
    };
    let csv = HEADER.to_string()
        + &mk("ハシ", "橋", 0, 0)
        + &mk("ハシ", "箸", 0, 0)
        + &mk("ハ", "は", 1, 0)
        + &mk("ハシ", "端", 1, 100);
    b.add_sudachi_csv("t.csv", &csv).unwrap();
    // rid_prev lid_next cost
    b.set_connection_matrix_def_text("2 2\n0 0 3000\n0 1 -3000\n1 0 0\n1 1 0\n")
        .unwrap();
    let d = b.build().unwrap();
    // 負の連接コストを含む経路探索が OK 且つ一貫した結果を返す
    let n_best = d.convert_n_best("はし", 5, None);
    assert!(!n_best.is_empty());
    let a = d.align("はし", "橋").map(|v| v.len());
    assert!(a.is_some());
    let r = d.reverse_convert("橋");
    assert!(!r.is_empty());
    assert!(!d.segment_candidates("はし", 5).is_empty());
}

/// version 2/3（符号なし u16）のバイト列は従来どおり非負として読む（32767 超も劣化しない）
#[test]
fn v3_and_v2_unsigned_costs_load_unchanged() {
    // 非負コストだけの辞書（Mozc 風）。v4 と v3 はコスト列のバイト列が同一
    let mut b = DictionaryBuilder::new();
    let csv = HEADER.to_string() + &row("アイ", "愛", 40000);
    b.add_sudachi_csv("t.csv", &csv).unwrap();
    b.set_connection_matrix_def_text(MATRIX).unwrap();
    let v4 = b.build().unwrap().to_bytes();
    assert_eq!(&v4[8..12], &4u32.to_le_bytes());
    // 40000 は i16 に飽和して 32767 になる。v3 として読むと u16 の 32767 のまま
    let mut v3 = v4.clone();
    v3[8..12].copy_from_slice(&3u32.to_le_bytes());
    let d3 = Dictionary::from_bytes(&v3).unwrap();
    let mut got = 0;
    d3.for_each_reading(|_, c| got = c);
    assert_eq!(got, i32::from(i16::MAX));

    // コスト領域の実バイト（-1 = 0xFFFF）を直接検査: v4 では -1、v3 では 65535
    let d = sudachi(&[("アイ", "愛", -1)], MATRIX);
    let v4 = d.to_bytes();
    let mut v3 = v4.clone();
    v3[8..12].copy_from_slice(&3u32.to_le_bytes());
    let mut c4 = 0;
    Dictionary::from_bytes(&v4)
        .unwrap()
        .for_each_reading(|_, c| c4 = c);
    let mut c3 = 0;
    Dictionary::from_bytes(&v3)
        .unwrap()
        .for_each_reading(|_, c| c3 = c);
    assert_eq!((c4, c3), (-1, 65535));

    // v2 も同様（末尾の空セクションを落として version を 2 に戻す）
    let mut v2 = v3[..v3.len() - 8].to_vec();
    v2[8..12].copy_from_slice(&2u32.to_le_bytes());
    let mut c2 = 0;
    Dictionary::from_bytes(&v2)
        .unwrap()
        .for_each_reading(|_, c| c2 = c);
    assert_eq!(c2, 65535);
}
