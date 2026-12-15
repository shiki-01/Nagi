//! `cargo xtask dict-expand` — 外部の語彙リストから、システム辞書に無い語だけを Mozc 互換の
//! ユーザー辞書 TSV（`読み<TAB>単語<TAB>品詞<TAB>コメント`）として半自動で抽出する。
//!
//! 入力は次の形式（行ごとに自動判定。区切りはタブ、`.csv` はカンマ）:
//!
//! - Mozc の辞書形式 `読み 左ID 右ID コスト 表記`（ID とコストが数字の 5 列以上）
//! - `読み 表記 [品詞|コスト [コスト|コメント]]`（Mozc のユーザー辞書 TSV を含む）
//!
//! 読みはひらがなへ正規化し、使えない行は件数だけ数えて読み飛ばす。重複は最良（最小）コストを残し、
//! `--dict` の既存システム辞書・`--existing-tsv` の既存の追記辞書に載っている `(読み, 表記)` は除く。
//! 品詞が無い行は表記から名詞 / 固有名詞を推定する。

use nagi_dict::{Dictionary, to_hiragana, valid_reading};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// コマンドラインの指定
pub struct Options {
    /// 入力ファイル（複数可）
    pub sources: Vec<PathBuf>,
    /// 既存のシステム辞書（`nagi-dict.bin`）。載っている語は除く
    pub dict: Option<PathBuf>,
    /// 既存の追記辞書（Mozc TSV）。載っている語は除く
    pub existing_tsv: Option<PathBuf>,
    /// 出力先（`dry_run` なら不要）
    pub out: Option<PathBuf>,
    /// 品詞が無く、固有名詞とも推定できない行の品詞
    pub default_pos: String,
    /// 統計だけ出して書き出さない
    pub dry_run: bool,
}

/// 入力 1 行から読み取った語
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parsed {
    /// 読み（ひらがなへ正規化済み）
    pub reading: String,
    /// 表記
    pub surface: String,
    /// 品詞（指定があれば）
    pub pos: Option<String>,
    /// コスト（指定があれば。小さいほど良い）
    pub cost: Option<u32>,
}

/// 抽出の集計
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Summary {
    /// 入力の語の行数（空行・コメントを除く）
    pub total_input: usize,
    /// 不正な行（列不足・読みに使えない文字・表記が不正）
    pub invalid: usize,
    /// システム辞書に既に載っている語
    pub in_dict: usize,
    /// 既存の追記辞書に既に載っている語
    pub in_existing: usize,
    /// 入力内の重複（最良コスト以外）
    pub duplicates: usize,
    /// 新規に追加する語
    pub added: usize,
}

/// 出力する 1 語
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutEntry {
    /// 読み
    pub reading: String,
    /// 表記
    pub surface: String,
    /// 品詞
    pub pos: String,
    /// 並べ替え・重複排除に使ったコスト（無ければ `u32::MAX`）
    pub cost: u32,
}

fn numeric(s: &str) -> Option<u32> {
    let s = s.trim();
    (!s.is_empty() && s.chars().all(|c| c.is_ascii_digit()))
        .then(|| s.parse().ok())
        .flatten()
}

/// 1 行を解析する。`None` は不正な行
fn parse_line(line: &str, comma: bool) -> Option<Parsed> {
    let cols: Vec<&str> = if comma {
        line.split(',').collect()
    } else {
        line.split('\t').collect()
    };
    let (reading, surface, pos, cost) = if cols.len() >= 5
        && numeric(cols[1]).is_some()
        && numeric(cols[2]).is_some()
        && numeric(cols[3]).is_some()
    {
        // Mozc の辞書形式: 読み 左ID 右ID コスト 表記
        (cols[0], cols[4], None, numeric(cols[3]))
    } else if cols.len() >= 2 {
        let third = cols.get(2).map(|c| c.trim()).filter(|c| !c.is_empty());
        let fourth = cols.get(3).map(|c| c.trim()).filter(|c| !c.is_empty());
        match third.and_then(numeric) {
            // 読み 表記 コスト
            Some(cost) => (cols[0], cols[1], None, Some(cost)),
            None => (
                cols[0],
                cols[1],
                third.map(str::to_string),
                fourth.and_then(numeric),
            ),
        }
    } else {
        return None;
    };
    let reading = to_hiragana(reading.trim());
    let surface = surface.trim();
    if !valid_reading(&reading)
        || surface.is_empty()
        || surface.chars().any(char::is_control)
        || surface == reading
    {
        return None;
    }
    Some(Parsed {
        reading,
        surface: surface.to_string(),
        pos,
        cost,
    })
}

/// テキスト全体を解析する。`(語, 不正な行数)` を返す（空行・`#`・`!` の行は数えない）
pub fn parse_text(text: &str, comma: bool) -> (Vec<Parsed>, usize) {
    let mut out = Vec::new();
    let mut invalid = 0;
    for raw in text.lines() {
        let line = raw.trim_end_matches('\r');
        if line.trim().is_empty() || line.starts_with('#') || line.starts_with('!') {
            continue;
        }
        match parse_line(line, comma) {
            Some(p) => out.push(p),
            None => invalid += 1,
        }
    }
    (out, invalid)
}

/// 品詞が無い語の品詞を、表記から安全側に推定する（地名・人名・組織の接尾辞なら固有名詞）
pub fn guess_pos(surface: &str, default_pos: &str) -> String {
    const PROPER_SUFFIXES: &[&str] = &[
        "県",
        "市",
        "区",
        "町",
        "村",
        "郡",
        "駅",
        "川",
        "山",
        "島",
        "湖",
        "空港",
        "大学",
        "株式会社",
        "氏",
        "さん",
        "社",
        "省",
        "庁",
    ];
    let n = surface.chars().count();
    if n >= 2 && PROPER_SUFFIXES.iter().any(|s| surface.ends_with(s)) {
        "固有名詞".to_string()
    } else {
        default_pos.to_string()
    }
}

/// 抽出の本体。`known` に載っている `(読み, 表記)` は `known_in_dict` / `known_in_existing` で数える
pub fn expand(
    parsed: Vec<Parsed>,
    in_dict: impl Fn(&str, &str) -> bool,
    existing: &HashSet<(String, String)>,
    default_pos: &str,
) -> (Vec<OutEntry>, Summary) {
    let mut summary = Summary {
        total_input: parsed.len(),
        ..Summary::default()
    };
    let mut best: HashMap<(String, String), OutEntry> = HashMap::new();
    for p in parsed {
        if in_dict(&p.reading, &p.surface) {
            summary.in_dict += 1;
            continue;
        }
        let key = (p.reading.clone(), p.surface.clone());
        if existing.contains(&key) {
            summary.in_existing += 1;
            continue;
        }
        let cost = p.cost.unwrap_or(u32::MAX);
        let pos = p
            .pos
            .clone()
            .unwrap_or_else(|| guess_pos(&p.surface, default_pos));
        match best.get_mut(&key) {
            Some(cur) => {
                summary.duplicates += 1;
                // 最良（最小）コストを残す。品詞は指定のあるほうを優先する
                if cost < cur.cost {
                    cur.cost = cost;
                    if p.pos.is_some() {
                        cur.pos = pos;
                    }
                }
            }
            None => {
                best.insert(
                    key,
                    OutEntry {
                        reading: p.reading,
                        surface: p.surface,
                        pos,
                        cost,
                    },
                );
            }
        }
    }
    let mut out: Vec<OutEntry> = best.into_values().collect();
    out.sort_by(|a, b| (&a.reading, a.cost, &a.surface).cmp(&(&b.reading, b.cost, &b.surface)));
    summary.added = out.len();
    (out, summary)
}

/// Mozc 互換 TSV（`読み<TAB>単語<TAB>品詞<TAB>コメント`）へ
pub fn to_tsv(entries: &[OutEntry]) -> String {
    let mut s =
        String::from("# nagi dict-expand: 読み\\t単語\\t品詞\\tコメント（Mozc TSV 互換）\n");
    for e in entries {
        s.push_str(&format!(
            "{}\t{}\t{}\tdict-expand\n",
            e.reading, e.surface, e.pos
        ));
    }
    s
}

fn read_text(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{} を読めません: {e}", path.display()))?;
    Ok(nagi_dict::decode_text(&bytes))
}

fn is_csv(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("csv"))
}

/// タスク実行
pub fn run(options: Options) -> Result<(), String> {
    if !options.dry_run && options.out.is_none() {
        return Err("--out（出力先）か --dry-run を指定してください".to_string());
    }
    let mut parsed = Vec::new();
    let mut invalid = 0;
    for path in &options.sources {
        let (p, bad) = parse_text(&read_text(path)?, is_csv(path));
        eprintln!(
            "入力: {}（{} 語・不正 {} 行）",
            path.display(),
            p.len(),
            bad
        );
        parsed.extend(p);
        invalid += bad;
    }
    let existing: HashSet<(String, String)> = match &options.existing_tsv {
        Some(path) => parse_text(&read_text(path)?, false)
            .0
            .into_iter()
            .map(|p| (p.reading, p.surface))
            .collect(),
        None => HashSet::new(),
    };
    let dictionary = match &options.dict {
        Some(path) => Some(
            Dictionary::load(path)
                .map_err(|e| format!("辞書の読み込みに失敗しました {}: {e}", path.display()))?,
        ),
        None => None,
    };
    let (entries, mut summary) = expand(
        parsed,
        |reading, surface| {
            dictionary
                .as_ref()
                .is_some_and(|d| d.lookup(reading).iter().any(|e| e.surface == surface))
        },
        &existing,
        &options.default_pos,
    );
    summary.invalid = invalid;
    summary.total_input += invalid;

    println!("## dict-expand サマリー");
    println!("| 項目 | 件数 |");
    println!("| --- | ---: |");
    println!("| 総入力（語の行） | {} |", summary.total_input);
    println!("| 不正行（除外） | {} |", summary.invalid);
    println!("| システム辞書に登録済み（除外） | {} |", summary.in_dict);
    println!(
        "| 既存の追記辞書に登録済み（除外） | {} |",
        summary.in_existing
    );
    println!("| 入力内の重複（除外） | {} |", summary.duplicates);
    println!("| 新規追加 | {} |", summary.added);

    if options.dry_run {
        eprintln!("--dry-run: 書き出しません");
        return Ok(());
    }
    let out = options.out.as_ref().expect("上で確認済み");
    if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("{} を作れません: {e}", parent.display()))?;
    }
    std::fs::write(out, to_tsv(&entries))
        .map_err(|e| format!("{} に書き出せません: {e}", out.display()))?;
    eprintln!("書き出しました: {}（{} 語）", out.display(), summary.added);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_dict(_: &str, _: &str) -> bool {
        false
    }

    #[test]
    fn parses_two_and_three_and_four_columns_and_normalizes_reading() {
        let text = "# c\n\nカタカナ\t単語A\nひらがな\t単語B\t固有名詞\nよみ\t単語C\t名詞\t12\nよみ\t単語D\t340\n";
        let (p, bad) = parse_text(text, false);
        assert_eq!(bad, 0);
        assert_eq!(p.len(), 4);
        assert_eq!(p[0].reading, "かたかな", "カタカナの読みはひらがなへ");
        assert_eq!(p[1].pos.as_deref(), Some("固有名詞"));
        assert_eq!((p[2].pos.as_deref(), p[2].cost), (Some("名詞"), Some(12)));
        assert_eq!((p[3].pos.as_deref(), p[3].cost), (None, Some(340)));
    }

    #[test]
    fn parses_mozc_dictionary_format_and_csv() {
        let (p, bad) = parse_text("あいう\t1\t2\t3000\t愛雨\n", false);
        assert_eq!(bad, 0);
        assert_eq!((p[0].surface.as_str(), p[0].cost), ("愛雨", Some(3000)));
        let (p, bad) = parse_text("あいう,愛雨,名詞,10\nえお,絵尾\n", true);
        assert_eq!(bad, 0);
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].cost, Some(10));
    }

    #[test]
    fn invalid_lines_are_skipped_and_counted() {
        let text =
            "列不足\n漢字読み\t単語\n\t空の読み\nあ\t\nあい\tあい\nあい\t制\u{7}御\nok\tOK語\n";
        let (p, bad) = parse_text(text, false);
        // 列不足 / 漢字の読み / 読みが空 / 表記が空 / 読み = 表記 / 制御文字
        assert_eq!(bad, 6);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].reading, "ok");
    }

    #[test]
    fn dedup_keeps_best_cost_and_excludes_known() {
        let (parsed, _) = parse_text(
            "あ\t亜\t名詞\t500\nあ\t亜\t名詞\t100\nい\t伊\nう\t宇\nえ\t絵\n",
            false,
        );
        let existing: HashSet<(String, String)> = [("う".to_string(), "宇".to_string())].into();
        let (out, s) = expand(parsed, |r, sf| (r, sf) == ("い", "伊"), &existing, "名詞");
        assert_eq!(
            (
                s.total_input,
                s.in_dict,
                s.in_existing,
                s.duplicates,
                s.added
            ),
            (5, 1, 1, 1, 2)
        );
        assert_eq!(out.len(), 2);
        assert_eq!((out[0].reading.as_str(), out[0].cost), ("あ", 100));
        assert_eq!(out[1].surface, "絵");
    }

    #[test]
    fn pos_is_guessed_conservatively() {
        assert_eq!(guess_pos("神奈川県", "名詞"), "固有名詞");
        assert_eq!(guess_pos("山田さん", "名詞"), "固有名詞");
        assert_eq!(
            guess_pos("県", "名詞"),
            "名詞",
            "接尾辞だけの 1 文字は推定しない"
        );
        assert_eq!(guess_pos("機械学習", "名詞"), "名詞");
        assert_eq!(guess_pos("機械学習", "副詞"), "副詞");
    }

    #[test]
    fn tsv_output_round_trips_through_the_parser_and_handles_empty() {
        let (parsed, _) = parse_text("かな\t仮名\nさと\t佐藤さん\n", false);
        let (out, _) = expand(parsed, no_dict, &HashSet::new(), "名詞");
        let tsv = to_tsv(&out);
        assert!(tsv.starts_with('#'));
        let (back, bad) = parse_text(&tsv, false);
        assert_eq!(bad, 0);
        assert_eq!(back.len(), 2);
        assert!(
            back.iter()
                .any(|p| p.surface == "佐藤さん" && p.pos.as_deref() == Some("固有名詞"))
        );
        // 空入力
        let (out, s) = expand(Vec::new(), no_dict, &HashSet::new(), "名詞");
        assert!(out.is_empty());
        assert_eq!(s, Summary::default());
        assert_eq!(parse_text("", false), (Vec::new(), 0));
    }

    #[test]
    fn run_writes_file_and_dry_run_does_not() {
        let dir = std::env::temp_dir().join(format!("nagi-dict-expand-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("src.tsv");
        std::fs::write(&src, "あ\t亜\nあ\t亜\n不正\n").unwrap();
        let out = dir.join("out").join("o.tsv");
        let opts = |dry_run, out: Option<PathBuf>| Options {
            sources: vec![src.clone()],
            dict: None,
            existing_tsv: None,
            out,
            default_pos: "名詞".into(),
            dry_run,
        };
        run(opts(true, Some(out.clone()))).unwrap();
        assert!(!out.exists());
        assert!(run(opts(false, None)).is_err());
        run(opts(false, Some(out.clone()))).unwrap();
        let text = std::fs::read_to_string(&out).unwrap();
        assert_eq!(text.lines().filter(|l| !l.starts_with('#')).count(), 1);
        assert!(
            run(Options {
                sources: vec![dir.join("missing.tsv")],
                ..opts(true, None)
            })
            .is_err()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
