//! Nagi ローマ字変換: Mozc 互換 TSV テーブルと入力バッファ（Composer）。

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// 句読点の表記スタイル設定
pub enum PunctuationStyle {
    /// 日本語スタイル: 、。
    Japanese,
    /// 西欧スタイル: ，．
    Western,
    /// 混合スタイル: ，。
    Mixed,
}

impl PunctuationStyle {
    /// 設定文字列からスタイルを解析する
    pub fn from_config_str(s: &str) -> Option<Self> {
        match s {
            "、。" => Some(PunctuationStyle::Japanese),
            "，．" => Some(PunctuationStyle::Western),
            "，。" => Some(PunctuationStyle::Mixed),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Error)]
#[error("ローマ字テーブルパースエラー")]
/// ローマ字テーブルパースエラー
pub enum TableError {
    /// 列数が不足しています
    #[error("行{line}: 列数が不足しています（{got}列、最小2列必要）")]
    InsufficientColumns {
        /// エラーが発生した行番号
        line: usize,
        /// 実際の列数
        got: usize,
    },

    /// 入力キーが重複しています
    #[error("行{line}: 入力が重複しています（'{input}'）")]
    DuplicateInput {
        /// エラーが発生した行番号
        line: usize,
        /// 重複した入力キー
        input: String,
    },
}

#[derive(Debug, Clone)]
/// ローマ字変換テーブル
pub struct RomajiTable {
    // 入力 -> (出力, 保留) のマッピング
    entries: HashMap<String, (String, String)>,
    // どれかのエントリの真の接頭辞（空でない）の集合。`has_longer_prefix` を全エントリの走査なしで答える
    prefixes: HashSet<String>,
}

/// エントリのキーの真の接頭辞（空でない）を全部集める
fn proper_prefixes(entries: &HashMap<String, (String, String)>) -> HashSet<String> {
    let mut prefixes = HashSet::new();
    for key in entries.keys() {
        for (i, _) in key.char_indices().skip(1) {
            prefixes.insert(key[..i].to_string());
        }
    }
    prefixes
}

impl RomajiTable {
    /// 標準ローマ字テーブルを取得する（キャッシュ済み）
    pub fn standard() -> Arc<Self> {
        // lazy_static や once_cell のような仕組みがなければ毎回パースするが、
        // 本来なら Arc<OnceLock> などで初回のみパースする想定
        let tsv = include_str!("../../../config/romaji/standard.tsv");
        Self::from_tsv(tsv)
            .expect("標準ローマ字テーブルのパースに失敗しました")
            .into()
    }

    /// TSV 形式のテーブルをパースする
    pub fn from_tsv(src: &str) -> Result<Self, TableError> {
        let mut entries = HashMap::new();

        for (line_num, line) in src.lines().enumerate() {
            let line_idx = line_num + 1;

            // コメント行と空行をスキップ
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }

            // タブで分割
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() < 2 {
                return Err(TableError::InsufficientColumns {
                    line: line_idx,
                    got: parts.len(),
                });
            }

            let input = parts[0].to_string();
            let output = parts[1].to_string();
            let pending = parts.get(2).map(|s| s.to_string()).unwrap_or_default();

            // 入力の重複チェック
            if entries.contains_key(&input) {
                return Err(TableError::DuplicateInput {
                    line: line_idx,
                    input,
                });
            }

            entries.insert(input, (output, pending));
        }

        let prefixes = proper_prefixes(&entries);
        Ok(RomajiTable { entries, prefixes })
    }

    /// 句読点スタイルを適用した新しいテーブルを生成する
    pub fn with_punctuation(&self, style: PunctuationStyle) -> Self {
        let mut entries = self.entries.clone();

        match style {
            PunctuationStyle::Japanese => {
                // デフォルト値、特に変更する必要なし（標準テーブルは日本語スタイル）
                entries.insert(",".to_string(), ("、".to_string(), "".to_string()));
                entries.insert(".".to_string(), ("。".to_string(), "".to_string()));
            }
            PunctuationStyle::Western => {
                entries.insert(",".to_string(), ("，".to_string(), "".to_string()));
                entries.insert(".".to_string(), ("．".to_string(), "".to_string()));
            }
            PunctuationStyle::Mixed => {
                entries.insert(",".to_string(), ("，".to_string(), "".to_string()));
                entries.insert(".".to_string(), ("。".to_string(), "".to_string()));
            }
        }

        let prefixes = proper_prefixes(&entries);
        RomajiTable { entries, prefixes }
    }

    /// テーブルの全エントリ `(入力, 出力, 保留)`（順不同。曖昧入力が仮名→ローマ字の逆引きを作るために使う）
    pub fn entries(&self) -> impl Iterator<Item = (&str, &str, &str)> {
        self.entries
            .iter()
            .map(|(input, (output, pending))| (input.as_str(), output.as_str(), pending.as_str()))
    }

    /// テーブルから入力に対応する出力と保留を取得する
    fn get(&self, input: &str) -> Option<(String, String)> {
        self.entries.get(input).cloned()
    }

    /// 入力がテーブルのいずれかのエントリの接頭辞であり、かつそれより長いエントリが存在するかを検査
    fn has_longer_prefix(&self, input: &str) -> bool {
        if input.is_empty() {
            return !self.entries.is_empty();
        }
        self.prefixes.contains(input)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
/// ローマ字変換器の出力
pub enum Emit {
    /// テーブルで変換された仮名等
    Converted(String),
    /// テーブルに無く素通しした文字
    Raw(char),
}

#[derive(Debug, Clone)]
/// ローマ字→ひらがな変換器
pub struct RomajiConverter {
    table: Arc<RomajiTable>,
    buffer: String,
    /// 直前の `feed` の巻き戻し情報（G-49）。巻き戻せる `feed` の直後だけ Some
    last: Option<Rollback>,
}

#[derive(Debug, Clone)]
/// 直前の `feed` を取り消すための情報
struct Rollback {
    /// `feed` する前の保留
    prev_buffer: String,
    /// `feed` が出力した文字数（Unicode スカラー）
    emitted_chars: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// `RomajiConverter::backspace` の結果
pub enum Backspace {
    /// 保留が無く、直前の `feed` の巻き戻しもできない（呼び出し側が確定済みの文字を消す）
    Nothing,
    /// 保留の末尾 1 文字を削除した
    Pending,
    /// 直前の `feed` を取り消した。保留は `feed` 前に戻ったので、
    /// 呼び出し側は直前の `feed` が出力した末尾の `retract` 文字を消すこと
    Rollback {
        /// 消すべき出力の文字数
        retract: usize,
    },
}

impl RomajiConverter {
    /// 新しい変換器を生成する
    pub fn new(table: Arc<RomajiTable>) -> Self {
        RomajiConverter {
            table,
            buffer: String::new(),
            last: None,
        }
    }

    /// 1 文字入力し、変換結果を返す（出力が無ければ空 Vec）
    ///
    /// 不一致で確定（Raw の素通し）が起きた場合と、確定の後に保留が残る場合
    /// （促音 `kk`→っ+k、`nk`→ん+k など）は、直後の `backspace` で `feed` 前の状態に戻せる。
    pub fn feed(&mut self, ch: char) -> Vec<Emit> {
        let prev_buffer = self.buffer.clone();
        self.last = None;
        self.buffer.push(ch);

        let mut result = Vec::new();

        // 最長一致アルゴリズム
        loop {
            // バッファと完全一致するエントリがあるか
            let exact_match = self.table.get(&self.buffer);
            // バッファを接頭辞とするより長いエントリがあるか
            let has_longer = self.table.has_longer_prefix(&self.buffer);

            if let Some((output, pending)) = exact_match.as_ref().filter(|_| !has_longer) {
                // 完全一致があり、より長い候補がない → emit
                result.push(Emit::Converted(output.clone()));
                self.buffer = pending.clone();
                break;
            }

            // 長い候補がまだあるなら待つ
            if has_longer {
                break;
            }

            // 完全一致がないし、接頭辞でもない → 先頭 1 文字を emit
            if self.buffer.is_empty() {
                break;
            }

            let first_char = self.buffer.chars().next().unwrap();
            result.push(Emit::Raw(first_char));
            self.buffer.remove(0);
        }

        let any_raw = result.iter().any(|e| matches!(e, Emit::Raw(_)));
        if any_raw || (!result.is_empty() && !self.buffer.is_empty()) {
            let emitted_chars = result
                .iter()
                .map(|e| match e {
                    Emit::Converted(t) => t.chars().count(),
                    Emit::Raw(_) => 1,
                })
                .sum();
            self.last = Some(Rollback {
                prev_buffer,
                emitted_chars,
            });
        }

        result
    }

    /// 表示用の保留ローマ字を取得
    pub fn pending(&self) -> &str {
        &self.buffer
    }

    /// 保留を `pending` に置き換える（Backspace で残った未変換の断片を保留に戻す。履歴は破棄）
    fn restore_pending(&mut self, pending: &str) {
        self.buffer = pending.to_string();
        self.last = None;
    }

    /// `input` が、より長いエントリが存在する有効な接頭辞か（保留として続きを待てるか）
    fn is_pending_prefix(&self, input: &str) -> bool {
        !input.is_empty() && self.table.has_longer_prefix(input)
    }

    /// 何かバッファにあるかを確認
    pub fn has_pending(&self) -> bool {
        !self.buffer.is_empty()
    }

    /// 保留を確定させる（"n"→ん 等）
    pub fn flush(&mut self) -> Vec<Emit> {
        self.last = None;
        let mut result = Vec::new();

        if self.buffer == "n" {
            // 単独の n は ん に変換
            result.push(Emit::Converted("ん".to_string()));
            self.buffer.clear();
        } else if !self.buffer.is_empty() {
            // その他の保留は Raw で 1 文字ずつ emit
            for ch in self.buffer.chars() {
                result.push(Emit::Raw(ch));
            }
            self.buffer.clear();
        }

        result
    }

    /// Backspace: 直前のキー入力の取り消し（G-49）
    ///
    /// 直前の `feed` が巻き戻せる形（不一致の確定など）なら、保留を `feed` 前に戻す。
    /// それ以外は保留の末尾 1 文字を削除する。履歴は直前の 1 キー分のみで、使うと消える
    pub fn backspace(&mut self) -> Backspace {
        if let Some(last) = self.last.take() {
            self.buffer = last.prev_buffer;
            return Backspace::Rollback {
                retract: last.emitted_chars,
            };
        }
        if self.buffer.pop().is_some() {
            Backspace::Pending
        } else {
            Backspace::Nothing
        }
    }

    /// バッファをクリアする
    pub fn clear(&mut self) {
        self.buffer.clear();
        self.last = None;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// Shift キー時の英字処理モード
pub enum ShiftLetterMode {
    /// Shift+英字以降の小文字も英字のまま（`Nagi`）
    LiteralContinue,
    /// Shift+英字のみ大文字、直後の小文字は日本語変換
    SingleUpper,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// セグメントの種類
pub enum PieceKind {
    /// 日本語
    Japanese,
    /// 英数・記号・数字（変換しない）
    Literal,
}

#[derive(Debug, Clone, PartialEq, Eq)]
/// 入力バッファの単位
pub struct Piece {
    /// セグメントの種類
    pub kind: PieceKind,
    /// テキスト
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
/// 実際に打たれた 1 打鍵（曖昧入力が「実際の打鍵列」から打ち間違いを推定するための記録）
pub struct Stroke {
    /// 打たれた ASCII 文字（キーの ID）
    pub ch: char,
    /// タッチ位置（押されたキーの矩形内の相対位置。左上が (0, 0)、右下が (1, 1)）。
    /// 物理キーボードや座標を送らないフロントでは `None`
    pub touch: Option<(f32, f32)>,
    /// かな 12 キーのフリック（角度[度]、距離[キー幅]）。`ch` が打たれたかな（非 ASCII）のとき、
    /// その文字を出したフリックの様子。曖昧入力が、方向の閾値に近いフリックを隣の方向と取り違えた
    /// 可能性として使う
    pub flick: Option<(f32, f32)>,
}

impl Stroke {
    /// 座標なしの打鍵
    pub const fn key(ch: char) -> Self {
        Stroke {
            ch,
            touch: None,
            flick: None,
        }
    }
}

/// 上フリックの誤爆とみなす数字の最大個数（これを超える入力は数字が意図したものとみなす）
pub const FLICK_DIGIT_MAX: usize = 3;

/// QWERTY 上段（`q w e r t y u i o p`）の上フリックに割り当てた数字（`1 2 3 4 5 6 7 8 9 0`）の、
/// 本来の英字。上段のキーを打つつもりで上フリックと判定された誤爆を戻す。数字以外は `None`
pub const fn top_row_letter_for_digit(digit: char) -> Option<char> {
    Some(match digit {
        '1' => 'q',
        '2' => 'w',
        '3' => 'e',
        '4' => 'r',
        '5' => 't',
        '6' => 'y',
        '7' => 'u',
        '8' => 'i',
        '9' => 'o',
        '0' => 'p',
        _ => return None,
    })
}

#[derive(Debug)]
/// ローマ字入力バッファ・カーソル管理
///
/// バッファは 1 文字ずつ種別（日本語 / Literal）を持つ平坦な列で、カーソルはその文字位置。
/// 保留中のローマ字はバッファに含めず、常にカーソル位置に付随する。
pub struct Composer {
    converter: RomajiConverter,
    /// 変換器と同じローマ字テーブル（上フリック数字の復元で打ち直すのに使う）
    table: Arc<RomajiTable>,
    shift_letter: ShiftLetterMode,
    /// (文字, 種別, ローマ字の取りこぼしか)。3 つ目は、テーブルに当たらず素通しされた ASCII 小文字
    /// （Shift 入力や数字・literal モードの英字ではない）。Backspace の引き継ぎ（H-23）で使う
    chars: Vec<(char, PieceKind, bool)>,
    /// `chars` と同じ長さ。各文字を作った打鍵（実際の打鍵列。曖昧入力用）。1 つの打鍵から複数の文字
    /// （`kya` → きゃ）ができるときは先頭の文字に全部を持たせ、残りは空にする。かな直接入力・
    /// 数字・復元した文字は空
    keys: Vec<Vec<Stroke>>,
    /// 保留中のローマ字を作った打鍵（`converter.pending()` と同じ文字数）
    pending_keys: Vec<Stroke>,
    cursor: usize,
    literal_mode: bool, // Shift+英字で開始した literal モード
    /// Backspace 後に残った未変換のローマ字を保留に戻すか（`input.romaji_carryover`）
    carryover: bool,
}

impl Composer {
    /// 新しい Composer を生成する
    pub fn new(table: Arc<RomajiTable>, shift_letter: ShiftLetterMode) -> Self {
        Composer {
            converter: RomajiConverter::new(table.clone()),
            table,
            shift_letter,
            chars: Vec::new(),
            keys: Vec::new(),
            pending_keys: Vec::new(),
            cursor: 0,
            literal_mode: false,
            carryover: true,
        }
    }

    /// Backspace で残った未変換のローマ字を保留に戻すか（既定 true。H-23）
    pub fn set_carryover(&mut self, enabled: bool) {
        self.carryover = enabled;
    }

    /// 設定の再読み込み用: Shift+英字の扱いと、ローマ字テーブルを差し替える。
    ///
    /// 保留中のローマ字は先に確定し、以降の入力から新しい設定を使う
    pub fn reconfigure(&mut self, table: Arc<RomajiTable>, shift_letter: ShiftLetterMode) {
        self.flush_pending();
        self.converter = RomajiConverter::new(table.clone());
        self.table = table;
        self.shift_letter = shift_letter;
    }

    /// 1 文字を挿入する
    ///
    /// ASCII 大文字は Shift 押下で打たれたものとして Literal になる。
    pub fn insert_char(&mut self, ch: char) {
        self.insert_stroke(Stroke::key(ch));
    }

    /// 1 打鍵を挿入する（`insert_char` と同じ。タッチ座標つき）。座標は preedit の間だけ持ち、
    /// 確定・破棄（`clear`）・部分確定で消える
    pub fn insert_stroke(&mut self, stroke: Stroke) {
        let ch = stroke.ch;
        if ch.is_control() {
            return;
        }
        if ch.is_ascii_uppercase() {
            self.flush_pending();
            self.literal_mode = matches!(self.shift_letter, ShiftLetterMode::LiteralContinue);
            self.insert_at_cursor(ch, PieceKind::Literal);
        } else if ch.is_ascii_digit()
            || (self.literal_mode && ch.is_ascii_graphic())
            || self.is_minus_after_digit(ch)
        {
            self.flush_pending();
            self.insert_at_cursor(ch, PieceKind::Literal);
        } else if !ch.is_ascii() {
            self.flush_pending();
            let keys = if stroke.flick.is_some() {
                vec![stroke]
            } else {
                Vec::new()
            };
            self.insert_marked(ch, PieceKind::Japanese, false, keys);
        } else {
            let emits = self.converter.feed(ch);
            self.pending_keys.push(stroke);
            self.insert_emits(emits);
        }
    }

    /// 数式の `-`（`1-2`・`(1-2)`）か。保留が無く、直前が数字（Literal）の `-` は長音 `ー` にしない。
    /// それ以外（`あ-` `ka-` など）の長音の規則はそのまま
    fn is_minus_after_digit(&self, ch: char) -> bool {
        ch == '-'
            && !self.converter.has_pending()
            && self.cursor > 0
            && matches!(
                self.chars.get(self.cursor - 1),
                Some((c, PieceKind::Literal, _)) if c.is_ascii_digit()
            )
    }

    /// 英字継続（literal モード）を開始して 1 文字を Literal で挿入する。以降の ASCII の
    /// 記号・英字は、`end_literal_run`（変換・確定・Esc）まで Literal になる。素通し（`/help` など）用
    pub fn begin_literal_run(&mut self, ch: char) {
        self.flush_pending();
        self.literal_mode = true;
        self.insert_at_cursor(ch, PieceKind::Literal);
    }

    /// 入力中の文字を作った実際の打鍵列（保留を除く。`text()` と同じ順）。
    /// 打鍵が分からない文字（かな直接入力・復元した文字など）の分は含まれないので、
    /// 使う側は `text()` を再現できるか確かめること
    pub fn strokes(&self) -> Vec<Stroke> {
        self.keys
            .iter()
            .flatten()
            .filter(|s| s.ch.is_ascii())
            .copied()
            .collect()
    }

    /// 各文字（`text()` と同じ順）を出したかな 12 キーのフリック（角度[度]、距離）。フリックでない文字は `None`
    pub fn flicks(&self) -> Vec<Option<(f32, f32)>> {
        self.keys
            .iter()
            .map(|k| k.iter().find_map(|s| s.flick))
            .collect()
    }

    /// 先頭から `n` 文字を取り除く（部分変換で先頭だけを確定したあと、残りを入力中に残す）。
    /// カーソルはその分だけ前へ動く。保留中のローマ字は先に確定する
    pub fn remove_front(&mut self, n: usize) {
        self.flush_pending();
        let n = n.min(self.chars.len());
        self.chars.drain(..n);
        self.keys.drain(..n);
        self.cursor = self.cursor.saturating_sub(n);
    }

    /// カーソル直前の 1 文字（保留中のローマ字がある場合は `None`）
    pub fn char_before_cursor(&self) -> Option<char> {
        if self.has_pending() {
            return None;
        }
        self.cursor
            .checked_sub(1)
            .and_then(|i| self.chars.get(i))
            .map(|&(c, _, _)| c)
    }

    /// カーソル直前の 1 文字を、日本語の文字 `ch` に置き換える（タッチ入力のトグル・濁点循環用）。
    /// 置き換えられたら `true`
    pub fn replace_before_cursor(&mut self, ch: char) -> bool {
        self.flush_pending();
        let Some(i) = self.cursor.checked_sub(1) else {
            return false;
        };
        let Some(slot) = self.chars.get_mut(i) else {
            return false;
        };
        *slot = (ch, PieceKind::Japanese, false);
        self.keys[i].clear();
        true
    }

    /// 保留を確定させる（`n` → ん など）
    pub fn flush_pending(&mut self) {
        let emits = self.converter.flush();
        self.insert_emits(emits);
    }

    /// literal_mode を解除する（変換・確定・ESC の時に呼ぶ）
    pub fn end_literal_run(&mut self) {
        self.literal_mode = false;
    }

    /// バックスペース（直前のキー入力の取り消し。G-49）
    ///
    /// 直前のキーで不一致の確定などが起きていれば、その出力を消して保留をキー入力前に戻す。
    /// そうでなければ保留の末尾 1 文字、保留も無ければカーソル直前の 1 文字を削除する
    pub fn backspace(&mut self) -> bool {
        match self.converter.backspace() {
            Backspace::Pending => {
                self.pending_keys.pop();
                true
            }
            Backspace::Rollback { retract } => {
                // 巻き戻せるのは直前の feed 直後だけ（カーソル移動等は履歴を破棄する）ので、
                // 出力はカーソル直前に並んでいる
                let n = retract.min(self.cursor);
                self.cursor -= n;
                self.chars.drain(self.cursor..self.cursor + n);
                // 打鍵列: 消した出力を作った打鍵 + 保留の打鍵の並びのうち、最後の 1 つ（今消した
                // キー）を除いたものが、巻き戻した保留の打鍵
                let mut all: Vec<Stroke> = self
                    .keys
                    .drain(self.cursor..self.cursor + n)
                    .flatten()
                    .collect();
                all.append(&mut self.pending_keys);
                all.pop();
                self.pending_keys = all;
                true
            }
            Backspace::Nothing => {
                if self.cursor == 0 {
                    return false;
                }
                self.cursor -= 1;
                self.keys.remove(self.cursor);
                let (_, kind, _) = self.chars.remove(self.cursor);
                if self.carryover && kind == PieceKind::Japanese {
                    self.carry_over_fragment();
                }
                true
            }
        }
    }

    /// カーソル直前に残った未変換のローマ字（取りこぼしの ASCII 小文字）のうち、
    /// 有効な接頭辞になる最長の末尾を保留に戻す（`kypu`→BS で `ky` が保留に戻り、`ou` で「きょう」。H-23）。
    /// 無効な断片（続きのエントリが無い）は何もしない
    fn carry_over_fragment(&mut self) {
        let run = self.chars[..self.cursor]
            .iter()
            .rev()
            .take_while(|&&(_, _, raw)| raw)
            .count();
        if run == 0 {
            return;
        }
        let fragment: Vec<char> = self.chars[self.cursor - run..self.cursor]
            .iter()
            .map(|&(c, _, _)| c)
            .collect();
        for start in 0..fragment.len() {
            let candidate: String = fragment[start..].iter().collect();
            if self.converter.is_pending_prefix(&candidate) {
                let n = fragment.len() - start;
                self.cursor -= n;
                self.chars.drain(self.cursor..self.cursor + n);
                self.pending_keys = self
                    .keys
                    .drain(self.cursor..self.cursor + n)
                    .flatten()
                    .collect();
                self.converter.restore_pending(&candidate);
                return;
            }
        }
    }

    /// カーソル直後の 1 文字を削除する（保留は先に確定する）
    pub fn delete(&mut self) -> bool {
        self.flush_pending();
        if self.cursor >= self.chars.len() {
            return false;
        }
        self.chars.remove(self.cursor);
        self.keys.remove(self.cursor);
        true
    }

    /// カーソルを左へ 1 文字移動する（保留は先に確定する）
    pub fn move_left(&mut self) -> bool {
        self.flush_pending();
        if self.cursor == 0 {
            return false;
        }
        self.cursor -= 1;
        true
    }

    /// カーソルを右へ 1 文字移動する（保留は先に確定する）
    pub fn move_right(&mut self) -> bool {
        self.flush_pending();
        if self.cursor >= self.chars.len() {
            return false;
        }
        self.cursor += 1;
        true
    }

    /// カーソルを先頭へ移動する
    pub fn move_home(&mut self) {
        self.flush_pending();
        self.cursor = 0;
    }

    /// カーソルを末尾へ移動する
    pub fn move_end(&mut self) {
        self.flush_pending();
        self.cursor = self.chars.len();
    }

    /// 保留を除いたバッファを、同種の連続ごとにまとめた Piece 列で返す
    pub fn pieces(&self) -> Vec<Piece> {
        let mut pieces: Vec<Piece> = Vec::new();
        for &(ch, kind, _) in &self.chars {
            match pieces.last_mut() {
                Some(last) if last.kind == kind => last.text.push(ch),
                _ => pieces.push(Piece {
                    kind,
                    text: ch.to_string(),
                }),
            }
        }
        pieces
    }

    /// 曖昧入力（タイプミス補正）の対象になる入力全体の読み。保留中のローマ字が無く、バッファの
    /// 全体が日本語の文字か、ローマ字の取りこぼし（テーブルに当たらず素通しされた英小文字）だけで、
    /// 取りこぼしを 1 文字以上含むときだけ `Some`（取りこぼしが無い入力は、通常の読みとして扱う）。
    /// Shift 入力・数字・literal モードの英字を含む入力は意図した英数字なので `None`
    pub fn leftover_reading(&self) -> Option<String> {
        if self.has_pending() || self.chars.is_empty() {
            return None;
        }
        let mut leftovers = 0;
        for &(_, kind, leftover) in &self.chars {
            match (kind, leftover) {
                (PieceKind::Japanese, _) => {}
                (PieceKind::Literal, true) => leftovers += 1,
                (PieceKind::Literal, false) => return None,
            }
        }
        (leftovers > 0).then(|| self.chars.iter().map(|&(c, _, _)| c).collect())
    }

    /// QWERTY 上段の上フリックの誤爆（`t` を打つつもりが `5`）で数字が混ざった入力を、数字を上段の英字
    /// （[`top_row_letter_for_digit`]）に戻して打ち直した、ひらがなの読み。
    ///
    /// 安全条件（どれか欠けたら `None`）:
    /// - 保留中のローマ字が無く、入力が実際の打鍵列から作られている（かな直接入力・復元した文字・
    ///   Shift 入力・literal モード・数式の記号を含まない。打ち直して今のテキストと一致するかで確かめる）
    /// - 数字は 1〜[`FLICK_DIGIT_MAX`] 個で、数字以外の打鍵が数字と同数以上ある
    ///   （`123`・`2026ねん` は対象外。`k8`・`5ou` のような 1 打鍵＋数字は対象）
    /// - 打ち直した結果が、1 文字以上のひらがな（と `ー`）だけで、未確定のローマ字や英字・数字が残らない
    ///   （`5nin` → `tnin` のように読めなければ `None`）
    pub fn flick_digit_recovered_reading(&self) -> Option<String> {
        self.flick_recovered_reading(top_row_letter_for_digit)
    }

    /// [`Self::flick_digit_recovered_reading`] の一般化。`map` は「フリックで出た文字 → 本来の英字」
    /// （レイアウトの実際の割り当て。数字に限らず `@`・`!` などの記号も可）。`map` が `None` を返す
    /// Literal（割り当てに無い数字・記号）が混ざっていれば、意図した入力とみなして `None`
    pub fn flick_recovered_reading<F>(&self, map: F) -> Option<String>
    where
        F: Fn(char) -> Option<char>,
    {
        if self.has_pending() || self.literal_mode || self.chars.is_empty() {
            return None;
        }
        let mut raw = String::new();
        let mut fixed = String::new();
        let (mut digits, mut others) = (0usize, 0usize);
        for (i, &(ch, kind, leftover)) in self.chars.iter().enumerate() {
            match kind {
                PieceKind::Literal if map(ch).is_some() => {
                    digits += 1;
                    raw.push(ch);
                    fixed.push(map(ch)?);
                }
                PieceKind::Literal if !leftover => return None,
                _ => {
                    for s in self.keys[i].iter().filter(|s| s.ch.is_ascii()) {
                        others += 1;
                        raw.push(s.ch);
                        fixed.push(s.ch);
                    }
                }
            }
        }
        if digits == 0 || digits > FLICK_DIGIT_MAX || others < digits {
            return None;
        }
        let replay = |input: &str| {
            let mut c = Composer::new(self.table.clone(), self.shift_letter);
            input.chars().for_each(|ch| c.insert_char(ch));
            (!c.has_pending()).then(|| c.text())
        };
        if replay(&raw)? != self.text() {
            return None;
        }
        let recovered = replay(&fixed)?;
        let kana = |c: char| ('ぁ'..='ん').contains(&c) || c == 'ー';
        (!recovered.is_empty() && recovered.chars().all(kana)).then_some(recovered)
    }

    /// バッファを Piece 列で置き換える（エンジン再起動後の復元・変換取消用）
    ///
    /// 保留と literal_mode はクリアされる。`cursor` は文字数単位で、範囲外は末尾に丸める。
    pub fn load_pieces(&mut self, pieces: &[Piece], cursor: usize) {
        self.converter.clear();
        self.literal_mode = false;
        self.chars = pieces
            .iter()
            .flat_map(|p| p.text.chars().map(move |c| (c, p.kind, false)))
            .collect();
        self.keys = vec![Vec::new(); self.chars.len()];
        self.pending_keys.clear();
        self.cursor = cursor.min(self.chars.len());
    }

    /// 表示用の保留ローマ字
    pub fn pending(&self) -> &str {
        self.converter.pending()
    }

    /// 文字（Unicode スカラー）単位のカーソル位置（保留を除く）
    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// バッファのテキスト（保留を除く）
    pub fn text(&self) -> String {
        self.chars.iter().map(|&(c, _, _)| c).collect()
    }

    /// バッファの文字数（保留を除く）
    pub fn len(&self) -> usize {
        self.chars.len()
    }

    /// バッファも保留も空かどうか
    pub fn is_empty(&self) -> bool {
        self.chars.is_empty() && !self.converter.has_pending()
    }

    /// 保留が残っているか
    pub fn has_pending(&self) -> bool {
        self.converter.has_pending()
    }

    /// literal_mode（Shift+英字で開始した英字継続）中か
    pub fn is_literal_mode(&self) -> bool {
        self.literal_mode
    }

    /// バッファをクリアする
    pub fn clear(&mut self) {
        self.chars.clear();
        self.keys.clear();
        self.pending_keys.clear();
        self.converter.clear();
        self.cursor = 0;
        self.literal_mode = false;
    }

    fn insert_at_cursor(&mut self, ch: char, kind: PieceKind) {
        self.insert_marked(ch, kind, false, Vec::new());
    }

    fn insert_marked(&mut self, ch: char, kind: PieceKind, raw: bool, keys: Vec<Stroke>) {
        self.chars.insert(self.cursor, (ch, kind, raw));
        self.keys.insert(self.cursor, keys);
        self.cursor += 1;
    }

    /// 変換器の出力を挿入する。出力になった打鍵（保留の打鍵のうち、変換器の保留に残らなかった分）を
    /// 出力の文字に割り当てる: 素通しは 1 文字に 1 打鍵、変換結果（出力の最後）は残り全部を先頭の文字に
    fn insert_emits(&mut self, emits: Vec<Emit>) {
        let keep = self.converter.pending().chars().count();
        let used = self.pending_keys.len().saturating_sub(keep);
        let mut consumed: std::collections::VecDeque<Stroke> =
            self.pending_keys.drain(..used).collect();
        for emit in emits {
            match emit {
                Emit::Converted(text) => {
                    let mut keys: Vec<Stroke> = consumed.drain(..).collect();
                    for ch in text.chars() {
                        self.insert_marked(
                            ch,
                            PieceKind::Japanese,
                            false,
                            std::mem::take(&mut keys),
                        );
                    }
                }
                Emit::Raw(c) => {
                    let kind = if c.is_ascii() {
                        PieceKind::Literal
                    } else {
                        PieceKind::Japanese
                    };
                    let keys: Vec<Stroke> = consumed.pop_front().into_iter().collect();
                    self.insert_marked(c, kind, c.is_ascii_lowercase(), keys);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup_composer() -> (Composer, Arc<RomajiTable>) {
        let table = RomajiTable::standard();
        let composer = Composer::new(table.clone(), ShiftLetterMode::LiteralContinue);
        (composer, table)
    }

    #[test]
    fn leftover_reading_only_for_romaji_leftovers() {
        let (mut c, _) = setup_composer();
        for ch in "kamji".chars() {
            c.insert_char(ch);
        }
        // m は変換できずに残った英小文字。取りこぼしを含む入力の全体が読みになる
        assert_eq!(c.leftover_reading().as_deref(), Some("かmじ"));
        // 取りこぼしの無い入力、保留のある入力は対象外
        let (mut c, _) = setup_composer();
        for ch in "kanji".chars() {
            c.insert_char(ch);
        }
        assert_eq!(c.leftover_reading(), None);
        let (mut c, _) = setup_composer();
        for ch in "kamj".chars() {
            c.insert_char(ch);
        }
        assert!(c.has_pending());
        assert_eq!(c.leftover_reading(), None);
        // Shift 入力・数字を含むなら意図した英数字（対象外）
        let (mut c, _) = setup_composer();
        for ch in "kamjiX".chars() {
            c.insert_char(ch);
        }
        assert_eq!(c.leftover_reading(), None);
        let (mut c, _) = setup_composer();
        for ch in "kamji1".chars() {
            c.insert_char(ch);
        }
        assert_eq!(c.leftover_reading(), None);
    }

    fn recovered(input: &str) -> Option<String> {
        let (mut c, _) = setup_composer();
        for ch in input.chars() {
            c.insert_char(ch);
        }
        c.flick_digit_recovered_reading()
    }

    #[test]
    fn flick_digit_recovery_restores_top_row_letters() {
        assert_eq!(recovered("5oukyou").as_deref(), Some("とうきょう"));
        assert_eq!(recovered("k8you").as_deref(), Some("きよう"));
        assert_eq!(recovered("ky9u").as_deref(), Some("きょう"));
        assert_eq!(recovered("t3s7t9").as_deref(), Some("てすと"));
        assert_eq!(recovered("konn8chiwa").as_deref(), Some("こんいちわ"));
        assert_eq!(recovered("k8").as_deref(), Some("き"));
    }

    #[test]
    fn flick_recovery_uses_layout_map() {
        let (mut c, _) = setup_composer();
        for ch in "5oukyou".chars() {
            c.insert_char(ch);
        }
        // 5 が割り当てに無ければ復元しない。`@` が `t` の上フリックなら記号も戻す
        assert_eq!(c.flick_recovered_reading(|_| None), None);
        let map = |ch| (ch == '5').then_some('t');
        assert_eq!(
            c.flick_recovered_reading(map).as_deref(),
            Some("とうきょう")
        );
        let (mut c, _) = setup_composer();
        for ch in "@oukyou".chars() {
            c.insert_char(ch);
        }
        let map = |ch| (ch == '@').then_some('t');
        assert_eq!(
            c.flick_recovered_reading(map).as_deref(),
            Some("とうきょう")
        );
        // 割り当てに無い数字が混ざれば安全側で復元しない
        let (mut c, _) = setup_composer();
        for ch in "@ou2kyou".chars() {
            c.insert_char(ch);
        }
        assert_eq!(c.flick_recovered_reading(map), None);
    }

    #[test]
    fn flick_digit_recovery_is_conservative() {
        // 数字だけ・数式・数字が多すぎる・数字が意図したもの
        assert_eq!(recovered("123"), None);
        assert_eq!(recovered("2026"), None);
        assert_eq!(recovered("1+2"), None);
        assert_eq!(recovered("2026nen"), None);
        // 数字が 3 個を超える・数字の方が多い
        assert_eq!(recovered("5o6u7k8y"), None);
        assert_eq!(recovered("55o"), None);
        // 助数詞: 読みにならない（5nin → tnin）・数字がそのまま意図
        assert_eq!(recovered("5nin"), None);
        // Shift 入力・数字なし・保留中
        assert_eq!(recovered("5Oukyou"), None);
        assert_eq!(recovered("toukyou"), None);
        assert_eq!(recovered("5ouk"), None);
        // かな直接入力が混ざる
        let (mut c, _) = setup_composer();
        c.insert_char('5');
        c.insert_char('お');
        assert_eq!(c.flick_digit_recovered_reading(), None);
    }

    #[test]
    fn flick_digit_recovery_follows_edits() {
        let (mut c, _) = setup_composer();
        for ch in "5oukyou".chars() {
            c.insert_char(ch);
        }
        c.backspace();
        assert_eq!(
            c.flick_digit_recovered_reading().as_deref(),
            Some("とうきょ")
        );
        c.insert_char('u');
        assert_eq!(
            c.flick_digit_recovered_reading().as_deref(),
            Some("とうきょう")
        );
        c.clear();
        assert_eq!(c.flick_digit_recovered_reading(), None);
    }

    fn insert_string(composer: &mut Composer, s: &str) {
        for ch in s.chars() {
            composer.insert_char(ch);
        }
    }

    fn text_after_flush(composer: &mut Composer) -> String {
        composer.flush_pending();
        composer.text()
    }

    #[test]
    fn test_basic_hiragana() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "ka");
        assert_eq!(text_after_flush(&mut composer), "か");
    }

    #[test]
    fn test_kya() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "kya");
        assert_eq!(text_after_flush(&mut composer), "きゃ");
    }

    #[test]
    fn test_double_consonant() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "kka");
        assert_eq!(text_after_flush(&mut composer), "っか");
    }

    #[test]
    fn test_nn() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "nn");
        assert_eq!(text_after_flush(&mut composer), "ん");
    }

    #[test]
    fn test_n_vowel() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "na");
        assert_eq!(text_after_flush(&mut composer), "な");
    }

    #[test]
    fn test_nka() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "nka");
        assert_eq!(text_after_flush(&mut composer), "んか");
    }

    #[test]
    fn test_konnichiha() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "konnichiha");
        // Mozc 標準どおり nn で「ん」が確定するので「こんいちは」になる（G-48）
        assert_eq!(text_after_flush(&mut composer), "こんいちは");
    }

    #[test]
    fn test_shinnyuu() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "shinnyuu");
        // nn の後の y は保留のまま「ゆ」になる（G-48）。「しんにゅう」は shinnnyuu / shin'nyuu
        assert_eq!(text_after_flush(&mut composer), "しんゆう");
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "shinnnyuu");
        assert_eq!(text_after_flush(&mut composer), "しんにゅう");
    }

    #[test]
    fn test_kanna() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "kanna");
        assert_eq!(text_after_flush(&mut composer), "かんあ");
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "kannna");
        assert_eq!(text_after_flush(&mut composer), "かんな");
    }

    #[test]
    fn test_honn() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "honn");
        assert_eq!(text_after_flush(&mut composer), "ほん");
    }

    #[test]
    fn test_hon() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "hon");
        assert_eq!(text_after_flush(&mut composer), "ほん");
    }

    #[test]
    fn test_gakkou() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "gakkou");
        assert_eq!(text_after_flush(&mut composer), "がっこう");
    }

    #[test]
    fn test_nippon() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "nippon");
        assert_eq!(text_after_flush(&mut composer), "にっぽん");
    }

    #[test]
    fn test_sensei() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "sensei");
        assert_eq!(text_after_flush(&mut composer), "せんせい");
    }

    #[test]
    fn test_tenki() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "tenki");
        assert_eq!(text_after_flush(&mut composer), "てんき");
    }

    #[test]
    fn test_kyouha() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "kyouha");
        assert_eq!(text_after_flush(&mut composer), "きょうは");
    }

    #[test]
    fn test_tocchi() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "tocchi");
        assert_eq!(text_after_flush(&mut composer), "とっち");
    }

    #[test]
    fn test_pending_display_k() {
        let (mut composer, _) = setup_composer();
        composer.insert_char('k');
        assert_eq!(composer.pending(), "k");
    }

    #[test]
    fn test_pending_display_n() {
        let (mut composer, _) = setup_composer();
        composer.insert_char('n');
        composer.insert_char('n');
        // nn は ん に変換され、保留は残らない（Mozc 原本どおり。G-48）
        assert_eq!(composer.pending(), "");
    }

    #[test]
    fn test_backspace_after_kya() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "ky");
        composer.backspace();
        assert_eq!(composer.pending(), "k");
    }

    #[test]
    fn test_backspace_after_ka() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "ka");
        composer.backspace();
        assert_eq!(text_after_flush(&mut composer), "");
    }

    #[test]
    fn test_unmatch_q() {
        let (mut composer, _) = setup_composer();
        composer.insert_char('q');
        composer.flush_pending();
        let pieces = composer.pieces();
        assert_eq!(pieces.len(), 1);
        assert_eq!(pieces[0].kind, PieceKind::Literal);
        assert_eq!(pieces[0].text, "q");
    }

    #[test]
    fn test_unmatch_kq() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "kq");
        composer.flush_pending();
        let pieces = composer.pieces();
        assert_eq!(pieces.len(), 1);
        assert_eq!(pieces[0].kind, PieceKind::Literal);
        assert_eq!(pieces[0].text, "kq");
    }

    #[test]
    fn test_shift_literal_continue() {
        let (mut composer, _) = setup_composer();
        composer.insert_char('N');
        composer.insert_char('a');
        composer.insert_char('g');
        composer.insert_char('i');
        composer.flush_pending();
        let pieces = composer.pieces();
        assert_eq!(pieces.len(), 1);
        assert_eq!(pieces[0].kind, PieceKind::Literal);
        assert_eq!(pieces[0].text, "Nagi");
    }

    #[test]
    fn test_shift_single_upper() {
        let table = RomajiTable::standard();
        let mut composer = Composer::new(table, ShiftLetterMode::SingleUpper);
        composer.insert_char('N');
        composer.insert_char('a');
        composer.flush_pending();
        let pieces = composer.pieces();
        // N は Literal、a は Japanese "あ"（ a 単独では あ）
        assert_eq!(pieces.len(), 2);
        assert_eq!(pieces[0].kind, PieceKind::Literal);
        assert_eq!(pieces[0].text, "N");
        assert_eq!(pieces[1].kind, PieceKind::Japanese);
        assert_eq!(pieces[1].text, "あ");
    }

    #[test]
    fn test_digit() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "3ji");
        assert_eq!(text_after_flush(&mut composer), "3じ");
    }

    #[test]
    fn test_cursor_move_left_right() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "kaki");
        composer.flush_pending();
        // cursor is at end
        assert!(composer.move_left());
        assert_eq!(composer.cursor(), 1); // after "か"
        assert!(composer.move_left());
        assert_eq!(composer.cursor(), 0); // before "か"
        assert!(!composer.move_left()); // at start
        assert!(composer.move_right());
        assert_eq!(composer.cursor(), 1);
    }

    #[test]
    fn test_cursor_insert_middle() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "kaki");
        composer.flush_pending();
        composer.move_left(); // cursor between "か" and "き"
        composer.insert_char('u');
        composer.flush_pending();
        assert_eq!(composer.text(), "かうき");
    }

    #[test]
    fn test_move_home_end() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "kaki");
        composer.flush_pending();
        composer.move_left();
        composer.move_home();
        assert_eq!(composer.cursor(), 0);
        composer.move_end();
        assert_eq!(composer.cursor(), 2); // length of "かき"
    }

    #[test]
    fn test_delete_after_cursor() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "kaki");
        composer.flush_pending();
        composer.move_left(); // cursor between "か" and "き"
        assert!(composer.delete());
        assert_eq!(composer.text(), "か"); // "き" is deleted
    }

    #[test]
    fn test_punctuation_japanese() {
        let table = RomajiTable::standard();
        let modified = table.with_punctuation(PunctuationStyle::Japanese);
        let mut composer = Composer::new(Arc::new(modified), ShiftLetterMode::LiteralContinue);
        composer.insert_char(',');
        composer.flush_pending();
        assert_eq!(composer.text(), "、");
    }

    #[test]
    fn test_punctuation_western() {
        let table = RomajiTable::standard();
        let modified = table.with_punctuation(PunctuationStyle::Western);
        let mut composer = Composer::new(Arc::new(modified), ShiftLetterMode::LiteralContinue);
        composer.insert_char(',');
        composer.flush_pending();
        assert_eq!(composer.text(), "，");
    }

    #[test]
    fn test_tsv_parse_error_insufficient_columns() {
        let tsv = "a\tb\na";
        let result = RomajiTable::from_tsv(tsv);
        assert!(matches!(
            result,
            Err(TableError::InsufficientColumns { .. })
        ));
    }

    #[test]
    fn test_tsv_parse_error_duplicate_input() {
        let tsv = "a\tb\na\tc";
        let result = RomajiTable::from_tsv(tsv);
        assert!(matches!(result, Err(TableError::DuplicateInput { .. })));
    }

    #[test]
    fn test_tsv_comment_and_empty_lines() {
        let tsv = "# comment\n\na\tb\n\nc\td";
        let result = RomajiTable::from_tsv(tsv);
        assert!(result.is_ok());
        let table = result.unwrap();
        assert!(table.get("a").is_some());
        assert!(table.get("c").is_some());
    }

    #[test]
    fn test_standard_table_parse() {
        let table = RomajiTable::standard();
        assert!(table.get("ka").is_some());
        assert!(table.get("kya").is_some());
        assert!(table.get("nn").is_some());
    }

    #[test]
    fn test_standard_table_no_duplicates() {
        let tsv = include_str!("../../../config/romaji/standard.tsv");
        let result = RomajiTable::from_tsv(tsv);
        assert!(result.is_ok(), "standard.tsv has parse errors");
    }

    #[test]
    fn test_empty_composer() {
        let (composer, _) = setup_composer();
        assert!(composer.is_empty());
        assert_eq!(composer.len(), 0);
    }

    #[test]
    fn test_has_pending() {
        let (mut composer, _) = setup_composer();
        composer.insert_char('k');
        assert!(composer.has_pending());
        composer.flush_pending();
        assert!(!composer.has_pending());
    }

    #[test]
    fn test_clear() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "kaki");
        composer.clear();
        assert_eq!(composer.text(), "");
        assert!(!composer.has_pending());
    }

    #[test]
    fn test_literal_mode_end() {
        let (mut composer, _) = setup_composer();
        composer.insert_char('A');
        assert!(composer.is_literal_mode());
        composer.end_literal_run();
        assert!(!composer.is_literal_mode());
        composer.insert_char('a');
        composer.flush_pending();
        assert_eq!(composer.text(), "Aあ");
    }

    #[test]
    fn test_shi_and_ti_variants() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "shi");
        assert_eq!(text_after_flush(&mut composer), "し");

        let (mut composer2, _) = setup_composer();
        insert_string(&mut composer2, "si");
        assert_eq!(text_after_flush(&mut composer2), "し");

        let (mut composer3, _) = setup_composer();
        insert_string(&mut composer3, "ti");
        assert_eq!(text_after_flush(&mut composer3), "ち");

        let (mut composer4, _) = setup_composer();
        insert_string(&mut composer4, "chi");
        assert_eq!(text_after_flush(&mut composer4), "ち");
    }

    #[test]
    fn test_tsu_variants() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "tsu");
        assert_eq!(text_after_flush(&mut composer), "つ");

        let (mut composer2, _) = setup_composer();
        insert_string(&mut composer2, "tu");
        assert_eq!(text_after_flush(&mut composer2), "つ");

        let (mut composer3, _) = setup_composer();
        insert_string(&mut composer3, "xtu");
        assert_eq!(text_after_flush(&mut composer3), "っ");

        let (mut composer4, _) = setup_composer();
        insert_string(&mut composer4, "ltu");
        assert_eq!(text_after_flush(&mut composer4), "っ");
    }

    #[test]
    fn test_foreign_sounds_fa_va() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "fa");
        assert_eq!(text_after_flush(&mut composer), "ふぁ");

        let (mut composer2, _) = setup_composer();
        insert_string(&mut composer2, "va");
        assert_eq!(text_after_flush(&mut composer2), "ゔぁ");
    }

    #[test]
    fn test_small_kana_xa_la() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "xa");
        assert_eq!(text_after_flush(&mut composer), "ぁ");

        let (mut composer2, _) = setup_composer();
        insert_string(&mut composer2, "la");
        assert_eq!(text_after_flush(&mut composer2), "ぁ");
    }

    #[test]
    fn test_wo_mark() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "wo");
        assert_eq!(text_after_flush(&mut composer), "を");
    }

    #[test]
    fn test_bracket_marks() {
        let (mut composer, _) = setup_composer();
        composer.insert_char('[');
        assert_eq!(text_after_flush(&mut composer), "「");

        let (mut composer2, _) = setup_composer();
        composer2.insert_char(']');
        assert_eq!(text_after_flush(&mut composer2), "」");
    }

    #[test]
    fn test_dash_mark() {
        let (mut composer, _) = setup_composer();
        composer.insert_char('-');
        assert_eq!(text_after_flush(&mut composer), "ー");
    }

    #[test]
    fn test_complex_kyouha() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "kyouha");
        assert_eq!(text_after_flush(&mut composer), "きょうは");
    }

    #[test]
    fn test_complex_shinnyuu() {
        let (mut composer, _) = setup_composer();
        // n を3つ打つか n' で区切る（nn で「ん」が確定するため。G-48）
        insert_string(&mut composer, "shinnnyuu");
        assert_eq!(text_after_flush(&mut composer), "しんにゅう");
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "shin'nyuu");
        assert_eq!(text_after_flush(&mut composer), "しんにゅう");
    }

    #[test]
    fn test_complex_ryokou() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "ryokou");
        assert_eq!(text_after_flush(&mut composer), "りょこう");
    }

    #[test]
    fn test_complex_gyuunyuu() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "gyuunyuu");
        assert_eq!(text_after_flush(&mut composer), "ぎゅうにゅう");
    }

    #[test]
    fn test_complex_shashin() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "shashin");
        assert_eq!(text_after_flush(&mut composer), "しゃしん");
    }

    #[test]
    fn test_complex_jishin() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "jishin");
        assert_eq!(text_after_flush(&mut composer), "じしん");
    }

    #[test]
    fn test_complex_chotto() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "chotto");
        assert_eq!(text_after_flush(&mut composer), "ちょっと");
    }

    #[test]
    fn test_complex_ocha() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "ocha");
        assert_eq!(text_after_flush(&mut composer), "おちゃ");
    }

    #[test]
    fn test_complex_benkyou() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "benkyou");
        assert_eq!(text_after_flush(&mut composer), "べんきょう");
    }

    #[test]
    fn test_complex_konnichiha() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "kon'nichiha");
        assert_eq!(text_after_flush(&mut composer), "こんにちは");
    }

    #[test]
    fn test_complex_hannou() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "hannou");
        // nn で「ん」が確定するので o は単独の「お」（G-48）
        assert_eq!(text_after_flush(&mut composer), "はんおう");
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "hannnou");
        assert_eq!(text_after_flush(&mut composer), "はんのう");
    }

    #[test]
    fn test_complex_onnna() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "onna");
        assert_eq!(text_after_flush(&mut composer), "おんあ");
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "onnna");
        assert_eq!(text_after_flush(&mut composer), "おんな");
    }

    #[test]
    fn test_sha_direct_form() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "sha");
        assert_eq!(text_after_flush(&mut composer), "しゃ");
    }

    #[test]
    fn test_ja_direct_form() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "ja");
        assert_eq!(text_after_flush(&mut composer), "じゃ");
    }

    #[test]
    fn test_cha_direct_form() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "cha");
        assert_eq!(text_after_flush(&mut composer), "ちゃ");
    }

    /// 入力列を流し込み、（確定前の表示テキスト, 表示用の保留）を返す
    fn display_after(input: &str) -> (String, String) {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, input);
        (composer.text(), composer.pending().to_string())
    }

    #[test]
    fn test_n_sequences_do_not_duplicate_nn() {
        // (入力, 確定前の表示テキスト, 表示用の保留, flush 後のテキスト)
        let cases = [
            ("n", "", "n", "ん"),
            ("nn", "ん", "", "ん"),
            ("na", "な", "", "な"),
            ("nk", "ん", "k", "んk"),
            ("nka", "んか", "", "んか"),
            ("nnk", "ん", "k", "んk"),
            ("nnka", "んか", "", "んか"),
            ("nna", "んあ", "", "んあ"),
            ("nni", "んい", "", "んい"),
            ("nnei", "んえい", "", "んえい"),
            ("nnya", "んや", "", "んや"),
            ("nnna", "んな", "", "んな"),
            ("nnnya", "んにゃ", "", "んにゃ"),
            ("n'", "ん", "", "ん"),
            ("xn", "ん", "", "ん"),
            ("kon", "こ", "n", "こん"),
            ("konn", "こん", "", "こん"),
            ("konni", "こんい", "", "こんい"),
            ("konnichi", "こんいち", "", "こんいち"),
            ("konnnichi", "こんにち", "", "こんにち"),
            ("kanji", "かんじ", "", "かんじ"),
            ("kanj", "かん", "j", "かんj"),
            ("kon'", "こん", "", "こん"),
            ("kon'a", "こんあ", "", "こんあ"),
            ("nnnk", "んん", "k", "んんk"),
            ("nnnn", "んん", "", "んん"),
        ];
        for (input, text, pending, flushed) in cases {
            assert_eq!(
                display_after(input),
                (text.to_string(), pending.to_string()),
                "表示: {input}"
            );
            let (mut composer, _) = setup_composer();
            insert_string(&mut composer, input);
            assert_eq!(text_after_flush(&mut composer), flushed, "flush: {input}");
        }
    }

    /// `input` を打ち、Backspace を `backspaces` 回押した後の（確定前の表示テキスト, 保留）
    fn after_backspaces(input: &str, backspaces: usize) -> (String, String) {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, input);
        for _ in 0..backspaces {
            composer.backspace();
        }
        (composer.text(), composer.pending().to_string())
    }

    #[test]
    fn test_backspace_rolls_back_mismatch_flush() {
        // hennk + p: k が不一致で確定するが、Backspace で k が保留に戻る（G-49）
        assert_eq!(
            after_backspaces("hennkp", 0),
            ("へんk".to_string(), "p".to_string())
        );
        assert_eq!(
            after_backspaces("hennkp", 1),
            ("へん".to_string(), "k".to_string())
        );
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "hennkp");
        composer.backspace();
        composer.insert_char('a');
        assert_eq!(text_after_flush(&mut composer), "へんか");
        // 巻き戻しで Literal の k は残らない
        assert!(
            composer
                .pieces()
                .iter()
                .all(|p| p.kind == PieceKind::Japanese)
        );
    }

    #[test]
    fn test_backspace_rolls_back_sokuon_and_n_consonant() {
        // kk → っ + 保留 k。Backspace で保留 k のみに戻る
        assert_eq!(
            after_backspaces("kk", 0),
            ("っ".to_string(), "k".to_string())
        );
        assert_eq!(after_backspaces("kk", 1), (String::new(), "k".to_string()));
        // nk → ん + 保留 k。Backspace で保留 n に戻る
        assert_eq!(
            after_backspaces("nk", 0),
            ("ん".to_string(), "k".to_string())
        );
        assert_eq!(after_backspaces("nk", 1), (String::new(), "n".to_string()));
        // 巻き戻し後に続けて打てる
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "nk");
        composer.backspace();
        composer.insert_char('a');
        assert_eq!(text_after_flush(&mut composer), "な");
        // kkp: っ + 保留 k に p が来て k が確定 → 「っk」+ 保留 p。Backspace で「っ」+ 保留 k
        assert_eq!(
            after_backspaces("kkp", 0),
            ("っk".to_string(), "p".to_string())
        );
        assert_eq!(
            after_backspaces("kkp", 1),
            ("っ".to_string(), "k".to_string())
        );
        // 保留の途中（tch → っ + ch）も直前キー前（tc）に戻る
        assert_eq!(
            after_backspaces("tch", 1),
            (String::new(), "tc".to_string())
        );
    }

    #[test]
    fn test_backspace_history_is_last_key_only() {
        // 2 回目以降は従来どおり（保留があれば保留を 1 文字、無ければ確定済みの末尾）
        assert_eq!(
            after_backspaces("hennkp", 2),
            ("へん".to_string(), String::new())
        );
        assert_eq!(
            after_backspaces("hennkp", 3),
            ("へ".to_string(), String::new())
        );
        // kk の 2 連続: 保留 k を消す（っ は戻らず消えたまま）
        assert_eq!(after_backspaces("kk", 2), (String::new(), String::new()));
    }

    #[test]
    fn test_backspace_without_flush_keeps_conventional_behavior() {
        // 確定が起きなかった（保留に足しただけ）: 保留を 1 文字戻す
        assert_eq!(after_backspaces("ky", 1), (String::new(), "k".to_string()));
        // 確定して保留が残らない: 確定済みの文字を消す
        assert_eq!(after_backspaces("ka", 1), (String::new(), String::new()));
        assert_eq!(after_backspaces("nn", 1), (String::new(), String::new()));
        // 履歴が無い（保留も直前の確定も無い）: 確定済みの末尾を消す
        assert_eq!(
            after_backspaces("kaki", 1),
            ("か".to_string(), String::new())
        );
    }

    #[test]
    fn test_backspace_rollback_of_raw_emit_with_empty_pending() {
        // k + `-`: k が Raw、`-` が ー で確定して保留は空。直前キー前（保留 k）に戻る
        assert_eq!(
            after_backspaces("k-", 0),
            ("kー".to_string(), String::new())
        );
        assert_eq!(after_backspaces("k-", 1), (String::new(), "k".to_string()));
    }

    #[test]
    fn test_backspace_history_discarded_by_other_operations() {
        // カーソル移動: 履歴を破棄し、保留は確定済み（Raw）になる
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "hennkp");
        composer.move_left();
        composer.move_right();
        assert_eq!(composer.text(), "へんkp");
        composer.backspace();
        assert_eq!(composer.text(), "へんk");
        assert_eq!(composer.pending(), "");
        // 文字以外の入力（数字）・確定・clear
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "hennkp5");
        composer.backspace();
        assert_eq!(composer.text(), "へんkp");
        assert_eq!(composer.pending(), "");
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "hennkp");
        composer.flush_pending();
        composer.backspace();
        assert_eq!(composer.text(), "へんk");
        assert_eq!(composer.pending(), "");
        // 途中挿入でも巻き戻しはカーソル直前の出力だけを消す
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "aiu");
        composer.move_left();
        insert_string(&mut composer, "kk");
        composer.backspace();
        assert_eq!(composer.text(), "あいう");
        assert_eq!(composer.pending(), "k");
        assert_eq!(composer.cursor(), 2);
    }

    #[test]
    fn test_converter_backspace_outcomes() {
        let mut c = RomajiConverter::new(RomajiTable::standard());
        assert_eq!(c.backspace(), Backspace::Nothing);
        c.feed('k');
        c.feed('p');
        assert_eq!(c.pending(), "p");
        assert_eq!(c.backspace(), Backspace::Rollback { retract: 1 });
        assert_eq!(c.pending(), "k");
        // 履歴は 1 キー分のみ
        assert_eq!(c.backspace(), Backspace::Pending);
        assert_eq!(c.backspace(), Backspace::Nothing);
        // 「ん」（1 文字）+ 保留
        c.feed('n');
        c.feed('k');
        assert_eq!(c.backspace(), Backspace::Rollback { retract: 1 });
        assert_eq!(c.pending(), "n");
    }

    #[test]
    fn test_nk_mora_n() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "nk");
        composer.flush_pending();
        // nk は ん（音便 n）+ 保留 k の flush で k は Raw
        let pieces = composer.pieces();
        assert_eq!(pieces.len(), 2);
        assert_eq!(pieces[0].kind, PieceKind::Japanese);
        assert_eq!(pieces[0].text, "ん");
        assert_eq!(pieces[1].kind, PieceKind::Literal);
        assert_eq!(pieces[1].text, "k");
    }

    #[test]
    fn test_nk_with_a() {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "nka");
        assert_eq!(text_after_flush(&mut composer), "んか");
    }

    #[test]
    fn test_load_pieces_and_mixed_insert() {
        let (mut composer, _) = setup_composer();
        composer.load_pieces(
            &[
                Piece {
                    kind: PieceKind::Japanese,
                    text: "きょう".to_string(),
                },
                Piece {
                    kind: PieceKind::Literal,
                    text: "Nagi".to_string(),
                },
            ],
            3,
        );
        assert_eq!(composer.cursor(), 3);
        assert_eq!(composer.text(), "きょうNagi");
        // 日本語と Literal の境界に Literal を挿入しても Piece が分断されない
        composer.insert_char('5');
        let kinds: Vec<_> = composer.pieces().iter().map(|p| p.kind).collect();
        assert_eq!(kinds, vec![PieceKind::Japanese, PieceKind::Literal]);
        // 日本語の途中に Literal を挿入すると 3 分割される
        composer.move_left();
        composer.move_left();
        composer.insert_char('7');
        let texts: Vec<_> = composer.pieces().into_iter().map(|p| p.text).collect();
        assert_eq!(texts, vec!["きょ", "7", "う", "5Nagi"]);
        // 範囲外の cursor は末尾に丸められる
        composer.load_pieces(&[], 9);
        assert_eq!(composer.cursor(), 0);
        assert!(composer.is_empty());
    }

    #[test]
    fn test_reconfigure_flushes_pending_and_applies_new_settings() {
        let (mut composer, table) = setup_composer();
        insert_string(&mut composer, "kan");
        // 保留中の n は ん として確定してから差し替える
        composer.reconfigure(
            Arc::new(table.with_punctuation(PunctuationStyle::Western)),
            ShiftLetterMode::SingleUpper,
        );
        assert_eq!(composer.text(), "かん");
        assert_eq!(composer.pending(), "");
        insert_string(&mut composer, ",");
        assert_eq!(composer.text(), "かん，");
        // SingleUpper: 大文字の直後の小文字は日本語のまま
        insert_string(&mut composer, "Na");
        assert_eq!(composer.text(), "かん，Nあ");
    }

    /// 標準テーブルで `input` を打って flush した結果
    fn convert_standard(input: &str) -> String {
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, input);
        text_after_flush(&mut composer)
    }

    /// Mozc の romanji-hiragana.tsv と同じ結果になるべき入力（系統別）
    const MOZC_CASES: &[(&str, &str)] = &[
        // c 系
        ("ca", "か"),
        ("ci", "し"),
        ("cu", "く"),
        ("ce", "せ"),
        ("co", "こ"),
        ("cya", "ちゃ"),
        ("cyi", "ちぃ"),
        ("cyu", "ちゅ"),
        ("cye", "ちぇ"),
        ("cyo", "ちょ"),
        ("cha", "ちゃ"),
        ("chi", "ち"),
        ("chu", "ちゅ"),
        ("che", "ちぇ"),
        ("cho", "ちょ"),
        // 拗音
        ("kya", "きゃ"),
        ("kyi", "きぃ"),
        ("kyu", "きゅ"),
        ("kye", "きぇ"),
        ("kyo", "きょ"),
        ("gya", "ぎゃ"),
        ("gyi", "ぎぃ"),
        ("gyu", "ぎゅ"),
        ("gye", "ぎぇ"),
        ("gyo", "ぎょ"),
        ("sya", "しゃ"),
        ("syi", "しぃ"),
        ("syu", "しゅ"),
        ("sye", "しぇ"),
        ("syo", "しょ"),
        ("sha", "しゃ"),
        ("shi", "し"),
        ("shu", "しゅ"),
        ("she", "しぇ"),
        ("sho", "しょ"),
        ("ja", "じゃ"),
        ("ji", "じ"),
        ("ju", "じゅ"),
        ("je", "じぇ"),
        ("jo", "じょ"),
        ("jya", "じゃ"),
        ("jyi", "じぃ"),
        ("jyu", "じゅ"),
        ("jye", "じぇ"),
        ("jyo", "じょ"),
        ("zya", "じゃ"),
        ("zyi", "じぃ"),
        ("zyu", "じゅ"),
        ("zye", "じぇ"),
        ("zyo", "じょ"),
        ("tya", "ちゃ"),
        ("tyi", "ちぃ"),
        ("tyu", "ちゅ"),
        ("tye", "ちぇ"),
        ("tyo", "ちょ"),
        ("dya", "ぢゃ"),
        ("dyi", "ぢぃ"),
        ("dyu", "ぢゅ"),
        ("dye", "ぢぇ"),
        ("dyo", "ぢょ"),
        ("nya", "にゃ"),
        ("nyi", "にぃ"),
        ("nyu", "にゅ"),
        ("nye", "にぇ"),
        ("nyo", "にょ"),
        ("hya", "ひゃ"),
        ("hyi", "ひぃ"),
        ("hyu", "ひゅ"),
        ("hye", "ひぇ"),
        ("hyo", "ひょ"),
        ("bya", "びゃ"),
        ("byi", "びぃ"),
        ("byu", "びゅ"),
        ("bye", "びぇ"),
        ("byo", "びょ"),
        ("pya", "ぴゃ"),
        ("pyi", "ぴぃ"),
        ("pyu", "ぴゅ"),
        ("pye", "ぴぇ"),
        ("pyo", "ぴょ"),
        ("mya", "みゃ"),
        ("myi", "みぃ"),
        ("myu", "みゅ"),
        ("mye", "みぇ"),
        ("myo", "みょ"),
        ("rya", "りゃ"),
        ("ryi", "りぃ"),
        ("ryu", "りゅ"),
        ("rye", "りぇ"),
        ("ryo", "りょ"),
        ("fya", "ふゃ"),
        ("fyu", "ふゅ"),
        ("fyo", "ふょ"),
        // 小書き
        ("xya", "ゃ"),
        ("xyi", "ぃ"),
        ("xyu", "ゅ"),
        ("xye", "ぇ"),
        ("xyo", "ょ"),
        ("lya", "ゃ"),
        ("lyi", "ぃ"),
        ("lyu", "ゅ"),
        ("lye", "ぇ"),
        ("lyo", "ょ"),
        ("xtu", "っ"),
        ("ltu", "っ"),
        ("xtsu", "っ"),
        ("ltsu", "っ"),
        ("xa", "ぁ"),
        ("xi", "ぃ"),
        ("xu", "ぅ"),
        ("xe", "ぇ"),
        ("xo", "ぉ"),
        ("la", "ぁ"),
        ("li", "ぃ"),
        ("lu", "ぅ"),
        ("le", "ぇ"),
        ("lo", "ぉ"),
        ("xwa", "ゎ"),
        ("lwa", "ゎ"),
        ("xka", "ヵ"),
        ("xke", "ヶ"),
        ("lka", "ヵ"),
        ("lke", "ヶ"),
        // 外来音
        ("fa", "ふぁ"),
        ("fi", "ふぃ"),
        ("fu", "ふ"),
        ("fe", "ふぇ"),
        ("fo", "ふぉ"),
        ("hwa", "ふぁ"),
        ("hwi", "ふぃ"),
        ("hwe", "ふぇ"),
        ("hwo", "ふぉ"),
        ("hwyu", "ふゅ"),
        ("va", "ゔぁ"),
        ("vi", "ゔぃ"),
        ("vu", "ゔ"),
        ("ve", "ゔぇ"),
        ("vo", "ゔぉ"),
        ("vya", "ゔゃ"),
        ("vyi", "ゔぃ"),
        ("vyu", "ゔゅ"),
        ("vye", "ゔぇ"),
        ("vyo", "ゔょ"),
        ("tsa", "つぁ"),
        ("tsi", "つぃ"),
        ("tsu", "つ"),
        ("tse", "つぇ"),
        ("tso", "つぉ"),
        ("tha", "てゃ"),
        ("thi", "てぃ"),
        ("thu", "てゅ"),
        ("the", "てぇ"),
        ("tho", "てょ"),
        ("dha", "でゃ"),
        ("dhi", "でぃ"),
        ("dhu", "でゅ"),
        ("dhe", "でぇ"),
        ("dho", "でょ"),
        ("twa", "とぁ"),
        ("twi", "とぃ"),
        ("twu", "とぅ"),
        ("twe", "とぇ"),
        ("two", "とぉ"),
        ("dwa", "どぁ"),
        ("dwi", "どぃ"),
        ("dwu", "どぅ"),
        ("dwe", "どぇ"),
        ("dwo", "どぉ"),
        ("t'i", "てぃ"),
        ("d'i", "でぃ"),
        ("t'u", "とぅ"),
        ("d'u", "どぅ"),
        ("t'yu", "てゅ"),
        ("d'yu", "でゅ"),
        ("wi", "うぃ"),
        ("we", "うぇ"),
        ("wu", "う"),
        ("ye", "いぇ"),
        ("wyi", "ゐ"),
        ("wye", "ゑ"),
        ("wha", "うぁ"),
        ("whi", "うぃ"),
        ("whu", "う"),
        ("whe", "うぇ"),
        ("who", "うぉ"),
        ("kwa", "くぁ"),
        ("kwi", "くぃ"),
        ("kwu", "くぅ"),
        ("kwe", "くぇ"),
        ("kwo", "くぉ"),
        ("gwa", "ぐぁ"),
        ("gwi", "ぐぃ"),
        ("gwu", "ぐぅ"),
        ("gwe", "ぐぇ"),
        ("gwo", "ぐぉ"),
        ("swa", "すぁ"),
        ("swi", "すぃ"),
        ("swu", "すぅ"),
        ("swe", "すぇ"),
        ("swo", "すぉ"),
        ("zwa", "ずぁ"),
        ("zwi", "ずぃ"),
        ("zwu", "ずぅ"),
        ("zwe", "ずぇ"),
        ("zwo", "ずぉ"),
        ("qa", "くぁ"),
        ("qi", "くぃ"),
        ("qu", "く"),
        ("qe", "くぇ"),
        ("qo", "くぉ"),
        // 促音（末尾の保留子音は flush で素通しされるので、続けて母音を打つ）
        ("kka", "っか"),
        ("ssa", "っさ"),
        ("tta", "った"),
        ("cca", "っか"),
        ("ppa", "っぱ"),
        ("qqa", "っくぁ"),
        ("lla", "っぁ"),
        ("xxa", "っぁ"),
        ("yya", "っや"),
        ("vva", "っゔぁ"),
        ("tcha", "っちゃ"),
        ("tchi", "っち"),
        ("ttya", "っちゃ"),
        ("ssha", "っしゃ"),
        // 撥音
        ("nn", "ん"),
        ("n'", "ん"),
        ("xn", "ん"),
        ("kan", "かん"),
        ("nna", "んあ"),
        ("nnei", "んえい"),
        ("nnna", "んな"),
        ("nka", "んか"),
        ("nja", "んじゃ"),
        ("nsa", "んさ"),
        ("nla", "んぁ"),
        ("nxa", "んぁ"),
        ("na", "な"),
        ("nya", "にゃ"),
        ("konnichiha", "こんいちは"),
        ("konnnichiha", "こんにちは"),
        ("kon'nichiha", "こんにちは"),
        ("kanni", "かんい"),
        // 記号
        ("-", "ー"),
        (",", "、"),
        (".", "。"),
        ("[", "「"),
        ("]", "」"),
        ("~", "〜"),
        ("z/", "・"),
        ("z.", "…"),
        ("z,", "‥"),
        ("z-", "〜"),
        ("z[", "『"),
        ("z]", "』"),
        ("zh", "←"),
        ("zj", "↓"),
        ("zk", "↑"),
        ("zl", "→"),
        // 基本（既存系統の退行防止）
        ("za", "ざ"),
        ("zi", "じ"),
        ("zu", "ず"),
        ("ze", "ぜ"),
        ("zo", "ぞ"),
        ("ta", "た"),
        ("ti", "ち"),
        ("tu", "つ"),
        ("da", "だ"),
        ("di", "ぢ"),
        ("du", "づ"),
        ("hu", "ふ"),
        ("wa", "わ"),
        ("wo", "を"),
        ("ya", "や"),
        ("yu", "ゆ"),
        ("yo", "よ"),
    ];

    #[test]
    fn test_mozc_compatible_table_cases() {
        let mut failures = Vec::new();
        for (input, expected) in MOZC_CASES {
            let got = convert_standard(input);
            if got != *expected {
                failures.push(format!("{input}: expected {expected}, got {got}"));
            }
        }
        assert!(
            failures.is_empty(),
            "Mozc 互換でない入力:\n{}",
            failures.join("\n")
        );
    }

    #[test]
    fn test_cya_row_explicit() {
        for (input, expected) in [
            ("cya", "ちゃ"),
            ("cyi", "ちぃ"),
            ("cyu", "ちゅ"),
            ("cye", "ちぇ"),
            ("cyo", "ちょ"),
        ] {
            let (mut composer, _) = setup_composer();
            insert_string(&mut composer, input);
            // 完成した時点で保留は残らない（flush 前に確定している）
            assert_eq!(composer.text(), expected, "{input}");
            assert_eq!(composer.pending(), "", "{input}");
        }
    }

    #[test]
    fn test_standard_table_entries_are_well_formed() {
        let table = RomajiTable::standard();
        for (input, (output, pending)) in &table.entries {
            assert!(!input.is_empty(), "空の入力キー");
            assert!(!output.is_empty(), "出力が空: {input}");
            assert!(
                !input.chars().any(char::is_whitespace),
                "入力に空白: {input:?}"
            );
            // 保留は入力の末尾（促音・撥音）か、テーブルのいずれかの接頭辞になっている
            if !pending.is_empty() {
                assert!(
                    input.ends_with(pending.as_str())
                        || table.has_longer_prefix(pending)
                        || table.get(pending).is_some(),
                    "保留が不正: {input} -> {output} / {pending}"
                );
            }
        }
    }

    // --- ローマ字の引き継ぎ（H-23） ---

    #[test]
    fn test_carryover_restores_prefix_after_deleting_kana() {
        // kypu: ky は不一致で素通しされ、pu が「ぷ」。BS で「ぷ」を消すと ky が保留に戻る
        assert_eq!(
            after_backspaces("kypu", 0),
            ("kyぷ".to_string(), "".to_string())
        );
        assert_eq!(
            after_backspaces("kypu", 1),
            ("".to_string(), "ky".to_string())
        );
        // 続けて ou で「きょう」
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "kypu");
        composer.backspace();
        insert_string(&mut composer, "ou");
        assert_eq!(text_after_flush(&mut composer), "きょう");
        // さらに BS は保留を 1 文字ずつ消す（G-49 と整合）
        assert_eq!(
            after_backspaces("kypu", 2),
            ("".to_string(), "k".to_string())
        );
        assert_eq!(
            after_backspaces("kypu", 3),
            ("".to_string(), "".to_string())
        );
        // 前に文字があっても、直前の断片だけを戻す
        assert_eq!(
            after_backspaces("aikypu", 1),
            ("あい".to_string(), "ky".to_string())
        );
    }

    #[test]
    fn test_carryover_keeps_invalid_fragment_and_other_inputs() {
        // 無効な接頭辞（続きのエントリが無い）は従来どおり固定のまま
        let table = Arc::new(RomajiTable::from_tsv("ka\tか\n").unwrap());
        let mut composer = Composer::new(table, ShiftLetterMode::LiteralContinue);
        insert_string(&mut composer, "zka");
        composer.backspace();
        assert_eq!((composer.text().as_str(), composer.pending()), ("z", ""));
        // Shift 入力（Literal）は戻さない
        assert_eq!(after_backspaces("Kyあ", 1).1, "");
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "Kyka");
        composer.backspace();
        assert_eq!((composer.text().as_str(), composer.pending()), ("Kyk", ""));
        // 数字も戻さない
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "1ka");
        composer.backspace();
        assert_eq!((composer.text().as_str(), composer.pending()), ("1", ""));
    }

    #[test]
    fn test_carryover_mid_cursor_and_disabled() {
        // 文中: かなの途中でも、直前が未変換の断片なら保留に戻す
        let (mut composer, _) = setup_composer();
        insert_string(&mut composer, "kypuあ");
        composer.move_left();
        composer.backspace();
        assert_eq!(composer.text(), "あ");
        assert_eq!(composer.pending(), "ky");
        assert_eq!(composer.cursor(), 0);
        // 設定オフは従来どおり
        let (mut composer, _) = setup_composer();
        composer.set_carryover(false);
        insert_string(&mut composer, "kypu");
        composer.backspace();
        assert_eq!((composer.text().as_str(), composer.pending()), ("ky", ""));
    }

    #[test]
    fn test_standard_table_no_duplicate_keys_in_file() {
        // from_tsv は重複を弾くが、ファイル内の行数とエントリ数が一致することでも確認する
        let tsv = include_str!("../../../config/romaji/standard.tsv");
        let lines = tsv
            .lines()
            .filter(|l| !l.trim().is_empty() && !l.trim().starts_with('#'))
            .count();
        assert_eq!(lines, RomajiTable::standard().entries.len());
    }

    // ---- 打鍵列の保持（曖昧入力 M2） ----

    fn typed(composer: &Composer) -> String {
        composer.strokes().iter().map(|s| s.ch).collect()
    }

    /// 打鍵列を変換し直すと、保持している文字と一致すること（フォールバック判定の前提）
    fn replays(composer: &mut Composer) -> bool {
        let strokes = composer.strokes();
        let mut conv = RomajiConverter::new(RomajiTable::standard());
        let mut out = String::new();
        for s in &strokes {
            for e in conv.feed(s.ch) {
                match e {
                    Emit::Converted(t) => out.push_str(&t),
                    Emit::Raw(c) => out.push(c),
                }
            }
        }
        for e in conv.flush() {
            match e {
                Emit::Converted(t) => out.push_str(&t),
                Emit::Raw(c) => out.push(c),
            }
        }
        out == composer.text()
    }

    #[test]
    fn strokes_follow_typing_and_flush() {
        let (mut c, _) = setup_composer();
        insert_string(&mut c, "kyouha");
        assert_eq!(typed(&c), "kyouha");
        assert!(replays(&mut c));
        // 保留 (n) は確定するまで打鍵列に入らない
        let (mut c, _) = setup_composer();
        insert_string(&mut c, "kan");
        assert_eq!(typed(&c), "ka");
        c.flush_pending();
        assert_eq!(typed(&c), "kan");
        // 取りこぼし（m）も打鍵として残る
        let (mut c, _) = setup_composer();
        insert_string(&mut c, "kamji");
        c.flush_pending();
        assert_eq!(typed(&c), "kamji");
        assert!(replays(&mut c));
    }

    #[test]
    fn strokes_follow_backspace_rollback_and_carryover() {
        // 保留の BS
        let (mut c, _) = setup_composer();
        insert_string(&mut c, "kak");
        c.backspace();
        insert_string(&mut c, "i");
        assert_eq!(typed(&c), "kai");
        // G-49 巻き戻し: kk → っ + k を BS
        let (mut c, _) = setup_composer();
        insert_string(&mut c, "kk");
        assert_eq!(typed(&c), "k");
        c.backspace();
        insert_string(&mut c, "a");
        c.flush_pending();
        assert_eq!(c.text(), "か");
        assert_eq!(typed(&c), "ka");
        assert!(replays(&mut c));
        // 引き継ぎ: kypu → BS → ou
        let (mut c, _) = setup_composer();
        insert_string(&mut c, "kypu");
        c.backspace();
        insert_string(&mut c, "ou");
        c.flush_pending();
        assert_eq!(c.text(), "きょう");
        assert_eq!(typed(&c), "kyou");
        assert!(replays(&mut c));
    }

    #[test]
    fn strokes_follow_cursor_delete_and_remove_front() {
        let (mut c, _) = setup_composer();
        insert_string(&mut c, "kanji");
        c.flush_pending();
        c.move_left();
        c.move_left();
        // カーソルが文中: 挿入は文中の打鍵として並ぶ
        insert_string(&mut c, "su");
        c.flush_pending();
        assert_eq!(c.text(), "かすんじ");
        assert_eq!(typed(&c), "kasunji");
        assert!(replays(&mut c));
        // 先頭の部分確定
        c.remove_front(2);
        assert_eq!(c.text(), "んじ");
        assert_eq!(typed(&c), "nji");
        // 文中の削除
        c.move_home();
        assert!(c.delete());
        assert_eq!(typed(&c), "ji");
        c.clear();
        assert!(c.strokes().is_empty());
    }

    #[test]
    fn strokes_keep_touch_until_cleared() {
        let (mut c, _) = setup_composer();
        c.insert_stroke(Stroke {
            ch: 'k',
            touch: Some((0.9, 0.5)),
            flick: None,
        });
        c.insert_stroke(Stroke::key('a'));
        let s = c.strokes();
        assert_eq!(s[0].touch, Some((0.9, 0.5)));
        assert_eq!(s[1].touch, None);
        c.clear();
        assert!(c.strokes().is_empty());
        // 復元した文字・かな直接入力には打鍵が無い
        c.load_pieces(
            &[Piece {
                kind: PieceKind::Japanese,
                text: "かな".into(),
            }],
            2,
        );
        assert!(c.strokes().is_empty());
    }

    #[test]
    fn flicks_follow_kana_chars() {
        let (mut c, _) = setup_composer();
        c.insert_stroke(Stroke {
            ch: 'か',
            touch: None,
            flick: Some((100.0, 0.8)),
        });
        c.insert_char('き');
        c.insert_stroke(Stroke {
            ch: 'く',
            touch: None,
            flick: Some((80.0, 0.9)),
        });
        assert_eq!(c.flicks(), [Some((100.0, 0.8)), None, Some((80.0, 0.9))]);
        assert!(c.strokes().is_empty());
        c.move_left();
        assert!(c.backspace());
        assert_eq!(c.flicks(), [Some((100.0, 0.8)), Some((80.0, 0.9))]);
        c.remove_front(1);
        assert_eq!(c.flicks(), [Some((80.0, 0.9))]);
    }

    #[test]
    fn minus_after_digit_is_ascii_but_long_vowel_rule_is_kept() {
        let (mut c, _) = setup_composer();
        for ch in "1-2".chars() {
            c.insert_char(ch);
        }
        assert_eq!(c.text(), "1-2");
        assert!(c.pieces().iter().all(|p| p.kind == PieceKind::Literal));
        // 数字の後ろの連続
        let (mut c, _) = setup_composer();
        for ch in "10-3-2".chars() {
            c.insert_char(ch);
        }
        assert_eq!(c.text(), "10-3-2");
        // かなの後ろ・保留のあとは長音のまま
        let (mut c, _) = setup_composer();
        for ch in "ka-".chars() {
            c.insert_char(ch);
        }
        assert_eq!(c.text(), "かー");
        // 数字の後ろでも、保留中のローマ字があれば長音の規則が先（`1ka-` は か + ー）
        let (mut c, _) = setup_composer();
        for ch in "1ka-".chars() {
            c.insert_char(ch);
        }
        assert_eq!(c.text(), "1かー");
        // 先頭の `-` は従来どおり
        let (mut c, _) = setup_composer();
        c.insert_char('-');
        assert_eq!(c.text(), "ー");
    }

    #[test]
    fn begin_literal_run_keeps_following_ascii_literal() {
        let (mut c, _) = setup_composer();
        c.begin_literal_run('/');
        for ch in "help".chars() {
            c.insert_char(ch);
        }
        assert_eq!(c.text(), "/help");
        assert!(c.pieces().iter().all(|p| p.kind == PieceKind::Literal));
        c.end_literal_run();
        c.insert_char('k');
        c.insert_char('a');
        assert_eq!(c.text(), "/helpか");
    }
}
