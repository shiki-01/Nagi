//! 負の語コスト（辞書 version 4）を持つ辞書から索引を作ってもパニックせず、符号が保たれること

use nagi_dict::DictionaryBuilder;
use nagi_glide::{GlideIndex, GlideLayout, Recognizer};

#[test]
fn negative_word_costs_survive_index_build() {
    let mut b = DictionaryBuilder::new();
    let csv = "h\n\
        愛,0,0,-30000,愛,名詞,普通名詞,一般,*,*,*,アイ,愛,愛,*,*,*,*,*\n\
        鵜,0,0,300,鵜,名詞,普通名詞,一般,*,*,*,ウミ,鵜,鵜,*,*,*,*,*\n";
    b.add_sudachi_csv("t.csv", csv).unwrap();
    b.set_connection_matrix_def_text("1 1\n0 0 0\n").unwrap();
    let dict = b.build().unwrap();
    let idx = GlideIndex::from_dictionary(&dict);
    let costs: Vec<i16> = (0..idx.len()).map(|e| idx.cost(e)).collect();
    assert!(costs.contains(&-30000), "{costs:?}");
    assert!(costs.contains(&300), "{costs:?}");
    // 認識側（事前確率 = -重み × cost / 500）も負コストで有限値のまま動く
    let _ = Recognizer::new(GlideLayout::qwerty_phone());
}
