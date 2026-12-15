//! `cargo xtask export-finetune-data` — 利用者の学習データ・ユーザー辞書（と任意の評価 TSV）から、
//! 自前の fine-tune 用データセット（JSONL）を書き出す。
//!
//! - 入力: `<user-dir>/learning.tsv`（`#nagi-learn` 形式）、`<user-dir>/user_dict/*.tsv`（Mozc TSV）、
//!   任意の評価 TSV（Mozc の `evaluation.tsv` の `Conversion Expected` 行、または `読み<TAB>表記`）
//! - 学習データは `(読み, 表記)` ごとに出現回数を合算し、`--min-count` 未満を除く
//! - `--redact-pii`（既定 ON）: メールアドレス・電話番号・長い数字列・URL・郵便記号を含む語を除く
//! - 出力形式: `zenz`（zenz-v3.1 の推論時プロンプトと同じ構造）/ `chatml`（Qwen 系 SFT）/ `jsonl`（素の項目）
//!
//! 学習ファイルは左文脈をハッシュでしか持たないため、左文脈は空で出す（復元できない）。
//! 出力は利用者の入力内容を含むので、共有・公開する前に必ず目視で確認すること。

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

/// 出力形式
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Format {
    /// `{"prompt": ..., "completion": ...}`（zenz-v3.1 のプロンプト構造）
    Zenz,
    /// `{"messages": [system, user, assistant]}`
    Chatml,
    /// `{"left_context", "reading", "surface", "source", "count"}`
    Jsonl,
}

/// コマンドラインの指定
pub struct Options {
    /// 利用者ディレクトリ（`learning.tsv`・`user_dict/*.tsv`）
    pub user_dir: PathBuf,
    /// 追加の評価 TSV
    pub eval_tsv: Option<PathBuf>,
    /// 出力形式
    pub format: Format,
    /// 学習データの最小出現回数
    pub min_count: u32,
    /// 個人情報らしき語を除くか
    pub redact_pii: bool,
    /// 出力先（`dry_run` なら不要）
    pub out: Option<PathBuf>,
    /// 件数だけ表示して書き出さない
    pub dry_run: bool,
}

/// 語の出所
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Source {
    /// 学習ファイル
    Learning,
    /// ユーザー辞書
    UserDict,
    /// 評価 TSV
    Eval,
}

impl Source {
    fn as_str(self) -> &'static str {
        match self {
            Source::Learning => "learning",
            Source::UserDict => "user_dict",
            Source::Eval => "eval",
        }
    }
}

/// 1 件の学習例
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Example {
    /// 左文脈（学習ファイルからは復元できないので空）
    pub left_context: String,
    /// 読み（ひらがな）
    pub reading: String,
    /// 表記
    pub surface: String,
    /// 出所
    pub source: Source,
    /// 出現回数
    pub count: u32,
}

/// 除外の内訳
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Stats {
    /// 読み込んだ行（語）の数
    pub total: usize,
    /// 不正な行
    pub invalid: usize,
    /// 出現回数が `min_count` 未満
    pub low_count: usize,
    /// URL を含む
    pub url: usize,
    /// メールアドレスを含む
    pub email: usize,
    /// 電話番号らしい
    pub phone: usize,
    /// 長い数字列・郵便記号を含む
    pub long_number: usize,
    /// 他の出所・行と重複
    pub duplicates: usize,
    /// 書き出す件数
    pub kept: usize,
}

/// 個人情報らしさの種別
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pii {
    /// URL
    Url,
    /// メールアドレス
    Email,
    /// 電話番号
    Phone,
    /// 長い数字列・郵便記号
    LongNumber,
}

fn digit_value(c: char) -> Option<u32> {
    match c {
        '0'..='9' => Some(c as u32 - '0' as u32),
        '０'..='９' => Some(c as u32 - '０' as u32),
        _ => None,
    }
}

/// 個人情報らしい語か。`text` は読み・表記をつなげたもの
pub fn detect_pii(text: &str) -> Option<Pii> {
    let lower = text.to_lowercase();
    if ["http://", "https://", "ftp://", "www."]
        .iter()
        .any(|p| lower.contains(p))
    {
        return Some(Pii::Url);
    }
    if let Some(at) = lower.find('@')
        && lower[at + 1..].contains('.')
        && at > 0
    {
        return Some(Pii::Email);
    }
    // 数字の連なり（電話番号の区切りを許す）と、区切りなしの長い連なり
    let mut run_digits = 0usize;
    let mut plain_run = 0usize;
    let mut max_run = 0usize;
    let mut max_plain = 0usize;
    for c in text.chars() {
        if digit_value(c).is_some() {
            run_digits += 1;
            plain_run += 1;
        } else if matches!(
            c,
            '-' | '‐' | '−' | 'ー' | '(' | ')' | '（' | '）' | ' ' | '　'
        ) {
            plain_run = 0;
        } else {
            run_digits = 0;
            plain_run = 0;
        }
        max_run = max_run.max(run_digits);
        max_plain = max_plain.max(plain_run);
    }
    if max_run >= 10 {
        return Some(Pii::Phone);
    }
    if max_plain >= 7 || text.contains('〒') {
        return Some(Pii::LongNumber);
    }
    None
}

/// 学習ファイル（`#nagi-learn` 形式）から `(読み, 表記, 回数)` を読む。不正な行は数を返す
pub fn parse_learning(text: &str) -> (Vec<(String, String, u32)>, usize) {
    let mut out = Vec::new();
    let mut invalid = 0;
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim_end_matches('\r');
        if line.trim().is_empty() || (i == 0 && line.starts_with("#nagi-learn")) {
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        let count = cols.get(3).and_then(|c| c.trim().parse::<u32>().ok());
        match (cols.len() >= 4, count) {
            (true, Some(count)) if !cols[0].is_empty() && !cols[1].is_empty() => {
                out.push((cols[0].to_string(), cols[1].to_string(), count));
            }
            _ => invalid += 1,
        }
    }
    (out, invalid)
}

/// Mozc TSV / 評価 TSV から `(読み, 表記)` を読む。
/// `評価 TSV`（`Conversion Expected` の行のみ使う）・`読み<TAB>表記[<TAB>品詞...]` の両方を受ける
pub fn parse_pairs(text: &str) -> (Vec<(String, String)>, usize) {
    let mut out = Vec::new();
    let mut invalid = 0;
    for raw in text.lines() {
        let line = raw.trim_end_matches('\r');
        if line.trim().is_empty() || line.starts_with('#') || line.starts_with('!') {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() >= 5 && cols[3].starts_with("Conversion") {
            // Mozc evaluation.tsv: id, 読み, 期待順位, コマンド, 引数（表記）
            if cols[3] == "Conversion Expected" && !cols[1].is_empty() && !cols[4].is_empty() {
                out.push((
                    nagi_dict::to_hiragana(cols[1].trim()),
                    cols[4].trim().to_string(),
                ));
            }
            continue;
        }
        if cols.len() >= 2 && !cols[0].trim().is_empty() && !cols[1].trim().is_empty() {
            out.push((
                nagi_dict::to_hiragana(cols[0].trim()),
                cols[1].trim().to_string(),
            ));
        } else {
            invalid += 1;
        }
    }
    (out, invalid)
}

/// 学習例を組み立てる。学習データは `(読み, 表記)` ごとに回数を合算してから `min_count` で絞る。
/// 同じ `(読み, 表記)` は出所の優先（学習 > ユーザー辞書 > 評価）で 1 件にする
pub fn build_examples(
    learning: Vec<(String, String, u32)>,
    user_dict: Vec<(String, String)>,
    eval: Vec<(String, String)>,
    min_count: u32,
    redact_pii: bool,
    mut stats: Stats,
) -> (Vec<Example>, Stats) {
    stats.total += learning.len() + user_dict.len() + eval.len();
    let mut merged: BTreeMap<(String, String), u32> = BTreeMap::new();
    for (r, s, c) in learning {
        match merged.entry((r, s)) {
            std::collections::btree_map::Entry::Occupied(mut e) => {
                stats.duplicates += 1;
                *e.get_mut() = e.get().saturating_add(c);
            }
            std::collections::btree_map::Entry::Vacant(e) => {
                e.insert(c);
            }
        }
    }
    let mut candidates: Vec<(Source, String, String, u32)> = Vec::new();
    for ((r, s), c) in merged {
        if c < min_count {
            stats.low_count += 1;
        } else {
            candidates.push((Source::Learning, r, s, c));
        }
    }
    candidates.extend(
        user_dict
            .into_iter()
            .map(|(r, s)| (Source::UserDict, r, s, 1)),
    );
    candidates.extend(eval.into_iter().map(|(r, s)| (Source::Eval, r, s, 1)));

    let mut seen: HashSet<(String, String)> = HashSet::new();
    let mut out = Vec::new();
    for (source, reading, surface, count) in candidates {
        if surface.chars().any(char::is_control) || reading.chars().any(char::is_control) {
            stats.invalid += 1;
            continue;
        }
        if redact_pii && let Some(kind) = detect_pii(&format!("{reading} {surface}")) {
            match kind {
                Pii::Url => stats.url += 1,
                Pii::Email => stats.email += 1,
                Pii::Phone => stats.phone += 1,
                Pii::LongNumber => stats.long_number += 1,
            }
            continue;
        }
        if !seen.insert((reading.clone(), surface.clone())) {
            stats.duplicates += 1;
            continue;
        }
        out.push(Example {
            left_context: String::new(),
            reading,
            surface,
            source,
            count,
        });
    }
    stats.kept = out.len();
    (out, stats)
}

fn hiragana_to_katakana(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\u{3041}'..='\u{3096}' => char::from_u32(c as u32 + 0x60).unwrap_or(c),
            _ => c,
        })
        .collect()
}

fn take_last_chars(s: &str, n: usize) -> String {
    let count = s.chars().count();
    s.chars().skip(count.saturating_sub(n)).collect()
}

/// ChatML の system 文（再ランクのプロンプトと同じ）
const CHATML_SYSTEM: &str =
    "あなたは日本語のかな漢字変換器です。読みに対する最も自然な表記だけを出力します。";

/// 1 件を JSONL の 1 行（改行なし）にする。`zenz` はコアの `ZenzV3Adapter` と同じ構造
/// （左文脈は末尾 40 文字 → `U+EE02`、読みはカタカナで `U+EE00` … `U+EE01`）
pub fn to_json_line(e: &Example, format: Format) -> String {
    let value = match format {
        Format::Zenz => {
            let mut prompt = String::new();
            if !e.left_context.is_empty() {
                prompt.push('\u{EE02}');
                prompt.push_str(&take_last_chars(&e.left_context, 40));
            }
            prompt.push('\u{EE00}');
            prompt.push_str(&hiragana_to_katakana(&e.reading));
            prompt.push('\u{EE01}');
            serde_json::json!({"prompt": prompt, "completion": e.surface})
        }
        Format::Chatml => {
            let user = if e.left_context.is_empty() {
                format!("読み: {}", e.reading)
            } else {
                format!("直前の文章: {}\n読み: {}", e.left_context, e.reading)
            };
            serde_json::json!({"messages": [
                {"role": "system", "content": CHATML_SYSTEM},
                {"role": "user", "content": user},
                {"role": "assistant", "content": e.surface},
            ]})
        }
        Format::Jsonl => serde_json::json!({
            "left_context": e.left_context,
            "reading": e.reading,
            "surface": e.surface,
            "source": e.source.as_str(),
            "count": e.count,
        }),
    };
    value.to_string()
}

fn read_utf8(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{} を読めません: {e}", path.display()))?;
    Ok(nagi_dict::decode_text(&bytes))
}

/// ユーザー辞書ディレクトリの `*.tsv` を（名前順に）読む
fn read_user_dict_dir(dir: &Path) -> Result<(Vec<(String, String)>, usize), String> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Ok((Vec::new(), 0));
    };
    let mut files: Vec<PathBuf> = rd
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("tsv")))
        .collect();
    files.sort();
    let (mut all, mut invalid) = (Vec::new(), 0);
    for f in files {
        let (p, bad) = parse_pairs(&read_utf8(&f)?);
        all.extend(p);
        invalid += bad;
    }
    Ok((all, invalid))
}

/// タスク実行
pub fn run(options: Options) -> Result<(), String> {
    if !options.dry_run && options.out.is_none() {
        return Err("--out（出力先）か --dry-run を指定してください".to_string());
    }
    let mut stats = Stats::default();

    let learning_path = options.user_dir.join("learning.tsv");
    let learning = if learning_path.is_file() {
        let (rows, bad) = parse_learning(&read_utf8(&learning_path)?);
        stats.invalid += bad;
        rows
    } else {
        eprintln!("学習ファイルがありません: {}", learning_path.display());
        Vec::new()
    };
    let (user_dict, bad) = read_user_dict_dir(&options.user_dir.join("user_dict"))?;
    stats.invalid += bad;
    let eval = match &options.eval_tsv {
        Some(path) => {
            let (p, bad) = parse_pairs(&read_utf8(path)?);
            stats.invalid += bad;
            p
        }
        None => Vec::new(),
    };

    let (examples, stats) = build_examples(
        learning,
        user_dict,
        eval,
        options.min_count,
        options.redact_pii,
        stats,
    );

    println!("## export-finetune-data サマリー");
    println!("| 項目 | 件数 |");
    println!("| --- | ---: |");
    println!("| 読み込んだ語（行） | {} |", stats.total);
    println!("| 不正行（除外） | {} |", stats.invalid);
    println!(
        "| 出現回数 {} 未満（除外） | {} |",
        options.min_count, stats.low_count
    );
    println!("| URL（除外） | {} |", stats.url);
    println!("| メールアドレス（除外） | {} |", stats.email);
    println!("| 電話番号（除外） | {} |", stats.phone);
    println!("| 長い数字列・郵便記号（除外） | {} |", stats.long_number);
    println!("| 重複（除外） | {} |", stats.duplicates);
    println!("| 書き出し | {} |", stats.kept);

    if options.dry_run {
        eprintln!("--dry-run: 書き出しません");
        return Ok(());
    }
    let out = options.out.as_ref().expect("上で確認済み");
    if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("{} を作れません: {e}", parent.display()))?;
    }
    let mut body = String::new();
    for e in &examples {
        body.push_str(&to_json_line(e, options.format));
        body.push('\n');
    }
    std::fs::write(out, body).map_err(|e| format!("{} に書き出せません: {e}", out.display()))?;
    eprintln!("書き出しました: {}（{} 件）", out.display(), examples.len());
    eprintln!("注意: 出力には入力内容が含まれます。共有する前に目視で確認してください。");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn build(
        learning: &[(&str, &str, u32)],
        user: &[(&str, &str)],
        eval: &[(&str, &str)],
        min_count: u32,
        redact: bool,
    ) -> (Vec<Example>, Stats) {
        build_examples(
            learning
                .iter()
                .map(|(r, s, c)| (r.to_string(), s.to_string(), *c))
                .collect(),
            user.iter()
                .map(|(r, s)| (r.to_string(), s.to_string()))
                .collect(),
            eval.iter()
                .map(|(r, s)| (r.to_string(), s.to_string()))
                .collect(),
            min_count,
            redact,
            Stats::default(),
        )
    }

    #[test]
    fn pii_filter_detects_each_kind() {
        assert_eq!(detect_pii("めーる taro@example.com"), Some(Pii::Email));
        assert_eq!(detect_pii("さいと https://example.com/a"), Some(Pii::Url));
        assert_eq!(detect_pii("www.example.com"), Some(Pii::Url));
        assert_eq!(detect_pii("でんわ 090-1234-5678"), Some(Pii::Phone));
        assert_eq!(detect_pii("でんわ 03(1234)5678"), Some(Pii::Phone));
        assert_eq!(detect_pii("ばんごう 1234567"), Some(Pii::LongNumber));
        assert_eq!(detect_pii("ばんごう １２３４５６７"), Some(Pii::LongNumber));
        assert_eq!(detect_pii("ゆうびん 〒100"), Some(Pii::LongNumber));
        // 通常の語・短い数字・@ だけは除外しない
        assert_eq!(detect_pii("きょう 今日"), None);
        assert_eq!(detect_pii("ねんど 2026年"), None);
        assert_eq!(detect_pii("あっと @ でぃー"), None);
        assert_eq!(detect_pii("あいう 123-45"), None);
    }

    #[test]
    fn learning_counts_are_merged_then_thresholded() {
        let (ex, st) = build(
            &[
                ("きょう", "今日", 1),
                ("きょう", "今日", 1),
                ("あした", "明日", 1),
            ],
            &[],
            &[],
            2,
            true,
        );
        assert_eq!(ex.len(), 1);
        assert_eq!((ex[0].surface.as_str(), ex[0].count), ("今日", 2));
        assert_eq!((st.low_count, st.duplicates, st.kept), (1, 1, 1));
        // min_count = 1 なら両方残る
        assert_eq!(
            build(&[("あした", "明日", 1)], &[], &[], 1, true).0.len(),
            1
        );
    }

    #[test]
    fn pii_is_excluded_only_when_redacting_and_counted() {
        let rows = [
            ("めーる", "a@b.com", 5),
            ("さいと", "https://x.jp", 5),
            ("でんわ", "090-1234-5678", 5),
            ("ばんごう", "12345678", 5),
            ("ふつう", "普通", 5),
        ];
        let (ex, st) = build(&rows, &[], &[], 2, true);
        assert_eq!(ex.len(), 1);
        assert_eq!(
            (st.email, st.url, st.phone, st.long_number, st.kept),
            (1, 1, 1, 1, 1)
        );
        let (ex, _) = build(&rows, &[], &[], 2, false);
        assert_eq!(ex.len(), 5);
    }

    #[test]
    fn sources_are_prioritized_and_deduplicated() {
        let (ex, st) = build(
            &[("あ", "亜", 3)],
            &[("あ", "亜"), ("い", "伊")],
            &[("い", "伊"), ("う", "宇")],
            2,
            true,
        );
        let got: Vec<(&str, Source)> = ex.iter().map(|e| (e.surface.as_str(), e.source)).collect();
        assert_eq!(
            got,
            vec![
                ("亜", Source::Learning),
                ("伊", Source::UserDict),
                ("宇", Source::Eval)
            ]
        );
        assert_eq!(st.duplicates, 2);
    }

    #[test]
    fn empty_and_malformed_inputs_are_tolerated() {
        let (ex, st) = build(&[], &[], &[], 2, true);
        assert!(ex.is_empty());
        assert_eq!(st, Stats::default());
        let (rows, bad) = parse_learning(
            "#nagi-learn\tv1\tgen=3\nきょう\t今日\t0000000000000000\t2\t1000\tlearned\nbroken\n\nいく\t行く\t0\tx\t1\tl\n",
        );
        assert_eq!(rows, vec![("きょう".to_string(), "今日".to_string(), 2)]);
        assert_eq!(bad, 2);
        assert_eq!(parse_learning(""), (Vec::new(), 0));
        assert_eq!(parse_pairs(""), (Vec::new(), 0));
    }

    #[test]
    fn parses_mozc_user_dict_and_evaluation_tsv() {
        let (p, bad) = parse_pairs("# c\nカナ\t仮名\t名詞\tcomment\nだけ\n");
        assert_eq!(p, vec![("かな".to_string(), "仮名".to_string())]);
        assert_eq!(bad, 1);
        let eval =
            "1\tきょうは\t1\tConversion Expected\t今日は\n2\tx\t1\tConversion Not Expected\t悪\n";
        let (p, _) = parse_pairs(eval);
        assert_eq!(p, vec![("きょうは".to_string(), "今日は".to_string())]);
    }

    fn ex(left: &str) -> Example {
        Example {
            left_context: left.into(),
            reading: "きょう".into(),
            surface: "今日".into(),
            source: Source::Learning,
            count: 3,
        }
    }

    #[test]
    fn three_formats_produce_valid_json_with_expected_shape() {
        let line = to_json_line(&ex(""), Format::Zenz);
        let v: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(v["prompt"], "\u{EE00}キョウ\u{EE01}");
        assert_eq!(v["completion"], "今日");
        // 左文脈つきは U+EE02 を前置し、末尾 40 文字に切る
        let long = "あ".repeat(50);
        let v: Value = serde_json::from_str(&to_json_line(&ex(&long), Format::Zenz)).unwrap();
        let prompt = v["prompt"].as_str().unwrap();
        assert!(prompt.starts_with('\u{EE02}'));
        assert_eq!(prompt.chars().filter(|&c| c == 'あ').count(), 40);

        let v: Value = serde_json::from_str(&to_json_line(&ex("昨日は"), Format::Chatml)).unwrap();
        let m = v["messages"].as_array().unwrap();
        assert_eq!(m.len(), 3);
        assert_eq!(
            [&m[0]["role"], &m[1]["role"], &m[2]["role"]],
            ["system", "user", "assistant"]
        );
        assert!(m[1]["content"].as_str().unwrap().contains("昨日は"));
        assert_eq!(m[2]["content"], "今日");

        let v: Value = serde_json::from_str(&to_json_line(&ex(""), Format::Jsonl)).unwrap();
        assert_eq!(v["reading"], "きょう");
        assert_eq!(v["surface"], "今日");
        assert_eq!(v["source"], "learning");
        assert_eq!(v["count"], 3);
        assert_eq!(v["left_context"], "");
        // 1 行（改行を含まない）
        assert!(!line.contains('\n'));
    }

    #[test]
    fn run_end_to_end_with_dry_run_and_output() {
        let dir = std::env::temp_dir().join(format!("nagi-finetune-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("user_dict")).unwrap();
        std::fs::write(
            dir.join("learning.tsv"),
            "#nagi-learn\tv1\tgen=0\nきょう\t今日\t0000000000000000\t3\t1\tlearned\nめーる\ta@b.com\t0000000000000000\t9\t1\tlearned\n",
        )
        .unwrap();
        std::fs::write(dir.join("user_dict").join("a.tsv"), "かな\t仮名\t名詞\n").unwrap();
        let out = dir.join("o").join("out.jsonl");
        let opts = |dry_run: bool, out: Option<PathBuf>, format| Options {
            user_dir: dir.clone(),
            eval_tsv: None,
            format,
            min_count: 2,
            redact_pii: true,
            out,
            dry_run,
        };
        run(opts(true, Some(out.clone()), Format::Jsonl)).unwrap();
        assert!(!out.exists());
        assert!(run(opts(false, None, Format::Jsonl)).is_err());
        run(opts(false, Some(out.clone()), Format::Jsonl)).unwrap();
        let lines: Vec<Value> = std::fs::read_to_string(&out)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0]["source"], "learning");
        assert_eq!(lines[1]["source"], "user_dict");
        // ユーザーディレクトリが空でも落ちない
        let empty = dir.join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        run(Options {
            user_dir: empty,
            ..opts(true, None, Format::Zenz)
        })
        .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
