//! Mozc `segmenter.def` による文節境界の判定表。
//!
//! `segmenter.def` は `<左パターン> <右パターン> <true|false>` を 1 行 1 規則で並べたもので、
//! 上から順に評価して最初に一致した規則の値（true = 境界あり）を採る。左パターンは直前の語の
//! 右 ID（rid）の品詞文字列、右パターンは次の語の左 ID（lid）の品詞文字列に対して判定する。
//! どれにも一致しなければ true。ID 0（BOS/EOS）が絡む場合は常に true。
//!
//! パターン構文は Mozc の `gen_segmenter_code.py` に従う（`regex` クレートは使わず、専用の軽量
//! マッチャを持つ。モバイルの依存制約のため）:
//!
//! - 先頭の `^` は任意（意味は変わらない。すべて先頭一致）
//! - `*` 単独のパターンは何にでも一致。カンマ区切り要素の中の `*` は「カンマ以外 1 文字以上」
//! - `(a|b|c)` は選択
//! - 末尾の `$` は終端
//!
//! 全品詞（`id.def`）の組に対する判定は、規則への一致パターンが同じ ID を同値類にまとめ、
//! さらに同一の行・列を畳んだコンパクトな表（`l_table` / `r_table` / `bitarray`）に圧縮する。
//! 実データ（Mozc OSS の `segmenter.def` + `id.def`）で数 KB。参照は O(1)。

use crate::error::DictError;
use std::collections::HashMap;

/// パターンを構成する要素
#[derive(Debug, Clone, PartialEq, Eq)]
enum Tok {
    Lit(char),
    /// `[^,]+`（カンマ以外 1 文字以上）
    Elem,
    /// `(a|b|c)`。各選択肢は要素列
    Alt(Vec<Vec<Tok>>),
    /// `$`（文字列の終端）
    End,
}

/// 左または右のパターン
#[derive(Debug, Clone)]
pub(crate) struct Pattern {
    /// `*` 単独（何にでも一致）
    any: bool,
    toks: Vec<Tok>,
}

fn parse_seq(chars: &[char], pos: &mut usize, in_group: bool) -> Result<Vec<Vec<Tok>>, String> {
    // 選択肢（`|` 区切り）の列を返す。グループ外では 1 本のみ（`|` はリテラル扱いにしない）
    let mut alts: Vec<Vec<Tok>> = vec![Vec::new()];
    while *pos < chars.len() {
        let c = chars[*pos];
        *pos += 1;
        match c {
            '*' => alts.last_mut().expect("非空").push(Tok::Elem),
            '$' => alts.last_mut().expect("非空").push(Tok::End),
            '(' => {
                let inner = parse_seq(chars, pos, true)?;
                alts.last_mut().expect("非空").push(Tok::Alt(inner));
            }
            ')' => {
                return if in_group {
                    Ok(alts)
                } else {
                    Err("対応しない `)` があります".into())
                };
            }
            '|' if in_group => alts.push(Vec::new()),
            c => alts.last_mut().expect("非空").push(Tok::Lit(c)),
        }
    }
    if in_group {
        Err("`(` が閉じられていません".into())
    } else {
        Ok(alts)
    }
}

impl Pattern {
    pub(crate) fn parse(src: &str) -> Result<Pattern, String> {
        let src = src.strip_prefix('^').unwrap_or(src);
        if src == "*" {
            return Ok(Pattern {
                any: true,
                toks: Vec::new(),
            });
        }
        let chars: Vec<char> = src.chars().collect();
        let mut pos = 0;
        let mut alts = parse_seq(&chars, &mut pos, false)?;
        Ok(Pattern {
            any: false,
            toks: alts.pop().expect("非空"),
        })
    }

    /// `text` の先頭がパターンに一致するか
    pub(crate) fn is_match(&self, text: &str) -> bool {
        if self.any {
            return true;
        }
        let chars: Vec<char> = text.chars().collect();
        match_toks(&self.toks, &chars)
    }
}

/// 先頭一致（`toks` を使い切ったら成功。`End` は残りが空のときだけ成功）
fn match_toks(toks: &[Tok], text: &[char]) -> bool {
    let Some((first, rest)) = toks.split_first() else {
        return true;
    };
    match first {
        Tok::Lit(c) => text.first() == Some(c) && match_toks(rest, &text[1..]),
        Tok::End => text.is_empty() && match_toks(rest, text),
        Tok::Elem => {
            let run = text.iter().take_while(|&&c| c != ',').count();
            (1..=run).rev().any(|k| match_toks(rest, &text[k..]))
        }
        Tok::Alt(alts) => alts.iter().any(|alt| {
            // 選択肢 + 残りを連結して照合する（選択肢ごとに後続との組み合わせを試すため）
            let joined: Vec<Tok> = alt.iter().chain(rest).cloned().collect();
            match_toks(&joined, text)
        }),
    }
}

/// `segmenter.def` の 1 規則
#[derive(Debug, Clone)]
pub(crate) struct Rule {
    left: Pattern,
    right: Pattern,
    boundary: bool,
}

/// `segmenter.def` のテキストを規則列に解析する（空行と `#` 行は無視）
pub(crate) fn parse_rules(text: &str) -> Result<Vec<Rule>, DictError> {
    let mut rules = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split_whitespace().collect();
        let [left, right, value] = fields[..] else {
            return Err(DictError::parse(
                "segmenter.def",
                i + 1,
                "`左パターン 右パターン true|false` の形式ではありません",
            ));
        };
        let boundary = match value {
            "true" => true,
            "false" => false,
            _ => {
                return Err(DictError::parse(
                    "segmenter.def",
                    i + 1,
                    format!("値は true か false です: {value:?}"),
                ));
            }
        };
        let pat =
            |s: &str| Pattern::parse(s).map_err(|m| DictError::parse("segmenter.def", i + 1, m));
        rules.push(Rule {
            left: pat(left)?,
            right: pat(right)?,
            boundary,
        });
    }
    Ok(rules)
}

/// 圧縮済みの文節境界表
///
/// `is_boundary(rid, lid)` は、`l_table[rid]`・`r_table[lid]` で行・列の同値類に落とし、
/// ビット配列を引く。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SegmenterTable {
    /// 直前の語の右 ID → 行（同値類）番号
    l_table: Vec<u16>,
    /// 次の語の左 ID → 列（同値類）番号
    r_table: Vec<u16>,
    n_rows: usize,
    n_cols: usize,
    /// 行優先のビット配列（1 = 境界あり）。`bit = row * n_cols + col`
    bits: Vec<u8>,
}

const HEADER_LEN: usize = 12;

/// 値ごとに連番を振る（出現順）。返り値は (各要素の番号, 種類数)
fn classify<K: std::hash::Hash + Eq>(keys: impl Iterator<Item = K>) -> (Vec<u16>, usize) {
    let mut ids: HashMap<K, u16> = HashMap::new();
    let classes = keys
        .map(|k| {
            let next = ids.len() as u16;
            *ids.entry(k).or_insert(next)
        })
        .collect();
    (classes, ids.len())
}

impl SegmenterTable {
    /// 規則列を `pos_defs`（`id.def` の品詞文字列。添字 = ID）の全組に対してコンパイルする
    pub(crate) fn compile(
        rules: &[Rule],
        pos_defs: &[String],
    ) -> Result<SegmenterTable, DictError> {
        let n = pos_defs.len();
        if n == 0 || n > usize::from(u16::MAX) {
            return Err(DictError::Build(format!(
                "segmenter: 品詞数 {n} は 1〜65535 の範囲外です"
            )));
        }
        // 各 ID が各規則の左 / 右パターンに一致するか。一致パターンが同じ ID は同値
        let sig = |side: fn(&Rule) -> &Pattern| -> Vec<Vec<bool>> {
            pos_defs
                .iter()
                .map(|d| rules.iter().map(|r| side(r).is_match(d)).collect())
                .collect()
        };
        let (left_sig, right_sig) = (sig(|r| &r.left), sig(|r| &r.right));
        let (l_class, n_l) = classify(left_sig.iter());
        let (r_class, n_r) = classify(right_sig.iter());

        // 同値類ごとの代表 ID で判定する
        let mut l_rep = vec![0usize; n_l];
        let mut r_rep = vec![0usize; n_r];
        for (id, &c) in l_class.iter().enumerate().rev() {
            l_rep[usize::from(c)] = id;
        }
        for (id, &c) in r_class.iter().enumerate().rev() {
            r_rep[usize::from(c)] = id;
        }
        let matrix: Vec<Vec<bool>> = l_rep
            .iter()
            .map(|&l| {
                r_rep
                    .iter()
                    .map(|&r| {
                        rules
                            .iter()
                            .enumerate()
                            .find(|(k, _)| left_sig[l][*k] && right_sig[r][*k])
                            .is_none_or(|(_, rule)| rule.boundary)
                    })
                    .collect()
            })
            .collect();

        // 同一の行・列を畳む（Mozc と同じ圧縮）
        let (row_map, n_rows) = classify(matrix.iter());
        let (col_map, n_cols) =
            classify((0..n_r).map(|c| matrix.iter().map(|row| row[c]).collect::<Vec<_>>()));
        let mut row_rep = vec![0usize; n_rows];
        let mut col_rep = vec![0usize; n_cols];
        for (c, &m) in row_map.iter().enumerate().rev() {
            row_rep[usize::from(m)] = c;
        }
        for (c, &m) in col_map.iter().enumerate().rev() {
            col_rep[usize::from(m)] = c;
        }
        let mut bits = vec![0u8; (n_rows * n_cols).div_ceil(8)];
        for (row, &r0) in row_rep.iter().enumerate() {
            for (col, &c0) in col_rep.iter().enumerate() {
                if matrix[r0][c0] {
                    let bit = row * n_cols + col;
                    bits[bit / 8] |= 1 << (bit % 8);
                }
            }
        }
        Ok(SegmenterTable {
            l_table: l_class.iter().map(|&c| row_map[usize::from(c)]).collect(),
            r_table: r_class.iter().map(|&c| col_map[usize::from(c)]).collect(),
            n_rows,
            n_cols,
            bits,
        })
    }

    /// 直前の語（右 ID `rid`）と次の語（左 ID `lid`）の間が文節境界か。
    /// ID 0（BOS/EOS）・表の範囲外は境界あり
    pub fn is_boundary(&self, rid: u16, lid: u16) -> bool {
        if rid == 0 || lid == 0 {
            return true;
        }
        let (Some(&row), Some(&col)) = (
            self.l_table.get(usize::from(rid)),
            self.r_table.get(usize::from(lid)),
        ) else {
            return true;
        };
        let bit = usize::from(row) * self.n_cols + usize::from(col);
        self.bits[bit / 8] >> (bit % 8) & 1 == 1
    }

    /// バイト列にシリアライズする（リトルエンディアン）。
    /// `n_ids u32 | n_rows u32 | n_cols u32 | l_table u16×n_ids | r_table u16×n_ids | bits`
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(HEADER_LEN + self.l_table.len() * 4 + self.bits.len());
        out.extend_from_slice(&(self.l_table.len() as u32).to_le_bytes());
        out.extend_from_slice(&(self.n_rows as u32).to_le_bytes());
        out.extend_from_slice(&(self.n_cols as u32).to_le_bytes());
        for v in self.l_table.iter().chain(&self.r_table) {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&self.bits);
        out
    }

    /// [`SegmenterTable::to_bytes`] の逆。長さ・範囲を検査する
    pub fn from_bytes(bytes: &[u8]) -> Result<SegmenterTable, DictError> {
        let bad = |m: &str| DictError::Format(format!("セグメンタ表: {m}"));
        if bytes.len() < HEADER_LEN {
            return Err(bad("ヘッダが途中で終わっています"));
        }
        let word =
            |i: usize| u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().expect("4B")) as usize;
        let (n_ids, n_rows, n_cols) = (word(0), word(1), word(2));
        let bit_len = n_rows
            .checked_mul(n_cols)
            .ok_or_else(|| bad("サイズが大きすぎます"))?
            .div_ceil(8);
        let expected = n_ids
            .checked_mul(4)
            .and_then(|t| t.checked_add(HEADER_LEN + bit_len))
            .ok_or_else(|| bad("サイズが大きすぎます"))?;
        if bytes.len() != expected {
            return Err(bad("長さが整合しません"));
        }
        let body = &bytes[HEADER_LEN..];
        let read = |range: std::ops::Range<usize>| -> Vec<u16> {
            body[range]
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect()
        };
        let l_table = read(0..n_ids * 2);
        let r_table = read(n_ids * 2..n_ids * 4);
        if l_table.iter().any(|&r| usize::from(r) >= n_rows)
            || r_table.iter().any(|&c| usize::from(c) >= n_cols)
        {
            return Err(bad("同値類の番号が範囲外です"));
        }
        Ok(SegmenterTable {
            l_table,
            r_table,
            n_rows,
            n_cols,
            bits: body[n_ids * 4..].to_vec(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pat(s: &str) -> Pattern {
        Pattern::parse(s).unwrap()
    }

    #[test]
    fn star_alone_matches_everything() {
        assert!(pat("*").is_match("名詞,一般,*,*,*,*,*"));
        assert!(pat("*").is_match(""));
        assert!(pat("^*").is_match("x"));
    }

    #[test]
    fn prefix_match_with_optional_caret() {
        for p in ["名詞,数", "^名詞,数", "名詞"] {
            assert!(pat(p).is_match("名詞,数,漢数字,*,*,*,*"), "{p}");
        }
        assert!(!pat("名詞,数").is_match("名詞,一般,*,*,*,*,*"));
        assert!(!pat("詞").is_match("名詞,数"), "先頭一致のみ");
    }

    #[test]
    fn alternation() {
        let p = pat("名詞,数,(アラビア数字|漢数字)");
        assert!(p.is_match("名詞,数,漢数字,*,*,*,*"));
        assert!(p.is_match("名詞,数,アラビア数字,*,*,*,*"));
        assert!(!p.is_match("名詞,数,区切り文字,*,*,*,*"));
        // 選択肢のあとに続くパターンも照合する（バックトラック）
        let p = pat("(動詞|動詞,自立),*,*");
        assert!(p.is_match("動詞,自立,*,*"));
    }

    #[test]
    fn star_inside_element_is_one_or_more_non_comma() {
        let p = pat("助動詞,*,*,*,特殊・デス");
        assert!(p.is_match("助動詞,*,*,*,特殊・デス,基本形,デス"));
        assert!(p.is_match("助動詞,あ,い,う,特殊・デス"));
        assert!(
            !p.is_match("助動詞,,*,*,特殊・デス"),
            "空要素には一致しない"
        );
        assert!(!p.is_match("助動詞,a,b,特殊・デス"), "要素数が違う");
        // `*` はカンマを越えない
        assert!(!pat("名詞,*,漢数字").is_match("名詞,a,b,漢数字"));
    }

    #[test]
    fn end_anchor() {
        let p = pat("助詞,*,*,*,*,*,(ヲ|ニ)$");
        assert!(p.is_match("助詞,格助詞,一般,*,*,*,ヲ"));
        assert!(!p.is_match("助詞,格助詞,一般,*,*,*,ヲヲ"));
    }

    #[test]
    fn bad_patterns_are_errors() {
        assert!(Pattern::parse("(a|b").is_err());
        assert!(Pattern::parse("a)").is_err());
    }

    #[test]
    fn parse_rules_skips_comments_and_validates() {
        let rules = parse_rules("# c\n\n名詞  名詞 false\n* * true\n").unwrap();
        assert_eq!(rules.len(), 2);
        assert!(parse_rules("名詞 名詞").is_err());
        assert!(parse_rules("名詞 名詞 maybe").is_err());
        let err = parse_rules("a b true\nc d e f").unwrap_err().to_string();
        assert!(err.contains("segmenter.def:2"), "{err}");
    }

    /// 検証用に、公開版 `segmenter.def` の代表的な規則を抜き出したもの
    const RULES: &str = "\
名詞,数,アラビア数字 名詞,数,(アラビア数字|漢数字) false
名詞,数,漢数字 名詞,数,アラビア数字 true
記号,(句点|読点|括弧開|括弧閉) * true
* 記号,(句点|読点|括弧開|括弧閉|空白) true
* ^動詞,非自立,*,*,*,*,(あげる|上げる|もらう|あう) true
^助詞,接続助詞  ^動詞,非自立 false
^動詞,自立      ^動詞,非自立 false
副詞,一般,*,*,*,*,よく 動詞,自立,*,*,五段・ラ行,*,なる false
名詞,接尾,サ変接続 動詞,自立,*,*,サ変・スル false
* 助動詞,*,*,*,特殊・デス,基本形,デス true
";

    fn defs() -> Vec<String> {
        [
            "BOS/EOS,*,*,*,*,*,*",
            "名詞,数,アラビア数字,*,*,*,*",
            "名詞,数,漢数字,*,*,*,*",
            "記号,句点,*,*,*,*,。",
            "名詞,接尾,サ変接続,*,*,*,*",
            "動詞,自立,*,*,サ変・スル,基本形,する",
            "助詞,接続助詞,*,*,*,*,て",
            "動詞,非自立,*,*,一段,連用形,みる",
            "動詞,非自立,*,*,五段・ワ行促音便,連用形,もらう",
            "動詞,非自立,*,*,一段,連用形,あげる",
            "副詞,一般,*,*,*,*,よく",
            "動詞,自立,*,*,五段・ラ行,基本形,なる",
            "動詞,自立,*,*,五段・カ行イ音便,基本形,書く",
            "助動詞,*,*,*,特殊・デス,基本形,デス",
            "名詞,一般,*,*,*,*,*",
        ]
        .map(String::from)
        .to_vec()
    }

    fn id_of(defs: &[String], prefix: &str) -> u16 {
        defs.iter().position(|d| d.starts_with(prefix)).unwrap() as u16
    }

    fn table() -> (SegmenterTable, Vec<String>) {
        let defs = defs();
        let t = SegmenterTable::compile(&parse_rules(RULES).unwrap(), &defs).unwrap();
        (t, defs)
    }

    #[test]
    fn representative_rules() {
        let (t, d) = table();
        let id = |p: &str| id_of(&d, p);
        // 数の連続
        assert!(!t.is_boundary(id("名詞,数,アラビア数字"), id("名詞,数,漢数字")));
        assert!(t.is_boundary(id("名詞,数,漢数字"), id("名詞,数,アラビア数字")));
        // サ変名詞 + する
        assert!(!t.is_boundary(id("名詞,接尾,サ変接続"), id("動詞,自立,*,*,サ変")));
        // 接続助詞 / 自立動詞 + 非自立動詞は 1 文節。例外語は境界
        assert!(!t.is_boundary(id("助詞,接続助詞"), id("動詞,非自立,*,*,一段")));
        assert!(!t.is_boundary(id("動詞,自立,*,*,サ変"), id("動詞,非自立,*,*,一段")));
        assert!(t.is_boundary(
            id("助詞,接続助詞"),
            id("動詞,非自立,*,*,五段・ワ行促音便,連用形,もらう")
        ));
        assert!(t.is_boundary(
            id("助詞,接続助詞"),
            id("動詞,非自立,*,*,一段,連用形,あげる")
        ));
        // 副詞 よく + なる
        assert!(!t.is_boundary(id("副詞,一般"), id("動詞,自立,*,*,五段・ラ行")));
        // 句点の前後は境界
        assert!(t.is_boundary(id("名詞,一般"), id("記号,句点")));
        assert!(t.is_boundary(id("記号,句点"), id("名詞,一般")));
        // 規則に一致しなければ境界あり
        assert!(t.is_boundary(id("名詞,一般"), id("動詞,自立,*,*,五段・カ行イ音便")));
        // 一致しないペアの既定値と BOS/EOS
        assert!(t.is_boundary(0, id("名詞,数,漢数字")));
        assert!(t.is_boundary(id("名詞,数,アラビア数字"), 0));
        assert!(t.is_boundary(60000, 1), "範囲外 ID は境界あり");
    }

    #[test]
    fn compressed_table_matches_naive_evaluation() {
        let (t, d) = table();
        let rules = parse_rules(RULES).unwrap();
        for (r, rd) in d.iter().enumerate().skip(1) {
            for (l, ld) in d.iter().enumerate().skip(1) {
                let expected = rules
                    .iter()
                    .find(|x| x.left.is_match(rd) && x.right.is_match(ld))
                    .is_none_or(|x| x.boundary);
                assert_eq!(t.is_boundary(r as u16, l as u16), expected, "{rd} → {ld}");
            }
        }
        // 重複する行・列は畳まれる
        assert!(t.n_rows < d.len() && t.n_cols < d.len());
    }

    #[test]
    fn serialization_round_trip() {
        let (t, _) = table();
        let bytes = t.to_bytes();
        assert_eq!(SegmenterTable::from_bytes(&bytes).unwrap(), t);
        assert!(SegmenterTable::from_bytes(&bytes[..bytes.len() - 1]).is_err());
        assert!(SegmenterTable::from_bytes(&bytes[..4]).is_err());
        // 同値類番号が範囲外
        let mut broken = bytes.clone();
        broken[HEADER_LEN] = 0xff;
        broken[HEADER_LEN + 1] = 0xff;
        assert!(SegmenterTable::from_bytes(&broken).is_err());
    }
}
