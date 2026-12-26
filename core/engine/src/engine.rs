//! 状態機械（Direct / Composing / Converting）と、セッションごとの入力処理。
//!
//! 状態遷移はすべて [`Action`] で駆動する。キーと Action の対応は [`KeyMap`] が解決する。
//! 状態機械は OS に一切依存しない純粋な Rust で、ヘッドレスにテストできる。
//!
//! `process_key` は同期で、応答に「前回フロントへ返した状態からの差分」（変化した
//! `preedit` / `candidates` / `mode` と、確定文字列）をまとめて返す。

use crate::action::{Action, Direction};
use crate::apps::AppsConfig;
use crate::backend::{
    BackendCandidate, BackendSegment, Completion, ConversionBackend, GlideReading, TypingHint,
};
use crate::ir::{
    Candidate, CandidateSet, CandidateSource, CursorPos, Preedit, Segment, SegmentKind,
};
use crate::kana::to_katakana;
use crate::keymap::{KeyContext, KeyMap};
use crate::observer::{CommitContext, CommitObserver, CommittedSegment, ModeObserver};
use crate::touch;
use nagi_protocol::key::{KeyEvent, KeyKind, Modifiers, keysym};
use nagi_protocol::methods::{
    AcceptRetroReviewResult, FlickDetail, GlideInputParams, KanaKey, KeyGesture, ProcessKeyResult,
    ReadingInput, RestoreSessionParams, RetroReviewCandidate, RetroReviewParams, SetContextParams,
    SetLayoutGeometryParams, TouchAction, TouchDirection, TouchPoint,
};
use nagi_protocol::utf16;
use nagi_protocol::view::{CandidateView, CandidatesView, InputMode, PreeditView};
use nagi_rewriter::Rewriter;
use nagi_rewriter::{to_fullwidth_alnum, to_halfwidth_katakana};
use nagi_romaji::{
    Composer, Piece, PieceKind, PunctuationStyle, RomajiTable, ShiftLetterMode, Stroke,
};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// 推論・変換に渡す左文脈の最大文字数（Unicode スカラー）
const LEFT_CONTEXT_CHARS: usize = 40;
/// 文節 1 つ分に集める候補数の上限
const CANDIDATE_LIMIT: usize = 50;
/// 候補の末尾に並べる「形式の変換」（ひらがな・カタカナ・全角英数・半角英数）の最大数。
/// 上限 `CANDIDATE_LIMIT` で切るときも、この枠は末尾に残す
const FORM_CANDIDATES_MAX: usize = 5;
/// 英語の綴りの「もしかして」の最大件数
const ENGLISH_SPELLINGS_MAX: usize = 3;
/// グライド入力で認識した読みを、候補として出す最大数
const GLIDE_READINGS: usize = 5;

/// 左文脈による読みの再順位付けで、文脈の対数確率に掛ける重み（認識のスコアに足す）。
/// 認識の差を文脈だけで覆しすぎないよう 1 未満にする
const GLIDE_CONTEXT_WEIGHT: f32 = 0.5;

/// 候補ウィンドウの初期表示（`conversion.initial_view`。設計書 §4.4）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InitialView {
    /// 文全体の N-best を表示する（既定）
    #[default]
    Sentence,
    /// 先頭文節の候補を表示する（MS-IME / Mozc と同じ）
    Segment,
}

/// 英語の自動判定の強さ（`input.auto_english.mode`。`docs/plan-auto-english.md` §3）
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum AutoEnglishMode {
    /// 判定しない（候補の並びは従来どおり）
    Off,
    /// 慎重（既定）。自信が高いときだけ候補の上位に ASCII を置く。自動では変えない
    #[default]
    Conservative,
    /// 標準（段階 2）。自信が非常に高い（High）ときは変換の先頭候補を ASCII にし、そのまま確定できる
    Standard,
    /// 積極的（段階 3）。`Standard` に加え、入力中の候補（サジェスト）の先頭も ASCII にする。
    /// かなに戻すには `ToHiragana`（F6）・`CycleForm` など
    Aggressive,
}

/// 入力中の候補に出す記号（`かっこ` → `「」` など。H-60）の位置（`convert.symbol_position`。H-63）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SymbolPosition {
    /// 候補の先頭（最良の変換より前）
    First,
    /// 最良の変換の直後（既定）
    #[default]
    AfterBest,
    /// 候補の末尾（既にある同じ表記は動かさず、出所だけ足す）
    Last,
    /// 入力中の候補には出さない（Space の候補窓の Rewriter は従来どおり）
    Off,
}

/// 数字・英字（Literal）を確定するときの幅（`convert.half_width_alnum`）。記号は変えない
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AlnumWidth {
    /// 半角にして確定する
    Half,
    /// 全角にして確定する
    Full,
    /// 打った通りに確定する（既定）
    #[default]
    FollowInput,
}

/// 未入力のときの Space で入れるスペースの幅（`input.space_width`）。Shift+Space は反対の幅。
/// かな系・全角英数のモードだけが対象（英数・半角英数は常に半角で素通し）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SpaceWidth {
    /// 半角スペース（既定。従来の動作）
    #[default]
    Half,
    /// 全角スペース
    Full,
    /// 入力モードに従う（ひらがな・カタカナ・全角英数は全角、半角カナは半角）
    FollowMode,
}

/// エンジンの設定（`config.toml` の `[input]` `[conversion]` に対応する部分）
#[derive(Debug, Clone)]
pub struct EngineConfig {
    /// Shift+英字の扱い（`input.shift_letter`）
    pub shift_letter: ShiftLetterMode,
    /// 句読点の表記（`input.punctuation`）
    pub punctuation: PunctuationStyle,
    /// 候補ウィンドウ 1 ページの候補数（`conversion.num_candidates`）
    pub page_size: usize,
    /// セッション開始時の入力モード
    pub initial_mode: InputMode,
    /// キーマップ（`[keymap]`。既定は内蔵の既定テーブルのみで上書きなし）
    pub keymap: KeyMap,
    /// 予測変換を行うか（`predict.enabled`）
    pub predict_enabled: bool,
    /// 予測変換を表示する最小の読みの文字数（`predict.min_chars`）
    pub predict_min_chars: usize,
    /// 確定直後の次語予測を行うか（`predict.next_word`）
    pub next_word_enabled: bool,
    /// 次語予測の候補数（`predict.next_word_count`）
    pub next_word_count: usize,
    /// 入力中の候補の最大件数（`convert.suggest_max`。接頭辞の候補を含めた総数の上限。H-58）
    pub suggest_max: usize,
    /// 入力中の候補に出す記号の位置（`convert.symbol_position`。H-63）
    pub symbol_position: SymbolPosition,
    /// 数字・英字（Literal）を確定するときの幅（`convert.half_width_alnum`）
    pub alnum_width: AlnumWidth,
    /// ライブ変換のチャンク長（`conversion.composing_chunk_len`）。この文字数を超える
    /// Composing 中の1つの日本語入力は、この文字数ごとに分けて変換する
    pub composing_chunk_len: usize,
    /// 候補ウィンドウの初期表示（`conversion.initial_view`）
    pub initial_view: InitialView,
    /// 文全体N-bestの候補数の起点（`conversion.beam_width`。既定値のみ。実行時のプロファイル
    /// 反映は `Effective.beam_width`（`nagi-server`）が別に持つ）
    pub beam_width: usize,
    /// 濁点・小書きキーの循環順（`input.dakuten_cycle`。タッチ入力のみ）
    pub dakuten_order: touch::DakutenOrder,
    /// Backspace で残った未変換のローマ字を保留に戻すか（`input.romaji_carryover`。H-23）
    pub romaji_carryover: bool,
    /// 曖昧入力（`input.fuzzy.enabled`）。ローマ字の取りこぼしが混ざる入力にも入力中の候補と
    /// Space 変換の候補を出し、補正の候補（出所 `Fuzzy`）を混ぜられるようにする
    pub fuzzy_input: bool,
    /// 確定後の遡及再評価（`input.fuzzy.retro_review`。`input.fuzzy.enabled` も有効なときだけ）。
    /// 直前に確定した文節を最大 2 件だけメモリ上に持ち、続きの読みが始まったら
    /// 修正候補をバックエンドに問い合わせる
    pub retro_review: bool,
    /// グライド入力（`input.glide`）。有効なときだけ `glide_input` がなぞり軌跡を認識する
    pub glide_input: bool,
    /// グライド入力の連続なぞり（`glide.continuous`）。有効なら、前の語を確定せず末尾へ連結する
    pub glide_continuous: bool,
    /// アプリごとの既定モード・素通し（`[apps]`）
    pub apps: AppsConfig,
    /// 英語の自動判定（`input.auto_english.mode`。H-51）
    pub auto_english: AutoEnglishMode,
    /// アプリごとの英語の自動判定の上書き（`input.auto_english.app_overrides`。キーは小文字のアプリ識別子）
    pub auto_english_apps: HashMap<String, AutoEnglishMode>,
    /// 英語の候補を選んで確定したとき、後ろに半角スペースを 1 つ足す（`input.auto_space_alpha`。H-74）。
    /// 続けて句読点を入力したら、足したスペースを消す
    pub auto_space_alpha: bool,
    /// 未入力のときの Space で入れるスペースの幅（`input.space_width`）
    pub space_width: SpaceWidth,
    /// スタイル変換の `{persona}` に展開する人物像（`profile.persona`。空は `None`）
    pub persona: Option<String>,
}

impl Default for EngineConfig {
    fn default() -> Self {
        EngineConfig {
            shift_letter: ShiftLetterMode::LiteralContinue,
            punctuation: PunctuationStyle::Japanese,
            page_size: 9,
            initial_mode: InputMode::Hiragana,
            keymap: KeyMap::default_preset(),
            predict_enabled: true,
            predict_min_chars: 1,
            next_word_enabled: false,
            next_word_count: 5,
            suggest_max: 200,
            symbol_position: SymbolPosition::default(),
            alnum_width: AlnumWidth::default(),
            composing_chunk_len: 30,
            initial_view: InitialView::Sentence,
            beam_width: 3,
            dakuten_order: touch::DakutenOrder::default(),
            romaji_carryover: true,
            fuzzy_input: false,
            retro_review: false,
            glide_input: false,
            glide_continuous: false,
            apps: AppsConfig::default(),
            auto_english: AutoEnglishMode::default(),
            auto_english_apps: HashMap::new(),
            auto_space_alpha: false,
            space_width: SpaceWidth::Half,
            persona: None,
        }
    }
}

/// 状態の種類（設計書 §4.3）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateKind {
    /// 未入力
    Direct,
    /// ローマ字入力中
    Composing,
    /// 変換中（注目文節あり）
    Converting,
    /// 2 文節以上の範囲選択
    RangeSelecting,
    /// スタイル変換の実行中（`Action::StyleAction`。結果の反映・Esc で抜ける）
    StyleAction,
}

/// テスト・診断用のセッションの現在状態
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionSnapshot {
    /// 状態
    pub state: StateKind,
    /// 現在のプリエディット表示
    pub preedit: PreeditView,
    /// 現在の候補ウィンドウ表示
    pub candidates: CandidatesView,
    /// 入力モード
    pub mode: InputMode,
    /// リビジョン
    pub revision: u32,
}

#[derive(Clone)]
struct Conv {
    segments: Vec<Segment>,
    focus: usize,
    visible: bool,
    /// 範囲選択の反対側の端（`Some` の間は複数文節を選択中）。選択範囲は `focus` と
    /// `range_anchor` を含む最小区間。`focus == range_anchor` になったら選択解除（`None` に戻す）
    range_anchor: Option<usize>,
    /// 文全体N-bestの表示中、各候補ごとの文節分割（`segments[0].candidates` の index と対応）。
    /// 候補選択（`NextCand`/`PrevCand`/`SelectCand`/`select_candidate`）以外の操作が来たら、
    /// 選択中の候補の分割へ丸ごと置き換えて `None` にする（`ensure_segmented`）
    sentence_alternatives: Option<Vec<Vec<Segment>>>,
}

mod style;

enum State {
    Direct,
    Composing,
    Converting(Conv),
}

struct Sent {
    preedit: PreeditView,
    candidates: CandidatesView,
    mode: InputMode,
}

/// 非同期完了の差し替え対象。`convert_sentence` に渡された引数と同じ値を持つ
#[derive(Debug, Clone)]
struct Origin {
    /// Conv.segments 内の先頭位置
    start: usize,
    /// 文節数
    count: usize,
    /// `convert_sentence` に渡した reading
    reading: String,
    /// `convert_sentence` に渡した left_context
    left: String,
}

struct Session {
    id: String,
    mode: InputMode,
    state: State,
    composer: Composer,
    /// 直前のテキスト（`set_context` の Surrounding Text のカーソル手前）
    left_context: String,
    /// フロントが報告したアプリケーション識別子
    app_id: Option<String>,
    /// フロントが報告した secure input（`set_context` が上書きする）
    secure_input: bool,
    /// 利用者が `ToggleSecret` で入れた手動シークレットモード（`set_context` の影響を受けない）
    manual_secret: bool,
    /// フロントが渡したキー矩形（曖昧入力のキー近接用）
    geometry: Option<Arc<SetLayoutGeometryParams>>,
    revision: u64,
    sent: Sent,
    /// 非同期の LLM 完了に対応する差し替え対象。未操作なら差し替える
    origins: Vec<Origin>,
    /// ライブ変換の結果（Composing 中のみ使う）。`source_reading` が現在の入力全体の reading と
    /// 一致する、または末尾への追記でその接頭辞になっている（カーソルが末尾）間だけ表示に使う
    /// （追記分は固定部分の後ろに未変換のかなとして足す。G-43）。それ以外は自然に無視される
    live_conversion: Option<LiveConversion>,
    /// ライブ変換の抑制。Backspace / DeleteForward / 変換の取り消し（Esc 等）でひらがな表示に
    /// 戻したあと、次に文字が入力（追記）されるまで `live_convert` の結果を反映しない（G-46）。
    /// Space 変換・Enter 確定など明示操作には影響しない
    live_suppressed: bool,
    /// 英語自動判定（段階 3）の入力中プレビューの抑制。F6・Esc・CycleForm 等でかなに戻したあと、
    /// 次に文字が入力されるまで入力中の自動切替を止める
    english_suppressed: bool,
    /// 変換（Space）で段階 2/3 により先頭に置いた英語の打鍵列。かな等へ戻した・別候補を確定した判定に使う
    auto_english_promoted: Option<String>,
    /// 直前の確定の記憶（`Action::UndoCommit` 用）
    last_commit: Option<LastCommit>,
    /// このキー処理で確定取消が成功した場合の `delete_before`（`finish` が読んで消費する）
    pending_delete_before: Option<u32>,
    /// 直前の確定で、英語の候補の後ろに自動のスペースを足した（`input.auto_space_alpha`）。
    /// 次の入力 1 回だけ意味を持ち、句読点だけの入力ならそのスペースを消す。フォーカス・文脈の変化でも消える
    auto_space: bool,
    /// `Action::Reconvert` の要求（次の応答の `reconvert_selection` で返す）
    pending_reconvert: bool,
    /// 12 キーのトグル入力の途中状態（直前の入力が `Toggle` のタップだったとき）
    touch_toggle: Option<TouchToggle>,
    /// 右⌘が押され、まだ他のキーが押されていない（単独タップの判定中）
    rcmd_armed: bool,
    /// 入力中（変換前）の候補。バックグラウンドで作る（`refresh_composing_candidates`）
    composing_cands: Option<ComposingCands>,
    /// 直前のグライド入力で認識した読みの候補。入力中の読みが `reading` と一致する間だけ、
    /// 入力中の候補の先頭に変換結果を並べる（Composing を抜けると捨てる）
    glide: Option<GlideState>,
    /// 入力中のサジェストの選択位置（`None` = 未選択）。サジェストが表示されている間だけ意味を持ち、
    /// 選択キー（`SuggestNext` / `SuggestPrev`）以外の操作・サジェストの入れ替わり・表示が消える
    /// ことで `None` に戻る
    suggest_selected: Option<usize>,
    /// 直前に確定した語（変換を経た最後の日本語の文節の表記）。次語予測の文脈と、
    /// 次の確定で学習するバイグラムの「直前の語」になる。語以外の確定・フォーカス喪失で消える
    last_word: Option<String>,
    /// 確定直後（Direct）の次語候補。入力が始まる・別の操作が来ると消える
    next_words: Vec<BackendCandidate>,
    /// 直近の操作（モード切替）が、確定を伴わなくても次語候補を保つ
    keep_next_words: bool,
    /// 変換開始時の入力の、読みの各部分を作ったローマ字（全角英数・半角英数の候補用）
    raw_map: RawMap,
    /// 素通しの語を入力中か（先頭が `[apps]` の対象記号だった。Space で語を確定してスペースを通す）
    passthrough_run: bool,
    /// 直近の操作で利用者がモードを切り替えた（アプリごとのモード記憶に反映する）
    mode_touched: bool,
    /// この入力エピソード（確定または入力の破棄まで）で提示済みの曖昧入力の補正候補
    /// （打った読み, 補正後の読み）。観測の二重計上を避けるためで、Direct に戻ると空にする
    fuzzy_shown: HashSet<(String, String)>,
    /// 直近に確定した日本語の文節（最大 2 件、古い順。確定後の遡及再評価用。メモリ上だけで、
    /// ディスクにもログにも出さない）。次の確定・取り消し・カーソル移動・フォーカス喪失・
    /// モード切替・状態のリセット・secure input で破棄する
    recent_commits: Vec<RecentCommit>,
    /// このキー処理の中で、確定が `recent_commits` に記録された（`finish` が読んで消費する。
    /// 記録を経ない確定が起きたら、古い記録を捨てるために使う）
    retro_fresh: bool,
    /// 直近に通知した遡及再評価の修正候補（`accept_retro_review` で採用できる）
    retro_offer: Option<RetroOffer>,
    /// 実行中のスタイル変換（`Some` の間が `StateKind::StyleAction`）
    style_run: Option<style::StyleRun>,
    /// スタイル変換の実行ごとに増える番号（`StyleRequest::revision`）
    style_seq: u64,
    /// まだ `take_style_request` で取り出されていないスタイル変換の要求
    style_request: Option<crate::style::StyleRequest>,
    /// 実行中のスタイル変換が取り消された（サーバーへ `style_done` を送る合図）
    style_cancelled: bool,
}

impl Session {
    /// 学習・次語予測・遡及再評価などを止める状況か（フロントの secure input または手動シークレット）
    fn effective_secure_input(&self) -> bool {
        self.secure_input || self.manual_secret
    }
}

/// 確定後の遡及再評価の対象にする、直近に確定した文節
#[derive(Debug, Clone)]
struct RecentCommit {
    /// 読み（ひらがな）
    reading: String,
    /// 確定した表記
    surface: String,
    /// 確定時点の左文脈
    left_context: String,
    /// 確定した表記の UTF-16 コード単位の長さ
    len_utf16: u32,
    /// すでに修正候補を問い合わせた（同じ確定に対しては 1 回だけ）
    reviewed: bool,
}

/// 通知した遡及再評価の修正候補（採用されたら学習に回す）
#[derive(Debug, Clone)]
struct RetroOffer {
    /// 確定した文節の読み
    prev_reading: String,
    /// 確定した表記
    prev_surface: String,
    /// 確定時点の左文脈
    left_context: String,
    /// 確定した表記の UTF-16 コード単位の長さ
    len_utf16: u32,
    /// 修正候補（補正後の読み, 表記）
    candidates: Vec<(String, String)>,
}

/// 保持する直近の確定の最大件数
const RECENT_COMMITS_MAX: usize = 2;
/// 遡及再評価を始める、続きの読みの最小文字数
const RETRO_MIN_NEXT_CHARS: usize = 2;
/// 遡及再評価の修正候補の最大数
const RETRO_LIMIT: usize = 3;

/// 入力中（変換前）の候補 1 つ
#[derive(Debug, Clone, PartialEq, Eq)]
struct ComposingItem {
    surface: String,
    /// 先頭から何文字（Unicode スカラー）の読みを置き換えるか
    covers: usize,
    sources: Vec<CandidateSource>,
    /// 曖昧入力の候補の、補正後の読み
    reading: Option<String>,
}

/// レイアウトが `flick:*` で伝えたフリック割り当て（`SetLayoutGeometryParams::flick_letter_map`）。
/// `flick:*` が 1 件でもあれば、そのレイアウトの実際の割り当てだけを返す（無い数字・記号は誤爆扱いしない）。
/// 1 件も無い（旧クライアント・幾何情報なし）ときは `None`で、呼び出し側が QWERTY 上段の数字
/// （`top_row_letter_for_digit`）へフォールバックする
fn layout_flick_map(
    geometry: Option<&SetLayoutGeometryParams>,
) -> Option<std::collections::HashMap<char, char>> {
    let g = geometry?;
    g.keys
        .iter()
        .any(|k| k.id.starts_with("flick:"))
        .then(|| g.flick_letter_map())
}

/// フリック誤爆を戻した読み（レイアウトの割り当て、無ければ上段の数字。入力全体のときの判断は呼び出し側）
fn flick_recovered(sess: &Session) -> Option<String> {
    match layout_flick_map(sess.geometry.as_deref()) {
        Some(map) => sess
            .composer
            .flick_recovered_reading(|c| map.get(&c).copied()),
        None => sess.composer.flick_digit_recovered_reading(),
    }
}

/// 曖昧入力に渡す、入力中の読みの元になった実際の打鍵列とキー矩形（所有版。`hint` で借りる）
#[derive(Default)]
struct TypingSnapshot {
    strokes: Option<Vec<Stroke>>,
    flicks: Option<Vec<Option<(f32, f32)>>>,
    geometry: Option<Arc<SetLayoutGeometryParams>>,
    /// QWERTY 上段の上フリックの数字誤爆を戻した読み（`5おうきょう` → `とうきょう`。`Composer::
    /// flick_digit_recovered_reading`）。入力全体のときだけ
    flick_recovered: Option<String>,
}

impl TypingSnapshot {
    /// `reading` が Composer の入力全体のときだけ、その打鍵列・フリックを取る
    /// （一部の読みや、変換結果から戻した読みでは対応が取れないので渡さない）
    fn of(sess: &Session, reading: &str) -> Self {
        let whole = sess.composer.text() == reading;
        TypingSnapshot {
            strokes: whole.then(|| sess.composer.strokes()),
            flicks: whole.then(|| sess.composer.flicks()),
            geometry: sess.geometry.clone(),
            flick_recovered: whole.then(|| flick_recovered(sess)).flatten(),
        }
    }

    fn hint(&self) -> TypingHint<'_> {
        TypingHint {
            strokes: self.strokes.as_deref(),
            flicks: self.flicks.as_deref(),
            geometry: self.geometry.as_deref(),
        }
    }
}

/// 入力全体の読みと、その各部分を作ったローマ字（打鍵）の対応。Space 変換の開始時に Composer の
/// 打鍵列から作る。`groups` は読みを先頭から順に区切った `(文字数, 元の打鍵)` で、1 つの打鍵列が
/// 作る文字（`kya` → きゃ）は分けない。Literal の文字は自身が元の打鍵。対応が取れなければ空
#[derive(Debug, Clone, Default)]
struct RawMap {
    /// 入力全体の読み（Composer のテキスト）
    reading: String,
    groups: Vec<(usize, String)>,
}

impl RawMap {
    /// 読みの `start` 文字目から始まる `reading` に対応するローマ字。区切りが合わない（文節の境界が
    /// 打鍵の途中にある）・対応が不明なら `None`
    fn raw_for(&self, start: usize, reading: &str) -> Option<String> {
        let len = reading.chars().count();
        let mut pos = 0;
        let mut out = String::new();
        for (count, raw) in &self.groups {
            if pos >= start + len {
                break;
            }
            if pos >= start {
                out.push_str(raw);
            } else if pos + count > start {
                return None;
            }
            pos += count;
            if pos > start + len {
                return None;
            }
        }
        (pos >= start + len && !out.is_empty()).then_some(out)
    }
}

/// グライド入力の認識結果（入力中の読みの元）
#[derive(Debug, Clone, PartialEq)]
struct GlideState {
    /// 最有力の読み（入力中の文字列に入れたもの。連続なぞりでは連結後の読み全体）
    reading: String,
    /// 認識した読み（良い順。先頭は `reading` と同じ。連続なぞりでは前の読みに末尾の語の各候補を連結したもの）
    readings: Vec<String>,
    /// 確定・学習の単位となる各ストロークの読み（単一ストロークは 1 要素、連続なぞりは各語を順に持つ）
    strokes: Vec<String>,
}

/// 入力中（変換前）の候補の一覧。`reading` が現在の入力と一致する間だけ表示と選択に使う
#[derive(Debug, Clone, PartialEq, Eq)]
struct ComposingCands {
    /// 一部の候補だけを先に出したもの（グライド入力の直後）。バックグラウンドで全体を作り直す
    partial: bool,
    reading: String,
    /// 計算時点の左文脈。文脈が変わった（同じ読みの再入力でも）ら作り直す
    left_context: String,
    items: Vec<ComposingItem>,
}

/// Rewriter が通常の候補として出した記号か（出所が Rewriter だけで、記号の読みの候補に含まれる）
fn is_rewriter_symbol(surface: &str, sources: &[CandidateSource], symbols: &[String]) -> bool {
    sources == [CandidateSource::Rewriter] && symbols.iter().any(|s| s == surface)
}

/// 入力中の候補の最大件数
const COMPOSING_CANDIDATES_LIMIT: usize = 12;
/// 上段の上フリックの数字誤爆の復元から混ぜる「もしかして」候補の最大数
const FLICK_DIGIT_ITEMS: usize = 3;

/// `partial_suggestions`（モバイル）での、読み全体を置き換える入力中の候補の最大件数。
/// 一覧をスクロールして接頭辞・単語単位の候補へ降りていくため、通常の候補を多めに出す
const COMPOSING_CANDIDATES_LIMIT_PARTIAL: usize = 30;

/// 読み全体が記号の読みに一致したときに入力中の候補へ足す記号の最大件数（H-60）
const SYMBOL_WHOLE_LIMIT: usize = 16;

/// 読みの接頭辞が記号の読みに一致したときに足す記号の最大件数（H-60）
const SYMBOL_PREFIX_LIMIT: usize = 3;

/// 読みの接頭辞 1 つあたりの候補の最大件数（長さ 2 以上。H-58）。長い接頭辞は、辞書が文の途中の
/// 切り方違いの似た候補を並べるので少なく、短いほど語として意味のある候補が増える
fn prefix_candidates_limit(len: usize) -> usize {
    match len {
        0..=1 => 30,
        2 => 10,
        3..=4 => 8,
        _ => 6,
    }
}

/// 1 文字の読みの候補（漢字）の最大件数（H-58）
const PREFIX_TAIL_LIMIT: usize = 30;

/// 12 キーのトグル入力で、直前に入れた文字（同じキーが続けて押されたら置き換える）
#[derive(Debug, Clone, Copy)]
struct TouchToggle {
    key: KanaKey,
    /// `touch::key_chars` の添字
    index: usize,
    /// 文字を入れたあとのカーソル位置（別の編集があれば一致しなくなる）
    cursor: usize,
    ch: char,
}

/// ライブ変換のキャッシュ
#[derive(Clone)]
struct LiveConversion {
    /// 計算時点の入力全体（Composing の全 piece を連結した）reading
    source_reading: String,
    /// 変換結果のセグメント列（reading を連結すると `source_reading` に一致する）
    segments: Vec<Segment>,
    /// 変換したチャンクのうち、バックエンドの結果が妥当だったものの `(reading, left_context)`。
    /// 予算超過で辞書寄りの結果になっていた場合に、LLM の遅延完了（`Completion`）で
    /// 全文を再変換して置き換えるための照合キー（G-47）
    chunks: Vec<(String, String)>,
}

/// 表示に使うライブ変換結果（`Engine::live_view`）
struct LiveView {
    /// 変換済みで固定された部分
    fixed: Vec<Segment>,
    /// 固定部分の後ろに追記された未変換の部分（追記が無ければ空）
    tail: Vec<Segment>,
}

/// 直前の確定の記憶（Ctrl+Backspace での確定取消に使う。確定のたびに置き換わり、
/// 確定取消以外の操作が来ると `handle_key` が破棄する。1回分だけ保持する）
#[derive(Clone)]
struct LastCommit {
    /// 確定前の入力（Composer に復元するための Piece 列。Converting だった場合は
    /// 各文節の reading から作る。変換結果は失われ、ひらがなに戻る（Escape での
    /// 変換取消と同じ扱い）
    pieces: Vec<Piece>,
    /// 確定した文字列の UTF-16 コード単位での長さ（`ProcessKeyResult.delete_before` に使う）
    committed_len_utf16: u32,
}

/// 変換の始め方
#[derive(Clone, Copy, PartialEq, Eq)]
enum Start {
    Convert,
    Katakana,
    Hiragana,
    HankakuKana,
    ZenkakuAlnum,
    HankakuAlnum,
}

/// 状態機械エンジン
pub struct Engine {
    backend: Arc<dyn ConversionBackend>,
    config: EngineConfig,
    keymap: KeyMap,
    table: Arc<RomajiTable>,
    sessions: HashMap<String, Session>,
    observer: Option<Arc<dyn CommitObserver>>,
    /// フロントが渡したキー矩形の既定（`set_layout_geometry` の `session_id` 省略）
    geometry: Option<Arc<SetLayoutGeometryParams>>,
    /// アプリごとに覚えたモード（キーは小文字のアプリ識別子。`[apps] remember_mode`。再起動で消える）
    app_modes: HashMap<String, InputMode>,
    /// アプリごとの記憶が変わったときの通知先（永続化。`set_mode_observer`）
    mode_observer: Option<Arc<dyn ModeObserver>>,
    /// フロントが「読みの接頭辞だけを置き換える候補」への対応を宣言したか（`initialize` の
    /// `capabilities.partial_suggestions`。設定の再読み込みでは変わらない）
    partial_suggestions: bool,
    /// フロントが拡張入力モード（カタカナ・半角カナ・全角英数・半角英数）の表示に対応しているか
    /// （`initialize` の `capabilities.extended_input_modes`）。対応しないフロントへは基本の 2 つに読み替えて返す
    extended_input_modes: bool,
    /// 利用者が `ToggleLive` でライブ変換を切っているか（実行中のエンジンの間だけ。設定の再読み込みでは変わらない）
    live_disabled: AtomicBool,
    /// `end_session` で破棄された実行中スタイル変換の件数（`take_style_cancellations` で回収）
    style_cancellations: usize,
}

/// ひらがな（小書き・濁点つきを含む）と長音符か
fn is_hiragana_char(c: char) -> bool {
    matches!(c, '\u{3041}'..='\u{3096}' | 'ー')
}

fn tail_chars(s: &str, n: usize) -> String {
    let count = s.chars().count();
    s.chars().skip(count.saturating_sub(n)).collect()
}

fn push_candidate(items: &mut Vec<Candidate>, surface: &str, sources: &[CandidateSource]) {
    push_candidate_with(items, surface, sources, None);
}

/// 補正後の読み（曖昧入力の候補）つきで候補を足す
fn push_candidate_with(
    items: &mut Vec<Candidate>,
    surface: &str,
    sources: &[CandidateSource],
    reading: Option<&str>,
) {
    if let Some(existing) = items.iter_mut().find(|c| c.surface == surface) {
        for s in sources {
            if !existing.sources.contains(s) {
                existing.sources.push(*s);
            }
        }
    } else {
        items.push(Candidate {
            surface: surface.to_string(),
            sources: sources.to_vec(),
            reading: reading.map(str::to_string),
        });
    }
}

/// 候補の末尾に並べる「形式の変換」（最大 `FORM_CANDIDATES_MAX` 種）: ひらがな・全角カタカナ・
/// 半角カタカナ（出所 `Kana`。半角は半角カナにできる文字だけのとき）、全角英数・半角英数
/// （出所 `Rewriter`。入力したローマ字 `raw` が分かるときだけ）。既出の表記は呼び出し側が
/// 重ねない（`push_candidate`）
fn form_candidates(reading: &str, raw: Option<&str>) -> Vec<(String, CandidateSource)> {
    let katakana = to_katakana(reading);
    let mut out = vec![
        (reading.to_string(), CandidateSource::Kana),
        (katakana.clone(), CandidateSource::Kana),
    ];
    for surface in nagi_rewriter::HankakuKatakana.rewrite(&katakana) {
        out.push((surface, CandidateSource::Kana));
    }
    if let Some(raw) = raw {
        for surface in nagi_rewriter::ZenkakuAlnum.rewrite(raw) {
            out.push((surface, CandidateSource::Rewriter));
        }
        if raw.chars().all(|c| c.is_ascii_graphic()) {
            out.push((raw.to_string(), CandidateSource::Rewriter));
        }
    }
    out
}

/// 英語の自動判定で、打鍵列 `raw` の ASCII 候補を動かす先の位置（`items` の添字）。動かさないなら `None`。
/// 自信が高い（High）なら先頭の次、中程度（Mid）なら主要な候補の少し後ろ（3 番目）。現在の先頭候補
/// （最初の Space で出るもの）は変えない。`main_len` は「形式の変換」を足す前の候補数
fn english_slot(
    level: nagi_english::Level,
    main_len: usize,
    mode: AutoEnglishMode,
) -> Option<usize> {
    if mode == AutoEnglishMode::Off {
        return None;
    }
    let target = match level {
        // 段階 2 以上: 非常に高い自信なら先頭（そのまま確定できる）
        nagi_english::Level::High if mode >= AutoEnglishMode::Standard => {
            return (main_len >= 1).then_some(0);
        }
        nagi_english::Level::High => 1,
        nagi_english::Level::Mid => 3,
        _ => return None,
    };
    let target = target.min(main_len);
    (target >= 1).then_some(target)
}

/// `items` の中の表記 `raw` を `slot` へ前に動かす（すでにその位置より前なら何もしない）。
/// 動かしたら元の位置を返す（呼び出し側が対応する並びも同じように動かせる）
fn move_candidate_forward(items: &mut [Candidate], raw: &str, slot: usize) -> Option<usize> {
    let pos = items.iter().position(|c| c.surface == raw)?;
    if pos <= slot || pos == 0 {
        return None;
    }
    items[slot..=pos].rotate_right(1);
    Some(pos)
}

impl Engine {
    /// エンジンを作る
    pub fn new(backend: Arc<dyn ConversionBackend>, config: EngineConfig) -> Self {
        let table = Arc::new(RomajiTable::standard().with_punctuation(config.punctuation));
        let keymap = config.keymap.clone();
        Engine {
            backend,
            config,
            keymap,
            table,
            sessions: HashMap::new(),
            observer: None,
            geometry: None,
            app_modes: HashMap::new(),
            mode_observer: None,
            partial_suggestions: false,
            extended_input_modes: false,
            live_disabled: AtomicBool::new(false),
            style_cancellations: 0,
        }
    }

    /// 拡張入力モードを応答の `mode` にそのまま出すか。フロントが対応を宣言したとき
    /// （`initialize` の `capabilities.extended_input_modes`）だけ有効にする。無効なら、
    /// かな系は `Hiragana`、英数系は `Alphanumeric` に読み替えて返す
    pub fn set_extended_input_modes(&mut self, enabled: bool) {
        self.extended_input_modes = enabled;
    }

    /// 応答に出す入力モード（`set_extended_input_modes` の設定による読み替え）
    fn wire_mode(&self, mode: InputMode) -> InputMode {
        if self.extended_input_modes {
            mode
        } else {
            mode.basic()
        }
    }

    /// 現在のキーマップ（`get_keymap` 用）
    pub fn keymap(&self) -> &KeyMap {
        &self.keymap
    }

    /// 利用者が `ToggleLive` でライブ変換を切っているか
    pub fn live_conversion_disabled(&self) -> bool {
        self.live_disabled.load(Ordering::Relaxed)
    }

    /// 接頭辞だけを置き換える候補（入力中のサジェストの拡充。H-58）を出すか。フロントが対応を
    /// 宣言したとき（`initialize` の `capabilities.partial_suggestions`）だけ有効にする
    pub fn set_partial_suggestions(&mut self, enabled: bool) {
        self.partial_suggestions = enabled;
    }

    /// `set_layout_geometry` メソッド: キーボードのキー矩形を受け取り、曖昧入力のキー配置に使う。
    /// `session_id` があればそのセッションだけ、無ければ既存のすべてのセッションと以後の新しい
    /// セッションの既定にする。曖昧入力に使えない配置（英字キーが 10 個未満。12 キーのかななど）は無視する
    pub fn set_layout_geometry(&mut self, params: &SetLayoutGeometryParams) {
        if !params.is_usable_for_fuzzy() {
            return;
        }
        let geometry = Arc::new(params.clone());
        match &params.session_id {
            Some(id) => {
                let mut sess = self.take_session(id);
                sess.geometry = Some(geometry);
                self.sessions.insert(id.clone(), sess);
            }
            None => {
                for sess in self.sessions.values_mut() {
                    sess.geometry = Some(geometry.clone());
                }
                self.geometry = Some(geometry);
            }
        }
    }

    /// セッションのレイアウトが伝えたフリック割り当て（フリック文字 → 本来の英字）。`flick:*` が無ければ
    /// `None`（呼び出し側は QWERTY 上段の数字へフォールバックする）
    pub fn session_flick_map(
        &self,
        session_id: &str,
    ) -> Option<std::collections::HashMap<char, char>> {
        let geometry = match self.sessions.get(session_id) {
            Some(sess) => sess.geometry.as_deref(),
            None => self.geometry.as_deref(),
        };
        layout_flick_map(geometry)
    }

    /// 確定・学習削除の通知先を設定する（学習など）
    pub fn set_commit_observer(&mut self, observer: Arc<dyn CommitObserver>) {
        self.observer = Some(observer);
    }

    /// アプリごとのモードの記憶の通知先を設定する（永続化など）
    pub fn set_mode_observer(&mut self, observer: Arc<dyn ModeObserver>) {
        self.mode_observer = Some(observer);
    }

    /// 保存済みのアプリごとのモードを記憶に投入する（起動時。キーは小文字に揃える）。既存の記憶は残す
    pub fn load_app_modes<I>(&mut self, modes: I)
    where
        I: IntoIterator<Item = (String, InputMode)>,
    {
        for (app, mode) in modes {
            self.app_modes.insert(app.to_lowercase(), mode);
        }
    }

    /// アプリごとのモードの記憶を全て消す（学習データの全削除など）
    pub fn clear_app_modes(&mut self) {
        self.app_modes.clear();
    }

    /// 設定を差し替える（設定ファイルの再読み込み）。既存のセッションにも、次の入力から反映される
    pub fn update_config(&mut self, config: EngineConfig) {
        self.table = Arc::new(RomajiTable::standard().with_punctuation(config.punctuation));
        for sess in self.sessions.values_mut() {
            sess.composer
                .reconfigure(self.table.clone(), config.shift_letter);
            sess.composer.set_carryover(config.romaji_carryover);
            sess.sent.candidates.page_size = config.page_size as u32;
        }
        self.keymap = config.keymap.clone();
        self.config = config;
    }

    /// 現在の設定
    pub fn config(&self) -> &EngineConfig {
        &self.config
    }

    /// 使用中のバックエンド名（診断用）
    pub fn backend_name(&self) -> &str {
        self.backend.name()
    }

    /// バックエンドの完了通知を取り出す
    pub fn backend_completions(&self) -> Vec<Completion> {
        self.backend.take_completions()
    }

    /// バックエンドの完了通知の waker を登録する
    pub fn set_backend_waker(&self, waker: Arc<dyn Fn() + Send + Sync>) {
        self.backend.set_waker(waker);
    }

    fn new_session(&self) -> Session {
        let mut composer = Composer::new(self.table.clone(), self.config.shift_letter);
        composer.set_carryover(self.config.romaji_carryover);
        Session {
            id: String::new(),
            mode: self.config.initial_mode,
            state: State::Direct,
            composer,
            left_context: String::new(),
            app_id: None,
            secure_input: false,
            manual_secret: false,
            geometry: self.geometry.clone(),
            revision: 0,
            sent: Sent {
                preedit: PreeditView::default(),
                candidates: CandidatesView {
                    page_size: self.config.page_size as u32,
                    ..Default::default()
                },
                mode: self.config.initial_mode,
            },
            origins: Vec::new(),
            live_conversion: None,
            live_suppressed: false,
            english_suppressed: false,
            auto_english_promoted: None,
            last_commit: None,
            pending_delete_before: None,
            auto_space: false,
            pending_reconvert: false,
            touch_toggle: None,
            rcmd_armed: false,
            composing_cands: None,
            glide: None,
            suggest_selected: None,
            last_word: None,
            next_words: Vec::new(),
            keep_next_words: false,
            raw_map: RawMap::default(),
            passthrough_run: false,
            mode_touched: false,
            fuzzy_shown: HashSet::new(),
            recent_commits: Vec::new(),
            retro_fresh: false,
            retro_offer: None,
            style_run: None,
            style_seq: 0,
            style_request: None,
            style_cancelled: false,
        }
    }

    fn take_session(&mut self, id: &str) -> Session {
        let s = match self.sessions.remove(id) {
            Some(s) => s,
            None => {
                let mut s = self.new_session();
                s.id = id.to_string();
                s
            }
        };
        self.announce_session(&s);
        s
    }

    /// シークレット（secure input・手動）の出入りで、確定した語・次語候補・遡及再評価の対象を持ち越さない
    fn enter_or_leave_secret(sess: &mut Session) {
        sess.last_word = None;
        sess.next_words.clear();
        Self::discard_recent_commits(sess);
    }

    /// バックエンドへ、これから処理するセッションの状況（学習を止めるかの判断材料）を伝える
    fn announce_session(&self, sess: &Session) {
        self.backend.set_session_context(&CommitContext {
            session_id: &sess.id,
            app_id: sess.app_id.as_deref(),
            secure_input: sess.effective_secure_input(),
        });
    }

    /// セッションの学習の判断材料 `(アプリの識別子, secure input または手動シークレットか)`。未知のセッションは `(None, false)`
    pub fn session_privacy(&self, session_id: &str) -> (Option<String>, bool) {
        self.sessions.get(session_id).map_or((None, false), |s| {
            (s.app_id.clone(), s.effective_secure_input())
        })
    }

    /// キー 1 つを処理する
    pub fn process_key(&mut self, session_id: &str, key: &KeyEvent) -> ProcessKeyResult {
        let mut sess = self.take_session(session_id);
        sess.origins.clear();
        sess.touch_toggle = None;
        let had_auto_space = std::mem::take(&mut sess.auto_space);
        let mut commit = String::new();
        let consumed = self.handle_key(&mut sess, key, &mut commit);
        Self::settle_auto_space(&mut sess, had_auto_space, &mut commit);
        // アプリに渡るキー（カーソル移動・削除・改行など）は、直前の確定との隣接を崩す
        if !consumed && key.kind != KeyKind::FlagsChanged {
            Self::discard_recent_commits(&mut sess);
        }
        self.remember_mode(&mut sess);
        let result = self.finish(&mut sess, consumed, commit);
        self.sessions.insert(session_id.to_string(), sess);
        result
    }

    /// `insert_reading` メソッド（タッチ入力）: ローマ字を経由せず、読み（かな）を挿入する。
    /// 12 キーのキー・操作（タップ・トグル・フリック）や、濁点・小書きの循環もここで解決する
    pub fn insert_reading(&mut self, session_id: &str, input: &ReadingInput) -> ProcessKeyResult {
        self.insert_reading_touch(session_id, input, None, None)
    }

    /// `insert_reading` に、タッチ位置（QWERTY の 1 文字のキー内の相対位置）とフリックの角度・距離
    /// （12 キー）を足したもの。曖昧入力が使う任意の情報で、省略すれば `insert_reading` と同じ。
    /// 座標は preedit の間だけ Composer が持ち、確定・破棄・フォーカス喪失で消える
    pub fn insert_reading_touch(
        &mut self,
        session_id: &str,
        input: &ReadingInput,
        touch: Option<TouchPoint>,
        flick: Option<FlickDetail>,
    ) -> ProcessKeyResult {
        let mut sess = self.take_session(session_id);
        sess.origins.clear();
        Self::cancel_style_run(&mut sess);
        sess.last_commit = None;
        let had_auto_space = std::mem::take(&mut sess.auto_space);
        let mut commit = String::new();
        let consumed = self.apply_reading(&mut sess, input, touch, flick, &mut commit);
        Self::settle_auto_space(&mut sess, had_auto_space, &mut commit);
        let result = self.finish(&mut sess, consumed, commit);
        self.sessions.insert(session_id.to_string(), sess);
        result
    }

    /// `glide_input` メソッド（タッチ入力）: QWERTY のなぞり軌跡から読みを求めて入力する。
    /// 1 ストローク = 1 語。`input.glide` が無効・配置（`set_layout_geometry`）が無い・ひらがなモードでない・
    /// 認識できないときは何も変えず消費しない。認識できたら、`glide.continuous` が無効（既定）なら
    /// 入力中・変換中の内容を確定してから新しい語を始め、有効なら確定せず既存の未確定列の末尾へ連結して
    /// 文変換・候補更新できるようにする。認識した読みを変換した表記を出所 `Glide` の候補にする
    /// （選ぶとその候補の読みで確定・学習する）
    pub fn glide_input(&mut self, params: &GlideInputParams) -> ProcessKeyResult {
        let mut sess = self.take_session(&params.session_id);
        sess.origins.clear();
        // 進行中のスタイル変換の結果が、なぞり入力の後に遅れて届いて入力を上書きしないようにする
        Self::cancel_style_run(&mut sess);
        sess.last_commit = None;
        sess.auto_space = false;
        let mut commit = String::new();
        let consumed = self.apply_glide(&mut sess, params, &mut commit);
        let result = self.finish(&mut sess, consumed, commit);
        self.sessions.insert(params.session_id.clone(), sess);
        result
    }

    fn apply_glide(
        &self,
        sess: &mut Session,
        params: &GlideInputParams,
        commit: &mut String,
    ) -> bool {
        if !self.config.glide_input || !sess.mode.is_kana() {
            return false;
        }
        let Some(geometry) = sess.geometry.clone() else {
            return false;
        };
        if params
            .layout_id
            .as_ref()
            .is_some_and(|id| *id != geometry.layout_id)
        {
            return false;
        }
        // 認識に失敗したときに入力中の内容を動かさないよう、確定の前に認識する
        let found = self
            .backend
            .glide_readings(&params.points, &geometry, GLIDE_READINGS);
        let found: Vec<GlideReading> = found
            .into_iter()
            .filter(|g| !g.reading.is_empty())
            .collect();
        let rerank_left = self.glide_rerank_left_context(sess);
        let readings = self.rerank_glide_readings(found, &rerank_left);
        let Some(top) = readings.first().cloned() else {
            return false;
        };
        // 連続なぞり（`glide.continuous = true`）かつすでに未確定の語がある: 自動確定せず末尾へ連結する
        if self.config.glide_continuous {
            if matches!(sess.state, State::Converting(_)) {
                self.append_glide_to_converting(sess, &top);
                return true;
            }
            if matches!(sess.state, State::Composing) {
                self.append_glide_to_composing(sess, top, readings, commit);
                return true;
            }
        }
        // 前の語（入力中・変換中）は確定して、新しい語を始める。直前もグライド入力で、まだ読みが
        // そのままなら、先頭の候補（変換結果）で確定する（選ぶのを省いた次の語へ進めるように）
        if !matches!(sess.state, State::Direct) {
            let previous_glide = matches!(sess.state, State::Composing)
                && sess.glide.as_ref().is_some_and(|g| {
                    sess.composer.text() == g.reading && !sess.composer.has_pending()
                })
                && sess
                    .composing_cands
                    .as_ref()
                    .and_then(|c| c.items.first())
                    .is_some_and(|i| i.sources.contains(&CandidateSource::Glide));
            if !(previous_glide && self.select_composing(sess, 0, commit)) {
                self.commit_all(sess, commit);
            }
        }
        sess.last_commit = None;
        sess.touch_toggle = None;
        sess.live_conversion = None;
        sess.live_suppressed = false;
        sess.english_suppressed = false;
        sess.auto_english_promoted = None;
        sess.composer.clear();
        let mut chars = top.chars();
        if let Some(first) = chars.next() {
            self.insert_stroke(
                sess,
                Stroke {
                    ch: first,
                    touch: None,
                    flick: None,
                },
                commit,
            );
        }
        for c in chars {
            sess.composer.insert_char(c);
        }
        sess.glide = Some(GlideState {
            reading: top.clone(),
            readings,
            strokes: vec![top.clone()],
        });
        // 認識した読みの変換結果を、すぐに候補として出す。残り（通常の候補）はバックグラウンドで足す
        let items = self.glide_items(sess, &top);
        sess.suggest_selected = None;
        sess.composing_cands = Some(ComposingCands {
            partial: true,
            reading: top,
            left_context: sess.left_context.clone(),
            items,
        });
        true
    }

    /// 連続なぞり（`State::Composing`）: 既存の未確定文字列の末尾へ新しい読みを連結し、
    /// 連結後の全体を 1 つの文として変換した候補を先頭に並べる
    fn append_glide_to_composing(
        &self,
        sess: &mut Session,
        top: String,
        readings: Vec<String>,
        commit: &mut String,
    ) {
        sess.composer.flush_pending();
        sess.composer.move_end();
        let prefix = sess.composer.text();
        let mut strokes = match sess.glide.take() {
            Some(g) if g.reading == prefix => g.strokes,
            _ if !prefix.is_empty() => vec![prefix.clone()],
            _ => Vec::new(),
        };
        strokes.push(top.clone());
        sess.last_commit = None;
        sess.touch_toggle = None;
        sess.live_conversion = None;
        sess.live_suppressed = false;
        sess.english_suppressed = false;
        sess.auto_english_promoted = None;
        if prefix.is_empty() {
            let mut chars = top.chars();
            if let Some(first) = chars.next() {
                self.insert_stroke(
                    sess,
                    Stroke {
                        ch: first,
                        touch: None,
                        flick: None,
                    },
                    commit,
                );
            }
            for c in chars {
                sess.composer.insert_char(c);
            }
        } else {
            self.backend.cancel_pending();
            for c in top.chars() {
                sess.composer.insert_char(c);
            }
        }
        let whole = sess.composer.text();
        let combined_readings: Vec<String> = readings
            .into_iter()
            .map(|r| format!("{prefix}{r}"))
            .collect();
        sess.glide = Some(GlideState {
            reading: whole.clone(),
            readings: combined_readings,
            strokes,
        });
        let items = self.glide_items(sess, &whole);
        sess.suggest_selected = None;
        sess.composing_cands = Some(ComposingCands {
            partial: true,
            reading: whole,
            left_context: sess.left_context.clone(),
            items,
        });
    }

    /// 連続なぞり（`State::Converting`）: 既存の変換中セグメント列を確定せず、末尾へ新しい語を
    /// 変換して連結し、連結した先頭文節に注目して候補を更新する
    fn append_glide_to_converting(&self, sess: &mut Session, top: &str) {
        sess.last_commit = None;
        sess.touch_toggle = None;
        let auto_mode = self.converting_auto_english(sess);
        let left_context = sess.left_context.clone();
        let State::Converting(conv) = &mut sess.state else {
            return;
        };
        self.ensure_segmented(conv);
        let mut left = left_context.clone();
        for seg in &conv.segments {
            left.push_str(&seg.surface);
        }
        let left = tail_chars(&left, LEFT_CONTEXT_CHARS);
        let converted = self.backend.convert_sentence(top, &left);
        let joined: String = converted.iter().map(|s| s.reading.as_str()).collect();
        let appended: Vec<Segment> = if converted.is_empty() || joined != top {
            vec![Segment::plain(top, SegmentKind::Japanese, 0)]
        } else {
            converted
                .into_iter()
                .map(|s| Segment {
                    reading: s.reading,
                    surface: s.surface,
                    kind: SegmentKind::Japanese,
                    candidates: None,
                    chunk_id: 0,
                    original: None,
                })
                .collect()
        };
        let new_focus = conv.segments.len();
        conv.segments.extend(appended);
        for (i, seg) in conv.segments.iter_mut().enumerate() {
            seg.chunk_id = i as u32;
        }
        conv.focus = new_focus;
        conv.range_anchor = None;
        conv.sentence_alternatives = None;
        conv.visible = true;
        self.ensure_candidates(&left_context, &sess.raw_map, conv, new_focus, auto_mode);
    }

    /// グライド読みの再順位付けに渡す左文脈（未確定の入力があればその表記・読みも末尾へ足す）
    fn glide_rerank_left_context(&self, sess: &Session) -> String {
        let mut left = sess.left_context.clone();
        match &sess.state {
            State::Direct => {}
            State::Composing => {
                let text = sess.composer.text();
                let chars = text.chars().count();
                if let Some(surface) = sess
                    .composing_cands
                    .as_ref()
                    .filter(|c| c.reading == text)
                    .and_then(|c| c.items.first())
                    .filter(|i| i.covers == chars)
                    .map(|i| i.surface.as_str())
                {
                    left.push_str(surface);
                } else {
                    left.push_str(&text);
                }
            }
            State::Converting(conv) => {
                for seg in &conv.segments {
                    left.push_str(&seg.surface);
                }
            }
        }
        left
    }

    /// 左文脈があれば、認識した読み（上位 [`GLIDE_READINGS`] 件）を左文脈のもとでの尤もらしさで並べ直す。
    /// 並べ替えは認識のスコア + 文脈の対数確率 × [`GLIDE_CONTEXT_WEIGHT`] の降順（同点は認識順）。
    /// 左文脈が空・読みが 1 つ・バックエンドが採点できないときは認識の順位のまま
    fn rerank_glide_readings(&self, found: Vec<GlideReading>, left_context: &str) -> Vec<String> {
        const FLOOR: f32 = -1000.0;
        let left = tail_chars(left_context, LEFT_CONTEXT_CHARS);
        let readings: Vec<String> = found.iter().map(|g| g.reading.clone()).collect();
        if left.is_empty() || readings.len() < 2 {
            return readings;
        }
        let Some(ctx) = self
            .backend
            .score_glide_readings(&readings, &left)
            .filter(|c| c.len() == readings.len())
        else {
            return readings;
        };
        // 採点がすべて非有限（NaN/Inf）なら信頼できないので、認識順のまま
        if ctx.iter().all(|c| !c.is_finite()) {
            return readings;
        }
        let clean = |x: f32| if x.is_finite() { x.max(FLOOR) } else { FLOOR };
        let mut order: Vec<(usize, f32)> = found
            .iter()
            .zip(&ctx)
            .enumerate()
            .map(|(i, (g, c))| (i, g.score + GLIDE_CONTEXT_WEIGHT * clean(*c)))
            .collect();
        order.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        order
            .into_iter()
            .map(|(i, _)| found[i].reading.clone())
            .collect()
    }

    /// グライド入力で認識した各読みの変換結果（出所 `Glide`）。最有力の読みは左文脈つきの
    /// 文変換（辞書 + LLM）、ほかの読みは軽い辞書・学習の最良候補（遅延を増やさないため LLM は通さない）。
    /// 同じ表記は 1 つにまとめる。入力中の読みが認識結果と食い違っていれば空
    fn glide_items(&self, sess: &Session, reading: &str) -> Vec<ComposingItem> {
        let Some(glide) = sess.glide.as_ref().filter(|g| g.reading == reading) else {
            return Vec::new();
        };
        let left = tail_chars(&sess.left_context, LEFT_CONTEXT_CHARS);
        let total = reading.chars().count();
        let mut items: Vec<ComposingItem> = Vec::new();
        for (i, alt) in glide.readings.iter().enumerate() {
            let (surface, mut sources) = if i == 0 {
                let segments = self.backend.convert_sentence(alt, &left);
                let joined: String = segments.iter().map(|s| s.reading.as_str()).collect();
                if segments.is_empty() || joined != *alt {
                    (alt.clone(), vec![CandidateSource::Kana])
                } else {
                    let mut sources: Vec<CandidateSource> = Vec::new();
                    for s in segments.iter().flat_map(|s| &s.sources) {
                        if !sources.contains(s) {
                            sources.push(*s);
                        }
                    }
                    (
                        segments.iter().map(|s| s.surface.as_str()).collect(),
                        sources,
                    )
                }
            } else {
                match self
                    .backend
                    .prefix_candidates(alt, &left, 1)
                    .into_iter()
                    .next()
                {
                    Some(c) => (c.surface, c.sources),
                    None => (alt.clone(), vec![CandidateSource::Kana]),
                }
            };
            sources.retain(|s| *s != CandidateSource::Glide);
            sources.insert(0, CandidateSource::Glide);
            if let Some(existing) = items.iter_mut().find(|x| x.surface == surface) {
                for s in sources {
                    if !existing.sources.contains(&s) {
                        existing.sources.push(s);
                    }
                }
            } else {
                items.push(ComposingItem {
                    surface,
                    // 読みが違っても候補は入力全体を置き換える（選ぶとその候補の読みで確定する）
                    covers: total,
                    sources,
                    reading: Some(alt.clone()),
                });
            }
        }
        items
    }

    /// 入力中の候補の先頭に、グライド入力の候補（`glide_items`）を並べる。通常の候補のうち同じ表記
    /// （読み全体を置き換えるもの）は 1 つにまとめ、出所を併記する
    fn prepend_glide_items(&self, items: &mut Vec<ComposingItem>, sess: &Session, reading: &str) {
        let mut glide = self.glide_items(sess, reading);
        if glide.is_empty() {
            return;
        }
        let total = reading.chars().count();
        items.retain(|i| {
            let Some(g) = glide
                .iter_mut()
                .find(|g| g.surface == i.surface && i.covers == total)
            else {
                return true;
            };
            for s in &i.sources {
                if !g.sources.contains(s) {
                    g.sources.push(*s);
                }
            }
            false
        });
        glide.append(items);
        *items = glide;
    }

    /// `perform_action` メソッド（タッチ入力）: ボタンに対応する操作を直接実行する。
    /// 未入力（Direct）で意味の無い操作（Backspace・Enter など）は消費せず、フロントが既定の処理をする
    pub fn perform_action(&mut self, session_id: &str, action: &TouchAction) -> ProcessKeyResult {
        let mut sess = self.take_session(session_id);
        sess.origins.clear();
        sess.touch_toggle = None;
        let had_auto_space = std::mem::take(&mut sess.auto_space);
        let mut commit = String::new();
        // 確定直後の次語候補は、Cancel（右端の ×）で破棄する。候補バーを閉じる操作なので消費する
        let dismiss_next_words = matches!(action, TouchAction::Cancel)
            && matches!(sess.state, State::Direct)
            && !sess.next_words.is_empty();
        if dismiss_next_words {
            sess.last_word = None;
            sess.next_words.clear();
        }
        let consumed = match Self::touch_to_action(&sess.state, action) {
            _ if dismiss_next_words => true,
            Some(mapped) => {
                // 確定取消以外の操作が来たら、確定直後の記憶を捨てる（キー経路と同じ）
                if !matches!(mapped, Action::UndoCommit) {
                    sess.last_commit = None;
                }
                let consumed = self.apply(&mut sess, mapped, &mut commit);
                // タッチ UI には候補バーがあるので、変換中は常に注目文節の候補の一覧を出す
                // （キー操作では、2 回目の Space で候補ウィンドウが開き、文節を動かすと閉じる）
                self.show_candidates(&mut sess);
                consumed
            }
            None => false,
        };
        Self::settle_auto_space(&mut sess, had_auto_space, &mut commit);
        if !consumed {
            Self::discard_recent_commits(&mut sess);
        }
        self.remember_mode(&mut sess);
        let result = self.finish(&mut sess, consumed, commit);
        self.sessions.insert(session_id.to_string(), sess);
        result
    }

    /// 変換中なら、注目文節の候補一覧を作って表示状態にする
    fn show_candidates(&self, sess: &mut Session) {
        let mode = self.converting_auto_english(sess);
        if let State::Converting(conv) = &mut sess.state {
            let focus = conv.focus;
            self.ensure_candidates(&sess.left_context, &sess.raw_map, conv, focus, mode);
            conv.visible = true;
        }
    }

    /// タッチ操作を Action に写す。`None` は「消費しない」（未入力で意味の無い操作）
    fn touch_to_action(state: &State, action: &TouchAction) -> Option<Action> {
        let dir = |d: &TouchDirection| match d {
            TouchDirection::Left => Direction::Left,
            TouchDirection::Right => Direction::Right,
        };
        let direct = matches!(state, State::Direct);
        let mapped = match action {
            TouchAction::Space => match state {
                State::Direct => return None,
                State::Composing => Action::StartConvert,
                State::Converting(_) => Action::NextCand,
            },
            TouchAction::Enter | TouchAction::Commit => Action::Commit,
            TouchAction::CommitFocused => Action::CommitFocused,
            TouchAction::StartConvert => Action::StartConvert,
            TouchAction::Predict => Action::Predict,
            TouchAction::NextCandidate => Action::NextCand,
            TouchAction::PrevCandidate => Action::PrevCand,
            TouchAction::Cancel => Action::Cancel,
            TouchAction::Backspace => Action::Backspace,
            TouchAction::DeleteForward => Action::DeleteForward,
            TouchAction::MoveCursor(d) => Action::MoveCursor(dir(d)),
            TouchAction::MoveCursorHome => Action::MoveCursorHome,
            TouchAction::MoveCursorEnd => Action::MoveCursorEnd,
            TouchAction::MoveFocus(d) => Action::MoveFocus(dir(d)),
            TouchAction::ResizeSegment(d) => Action::ResizeSegment(dir(d)),
            TouchAction::ExtendSelection(d) => Action::ExtendSelection(dir(d)),
            TouchAction::DeleteLearning => Action::DeleteLearning,
            TouchAction::ToKatakana => Action::ToKatakana,
            TouchAction::ToHiragana => Action::ToHiragana,
            TouchAction::ToHankaku => Action::ToHankaku,
            TouchAction::ConvertSelection => Action::ConvertSelection,
            TouchAction::StyleAction(id) => Action::StyleAction(id.clone()),
            TouchAction::ToggleMode => Action::ToggleMode,
            TouchAction::SetMode(mode) => Action::SetMode(*mode),
            TouchAction::UndoCommit => Action::UndoCommit,
        };
        // 未入力では、モード切替と確定取消だけが意味を持つ。ほかはフロントの既定処理に任せる
        if direct
            && !matches!(
                mapped,
                Action::SetMode(_) | Action::ToggleMode | Action::UndoCommit
            )
        {
            return None;
        }
        Some(mapped)
    }

    fn apply_reading(
        &self,
        sess: &mut Session,
        input: &ReadingInput,
        touch: Option<TouchPoint>,
        flick: Option<FlickDetail>,
        commit: &mut String,
    ) -> bool {
        // かな入力でないモード（英数・全角英数・半角英数）では、読みを組み立てず、文字をそのまま確定する
        // （入力した文字を失わない。既存の未確定があれば先に確定する）
        if !sess.mode.is_kana() {
            sess.touch_toggle = None;
            let text = match input {
                ReadingInput::Text(text) => text.clone(),
                ReadingInput::Key12 { key, gesture } => {
                    touch::key_chars(*key)[touch::gesture_index(*gesture)].to_string()
                }
                ReadingInput::Variant => return false,
            };
            if text.is_empty() {
                return false;
            }
            self.commit_all(sess, commit);
            if sess.mode == InputMode::ZenkakuAlnum {
                commit.push_str(&nagi_rewriter::to_fullwidth_alnum(&text));
            } else {
                commit.push_str(&text);
            }
            return true;
        }
        match input {
            ReadingInput::Text(text) => {
                sess.touch_toggle = None;
                let mut chars = text.chars();
                let Some(first) = chars.next() else {
                    return false;
                };
                // 座標は 1 文字の入力にだけ意味がある
                let touch = touch
                    .filter(|_| text.chars().count() == 1)
                    .map(|t| (t.x as f32, t.y as f32));
                self.insert_stroke(
                    sess,
                    Stroke {
                        ch: first,
                        touch,
                        flick: None,
                    },
                    commit,
                );
                for c in chars {
                    sess.composer.insert_char(c);
                }
                true
            }
            ReadingInput::Key12 { key, gesture } => {
                let chars = touch::key_chars(*key);
                // トグル: 直前に同じキーで入れた文字がカーソルの直前にそのまま残っていれば、次の文字に置き換える
                if *gesture == KeyGesture::Toggle
                    && let Some(t) = sess.touch_toggle
                    && t.key == *key
                    && matches!(sess.state, State::Composing)
                    && sess.composer.cursor() == t.cursor
                    && sess.composer.char_before_cursor() == Some(t.ch)
                {
                    let index = (t.index + 1) % chars.len();
                    let ch = chars[index];
                    sess.composer.replace_before_cursor(ch);
                    // 入力済みの文字を書き換えたので、ライブ変換の結果は捨てる（文中編集と同じ）
                    sess.live_conversion = None;
                    sess.touch_toggle = Some(TouchToggle {
                        key: *key,
                        index,
                        cursor: sess.composer.cursor(),
                        ch,
                    });
                    return true;
                }
                let index = touch::gesture_index(*gesture);
                let ch = chars[index];
                let flick = flick
                    .filter(|_| !matches!(gesture, KeyGesture::Tap | KeyGesture::Toggle))
                    .map(|f| (f.angle_deg as f32, f.distance as f32));
                self.insert_stroke(
                    sess,
                    Stroke {
                        ch,
                        touch: None,
                        flick,
                    },
                    commit,
                );
                sess.touch_toggle = (*gesture == KeyGesture::Toggle).then(|| TouchToggle {
                    key: *key,
                    index,
                    cursor: sess.composer.cursor(),
                    ch,
                });
                true
            }
            ReadingInput::Variant => {
                sess.touch_toggle = None;
                match sess.state {
                    // 未入力: フロントの既定処理に任せる（消費しない）
                    State::Direct => false,
                    State::Converting(_) => true,
                    State::Composing => {
                        if let Some(next) = sess
                            .composer
                            .char_before_cursor()
                            .and_then(|c| touch::next_variant(c, self.config.dakuten_order))
                        {
                            sess.composer.replace_before_cursor(next);
                            sess.live_conversion = None;
                        }
                        true
                    }
                }
            }
        }
    }

    /// フォーカスを得た。入力の状態は変えないが、アプリの種類ごとの既定モード（`[apps]`）があれば
    /// モードを切り替える（`set_context` で伝わったアプリ識別子による。優先順位は、アプリごとの
    /// 記憶、種類ごとの既定、変えない）。入力中の文字列があれば、切り替えの前に確定する
    pub fn focus_in(&mut self, session_id: &str) -> ProcessKeyResult {
        let mut sess = self.take_session(session_id);
        let mut commit = String::new();
        if let Some(mode) = self.focus_mode(&sess)
            && mode != sess.mode
        {
            self.commit_all(&mut sess, &mut commit);
            Self::drop_auto_space(&mut sess, &mut commit);
            sess.mode = mode;
            sess.keep_next_words = true;
        }
        sess.auto_space = false;
        let result = self.finish(&mut sess, false, commit);
        self.sessions.insert(session_id.to_string(), sess);
        result
    }

    /// フォーカスを得たときに使うモード。`None` は変えない
    fn focus_mode(&self, sess: &Session) -> Option<InputMode> {
        let app = sess.app_id.as_deref()?;
        let apps = &self.config.apps;
        if apps.remember_mode
            && let Some(mode) = self.app_modes.get(&app.to_lowercase())
        {
            return Some(*mode);
        }
        apps.default_mode(apps.classify(app))
    }

    /// 利用者がモードを切り替えていたら、アプリごとの記憶に反映する
    fn remember_mode(&mut self, sess: &mut Session) {
        if !std::mem::take(&mut sess.mode_touched) || !self.config.apps.remember_mode {
            return;
        }
        if let Some(app) = &sess.app_id {
            let key = app.to_lowercase();
            self.app_modes.insert(key.clone(), sess.mode);
            // secure input 中（パスワード欄など）は永続化の通知をしない。記憶はメモリ上にだけ残る
            if !sess.effective_secure_input()
                && let Some(observer) = &self.mode_observer
            {
                observer.on_mode_remembered(&key, sess.mode);
            }
        }
    }

    /// フォーカスを失った: 表示中の surface を確定して Direct へ戻る
    pub fn focus_out(&mut self, session_id: &str) -> ProcessKeyResult {
        let mut sess = self.take_session(session_id);
        self.backend.cancel_pending();
        sess.origins.clear();
        Self::cancel_style_run(&mut sess);
        sess.english_suppressed = false;
        sess.auto_english_promoted = None;
        let mut commit = String::new();
        self.commit_all(&mut sess, &mut commit);
        Self::drop_auto_space(&mut sess, &mut commit);
        // フォーカスを離れたら文脈は続かない（次語予測を出さない）
        sess.last_word = None;
        sess.next_words.clear();
        Self::discard_recent_commits(&mut sess);
        let result = self.finish(&mut sess, true, commit);
        self.sessions.insert(session_id.to_string(), sess);
        result
    }

    /// 未確定状態を破棄して Direct へ戻る（確定はしない）
    pub fn reset(&mut self, session_id: &str) -> ProcessKeyResult {
        let mut sess = self.take_session(session_id);
        self.backend.cancel_pending();
        sess.origins.clear();
        Self::cancel_style_run(&mut sess);
        sess.english_suppressed = false;
        sess.auto_english_promoted = None;
        sess.state = State::Direct;
        sess.composer.clear();
        sess.auto_space = false;
        sess.last_word = None;
        sess.next_words.clear();
        Self::discard_recent_commits(&mut sess);
        let result = self.finish(&mut sess, true, String::new());
        self.sessions.insert(session_id.to_string(), sess);
        result
    }

    /// 入力中（変換前）の候補を作る対象の読み。Composing で、保留中のローマ字が無く、日本語だけの入力で、
    /// まだその読みの候補を作っていないときだけ `Some`（サーバーがデバウンス後の更新を決めるのに使う）
    pub fn composing_candidate_reading(&self, session_id: &str) -> Option<String> {
        let sess = self.sessions.get(session_id)?;
        let reading = self.candidate_reading(sess)?;
        match &sess.composing_cands {
            Some(c)
                if !c.partial && c.reading == reading && c.left_context == sess.left_context =>
            {
                None
            }
            _ => Some(reading),
        }
    }

    /// 入力中の候補を作れる状態なら、現在の読み。日本語の読みとして作れなければ、英語らしい打鍵列
    /// （`english_only_reading`）の表示の読み
    fn candidate_reading(&self, sess: &Session) -> Option<String> {
        self.japanese_candidate_reading(sess)
            .or_else(|| self.english_only_reading(sess))
    }

    /// アプリ別の指定（`input.auto_english.app_overrides`）を加味した、このセッションでの実効モード
    fn effective_auto_english_for(&self, app_id: Option<&str>) -> AutoEnglishMode {
        if let Some(app) = app_id {
            let lower = app.to_lowercase();
            if let Some(&mode) = self.config.auto_english_apps.get(&lower).or_else(|| {
                self.config
                    .auto_english_apps
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case(app))
                    .map(|(_, v)| v)
            }) {
                return mode;
            }
        }
        self.config.auto_english
    }

    fn effective_auto_english(&self, sess: &Session) -> AutoEnglishMode {
        self.effective_auto_english_for(sess.app_id.as_deref())
    }

    /// 変換中・サジェスト候補用の実効モード。入力中に英語プレビューを明示的に戻した直後は `Conservative` に抑える
    fn converting_auto_english(&self, sess: &Session) -> AutoEnglishMode {
        let mode = self.effective_auto_english(sess);
        if sess.english_suppressed && mode >= AutoEnglishMode::Standard {
            AutoEnglishMode::Conservative
        } else {
            mode
        }
    }

    /// 段階 3（`Aggressive`）: 入力中（Composing）にローマ字にならなかった ASCII が残る入力で、
    /// 英語の確信度が `High` なら `(raw, japanese)` を返す。入力中プレビューの切り替えに使う
    fn composing_auto_english(&self, sess: &Session) -> Option<(String, String)> {
        if self.effective_auto_english(sess) != AutoEnglishMode::Aggressive
            || !matches!(sess.state, State::Composing)
            || sess.mode != InputMode::Hiragana
            || sess.english_suppressed
            || sess.composer.cursor() != sess.composer.len()
        {
            return None;
        }
        if !sess.composer.text().bytes().any(|b| b.is_ascii_lowercase()) {
            return None;
        }
        let (raw, japanese) = self.english_typing(sess)?;
        (self.backend.english_level(&raw, &japanese) == nagi_english::Level::High)
            .then_some((raw, japanese))
    }

    /// 英語の自動判定（入力中の候補）の対象になりうる打鍵列。保留中のローマ字を含む打鍵列 `raw`
    /// （小文字の ASCII 3 文字以上）と、日本語として読んだかな `reading`（保留の n は ん）。
    /// 実際の打鍵列を打ち直して、いまの入力と一致するときだけ（かな直接入力・フリック・数字・Shift 入力を含む
    /// 入力は対象外）。判定そのものはここでは行わない（キー入力の経路を軽く保つ）
    fn english_typing(&self, sess: &Session) -> Option<(String, String)> {
        if self.effective_auto_english(sess) == AutoEnglishMode::Off
            || !matches!(sess.state, State::Composing)
        {
            return None;
        }
        let composer = &sess.composer;
        let pending = composer.pending();
        let raw: String = composer
            .strokes()
            .iter()
            .map(|s| s.ch)
            .chain(pending.chars())
            .collect();
        if raw.chars().count() < 3 || !raw.bytes().all(|b| b.is_ascii_lowercase()) {
            return None;
        }
        let mut replay = Composer::new(self.table.clone(), self.config.shift_letter);
        for ch in raw.chars() {
            replay.insert_char(ch);
        }
        let text = composer.text();
        if replay.text() != text || replay.pending() != pending {
            return None;
        }
        let tail = if pending == "n" { "ん" } else { pending };
        Some((raw, format!("{text}{tail}")))
    }

    /// 日本語の読みとして入力中の候補を作れない英語らしい打鍵列の、候補の対象の読み（表示どおりの
    /// 打った通りの文字列。保留のローマ字も含む）。ローマ字にならなかった英字（`こmぷてr` の m）を
    /// 含み、保留中か曖昧入力が無効で日本語の候補を作れない入力のときだけ。英語かどうかの判定は
    /// 候補の計算側（バックグラウンド）で行う
    fn english_only_reading(&self, sess: &Session) -> Option<String> {
        if !sess.composer.text().bytes().any(|b| b.is_ascii_lowercase()) {
            return None;
        }
        self.english_typing(sess)?;
        // 表示の読みは保留のローマ字を打った通りに並べる（`n` も ん にしない）
        Some(format!(
            "{}{}",
            sess.composer.text(),
            sess.composer.pending()
        ))
    }

    /// 日本語の読みとして入力中の候補を作れる状態なら、現在の読み
    fn japanese_candidate_reading(&self, sess: &Session) -> Option<String> {
        if !matches!(sess.state, State::Composing) || sess.composer.has_pending() {
            return None;
        }
        let pieces = sess.composer.pieces();
        if pieces.is_empty() {
            return None;
        }
        if let Some(text) = Self::literal_expression(&pieces) {
            return Some(text);
        }
        if pieces.iter().any(|p| p.kind != PieceKind::Japanese) {
            // 曖昧入力: ローマ字の取りこぼし（`kamji` の m など）だけが混ざる入力も、
            // 打った通りの読みとして候補（補正の「もしかして」を含む）を作る
            return self
                .config
                .fuzzy_input
                .then(|| {
                    sess.composer.leftover_reading().or_else(|| {
                        // 上段の上フリックの数字誤爆（`5おうきょう`）: 打った通りを読みにして、復元した読みの
                        // 変換を「もしかして」に混ぜる（`flick_digit_fuzzy_items`）
                        let flick = flick_recovered(sess);
                        flick.map(|_| sess.composer.text())
                    })
                })
                .flatten();
        }
        Some(pieces.iter().map(|p| p.text.as_str()).collect())
    }

    /// 入力全体が数式・記号の 1 つの Literal（`1+2`・`(1+2)*3`・`$`。括弧が全角になる分は
    /// `merge_math_pieces` で 1 つにまとめる）なら、その文字列。入力中の候補（電卓・全角・記号）を出す対象。
    /// 数字だけ・英字だけ（`1`・`abc`）は、打つたびに候補が出て邪魔なので対象外（Space 変換では出る）
    fn literal_expression(pieces: &[Piece]) -> Option<String> {
        let merged = merge_math_pieces(pieces.to_vec());
        let [piece] = merged.as_slice() else {
            return None;
        };
        if piece.kind != PieceKind::Literal {
            return None;
        }
        let text = &piece.text;
        let has_symbol = text.chars().any(|c| !c.is_alphanumeric());
        let has_digit = text.chars().any(|c| c.is_ascii_digit());
        let single = text.chars().count() == 1;
        (has_symbol && (has_digit || single)).then(|| text.clone())
    }

    /// 現在の入力中の候補が Literal（式・記号）向けか
    fn composing_is_literal(&self, sess: &Session) -> bool {
        Self::literal_expression(&sess.composer.pieces()).is_some()
    }

    /// 入力中の候補を作り直す（バックグラウンドのスレッドから、デバウンス後に呼ぶ）。
    /// 入力が `reading` から変わっていれば何もしない。候補が変わったときだけ、差分を返す
    pub fn refresh_composing_candidates(
        &mut self,
        session_id: &str,
        reading: &str,
    ) -> Option<ProcessKeyResult> {
        let mut sess = self.take_session(session_id);
        let current = self.candidate_reading(&sess);
        let result = if current.as_deref() == Some(reading) {
            let items = self.compute_items_for(&sess, reading);
            // 中身が入れ替わったら選択は無効（同じなら選択を保つ）
            let same = sess
                .composing_cands
                .as_ref()
                .is_some_and(|c| c.reading == reading && c.items == items);
            if !same {
                sess.suggest_selected = None;
            }
            sess.composing_cands = Some(ComposingCands {
                partial: false,
                reading: reading.to_string(),
                left_context: sess.left_context.clone(),
                items,
            });
            let result = self.finish(&mut sess, false, String::new());
            result.candidates.is_some().then_some(result)
        } else {
            None
        };
        self.sessions.insert(session_id.to_string(), sess);
        result
    }

    /// 現在の入力（`reading` はその候補の読み）の入力中の候補を作る。式・記号（Literal）、日本語の読み、
    /// 日本語の読みを作れない英語らしい打鍵列の 3 通り
    fn compute_items_for(&self, sess: &Session, reading: &str) -> Vec<ComposingItem> {
        if self.composing_is_literal(sess) {
            return self.compute_literal_composing_items(reading);
        }
        let english = self.english_typing(sess);
        let auto_mode = self.converting_auto_english(sess);
        if self.japanese_candidate_reading(sess).as_deref() == Some(reading) {
            let typing = TypingSnapshot::of(sess, reading);
            let mut items = self.compute_composing_items(reading, &sess.left_context, &typing);
            if let Some((raw, japanese)) = &english {
                self.insert_english_item(
                    &mut items,
                    raw,
                    japanese,
                    reading.chars().count(),
                    auto_mode,
                );
            }
            self.insert_loanword_items(&mut items, reading);
            // 末尾に置く設定のときは、接頭辞の候補まで並べたあとに足す
            if self.config.symbol_position != SymbolPosition::Last {
                self.insert_symbol_items(&mut items, reading);
            }
            if self.partial_suggestions {
                self.append_prefix_items(&mut items, sess, reading);
            }
            if self.config.symbol_position == SymbolPosition::Last {
                self.insert_symbol_items(&mut items, reading);
            }
            if self.partial_suggestions {
                self.append_form_items(&mut items, sess, reading);
            }
            self.prepend_glide_items(&mut items, sess, reading);
            items
        } else {
            // 日本語の読みを作れない（保留中、または曖昧入力が無効）: 英語らしいときだけ、打った通りの文字列と
            // その ASCII を出す。英語らしくなければ候補なし（従来も保留中は候補を出さない）
            let mut items = Vec::new();
            if let Some((raw, japanese)) = &english {
                let total = reading.chars().count();
                items.push(ComposingItem {
                    surface: reading.to_string(),
                    covers: total,
                    sources: vec![CandidateSource::Kana],
                    reading: None,
                });
                self.insert_english_item(&mut items, raw, japanese, total, auto_mode);
                if items.len() < 2 {
                    items.clear();
                }
            }
            items
        }
    }

    /// 入力中の候補の一番最後に「形式の変換」（ひらがな・全角カタカナ・半角カタカナ、打鍵列が分かれば
    /// 全角英数・半角英数）を足す。上限（`suggest_max`）で押し出されないよう上限の外に置く。
    /// すでに読み全体の候補にある表記は重ねない
    fn append_form_items(&self, items: &mut Vec<ComposingItem>, sess: &Session, reading: &str) {
        let total = reading.chars().count();
        let composer = &sess.composer;
        let raw = (composer.text() == reading && composer.pending().is_empty())
            .then(|| self.build_raw_map(composer).raw_for(0, reading))
            .flatten();
        for (surface, source) in form_candidates(reading, raw.as_deref()) {
            if items
                .iter()
                .any(|i| i.surface == surface && i.covers == total)
            {
                continue;
            }
            items.push(ComposingItem {
                surface,
                covers: total,
                sources: vec![source],
                reading: None,
            });
        }
    }

    /// 読み全体を置き換える入力中の候補の最大件数（`partial_suggestions` のときは多め）
    fn composing_limit(&self) -> usize {
        if self.partial_suggestions {
            COMPOSING_CANDIDATES_LIMIT_PARTIAL
        } else {
            COMPOSING_CANDIDATES_LIMIT
        }
    }

    /// 英語の自動判定（入力中の候補）: 打鍵列 `raw` の判定に応じた位置に ASCII を足す:
    /// - 段階 3（`Aggressive`）かつ High: 先頭（index 0）
    /// - 段階 1/2 かつ High: 先頭の次（index 1）
    /// - Mid: 主要な候補の後ろ（ひらがな・カタカナの前）
    ///
    /// Low 以下は足さない（日本語として引ける読みはバックエンドが `english_level` の中で除く）。
    /// `japanese` は同じ打鍵列を日本語として読んだかな、`total` は候補が置き換える読みの文字数
    fn insert_english_item(
        &self,
        items: &mut Vec<ComposingItem>,
        raw: &str,
        japanese: &str,
        total: usize,
        mode: AutoEnglishMode,
    ) {
        if mode == AutoEnglishMode::Off {
            return;
        }
        let level = self.backend.english_level(raw, japanese);
        let promote_first =
            mode == AutoEnglishMode::Aggressive && level == nagi_english::Level::High;
        let slot = match level {
            nagi_english::Level::High if promote_first => 0,
            nagi_english::Level::High => 1.min(items.len()),
            nagi_english::Level::Mid => items
                .iter()
                .position(|i| i.sources == [CandidateSource::Kana] && i.covers == total)
                .unwrap_or(items.len()),
            _ => return,
        };
        items.retain(|i| !(i.surface == raw && i.covers == total));
        let min_slot = if promote_first { 0 } else { 1.min(items.len()) };
        let slot = slot.clamp(min_slot, items.len());
        items.insert(
            slot,
            ComposingItem {
                surface: raw.to_string(),
                covers: total,
                sources: vec![CandidateSource::Rewriter],
                reading: None,
            },
        );
        items.truncate(self.composing_limit());
    }

    /// カタカナ語の原語（`こんぴゅーたー` → `コンピューター` の次に `computer`）を、読み全体の候補に足す。
    /// 引く語は読み全体を置き換える候補のうちカタカナだけの表記と、読みをカタカナにしたもの。
    /// 並びは読み全体のカタカナの候補の直後（無ければ読み全体の候補の末尾）。すでにある表記は重ねない。
    /// 原語のデータが無い・設定で無効のときは何も足さない（H-58 件 B）
    fn insert_loanword_items(&self, items: &mut Vec<ComposingItem>, reading: &str) {
        let total = reading.chars().count();
        let surfaces: Vec<&str> = items
            .iter()
            .filter(|i| i.covers == total)
            .map(|i| i.surface.as_str())
            .collect();
        let spellings = self.backend.loanword_candidates(&surfaces, reading);
        if spellings.is_empty() {
            return;
        }
        let katakana = to_katakana(reading);
        let mut pos = items
            .iter()
            .rposition(|i| i.covers == total && i.surface == katakana)
            .or_else(|| items.iter().rposition(|i| i.covers == total))
            .map_or(items.len(), |p| p + 1);
        for spelling in spellings {
            if items
                .iter()
                .any(|i| i.surface == spelling && i.covers == total)
            {
                continue;
            }
            items.insert(
                pos,
                ComposingItem {
                    surface: spelling,
                    covers: total,
                    sources: vec![CandidateSource::Rewriter],
                    reading: None,
                },
            );
            pos += 1;
        }
    }

    /// 読み全体が記号の読みに一致するとき（`かっこ` → `「」` `『』` …）、その記号を足す。位置は
    /// `convert.symbol_position`（H-63）: 既定は読み全体の候補の先頭（最良の変換）の直後（辞書の通常候補
    /// （括弧・格好）より後ろ・他の通常候補より前）、`first` は先頭、`last` は末尾、`off` は足さない。
    /// すでにある同じ表記は、先頭・直後では前へ動かして出所を併記し、末尾では動かさず出所だけ併記する（H-60）
    fn insert_symbol_items(&self, items: &mut Vec<ComposingItem>, reading: &str) {
        let position = self.config.symbol_position;
        let total = reading.chars().count();
        let symbols = self.backend.symbol_candidates(reading);
        if symbols.is_empty() {
            return;
        }
        // 末尾・出さない: Rewriter が通常の候補として出している同じ記号（出所が Rewriter だけ）も取り除く
        // （末尾では下のループで改めて末尾に足す）
        if matches!(position, SymbolPosition::Last | SymbolPosition::Off) {
            items.retain(|i| {
                !(i.covers == total && is_rewriter_symbol(&i.surface, &i.sources, &symbols))
            });
        }
        if position == SymbolPosition::Off {
            return;
        }
        let mut pos = match position {
            SymbolPosition::First => 0,
            SymbolPosition::Last => items.len(),
            _ => items
                .iter()
                .position(|i| i.covers == total)
                .map_or(0, |p| p + 1),
        };
        for surface in symbols.into_iter().take(SYMBOL_WHOLE_LIMIT) {
            if surface == reading {
                continue;
            }
            if let Some(at) = items
                .iter()
                .position(|i| i.surface == surface && i.covers == total)
            {
                if position == SymbolPosition::Last {
                    if !items[at].sources.contains(&CandidateSource::Rewriter) {
                        items[at].sources.push(CandidateSource::Rewriter);
                    }
                    continue;
                }
                let mut item = items.remove(at);
                if !item.sources.contains(&CandidateSource::Rewriter) {
                    item.sources.push(CandidateSource::Rewriter);
                }
                pos = pos.min(items.len());
                if at < pos {
                    pos -= 1;
                }
                items.insert(pos, item);
            } else {
                items.insert(
                    pos,
                    ComposingItem {
                        surface,
                        covers: total,
                        sources: vec![CandidateSource::Rewriter],
                        reading: None,
                    },
                );
            }
            pos += 1;
        }
    }

    /// 読みの接頭辞だけを置き換える候補を、読み全体の候補の後ろに足す（H-58。フロントが
    /// `partial_suggestions` を宣言したときだけ）。読みの末尾を 1 文字ずつ削り（長い順 len-1 … 2）、
    /// それぞれの辞書候補を並べ、最後に 1 文字の読みの候補（漢字）を置く。LLM は使わない
    /// （`prefix_candidates`）。総数は `suggest_max` まで。1 文字の分は、途中の接頭辞が多くても
    /// 押し出されないよう先に枠を取る。読みが Composer の入力そのもの（日本語だけ）のときだけ
    fn append_prefix_items(&self, items: &mut Vec<ComposingItem>, sess: &Session, reading: &str) {
        if sess.composer.text() != reading {
            return;
        }
        let chars: Vec<char> = reading.chars().collect();
        let total = chars.len();
        if total < 2 {
            return;
        }
        let max = self.config.suggest_max.max(items.len());
        let left = tail_chars(&sess.left_context, LEFT_CONTEXT_CHARS);
        // 接頭辞の候補（辞書など）の先頭の次に、その接頭辞が記号の読みなら記号を最大
        // `SYMBOL_PREFIX_LIMIT` 件挟む（H-60）。第 2 要素は挟んだ記号の件数
        let candidates_of =
            |len: usize, limit: usize| -> (Vec<(String, Vec<CandidateSource>)>, usize) {
                let prefix: String = chars[..len].iter().collect();
                let mut found: Vec<(String, Vec<CandidateSource>)> = self
                    .backend
                    .prefix_candidates(&prefix, &left, limit)
                    .into_iter()
                    // ひらがな・カタカナだけの形式の候補は、読み全体のものだけで足りる
                    .filter(|c| c.surface != prefix && c.sources != [CandidateSource::Kana])
                    .map(|c| (c.surface, c.sources))
                    .collect();
                let mut inserted = 0;
                let position = self.config.symbol_position;
                let all = self.backend.symbol_candidates(&prefix);
                if matches!(position, SymbolPosition::Last | SymbolPosition::Off) {
                    found.retain(|(s, src)| !is_rewriter_symbol(s, src, &all));
                } else {
                    // 記号は下の挟み込み（最大 `SYMBOL_PREFIX_LIMIT` 件）だけにする。接頭辞の上限が大きい
                    // ほど Rewriter の記号が通常の候補として溢れるため、挟む分より後ろの記号は落とす
                    let keep: Vec<&String> = all.iter().take(SYMBOL_PREFIX_LIMIT).collect();
                    found.retain(|(s, src)| !is_rewriter_symbol(s, src, &all) || keep.contains(&s));
                }
                if len >= 2 && position != SymbolPosition::Off {
                    for surface in self
                        .backend
                        .symbol_candidates(&prefix)
                        .into_iter()
                        .filter(|s| *s != prefix)
                        .take(SYMBOL_PREFIX_LIMIT)
                    {
                        let sources = vec![CandidateSource::Rewriter];
                        // 先頭: その接頭辞の候補の先頭、直後: 先頭の次、末尾: その接頭辞の候補の末尾
                        let base = usize::from(position == SymbolPosition::AfterBest);
                        match found.iter().position(|(s, _)| *s == surface) {
                            Some(at) if position == SymbolPosition::Last => {
                                if !found[at].1.contains(&CandidateSource::Rewriter) {
                                    found[at].1.push(CandidateSource::Rewriter);
                                }
                            }
                            Some(at) => {
                                let mut entry = found.remove(at);
                                if !entry.1.contains(&CandidateSource::Rewriter) {
                                    entry.1.push(CandidateSource::Rewriter);
                                }
                                let to = (base + inserted).min(found.len());
                                found.insert(to, entry);
                            }
                            None if position == SymbolPosition::Last => {
                                found.push((surface, sources));
                            }
                            None => {
                                let to = (base + inserted).min(found.len());
                                found.insert(to, (surface, sources));
                            }
                        }
                        inserted += 1;
                    }
                }
                (found, inserted)
            };
        // 学習・ユーザー辞書の前方一致予測（接頭辞を予測の入力として、その接頭辞だけを置き換える）
        let predicted = |len: usize, limit: usize| -> Vec<(String, Vec<CandidateSource>)> {
            if !self.config.predict_enabled || len < self.config.predict_min_chars {
                return Vec::new();
            }
            let prefix: String = chars[..len].iter().collect();
            let ctx = CommitContext {
                session_id: &sess.id,
                app_id: sess.app_id.as_deref(),
                secure_input: sess.effective_secure_input(),
            };
            self.backend
                .predict(&ctx, &prefix, &left, limit)
                .into_iter()
                .filter(|c| c.surface != prefix && c.sources != [CandidateSource::Kana])
                .map(|c| (c.surface, c.sources))
                .collect()
        };
        let add = |items: &mut Vec<ComposingItem>,
                   len: usize,
                   found: Vec<(String, Vec<CandidateSource>)>,
                   room: usize| {
            let mut added = 0;
            for (surface, sources) in found {
                if added >= room {
                    break;
                }
                if items
                    .iter()
                    .any(|i| i.surface == surface && i.covers == len)
                {
                    continue;
                }
                items.push(ComposingItem {
                    surface,
                    covers: len,
                    sources,
                    reading: None,
                });
                added += 1;
            }
        };
        let (mut tail, _) = candidates_of(1, PREFIX_TAIL_LIMIT);
        tail.extend(predicted(1, PREFIX_TAIL_LIMIT / 3));
        let reserved = tail.len().min(PREFIX_TAIL_LIMIT);
        for len in (2..total).rev() {
            let room = max.saturating_sub(items.len() + reserved);
            if room == 0 {
                break;
            }
            let limit = prefix_candidates_limit(len);
            let (mut found, symbols) = candidates_of(len, limit);
            let predict_limit = limit.div_ceil(2);
            found.extend(predicted(len, predict_limit));
            add(items, len, found, room.min(limit + symbols + predict_limit));
        }
        let room = max.saturating_sub(items.len());
        add(items, 1, tail, room);
    }

    /// Literal（式・記号）の入力中の候補: Rewriter だけ（電卓 → 記号の装飾 → 全角/半角）。
    /// 辞書・LLM は通さないので軽い。表記そのもの（入力済み）は含めない
    fn compute_literal_composing_items(&self, text: &str) -> Vec<ComposingItem> {
        let total = text.chars().count();
        self.backend
            .literal_candidates(text, COMPOSING_CANDIDATES_LIMIT)
            .into_iter()
            .filter(|c| c.surface != text)
            .map(|c| ComposingItem {
                surface: c.surface,
                covers: total,
                sources: c.sources,
                reading: None,
            })
            .collect()
    }

    /// 入力中の候補: 読み全体の最良の変換、先頭の文節の候補（部分変換）、ひらがな・カタカナ
    fn compute_composing_items(
        &self,
        reading: &str,
        left_context: &str,
        typing: &TypingSnapshot,
    ) -> Vec<ComposingItem> {
        let left = tail_chars(left_context, LEFT_CONTEXT_CHARS);
        let limit = self.composing_limit();
        let total = reading.chars().count();
        let mut items: Vec<ComposingItem> = Vec::new();
        let mut push =
            |surface: String, covers: usize, sources: Vec<CandidateSource>, cap: usize| {
                if surface.is_empty() || items.len() >= cap {
                    return;
                }
                if let Some(existing) = items
                    .iter_mut()
                    .find(|i| i.surface == surface && i.covers == covers)
                {
                    for s in sources {
                        if !existing.sources.contains(&s) {
                            existing.sources.push(s);
                        }
                    }
                } else {
                    items.push(ComposingItem {
                        surface,
                        covers,
                        sources,
                        reading: None,
                    });
                }
            };
        // 曖昧入力の「もしかして」候補は、通常の候補が上限まで埋めても押し出されないよう枠を取っておく
        let is_fuzzy = |sources: &[CandidateSource]| sources == [CandidateSource::Fuzzy];
        let mut fuzzy: Vec<(String, usize, Option<String>)> = Vec::new();

        let best = self.backend.convert_sentence(reading, &left);
        let joined: String = best.iter().map(|s| s.reading.as_str()).collect();
        if !best.is_empty() && joined == reading {
            let surface: String = best.iter().map(|s| s.surface.as_str()).collect();
            let mut sources: Vec<CandidateSource> = Vec::new();
            for seg in &best {
                for s in &seg.sources {
                    if !sources.contains(s) {
                        sources.push(*s);
                    }
                }
            }
            // 先頭の文節の候補。複数の文節なら先頭だけを置き換える部分変換、1 文節なら読み全体の別の候補
            let first = &best[0];
            let covers = if best.len() > 1 {
                first.reading.chars().count()
            } else {
                total
            };
            let from_first = self
                .backend
                .segment_candidates(&first.reading, &left, limit);
            // 先頭の文節だけへの補正（文節に割れた入力。実際の打鍵列は文節に対応づけられないので、
            // 読みからの復元で推定する）
            if best.len() > 1 {
                for c in &from_first {
                    if is_fuzzy(&c.sources) {
                        fuzzy.push((c.surface.clone(), covers, c.reading.clone()));
                    }
                }
            }
            // 読み全体への補正。実際の打鍵列・タッチ座標・キー矩形はここで使う
            for c in self
                .backend
                .fuzzy_candidates(reading, &typing.hint(), &left, limit)
            {
                fuzzy.push((c.surface, total, c.reading));
            }
            let normal_cap = limit.saturating_sub(fuzzy.len().min(3));
            push(surface, total, sources, normal_cap);
            for c in from_first {
                if !is_fuzzy(&c.sources) {
                    push(c.surface, covers, c.sources, normal_cap);
                }
            }
        }
        if self.config.fuzzy_input
            && let Some(recovered) = typing.flick_recovered.as_deref()
        {
            for c in self.flick_digit_fuzzy_items(recovered, &left) {
                fuzzy.push((c.surface, total, c.reading));
            }
        }
        let mut corrections: Vec<(String, usize, Option<String>)> = Vec::new();
        for (surface, covers, corrected) in fuzzy {
            push(surface.clone(), covers, vec![CandidateSource::Fuzzy], limit);
            corrections.push((surface, covers, corrected));
        }
        push(
            reading.to_string(),
            total,
            vec![CandidateSource::Kana],
            limit,
        );
        push(
            to_katakana(reading),
            total,
            vec![CandidateSource::Kana],
            limit,
        );
        // 補正候補に補正後の読みを付ける（通常の候補と同じ表記なら統合済みなので付けない）
        for (surface, covers, corrected) in corrections {
            if let Some(item) = items
                .iter_mut()
                .find(|i| i.surface == surface && i.covers == covers)
                && item.sources == [CandidateSource::Fuzzy]
            {
                item.reading = corrected;
            }
        }
        items
    }

    /// 上段の上フリックの数字誤爆（`5おうきょう`）を戻した読み `recovered`（`とうきょう`）の変換候補を、
    /// 曖昧入力の「もしかして」（出所 `Fuzzy`、補正後の読み付き）にしたもの（最大 [`FLICK_DIGIT_ITEMS`] 件）。
    /// 元の入力（数字入りの打った通り）は呼び出し側が先頭に残すので、ここでは触れない
    fn flick_digit_fuzzy_items(&self, recovered: &str, left: &str) -> Vec<BackendCandidate> {
        let mut surfaces: Vec<String> = Vec::new();
        let best: String = self
            .backend
            .convert_sentence(recovered, left)
            .iter()
            .map(|s| s.surface.as_str())
            .collect();
        surfaces.push(best);
        surfaces.extend(
            self.backend
                .segment_candidates(recovered, left, FLICK_DIGIT_ITEMS)
                .into_iter()
                .filter(|c| !c.sources.contains(&CandidateSource::Fuzzy))
                .map(|c| c.surface),
        );
        let mut out: Vec<BackendCandidate> = Vec::new();
        for surface in surfaces {
            if surface.is_empty() || out.iter().any(|c| c.surface == surface) {
                continue;
            }
            out.push(BackendCandidate {
                surface,
                sources: vec![CandidateSource::Fuzzy],
                reading: Some(recovered.to_string()),
            });
            if out.len() >= FLICK_DIGIT_ITEMS {
                break;
            }
        }
        out
    }

    /// 入力中の候補を選ぶ: 候補が置き換える読みの先頭部分を確定し、残りは入力中のまま続ける。
    /// 候補が現在の入力と対応していなければ何もしない（`false`）
    fn select_composing(&self, sess: &mut Session, index: usize, commit: &mut String) -> bool {
        let Some(reading) = self.candidate_reading(sess) else {
            return false;
        };
        let Some(item) = sess
            .composing_cands
            .as_ref()
            .filter(|c| c.reading == reading)
            .and_then(|c| c.items.get(index))
            .cloned()
        else {
            return false;
        };
        let total = reading.chars().count();
        let covers = item.covers.min(total);
        let prefix: String = reading.chars().take(covers).collect();
        let literal = self.composing_is_literal(sess);
        let english_preview = (covers >= total && !literal)
            .then(|| self.composing_auto_english(sess))
            .flatten()
            .map(|(raw, _)| raw);
        let english_raw = (covers >= total && !literal)
            .then(|| self.english_typing(sess))
            .flatten()
            .map(|(raw, _)| raw);
        if !literal
            && item.sources == [CandidateSource::Fuzzy]
            && let Some(corrected) = &item.reading
        {
            self.observe_fuzzy_adopted(sess, &prefix, corrected);
        }
        // Literal（式・記号）の候補と、ローマ字にならなかった英字を含む読み（英語の ASCII 候補）は学習しない
        if !literal && (item.reading.is_some() || !prefix.bytes().any(|b| b.is_ascii_lowercase())) {
            self.notify_commit(
                sess,
                &[Segment {
                    // 曖昧入力の補正候補は、補正後の読みで確定・学習する
                    reading: item.reading.clone().unwrap_or_else(|| prefix.clone()),
                    surface: item.surface.clone(),
                    kind: SegmentKind::Japanese,
                    candidates: None,
                    chunk_id: 0,
                    original: None,
                }],
            );
        }
        if let Some(raw) = &english_raw
            && item.surface == *raw
        {
            self.observe_auto_english(sess, raw, true);
        } else if let Some(raw) = &english_preview
            && item.surface != *raw
        {
            self.observe_auto_english(sess, raw, false);
        }
        let before_len = commit.len();
        commit.push_str(&item.surface);
        sess.live_conversion = None;
        sess.composing_cands = None;
        sess.touch_toggle = None;
        sess.live_suppressed = false;
        sess.english_suppressed = false;
        if covers >= total {
            if !literal && self.config.auto_space_alpha && is_english_surface(&item.surface) {
                commit.push(' ');
                sess.auto_space = true;
            }
            sess.composer.clear();
            sess.state = State::Direct;
            sess.last_commit = Some(LastCommit {
                pieces: vec![Piece {
                    kind: if literal {
                        PieceKind::Literal
                    } else {
                        PieceKind::Japanese
                    },
                    text: prefix,
                }],
                committed_len_utf16: utf16::utf16_len(&commit[before_len..]),
            });
        } else {
            // 一部だけを確定した。残りは入力中のまま（確定の取消は対象外）
            sess.composer.remove_front(covers);
            sess.last_commit = None;
        }
        true
    }

    /// 確定直後の次語候補を選ぶ: その語を確定文字列に足す。バイグラムを学習へ通知し
    /// （`reading` が空の文節。学習側は単語の学習をせず、次語だけを記録する）、
    /// 選んだ語を新しい「直前の語」にする（`finish` が続きの次語候補を作る）。
    /// 候補が無い・範囲外なら何もしない
    fn select_next_word(&self, sess: &mut Session, index: usize, commit: &mut String) {
        let Some(item) = sess.next_words.get(index).cloned() else {
            return;
        };
        self.notify_commit(
            sess,
            &[Segment {
                reading: String::new(),
                surface: item.surface.clone(),
                kind: SegmentKind::Japanese,
                candidates: None,
                chunk_id: 0,
                original: None,
            }],
        );
        commit.push_str(&item.surface);
        sess.last_commit = None;
    }

    /// `select_candidate` メソッド: 注目文節の候補一覧から絶対インデックスで選択する
    /// （マウス操作等。ページ相対の数字キー（`Action::SelectCand`）とは別経路）。
    /// Converting 状態でなければ何もしない。候補一覧が未生成なら作ってから選択する。
    /// index が範囲外なら選択を変えない
    pub fn select_candidate(&mut self, session_id: &str, index: u32) -> ProcessKeyResult {
        let mut sess = self.take_session(session_id);
        sess.origins.clear();
        sess.auto_space = false;
        let mut commit = String::new();
        if matches!(sess.state, State::Direct) {
            // 確定直後の次語候補: その語をそのまま挿入する
            self.select_next_word(&mut sess, index as usize, &mut commit);
        } else if matches!(sess.state, State::Composing) {
            // 入力中（変換前）の候補: 置き換える読みの部分を確定する
            self.select_composing(&mut sess, index as usize, &mut commit);
        } else if let State::Converting(conv) = &mut sess.state {
            let f = conv.focus;
            let mode = self.converting_auto_english(&sess);
            if let State::Converting(conv) = &mut sess.state {
                self.ensure_candidates(&sess.left_context, &sess.raw_map, conv, f, mode);
                let index = index as usize;
                if let Some(set) = conv.segments[f].candidates.as_mut()
                    && index < set.items.len()
                {
                    set.selected = index;
                    let surface = set.items[index].surface.clone();
                    conv.segments[f].surface = surface;
                }
                conv.visible = false;
            }
        }
        let result = self.finish(&mut sess, true, commit);
        self.sessions.insert(session_id.to_string(), sess);
        result
    }

    /// 現在 Composing 状態なら、入力中の全体の reading（ローマ字変換済みのひらがな連結）を返す。
    /// Composing でない・未入力・ライブ変換の抑制中（G-46）なら `None`（サーバーがライブ変換のデバウンス判定に使う）
    pub fn composing_reading(&self, session_id: &str) -> Option<String> {
        let sess = self.sessions.get(session_id)?;
        let State::Composing = sess.state else {
            return None;
        };
        if sess.live_suppressed {
            return None;
        }
        let pieces = sess.composer.pieces();
        if pieces.is_empty() {
            return None;
        }
        Some(pieces.iter().map(|p| p.text.as_str()).collect())
    }

    /// ライブ変換の再変換を試みる（サーバーがデバウンス後に呼ぶ）。Composing 状態で、かつ
    /// 現在の入力全体の reading が `expected_reading` と一致する場合だけ変換を行い、Session に
    /// 反映する。一致しない（すでに別の入力になっている）場合や、変換しても表示が変わらない
    /// 場合は `None` を返す（フロントへ何も送らなくてよいという意味）
    pub fn live_convert(
        &mut self,
        session_id: &str,
        expected_reading: &str,
    ) -> Option<ProcessKeyResult> {
        let mut sess = self.take_session(session_id);
        let applied = self.try_apply_live_conversion(&mut sess, expected_reading);
        let result = if applied {
            let r = self.finish(&mut sess, false, String::new());
            r.preedit.is_some().then_some(r)
        } else {
            None
        };
        self.sessions.insert(session_id.to_string(), sess);
        result
    }

    /// `live_convert` の内部処理。反映できたら `true`
    fn try_apply_live_conversion(&self, sess: &mut Session, expected_reading: &str) -> bool {
        let State::Composing = sess.state else {
            return false;
        };
        // `ToggleLive` で切っているとき、カタカナ・半角カナのモード（かなのまま表示する）では変換しない
        if self.live_disabled.load(Ordering::Relaxed) || sess.mode != InputMode::Hiragana {
            return false;
        }
        if sess.live_suppressed {
            return false;
        }
        let pieces = sess.composer.pieces();
        if pieces.is_empty() {
            return false;
        }
        let full_reading: String = pieces.iter().map(|p| p.text.as_str()).collect();
        if full_reading != expected_reading {
            return false;
        }
        sess.live_conversion = Some(self.convert_live(&sess.left_context, &pieces, full_reading));
        true
    }

    /// 入力全体（`pieces`）を変換して `LiveConversion` にする。打鍵中の暫定表示（固定部分 + 追記の
    /// かな）ではなく、reading 全体を `composing_chunk_len` で分けて変換する（G-47）
    fn convert_live(
        &self,
        left_context: &str,
        pieces: &[Piece],
        full_reading: String,
    ) -> LiveConversion {
        let mut segments = Vec::new();
        let mut chunks = Vec::new();
        let mut context = left_context.to_string();
        for piece in pieces {
            match piece.kind {
                PieceKind::Japanese => {
                    self.convert_japanese_chunked(
                        &piece.text,
                        &mut context,
                        &mut segments,
                        &mut chunks,
                    );
                }
                PieceKind::Literal => {
                    context.push_str(&piece.text);
                    let id = segments.len() as u32;
                    segments.push(Segment::plain(&piece.text, SegmentKind::Literal, id));
                }
            }
        }
        LiveConversion {
            source_reading: full_reading,
            segments,
            chunks,
        }
    }

    /// ライブ変換の表示がひらがなの reading と異なる（変換結果が見えている）か。
    /// Esc で「ライブ変換の破棄」と「入力全体の破棄」を分けるのに使う（G-45）
    fn live_displays_conversion(sess: &Session) -> bool {
        let pieces = sess.composer.pieces();
        Self::live_view(sess, &pieces)
            .is_some_and(|v| v.fixed.iter().any(|s| s.surface != s.reading))
    }

    /// 現在の Composing で表示に使えるライブ変換結果。`source_reading` が現在の reading と一致すれば
    /// 全体が固定部分、末尾への追記で接頭辞になっていれば（カーソルが末尾のときだけ）固定部分 +
    /// 追記分（未変換のかな。`SegmentKind` は piece の種類どおり）を返す。それ以外は `None`
    fn live_view(sess: &Session, pieces: &[Piece]) -> Option<LiveView> {
        let lc = sess.live_conversion.as_ref()?;
        let full_reading: String = pieces.iter().map(|p| p.text.as_str()).collect();
        if lc.source_reading == full_reading {
            return Some(LiveView {
                fixed: lc.segments.clone(),
                tail: Vec::new(),
            });
        }
        let total = full_reading.chars().count();
        let fixed_chars = lc.source_reading.chars().count();
        if fixed_chars == 0
            || !full_reading.starts_with(&lc.source_reading)
            || sess.composer.cursor() != total
        {
            return None;
        }
        let mut tail = Vec::new();
        for piece in Self::pieces_after(pieces, fixed_chars) {
            let kind = match piece.kind {
                PieceKind::Japanese => SegmentKind::Japanese,
                PieceKind::Literal => SegmentKind::Literal,
            };
            let id = (lc.segments.len() + tail.len()) as u32;
            tail.push(Segment::plain(&piece.text, kind, id));
        }
        Some(LiveView {
            fixed: lc.segments.clone(),
            tail,
        })
    }

    /// `pieces` の先頭 `skip` 文字を取り除いた残りの piece 列
    fn pieces_after(pieces: &[Piece], skip: usize) -> Vec<Piece> {
        let mut skip = skip;
        let mut out = Vec::new();
        for p in pieces {
            let len = p.text.chars().count();
            if skip >= len {
                skip -= len;
                continue;
            }
            out.push(Piece {
                kind: p.kind,
                text: p.text.chars().skip(skip).collect(),
            });
            skip = 0;
        }
        out
    }

    /// 日本語の入力（ひらがなのみ）を `composing_chunk_len` 文字ずつのチャンクに分けて変換し、
    /// `segments` に追記する。`context` はチャンクをまたいで更新される左文脈（前のチャンクの
    /// 変換結果を含む）。1文字数が `composing_chunk_len` 以下なら1回のループで既存と同じ動作になる
    fn convert_japanese_chunked(
        &self,
        text: &str,
        context: &mut String,
        segments: &mut Vec<Segment>,
        chunks: &mut Vec<(String, String)>,
    ) {
        let chunk_len = self.config.composing_chunk_len.max(1);
        let chars: Vec<char> = text.chars().collect();
        for start in (0..chars.len()).step_by(chunk_len) {
            let end = (start + chunk_len).min(chars.len());
            let chunk: String = chars[start..end].iter().collect();
            let left = tail_chars(context, LEFT_CONTEXT_CHARS);
            let converted = self.backend.convert_sentence(&chunk, &left);
            let valid = !converted.is_empty()
                && converted
                    .iter()
                    .map(|s| s.reading.as_str())
                    .collect::<String>()
                    == chunk;
            if valid {
                chunks.push((chunk.clone(), left));
                for bs in converted {
                    context.push_str(&bs.surface);
                    let id = segments.len() as u32;
                    segments.push(Segment {
                        reading: bs.reading,
                        surface: bs.surface,
                        kind: SegmentKind::Japanese,
                        candidates: None,
                        chunk_id: id,
                        original: None,
                    });
                }
            } else {
                context.push_str(&chunk);
                let id = segments.len() as u32;
                segments.push(Segment::plain(&chunk, SegmentKind::Japanese, id));
            }
        }
    }

    /// エンジン再起動後に、フロントが保持していた preedit を復元する
    pub fn restore_session(
        &mut self,
        session_id: &str,
        params: &RestoreSessionParams,
    ) -> ProcessKeyResult {
        let mut sess = self.take_session(session_id);
        sess.origins.clear();
        Self::cancel_style_run(&mut sess);
        sess.composer.clear();
        sess.state = State::Direct;
        sess.auto_space = false;
        if !params.segments.is_empty() {
            if params.converting {
                let segments: Vec<Segment> = params
                    .segments
                    .iter()
                    .enumerate()
                    .map(|(i, s)| Segment {
                        reading: s.reading.clone(),
                        surface: s.surface.clone(),
                        kind: s.kind,
                        candidates: None,
                        chunk_id: i as u32,
                        original: None,
                    })
                    .collect();
                let focus = (params.focus.unwrap_or(0) as usize).min(segments.len() - 1);
                sess.state = State::Converting(Conv {
                    segments,
                    focus,
                    visible: false,
                    range_anchor: None,
                    sentence_alternatives: None,
                });
            } else {
                let pieces: Vec<Piece> = params
                    .segments
                    .iter()
                    .map(|s| Piece {
                        kind: match s.kind {
                            SegmentKind::Literal => PieceKind::Literal,
                            _ => PieceKind::Japanese,
                        },
                        text: s.reading.clone(),
                    })
                    .collect();
                sess.composer.load_pieces(&pieces, params.cursor as usize);
                sess.state = State::Composing;
            }
        }
        let result = self.finish(&mut sess, true, String::new());
        self.sessions.insert(session_id.to_string(), sess);
        result
    }

    /// 確定済みテキストの再変換要求（`reconvert` RPC。OS の再変換 API から）。
    /// 読みは辞書の逆引きで推定する（[`ConversionBackend::reconvert`]）。推定できなければ
    /// （バックエンドが空を返したら）Literal な1文節として扱う（reading = surface。
    /// 再変換はできないが表示・編集はできる）
    pub fn reconvert(&mut self, session_id: &str, text: &str) -> ProcessKeyResult {
        let mut sess = self.take_session(session_id);
        Self::cancel_style_run(&mut sess);
        let mut commit = String::new();
        self.commit_all(&mut sess, &mut commit);
        Self::drop_auto_space(&mut sess, &mut commit);
        if !text.is_empty() {
            let backend_segments = self.backend.reconvert(text);
            let segments: Vec<Segment> = if backend_segments.is_empty() {
                vec![Segment::plain(text, SegmentKind::Literal, 0)]
            } else {
                backend_segments
                    .into_iter()
                    .enumerate()
                    .map(|(i, bs)| Segment {
                        reading: bs.reading,
                        surface: bs.surface,
                        kind: SegmentKind::Japanese,
                        candidates: None,
                        chunk_id: i as u32,
                        original: None,
                    })
                    .collect()
            };
            sess.state = State::Converting(Conv {
                segments,
                focus: 0,
                visible: false,
                range_anchor: None,
                sentence_alternatives: None,
            });
        }
        let result = self.finish(&mut sess, true, commit);
        self.sessions.insert(session_id.to_string(), sess);
        result
    }

    /// Surrounding Text・secure input などの文脈を保存する（secure input 中は文脈を持たない）。
    ///
    /// 入力中（Composing）に左文脈が変わった場合は、文脈が違う前提で作ったサジェストを捨てる。
    /// 表示中のサジェストが消える差分があれば返す（サーバーが `update_candidates` で届け、続けて
    /// 新しい文脈で作り直す）
    pub fn set_context(
        &mut self,
        session_id: &str,
        ctx: &SetContextParams,
    ) -> Option<ProcessKeyResult> {
        let mut sess = self.take_session(session_id);
        let old_left = sess.left_context.clone();
        let old_app = sess.app_id.clone();
        let was_secure = sess.effective_secure_input();
        if let Some(app) = &ctx.app_id
            && sess.app_id.as_ref() != Some(app)
        {
            // アプリが変わったら、直前の語・次語候補は別のテキストのものになる
            sess.app_id = Some(app.clone());
            sess.auto_space = false;
            sess.last_word = None;
            sess.next_words.clear();
            Self::discard_recent_commits(&mut sess);
        }
        if let Some(secure) = ctx.secure_input {
            let was = sess.effective_secure_input();
            sess.secure_input = secure;
            let now = sess.effective_secure_input();
            if was != now {
                // secure input の出入りをまたいで、確定した語を持ち越さない
                Self::enter_or_leave_secret(&mut sess);
            }
            if now {
                sess.left_context.clear();
            }
        }
        if !sess.effective_secure_input()
            && let Some(st) = &ctx.surrounding_text
        {
            let end = utf16::utf16_to_char_index(&st.text, st.cursor).unwrap_or(0);
            let before: String = st.text.chars().take(end).collect();
            sess.left_context = tail_chars(&before, LEFT_CONTEXT_CHARS);
            // 自動で足したスペースの直後にカーソルが無ければ（移動した・別の場所）、消す対象ではない
            if !before.ends_with(' ') {
                sess.auto_space = false;
            }
            // 直前のテキストが最後に確定した語で終わっていなければ、文脈は途切れている
            if sess
                .last_word
                .as_ref()
                .is_some_and(|w| !before.ends_with(w))
            {
                sess.last_word = None;
                sess.next_words.clear();
            }
            // カーソルが直前の確定の直後に無ければ（移動した・別の場所で編集した）、遡及再評価の対象から外す。
            // 入力中の読みがカーソルの手前に含まれて渡るフロントもあるので、それを除いても照合する
            if let Some(last) = sess.recent_commits.last() {
                let preedit = sess.composer.text();
                let stripped = before.strip_suffix(preedit.as_str()).unwrap_or(&before);
                if !before.ends_with(&last.surface) && !stripped.ends_with(&last.surface) {
                    Self::discard_recent_commits(&mut sess);
                }
            }
        }
        // app_id・secure_input が変わった後の状況を伝える（続く finish の再計算に効く）
        self.announce_session(&sess);
        let mut result = None;
        let app_changed = sess.app_id != old_app;
        let secure_changed = sess.effective_secure_input() != was_secure;
        if (sess.left_context != old_left || app_changed || secure_changed)
            && matches!(sess.state, State::Composing)
        {
            let mut invalidated = sess.composing_cands.take().is_some();
            if invalidated {
                sess.suggest_selected = None;
            }
            if secure_changed
                || (app_changed
                    && self.effective_auto_english(&sess)
                        != self.effective_auto_english_for(old_app.as_deref()))
            {
                invalidated = true;
            }
            if invalidated {
                result = Some(self.finish(&mut sess, false, String::new()));
            }
        }
        self.sessions.insert(session_id.to_string(), sess);
        result.filter(|r| r.candidates.is_some() || r.preedit.is_some())
    }

    /// セッションを破棄する
    pub fn end_session(&mut self, session_id: &str) {
        if let Some(mut s) = self.sessions.remove(session_id) {
            Self::cancel_style_run(&mut s);
            if s.style_cancelled {
                self.style_cancellations += 1;
            }
        }
    }

    /// 完了通知に対応する変換中セッションの未操作のプリエディットを、最新の変換結果に差し替える。
    /// 返り値は差分（`finish` の結果）があったセッションだけ
    pub fn apply_completions(&mut self, done: &[Completion]) -> Vec<(String, ProcessKeyResult)> {
        let ids: Vec<String> = self
            .sessions
            .iter()
            .filter(|(_, s)| match s.state {
                State::Converting(_) => !s.origins.is_empty(),
                State::Composing => {
                    s.live_conversion
                        .as_ref()
                        .is_some_and(|l| !l.chunks.is_empty())
                        || s.composing_cands
                            .as_ref()
                            .is_some_and(|c| done.iter().any(|d| d.reading == c.reading))
                }
                State::Direct => false,
            })
            .map(|(id, _)| id.clone())
            .collect();
        let mut out = Vec::new();
        for id in ids {
            let mut sess = self.take_session(&id);
            let changed = if matches!(sess.state, State::Composing) {
                // LLM の遅延結果が入ったので、入力中の候補も作り直す（キャッシュに結果がある）
                let live = self.replace_live(&mut sess, done);
                let cands = self.recompute_composing(&mut sess, done);
                live || cands
            } else {
                self.replace_origins(&mut sess, done)
            };
            if changed {
                let result = self.finish(&mut sess, false, String::new());
                if result.preedit.is_some() || result.candidates.is_some() {
                    out.push((id.clone(), result));
                }
            }
            self.sessions.insert(id, sess);
        }
        out
    }

    /// `done` が入力中の候補の読みと一致すれば、候補を作り直す。変わったら `true`
    fn recompute_composing(&self, sess: &mut Session, done: &[Completion]) -> bool {
        let Some(cc) = &sess.composing_cands else {
            return false;
        };
        if !done.iter().any(|d| d.reading == cc.reading)
            || self.candidate_reading(sess).as_deref() != Some(cc.reading.as_str())
        {
            return false;
        }
        let reading = cc.reading.clone();
        let items = self.compute_items_for(sess, &reading);
        if items == cc.items {
            return false;
        }
        sess.suggest_selected = None;
        sess.composing_cands = Some(ComposingCands {
            partial: false,
            reading,
            left_context: sess.left_context.clone(),
            items,
        });
        true
    }

    /// ライブ変換の LLM 遅延完了の取り込み。`done` が表示中のライブ変換のチャンクと一致し、
    /// 入力が変換時から変わっていなければ、全文を変換し直して置き換える（キャッシュに結果が
    /// あるので LLM 込みの結果になる）。入力が変わっていれば、デバウンス後の `live_convert` が
    /// 全文を変換するのでここでは何もしない。変更したら `true`（G-47）
    fn replace_live(&self, sess: &mut Session, done: &[Completion]) -> bool {
        if sess.live_suppressed {
            return false;
        }
        let Some(lc) = &sess.live_conversion else {
            return false;
        };
        let matched = lc
            .chunks
            .iter()
            .any(|(r, l)| done.iter().any(|c| &c.reading == r && &c.left_context == l));
        if !matched {
            return false;
        }
        let pieces = sess.composer.pieces();
        let full_reading: String = pieces.iter().map(|p| p.text.as_str()).collect();
        if full_reading != lc.source_reading {
            return false;
        }
        let fresh = self.convert_live(&sess.left_context, &pieces, full_reading);
        let same = lc
            .segments
            .iter()
            .map(|s| (&s.reading, &s.surface))
            .eq(fresh.segments.iter().map(|s| (&s.reading, &s.surface)));
        if same {
            return false;
        }
        sess.live_conversion = Some(fresh);
        true
    }

    /// `done` に一致する `Origin` の範囲を最新の変換結果で置き換える。変更したら `true`
    fn replace_origins(&self, sess: &mut Session, done: &[Completion]) -> bool {
        let State::Converting(conv) = &mut sess.state else {
            return false;
        };
        let mut changed = false;
        // 前の差し替えによる文節数の増減
        let mut delta: isize = 0;
        for origin in sess.origins.iter_mut() {
            origin.start = (origin.start as isize + delta) as usize;
            let matched = done
                .iter()
                .any(|c| c.reading == origin.reading && c.left_context == origin.left);
            let range = origin.start..origin.start + origin.count;
            if !matched || range.end > conv.segments.len() {
                continue;
            }
            let (fresh, valid) = self.convert_piece(&origin.reading, &origin.left);
            let same = conv.segments[range.clone()]
                .iter()
                .map(|s| (&s.reading, &s.surface))
                .eq(fresh.iter().map(|s| (&s.reading, &s.surface)));
            if !valid || same {
                continue;
            }
            delta += fresh.len() as isize - origin.count as isize;
            origin.count = fresh.len();
            conv.segments.splice(range, fresh);
            changed = true;
        }
        if changed {
            for (i, s) in conv.segments.iter_mut().enumerate() {
                s.chunk_id = i as u32;
            }
            conv.focus = conv.focus.min(conv.segments.len() - 1);
            // 差し替え前の sentence_alternatives は、もう conv.segments と対応しないので捨てる
            // （そのまま残すと、次の ensure_segmented で古い切り方に巻き戻ってしまう）
            conv.sentence_alternatives = None;
        }
        changed
    }

    /// セッションの現在状態（未作成なら None）
    pub fn snapshot(&self, session_id: &str) -> Option<SessionSnapshot> {
        let sess = self.sessions.get(session_id)?;
        Some(SessionSnapshot {
            state: match sess.state {
                _ if sess.style_run.is_some() => StateKind::StyleAction,
                State::Direct => StateKind::Direct,
                State::Composing => StateKind::Composing,
                State::Converting(ref conv) if conv.range_anchor.is_some() => {
                    StateKind::RangeSelecting
                }
                State::Converting(_) => StateKind::Converting,
            },
            preedit: self.build_preedit(sess).to_view(),
            candidates: self.build_candidates(sess),
            mode: sess.mode,
            revision: sess.revision as u32,
        })
    }

    // ---- キー処理 ----

    fn handle_key(&self, sess: &mut Session, key: &KeyEvent, commit: &mut String) -> bool {
        if key.kind == KeyKind::FlagsChanged {
            // 右⌘の単独タップ（US 配列向けのかな切替）: 右⌘の押下から、他のキー・修飾キーを挟まずに
            // 離したときだけ、`keysym::SUPER_R` の押下として解決する（⌘C などの組み合わせでは働かない）
            if key.keysym == keysym::SUPER_R {
                if key.modifiers.meta {
                    sess.rcmd_armed = true;
                    return false;
                }
                if std::mem::take(&mut sess.rcmd_armed) {
                    let tap = KeyEvent {
                        kind: KeyKind::Down,
                        modifiers: Modifiers::default(),
                        text: String::new(),
                        ..key.clone()
                    };
                    self.handle_key(sess, &tap, commit);
                }
            } else {
                sess.rcmd_armed = false;
            }
            // 修飾キーの変化そのものはアプリにも渡す
            return false;
        }
        sess.rcmd_armed = false;
        let ctx = match sess.state {
            State::Direct => KeyContext::Direct,
            State::Composing => KeyContext::Composing,
            State::Converting(_) => KeyContext::Converting,
        };
        let mut action = self.keymap.resolve(ctx, sess.mode, key);
        if sess.style_run.is_some() {
            Self::style_busy_key(sess, action.as_ref());
            return true;
        }
        // サジェスト表示中は、既定の割当（Tab = Predict / ↑↓ = NoOp）をサジェストの選択に読み替える
        // （キーマップで上書きされたキーは `suggest_action` が `None` を返すので上書きが優先）
        if ctx == KeyContext::Composing
            && matches!(action, Some(Action::Predict | Action::NoOp))
            && self
                .visible_suggest(sess)
                .is_some_and(|(_, cc)| !cc.items.is_empty())
            && let Some(suggest) = self.keymap.suggest_action(key)
        {
            action = Some(suggest);
        }
        // 未入力の Space / Shift+Space: `input.space_width` に従って全角・半角のスペースを入れる
        if ctx == KeyContext::Direct
            && action.is_none()
            && let Some(space) = self.direct_space_action(sess, key)
        {
            action = Some(space);
        }
        // 素通しの語の入力中の Space は、変換ではなく語の確定（スペース自体はアプリに渡す）
        if sess.passthrough_run
            && matches!(sess.state, State::Composing)
            && matches!(action, Some(Action::StartConvert))
        {
            action = Some(Action::CommitAndPassThrough);
        }
        // 確定取消（Ctrl+Backspace）以外の操作が来たら、確定直後の記憶を捨てる。
        // 未割当キー（素通し）でも捨てる（「確定直後のみ有効」という制約はここで実現する）
        if !matches!(action, Some(Action::UndoCommit)) {
            sess.last_commit = None;
        }
        // サジェストの選択中の操作。選択キー以外は選択を解除してから従来どおり処理する
        if let Some(selected) = sess.suggest_selected
            && !matches!(
                action,
                Some(
                    Action::SuggestNext | Action::SuggestPrev | Action::NextPage | Action::PrevPage
                )
            )
        {
            sess.suggest_selected = None;
            match action {
                // Enter: 選択中の候補を確定する（選べなければ表示中の読みの確定）
                Some(Action::Commit) if self.select_composing(sess, selected, commit) => {
                    return true;
                }
                // Esc: 選択を解除するだけ（入力中のまま）
                Some(Action::Cancel) => return true,
                _ => {}
            }
        }
        match action {
            Some(action) => self.apply(sess, action, commit),
            // 割当なし: 未入力なら素通し、入力中はキーを消費して何もしない
            None => !matches!(sess.state, State::Direct),
        }
    }

    /// Action を適用する。戻り値は「キーを消費したか」
    fn apply(&self, sess: &mut Session, action: Action, commit: &mut String) -> bool {
        // スタイル変換の実行中は Cancel だけを受け付ける（タッチ操作もここを通る）
        if sess.style_run.is_some() {
            Self::style_busy_key(sess, Some(&action));
            return true;
        }
        match action {
            Action::SetMode(mode) => {
                self.commit_all(sess, commit);
                sess.mode = mode;
                sess.mode_touched = true;
                sess.keep_next_words = true;
                true
            }
            Action::ToggleMode => {
                self.commit_all(sess, commit);
                // かな系 → 英数。それ以外（英数・全角英数・半角英数）→ ひらがな
                sess.mode = if sess.mode.is_kana() {
                    InputMode::Alphanumeric
                } else {
                    InputMode::Hiragana
                };
                sess.mode_touched = true;
                sess.keep_next_words = true;
                true
            }
            Action::CommitAndPassThrough => {
                self.commit_all(sess, commit);
                false
            }
            Action::UndoCommit => self.try_undo_commit(sess),
            Action::CommitText(text) => {
                // 入力中・変換中の内容を先に確定してから、そのまま確定する（全角スペースなど）
                self.commit_all(sess, commit);
                commit.push_str(&text);
                true
            }
            Action::ToggleSecret => {
                // 入力中・変換中の内容はそのまま。以後の確定・文脈を secure input と同じ扱いにする
                sess.manual_secret = !sess.manual_secret;
                Self::enter_or_leave_secret(sess);
                if sess.manual_secret {
                    sess.left_context.clear();
                }
                self.announce_session(sess);
                true
            }
            Action::ToggleLive => {
                let was_disabled = self.live_disabled.fetch_xor(true, Ordering::Relaxed);
                if !was_disabled {
                    // 切ったら、表示中のライブ変換をひらがなに戻す
                    sess.live_conversion = None;
                }
                true
            }
            Action::Reconvert => {
                sess.pending_reconvert = true;
                sess.keep_next_words = true;
                true
            }
            Action::NoOp => true,
            Action::StyleAction(id) => self.start_style(sess, id),
            Action::Insert(c) => {
                self.insert_char(sess, c, commit);
                true
            }
            Action::InsertText(text) => {
                let mut chars = text.chars();
                if let Some(first) = chars.next() {
                    self.insert_char(sess, first, commit);
                    for c in chars {
                        sess.composer.insert_char(c);
                    }
                }
                true
            }
            action => {
                match sess.state {
                    State::Direct => {}
                    State::Composing => self.apply_composing(sess, action, commit),
                    State::Converting(_) => self.apply_converting(sess, action, commit),
                }
                true
            }
        }
    }

    fn insert_char(&self, sess: &mut Session, c: char, commit: &mut String) {
        self.insert_stroke(sess, Stroke::key(c), commit);
    }

    fn insert_stroke(&self, sess: &mut Session, stroke: Stroke, commit: &mut String) {
        if matches!(sess.state, State::Converting(_)) {
            // 変換結果を確定して新しい入力を始める
            self.commit_all(sess, commit);
        }
        // 素通し: 未入力で先頭が対象の記号なら、その語は日本語に変換せず ASCII（Literal）で入力する
        if matches!(sess.state, State::Direct)
            && sess.composer.is_empty()
            && sess.mode.is_kana()
            && self.config.apps.is_passthrough_start(stroke.ch)
        {
            sess.live_conversion = None;
            sess.live_suppressed = false;
            sess.english_suppressed = false;
            sess.composer.begin_literal_run(stroke.ch);
            sess.passthrough_run = true;
            sess.state = State::Composing;
            return;
        }
        // 文中編集は固定部分と対応が取れないので変換結果を捨てる（G-43）
        // 新規入力の開始でも古い結果を持ち越さない
        if sess.composer.cursor() != sess.composer.len() || matches!(sess.state, State::Direct) {
            sess.live_conversion = None;
        }
        // 新しい入力が来たら、進行中だった前回変換の推論は不要なので打ち切る
        self.backend.cancel_pending();
        // 文字の入力（追記）でライブ変換・段階 3 英語の抑制を解く（G-46）
        sess.live_suppressed = false;
        sess.english_suppressed = false;
        sess.composer.insert_stroke(stroke);
        sess.state = State::Composing;
    }

    fn apply_composing(&self, sess: &mut Session, action: Action, commit: &mut String) {
        match action {
            Action::Backspace => {
                // 表示中の変換（固定部分を含む）はすべて破棄し、ひらがなに戻してから1文字削除する
                self.backend.cancel_pending();
                sess.live_conversion = None;
                sess.live_suppressed = true;
                sess.english_suppressed = true;
                sess.composer.backspace();
                self.leave_if_empty(sess);
            }
            Action::DeleteForward => {
                self.backend.cancel_pending();
                sess.live_conversion = None;
                sess.live_suppressed = true;
                sess.english_suppressed = true;
                sess.composer.delete();
                self.leave_if_empty(sess);
            }
            Action::MoveCursor(Direction::Left) => {
                sess.composer.move_left();
            }
            Action::MoveCursor(Direction::Right) => {
                sess.composer.move_right();
            }
            Action::MoveCursorHome => sess.composer.move_home(),
            Action::MoveCursorEnd => sess.composer.move_end(),
            Action::Cancel => {
                self.backend.cancel_pending();
                if Self::live_displays_conversion(sess) {
                    // ライブ変換の表示中は、変換だけを破棄してひらがな表示に戻す（G-45）
                    sess.live_conversion = None;
                    sess.live_suppressed = true;
                } else if let Some((raw, _)) = self.composing_auto_english(sess) {
                    // 段階 3 の入力中英語プレビュー中は、英語表示だけを破棄してかなへ戻す
                    sess.english_suppressed = true;
                    self.observe_auto_english(sess, &raw, false);
                } else {
                    sess.composer.clear();
                    sess.live_conversion = None;
                    sess.english_suppressed = false;
                    sess.state = State::Direct;
                }
            }
            // 入力中は注目文節が無いので、注目文節までの確定もすべての確定と同じ
            Action::Commit | Action::CommitFocused => self.commit_all(sess, commit),
            Action::StartConvert | Action::NextCand => self.start_converting(sess, Start::Convert),
            Action::Predict => self.predict(sess),
            Action::SuggestNext | Action::SuggestPrev => self.select_suggest(sess, action),
            Action::ToKatakana => {
                if self.composing_auto_english(sess).is_some() {
                    sess.english_suppressed = true;
                }
                self.start_converting(sess, Start::Katakana);
            }
            Action::ToHiragana => {
                if let Some((raw, _)) = self.composing_auto_english(sess) {
                    self.observe_auto_english(sess, &raw, false);
                    sess.english_suppressed = true;
                    self.revert_composing_english_to_hiragana(sess);
                } else {
                    self.start_converting(sess, Start::Hiragana);
                }
            }
            Action::ToHankakuKana => {
                if self.composing_auto_english(sess).is_some() {
                    sess.english_suppressed = true;
                }
                self.start_converting(sess, Start::HankakuKana);
            }
            Action::ToZenkakuAlnum => self.start_converting(sess, Start::ZenkakuAlnum),
            Action::ToHankakuAlnum => self.start_converting(sess, Start::HankakuAlnum),
            // 入力中に見えている表記（ひらがな、カタカナ系のモードならそのカナ）の次の形にする
            Action::CycleForm => {
                if let Some((raw, _)) = self.composing_auto_english(sess) {
                    self.observe_auto_english(sess, &raw, false);
                    sess.english_suppressed = true;
                    self.revert_composing_english_to_hiragana(sess);
                } else {
                    let next = match sess.mode {
                        InputMode::Katakana => Start::HankakuKana,
                        InputMode::HankakuKatakana => Start::Hiragana,
                        _ => Start::Katakana,
                    };
                    self.start_converting(sess, next);
                }
            }
            Action::ConvertSelection => self.start_converting(sess, Start::Convert),
            Action::NextPage => self.page_suggest(sess, 1),
            Action::PrevPage => self.page_suggest(sess, -1),
            _ => {}
        }
    }

    /// 入力中のサジェストをページ単位で動かす（`NextPage` / `PrevPage`）。選ぶのはページの先頭。
    /// 最後のページの次は最初のページへ、最初のページの前は最後のページへ戻る。サジェストが無ければ何もしない
    fn page_suggest(&self, sess: &mut Session, delta: isize) {
        let len = self
            .visible_suggest(sess)
            .map_or(0, |(_, cc)| cc.items.len());
        if len == 0 {
            sess.suggest_selected = None;
            return;
        }
        let page = self.config.page_size.max(1);
        let pages = len.div_ceil(page) as isize;
        let current = sess.suggest_selected.map_or(0, |i| i / page) as isize;
        let next = (current + delta).rem_euclid(pages) as usize;
        sess.suggest_selected = Some((next * page).min(len - 1));
    }

    /// サジェストの選択を動かす。次: 未選択 → 先頭 → … → 末尾 → 先頭（循環）。
    /// 前: 先頭 → 未選択、未選択 → 末尾。サジェストが表示されていなければ何もしない
    fn select_suggest(&self, sess: &mut Session, action: Action) {
        let len = self
            .visible_suggest(sess)
            .map_or(0, |(_, cc)| cc.items.len());
        if len == 0 {
            sess.suggest_selected = None;
            return;
        }
        sess.suggest_selected = match (action, sess.suggest_selected) {
            (Action::SuggestNext, None) => Some(0),
            (Action::SuggestNext, Some(i)) => Some((i + 1) % len),
            (_, None) => Some(len - 1),
            (_, Some(0)) => None,
            (_, Some(i)) => Some(i - 1),
        };
    }

    fn leave_if_empty(&self, sess: &mut Session) {
        if sess.composer.is_empty() {
            sess.composer.clear();
            sess.state = State::Direct;
        }
    }

    /// 読みを `convert_sentence` で変換し、(文節列, バックエンドの結果が妥当か) を返す。
    /// 妥当でなければ読みそのままの 1 文節にする（`chunk_id` は呼び出し側で振る）
    fn convert_piece(&self, reading: &str, left: &str) -> (Vec<Segment>, bool) {
        let converted = self.backend.convert_sentence(reading, left);
        let valid = !converted.is_empty()
            && converted
                .iter()
                .map(|s| s.reading.as_str())
                .collect::<String>()
                == reading;
        let converted = if valid {
            converted
        } else {
            vec![BackendSegment {
                reading: reading.to_string(),
                surface: reading.to_string(),
                sources: vec![CandidateSource::Kana],
            }]
        };
        let segments: Vec<Segment> = converted
            .into_iter()
            .map(|bs| Segment {
                reading: bs.reading,
                surface: bs.surface,
                kind: SegmentKind::Japanese,
                candidates: None,
                chunk_id: 0, // あとで振り直す
                original: None,
            })
            .collect();
        (segments, valid)
    }

    /// 文全体N-best（`conv.sentence_alternatives`）を表示中に、候補選択以外の操作が来たら、
    /// 現在選択中の候補の文節分割へ丸ごと置き換える（以後は通常の文節編集として扱う）
    fn ensure_segmented(&self, conv: &mut Conv) {
        let Some(alternatives) = conv.sentence_alternatives.take() else {
            return;
        };
        let selected = conv
            .segments
            .first()
            .and_then(|s| s.candidates.as_ref())
            .map(|c| c.selected)
            .unwrap_or(0);
        if let Some(segments) = alternatives.into_iter().nth(selected) {
            conv.segments = segments;
            conv.focus = 0;
        }
    }

    fn apply_converting(&self, sess: &mut Session, action: Action, commit: &mut String) {
        // スタイル変換の結果（Styled）に注目して Backspace / Esc: 変換前へ戻す（Undo）
        if matches!(action, Action::Backspace | Action::Cancel) && Self::undo_styled(sess) {
            return;
        }
        // 文全体N-best（メガ文節）の表示中は、表示上の注目文節が文全体なので、注目文節までの
        // 確定はすべての確定になる（下の ensure_segmented で文節に分かれる前に判定する）
        let whole_sentence = matches!(
            &sess.state,
            State::Converting(conv) if conv.sentence_alternatives.is_some()
        );
        if !matches!(
            action,
            Action::NextCand
                | Action::StartConvert
                | Action::PrevCand
                | Action::SelectCand(_)
                | Action::NextPage
                | Action::PrevPage
        ) && let State::Converting(conv) = &mut sess.state
        {
            self.ensure_segmented(conv);
        }
        let selecting =
            matches!(&sess.state, State::Converting(conv) if conv.range_anchor.is_some());
        match action {
            Action::NextCand
            | Action::StartConvert
            | Action::PrevCand
            | Action::ConvertSelection
                if selecting =>
            {
                self.reconvert_selection(sess);
            }
            Action::ConvertSelection => self.step_candidate(sess, 1),
            Action::NextPage if !selecting => self.page_candidates(sess, 1),
            Action::PrevPage if !selecting => self.page_candidates(sess, -1),
            Action::NextCand | Action::StartConvert => self.step_candidate(sess, 1),
            Action::PrevCand => self.step_candidate(sess, -1),
            Action::MoveFocus(dir) => self.move_focus(sess, dir),
            Action::ResizeSegment(dir) => self.resize_segment(sess, dir),
            Action::ExtendSelection(dir) => self.extend_selection(sess, dir),
            Action::Commit => self.commit_all(sess, commit),
            Action::CommitFocused if whole_sentence => self.commit_all(sess, commit),
            Action::CommitFocused => self.commit_focused(sess, commit),
            Action::Cancel => self.cancel_converting(sess),
            Action::ToKatakana => self.set_focus_kana(sess, true),
            Action::ToHiragana => self.set_focus_kana(sess, false),
            Action::ToHankaku => self.set_focus_hankaku(sess),
            Action::ToHankakuKana => self.set_focus_form(sess, FormKey::HankakuKana),
            Action::ToZenkakuAlnum => self.set_focus_form(sess, FormKey::ZenkakuAlnum),
            Action::ToHankakuAlnum => self.set_focus_form(sess, FormKey::HankakuAlnum),
            Action::CycleForm => self.cycle_focus_form(sess),
            Action::SelectCand(n) => self.select_candidate_page_relative(sess, n, commit),
            Action::DeleteLearning => self.delete_learning(sess),
            _ => {}
        }
    }

    /// Escape: 複数文節選択中はまず選択だけ解除する。選択していなければ Composing へ戻る
    fn cancel_converting(&self, sess: &mut Session) {
        self.backend.cancel_pending();
        let cleared = if let State::Converting(conv) = &mut sess.state {
            conv.range_anchor.take().is_some()
        } else {
            false
        };
        if !cleared {
            self.back_to_composing(sess);
        }
    }

    /// `Ctrl+Shift+←/→`: 複数文節の選択を開始・伸縮する。`focus` を選択の可動端として動かし、
    /// 反対側の固定端を `range_anchor` に持つ。`focus` が `range_anchor` まで戻ったら選択を解除する
    fn extend_selection(&self, sess: &mut Session, dir: Direction) {
        let State::Converting(conv) = &mut sess.state else {
            return;
        };
        if conv.range_anchor.is_none() {
            conv.range_anchor = Some(conv.focus);
        }
        conv.visible = false;
        match dir {
            Direction::Left => conv.focus = conv.focus.saturating_sub(1),
            Direction::Right => conv.focus = (conv.focus + 1).min(conv.segments.len() - 1),
        }
        if conv.range_anchor == Some(conv.focus) {
            conv.range_anchor = None;
        }
    }

    /// 現在の選択範囲（セグメント index の半開区間）。選択していなければ `None`
    fn selection_range(conv: &Conv) -> Option<Range<usize>> {
        let anchor = conv.range_anchor?;
        let lo = anchor.min(conv.focus);
        let hi = anchor.max(conv.focus);
        Some(lo..hi + 1)
    }

    /// 複数文節選択中に Space（`NextCand`/`PrevCand`/`StartConvert`）が来たら、選択範囲全体を
    /// 1つの読みとして再変換する（設計書 §4.10「範囲のみ再変換（候補は範囲の reading に対して
    /// 生成）」）。結果は1つの文節に置き換わり、候補ウィンドウを開いた状態にする
    /// （そのまま Space で候補をめくれる。「選択状態の維持」の意図を、選択そのものではなく
    /// 再変換結果への候補アクセスの継続として実現する）
    fn reconvert_selection(&self, sess: &mut Session) {
        let State::Converting(conv) = &mut sess.state else {
            return;
        };
        let Some(range) = Self::selection_range(conv) else {
            return;
        };
        let merged_reading: String = conv.segments[range.clone()]
            .iter()
            .map(|s| s.reading.as_str())
            .collect();
        let left = Self::left_context_for(&sess.left_context, conv, range.start);
        let backend_candidates =
            self.backend
                .segment_candidates(&merged_reading, &left, CANDIDATE_LIMIT);
        let katakana = to_katakana(&merged_reading);
        let mut items: Vec<Candidate> = Vec::new();
        for c in &backend_candidates {
            push_candidate(&mut items, &c.surface, &c.sources);
        }
        push_candidate(&mut items, &merged_reading, &[CandidateSource::Kana]);
        push_candidate(&mut items, &katakana, &[CandidateSource::Kana]);
        let surface = items
            .first()
            .map(|c| c.surface.clone())
            .unwrap_or_else(|| merged_reading.clone());
        let new_focus = range.start;
        let new_segment = Segment {
            reading: merged_reading,
            surface,
            kind: SegmentKind::Japanese,
            candidates: Some(CandidateSet { items, selected: 0 }),
            chunk_id: range.start as u32,
            original: None,
        };
        conv.segments.splice(range, [new_segment]);
        for (i, s) in conv.segments.iter_mut().enumerate() {
            s.chunk_id = i as u32;
        }
        conv.focus = new_focus;
        conv.range_anchor = None;
        conv.visible = true;
    }

    // ---- 確定・遷移 ----

    /// 表示中の内容をすべて確定文字列へ移し、Direct に戻す
    fn commit_all(&self, sess: &mut Session, commit: &mut String) {
        let before_len = commit.len();
        let mut notified = false;
        let auto_eng_composing = self.composing_auto_english(sess);
        let promoted = sess.auto_english_promoted.take();
        let glide = sess.glide.take();
        let pieces = match std::mem::replace(&mut sess.state, State::Direct) {
            State::Direct => None,
            State::Composing => {
                sess.english_suppressed = false;
                if let Some((raw, _)) = auto_eng_composing {
                    sess.live_conversion = None;
                    sess.composer.flush_pending();
                    let pieces = sess.composer.pieces();
                    self.observe_auto_english(sess, &raw, true);
                    commit.push_str(&raw);
                    (!pieces.is_empty()).then_some(pieces)
                } else {
                    // 表示中のライブ変換結果（`build_preedit` と同じ条件）。flush 前の reading で照合する
                    let displayed_pieces = sess.composer.pieces();
                    let displayed_reading: String =
                        displayed_pieces.iter().map(|p| p.text.as_str()).collect();
                    let live = Self::live_view(sess, &displayed_pieces);
                    sess.live_conversion = None;
                    sess.composer.flush_pending();
                    let pieces = sess.composer.pieces();
                    let flushed_text = sess.composer.text();
                    match live {
                        // 保留（単独の n 等）の flush が末尾にだけ足された場合は、その分を後ろに付ける。
                        // カーソルが途中で flush 分が途中に入った場合は対応を取れないので読みで確定する
                        Some(v) if flushed_text.starts_with(&displayed_reading) => {
                            // 学習するのは変換済みの固定部分だけ（追記分は未変換のかな）
                            self.notify_commit(sess, &v.fixed);
                            notified = true;
                            for s in v.fixed.iter().chain(&v.tail) {
                                commit.push_str(&self.committed_surface(s));
                            }
                            let rest = &flushed_text[displayed_reading.len()..];
                            if !rest.is_empty() || !v.tail.is_empty() {
                                // 未変換のかなが続くので、最後の語は変換済みの語ではない
                                sess.last_word = None;
                                Self::discard_recent_commits(sess);
                            }
                            commit.push_str(rest);
                        }
                        _ => {
                            let text =
                                self.committed_pieces_text(sess.mode, &pieces, &flushed_text);
                            // グライド入力由来の未編集の読みを Enter で確定した場合も学習対象として通知する
                            // （`notify_commit` が `secure_input` を伝えるので、セキュア時は学習側が除外する）
                            if !text.is_empty()
                                && let Some(g) =
                                    glide.as_ref().filter(|g| g.reading == flushed_text)
                            {
                                let segments: Vec<Segment> = g
                                    .strokes
                                    .iter()
                                    .enumerate()
                                    .map(|(i, r)| Segment {
                                        reading: r.clone(),
                                        surface: kana_mode_surface(sess.mode, r)
                                            .unwrap_or_else(|| r.clone()),
                                        kind: SegmentKind::Japanese,
                                        candidates: None,
                                        chunk_id: i as u32,
                                        original: None,
                                    })
                                    .collect();
                                if !segments.is_empty() {
                                    self.notify_commit(sess, &segments);
                                    notified = true;
                                }
                            }
                            commit.push_str(&text);
                        }
                    }
                    (!pieces.is_empty()).then_some(pieces)
                }
            }
            State::Converting(conv) => {
                sess.english_suppressed = false;
                self.notify_commit(sess, &conv.segments);
                self.notify_converting_auto_english(sess, &conv.segments, promoted);
                notified = true;
                let pieces: Vec<Piece> = conv
                    .segments
                    .iter()
                    .map(|s| Piece {
                        kind: match s.kind {
                            SegmentKind::Literal => PieceKind::Literal,
                            _ => PieceKind::Japanese,
                        },
                        text: s.reading.clone(),
                    })
                    .collect();
                for s in &conv.segments {
                    commit.push_str(&self.committed_surface(s));
                }
                // 英語の候補を選んで確定したときだけ、後ろにスペースを足す
                if self.config.auto_space_alpha
                    && conv.segments.last().is_some_and(|s| {
                        s.kind == SegmentKind::Japanese
                            && s.candidates.as_ref().is_some_and(|c| c.selected != 0)
                            && is_english_surface(&s.surface)
                    })
                {
                    commit.push(' ');
                    sess.auto_space = true;
                }
                (!pieces.is_empty()).then_some(pieces)
            }
        };
        if !notified {
            // 変換を経ない確定（ひらがなのまま等）は、次語予測の文脈を断つ
            sess.last_word = None;
        }
        sess.composer.clear();
        sess.last_commit = pieces.map(|pieces| LastCommit {
            pieces,
            committed_len_utf16: utf16::utf16_len(&commit[before_len..]),
        });
    }

    /// 自動スペース（`input.auto_space_alpha`）の後始末。直前の確定（`had`）または今回の確定で
    /// スペースを足していて、今回の入力が句読点 1 文字だけで始まったなら、そのスペースを消す
    /// （前の確定の分は `delete_before`、今回の確定と同時の分は確定文字列から外す）
    fn settle_auto_space(sess: &mut Session, had: bool, commit: &mut String) {
        let lone_punct = matches!(sess.state, State::Composing) && {
            let text = sess.composer.text();
            let mut chars = text.chars();
            matches!((chars.next(), chars.next()), (Some(c), None) if is_sentence_punct(c))
        };
        if !lone_punct {
            return;
        }
        if had {
            sess.pending_delete_before = Some(1);
        } else if sess.auto_space {
            Self::drop_auto_space(sess, commit);
        }
        sess.auto_space = false;
    }

    /// 今回の確定の末尾に足した自動スペースを取り除く
    fn drop_auto_space(sess: &mut Session, commit: &mut String) {
        if std::mem::take(&mut sess.auto_space) && commit.ends_with(' ') {
            commit.pop();
            if let Some(last) = sess.last_commit.as_mut() {
                last.committed_len_utf16 = last.committed_len_utf16.saturating_sub(1);
            }
        }
    }

    /// 確定する文節の表記。Literal の数字・英字は `convert.half_width_alnum` の幅にそろえる。
    /// 候補ウィンドウで明示的に選んだ候補（`selected != 0`）はその表記のまま確定する
    fn committed_surface<'a>(&self, seg: &'a Segment) -> Cow<'a, str> {
        let explicit = seg.candidates.as_ref().is_some_and(|c| c.selected != 0);
        if seg.kind != SegmentKind::Literal || explicit {
            return Cow::Borrowed(&seg.surface);
        }
        self.with_alnum_width(&seg.surface)
    }

    /// 入力中（Composing）の確定文字列。Literal の塊だけ `convert.half_width_alnum` の幅にそろえる。
    /// 塊を連結した文字列が `text`（flush 後の全文）と一致しないときは `text` をそのまま使う
    fn committed_pieces_text(&self, mode: InputMode, pieces: &[Piece], text: &str) -> String {
        let joined: String = pieces.iter().map(|p| p.text.as_str()).collect();
        if joined != text {
            // 塊と全文が対応しない（途中の保留の flush など）。かな系のモードは全文をそのカナにする
            // （ひらがな以外の文字は変わらない）
            return kana_mode_surface(mode, text).unwrap_or_else(|| text.to_string());
        }
        if self.config.alnum_width == AlnumWidth::FollowInput
            && kana_mode_surface(mode, "").is_none()
        {
            return text.to_string();
        }
        pieces
            .iter()
            .map(|p| match p.kind {
                PieceKind::Literal => self.with_alnum_width(&p.text),
                _ => Cow::Owned(kana_mode_surface(mode, &p.text).unwrap_or_else(|| p.text.clone())),
            })
            .collect()
    }

    /// 数字・英字だけを `convert.half_width_alnum` の幅にそろえる（記号・その他は変えない）。
    /// 変換は `nagi_rewriter` の `ZenkakuAlnum` / `HankakuAlnum` を 1 文字ずつ使う
    fn with_alnum_width<'a>(&self, text: &'a str) -> Cow<'a, str> {
        let to_half = match self.config.alnum_width {
            AlnumWidth::FollowInput => return Cow::Borrowed(text),
            AlnumWidth::Half => true,
            AlnumWidth::Full => false,
        };
        let convert = |c: char| -> char {
            let is_target = if to_half {
                matches!(c, '０'..='９' | 'Ａ'..='Ｚ' | 'ａ'..='ｚ')
            } else {
                c.is_ascii_alphanumeric()
            };
            if !is_target {
                return c;
            }
            let one = c.to_string();
            let converted = if to_half {
                nagi_rewriter::HankakuAlnum.rewrite(&one)
            } else {
                nagi_rewriter::ZenkakuAlnum.rewrite(&one)
            };
            converted
                .into_iter()
                .next()
                .and_then(|s| s.chars().next())
                .unwrap_or(c)
        };
        let out: String = text.chars().map(convert).collect();
        if out == text {
            Cow::Borrowed(text)
        } else {
            Cow::Owned(out)
        }
    }

    /// `Action::CommitFocused`: 先頭から注目文節（複数文節の選択中は選択範囲の末尾）までを確定し、
    /// 残りの文節は変換中のまま続ける（注目は残りの先頭、候補は `perform_action` が出す）。
    /// 注目文節が最後の文節なら `commit_all` と同じ。確定した表記は左文脈の末尾に足し、残りの
    /// 文節の候補・学習の文脈にする（フロントの次の `set_context` で上書きされる）
    fn commit_focused(&self, sess: &mut Session, commit: &mut String) {
        let State::Converting(conv) = &mut sess.state else {
            return;
        };
        let end = Self::selection_range(conv).map_or(conv.focus + 1, |r| r.end);
        if end >= conv.segments.len() {
            self.commit_all(sess, commit);
            return;
        }
        let committed: Vec<Segment> = conv.segments.drain(..end).collect();
        for (i, s) in conv.segments.iter_mut().enumerate() {
            s.chunk_id = i as u32;
        }
        conv.focus = 0;
        conv.range_anchor = None;
        conv.visible = false;
        // 学習の左文脈は確定前の Surrounding Text（`commit_all` と同じ）
        self.notify_commit(sess, &committed);
        let promoted = sess.auto_english_promoted.take();
        self.notify_converting_auto_english(sess, &committed, promoted);
        let surface: String = committed
            .iter()
            .map(|s| self.committed_surface(s))
            .collect();
        commit.push_str(&surface);
        // secure input 中は文脈を持たない（`set_context` と同じ）
        if !sess.effective_secure_input() {
            let mut left = std::mem::take(&mut sess.left_context);
            left.push_str(&surface);
            sess.left_context = tail_chars(&left, LEFT_CONTEXT_CHARS);
        }
        // 非同期の LLM 完了の差し替え対象は文節の位置が変わったので捨てる
        sess.origins.clear();
        // 一部だけを確定した。残りは変換中のまま（確定の取消は対象外。`select_composing` と同じ）
        sess.last_commit = None;
    }

    /// `Action::UndoCommit`（Ctrl+Backspace）の処理。確定直後で `last_commit` が残っている
    /// 場合だけ、確定前の入力状態（Composing）に戻す。戻り値は「キーを消費したか」
    /// （何も戻すものが無ければ消費せず素通しする。ホスト側の Ctrl+Backspace の既定動作に譲る）
    fn try_undo_commit(&self, sess: &mut Session) -> bool {
        let Some(last) = sess.last_commit.take() else {
            return false;
        };
        Self::discard_recent_commits(sess);
        let len = last.pieces.iter().map(|p| p.text.chars().count()).sum();
        sess.composer.load_pieces(&last.pieces, len);
        sess.state = State::Composing;
        sess.pending_delete_before = Some(last.committed_len_utf16);
        true
    }

    // ---- 確定後の遡及再評価（`input.fuzzy.retro_review`） ----

    /// 直近の確定の記録と、通知済みの修正候補を捨てる
    fn discard_recent_commits(sess: &mut Session) {
        sess.recent_commits.clear();
        sess.retro_offer = None;
    }

    /// 遡及再評価を使ってよい状況か（設定が有効で、secure input でなく、学習を止める状況でもない）
    fn retro_allowed(&self, sess: &Session) -> bool {
        if !self.config.retro_review || sess.effective_secure_input() {
            return false;
        }
        match &self.observer {
            Some(observer) => observer.allows_retro_review(&CommitContext {
                session_id: &sess.id,
                app_id: sess.app_id.as_deref(),
                secure_input: sess.effective_secure_input(),
            }),
            None => true,
        }
    }

    /// 確定した文節のうち、末尾の連続した「日本語の変換結果」を直近の確定として記録する
    /// （前回の記録は置き換える）。ひらがな・カタカナのままの確定・記号・曖昧入力の補正候補・
    /// Literal・Fixed・Styled は対象外で、対象外の文節があればそこまでの記録は捨てる
    /// （続きの入力と隣り合っていないため）
    fn record_recent_commits(&self, sess: &mut Session, committed: &[Segment]) {
        sess.retro_fresh = true;
        Self::discard_recent_commits(sess);
        if !self.retro_allowed(sess) {
            return;
        }
        let mut left = sess.left_context.clone();
        let mut run: Vec<RecentCommit> = Vec::new();
        for seg in committed {
            let left_context = tail_chars(&left, LEFT_CONTEXT_CHARS);
            left.push_str(&seg.surface);
            if Self::retro_eligible(seg) {
                run.push(RecentCommit {
                    reading: seg.reading.clone(),
                    surface: seg.surface.clone(),
                    left_context,
                    len_utf16: utf16::utf16_len(&seg.surface),
                    reviewed: false,
                });
            } else {
                run.clear();
            }
        }
        let skip = run.len().saturating_sub(RECENT_COMMITS_MAX);
        sess.recent_commits = run.split_off(skip);
    }

    /// 遡及再評価の対象になる文節か: 日本語の変換結果（読みがひらがな、表記が読みのままでもカタカナでもない）で、
    /// 選んだ候補が辞書・学習・LLM 由来のもの
    fn retro_eligible(seg: &Segment) -> bool {
        if seg.kind != SegmentKind::Japanese
            || seg.reading.is_empty()
            || !seg.reading.chars().all(is_hiragana_char)
            || seg.surface == seg.reading
            || seg.surface == to_katakana(&seg.reading)
        {
            return false;
        }
        let chosen = seg
            .candidates
            .as_ref()
            .and_then(|set| set.items.iter().find(|c| c.surface == seg.surface));
        chosen.is_none_or(|c| {
            !c.sources.is_empty()
                && c.sources.iter().any(|s| {
                    !matches!(
                        s,
                        CandidateSource::Kana
                            | CandidateSource::Rewriter
                            | CandidateSource::Fuzzy
                            | CandidateSource::Glide
                    )
                })
        })
    }

    /// 遡及再評価の続きの読み: 直前の確定のすぐ後に入力中の読み（ひらがなのみ、保留のローマ字なし）が
    /// あり、2 文字以上で、その確定をまだ見直していないときだけ `Some`
    fn retro_next_reading(&self, sess: &Session) -> Option<String> {
        if !self.retro_allowed(sess) || !matches!(sess.state, State::Composing) {
            return None;
        }
        let last = sess.recent_commits.last()?;
        if last.reviewed || sess.composer.has_pending() {
            return None;
        }
        let pieces = sess.composer.pieces();
        if pieces.is_empty() || pieces.iter().any(|p| p.kind != PieceKind::Japanese) {
            return None;
        }
        let reading: String = pieces.iter().map(|p| p.text.as_str()).collect();
        (reading.chars().count() >= RETRO_MIN_NEXT_CHARS && reading.chars().all(is_hiragana_char))
            .then_some(reading)
    }

    /// 遡及再評価を問い合わせる対象の、続きの読み（サーバーが予約の要否を決めるのに使う）。
    /// 対象でなければ `None`
    pub fn retro_review_reading(&self, session_id: &str) -> Option<String> {
        let sess = self.sessions.get(session_id)?;
        self.retro_next_reading(sess)
    }

    /// 確定後の遡及再評価: 直前の確定に対する修正候補をバックエンドに問い合わせる。
    /// `reading` は [`Self::retro_review_reading`] の値で、入力が変わっていれば何もしない。
    /// 問い合わせは同じ確定に対して 1 回だけ（結果が空でも再計算しない）。候補があれば通知の内容を返す
    pub fn retro_review(&mut self, session_id: &str, reading: &str) -> Option<RetroReviewParams> {
        let mut sess = self.take_session(session_id);
        let params = self.retro_review_inner(&mut sess, reading);
        self.sessions.insert(session_id.to_string(), sess);
        params
    }

    fn retro_review_inner(&self, sess: &mut Session, reading: &str) -> Option<RetroReviewParams> {
        if self.retro_next_reading(sess).as_deref() != Some(reading) {
            return None;
        }
        let last = sess.recent_commits.last_mut()?;
        last.reviewed = true;
        let last = last.clone();
        let found = self.backend.retro_candidates(
            &last.reading,
            &last.surface,
            reading,
            &last.left_context,
            RETRO_LIMIT,
        );
        let mut candidates: Vec<(String, String)> = Vec::new();
        for c in found {
            let Some(r) = c.reading else { continue };
            if c.surface != last.surface && !candidates.iter().any(|(_, s)| *s == c.surface) {
                candidates.push((r, c.surface));
            }
        }
        if candidates.is_empty() {
            return None;
        }
        // 提示された補正として採用状況に数える（同じ読みの組は `fuzzy_shown` で二重計上しない）
        if let Some(observer) = &self.observer {
            let ctx = CommitContext {
                session_id: &sess.id,
                app_id: sess.app_id.as_deref(),
                secure_input: sess.effective_secure_input(),
            };
            for (r, _) in &candidates {
                observer.on_fuzzy_shown(&ctx, &last.reading, r);
            }
        }
        let params = RetroReviewParams {
            session_id: sess.id.clone(),
            revision: sess.revision as u32,
            original_surface: last.surface.clone(),
            replace_len_utf16: last.len_utf16,
            candidates: candidates
                .iter()
                .map(|(reading, surface)| RetroReviewCandidate {
                    reading: reading.clone(),
                    surface: surface.clone(),
                })
                .collect(),
        };
        sess.retro_offer = Some(RetroOffer {
            prev_reading: last.reading,
            prev_surface: last.surface,
            left_context: last.left_context,
            len_utf16: last.len_utf16,
            candidates,
        });
        Some(params)
    }

    /// `accept_retro_review` メソッド: 直近に通知した修正候補の `index` 番目を採用する。
    /// 採用した補正後の `(読み, 表記)` を通常の確定と同じ扱いで学習に回し、置換する文字列を返す
    /// （フロントが直前の確定文字列をこの文字列で置き換える）。有効な候補が無い・範囲外なら
    /// `text` が空の結果を返し、何も変えない
    pub fn accept_retro_review(&mut self, session_id: &str, index: u32) -> AcceptRetroReviewResult {
        let mut sess = self.take_session(session_id);
        let result = self.accept_retro_inner(&mut sess, index as usize);
        self.sessions.insert(session_id.to_string(), sess);
        result
    }

    fn accept_retro_inner(&self, sess: &mut Session, index: usize) -> AcceptRetroReviewResult {
        let none = AcceptRetroReviewResult {
            replace_len_utf16: 0,
            text: String::new(),
        };
        if sess.effective_secure_input() || !self.config.retro_review {
            return none;
        }
        let Some(offer) = sess.retro_offer.take() else {
            return none;
        };
        let Some((reading, surface)) = offer.candidates.get(index).cloned() else {
            sess.retro_offer = Some(offer);
            return none;
        };
        if let Some(observer) = &self.observer {
            let ctx = CommitContext {
                session_id: &sess.id,
                app_id: sess.app_id.as_deref(),
                secure_input: sess.effective_secure_input(),
            };
            observer.on_commit(
                &ctx,
                &[CommittedSegment {
                    reading: reading.clone(),
                    surface: surface.clone(),
                    kind: SegmentKind::Japanese,
                    left_context: offer.left_context.clone(),
                    prev_word: String::new(),
                }],
            );
            observer.on_fuzzy_adopted(&ctx, &offer.prev_reading, &reading);
        }
        // 直前の語は置き換えた表記になる（続きの確定のバイグラムの文脈）
        if sess.last_word.as_deref() == Some(offer.prev_surface.as_str()) {
            sess.last_word = Some(surface.clone());
        }
        sess.recent_commits.clear();
        AcceptRetroReviewResult {
            replace_len_utf16: offer.len_utf16,
            text: surface,
        }
    }

    /// 提示された曖昧入力の補正候補が選ばれて確定されたことを observer へ通知する
    fn observe_fuzzy_adopted(&self, sess: &Session, typed: &str, corrected: &str) {
        let Some(observer) = &self.observer else {
            return;
        };
        let ctx = CommitContext {
            session_id: &sess.id,
            app_id: sess.app_id.as_deref(),
            secure_input: sess.effective_secure_input(),
        };
        observer.on_fuzzy_adopted(&ctx, typed, corrected);
    }

    /// 英語の自動判定での確定・かな戻しを observer へ通知する
    fn observe_auto_english(&self, sess: &Session, raw: &str, english: bool) {
        let Some(observer) = &self.observer else {
            return;
        };
        if raw.len() < 3 || !raw.bytes().all(|b| b.is_ascii_lowercase()) {
            return;
        }
        let ctx = CommitContext {
            session_id: &sess.id,
            app_id: sess.app_id.as_deref(),
            secure_input: sess.effective_secure_input(),
        };
        observer.on_auto_english(&ctx, raw, english);
    }

    /// 変換中の確定文節に英語候補の確定または自動昇格後の日本語選択があれば学習へ通知する
    fn notify_converting_auto_english(
        &self,
        sess: &Session,
        segments: &[Segment],
        promoted: Option<String>,
    ) {
        let mut offset = 0usize;
        let whole: String = segments.iter().map(|s| s.reading.as_str()).collect();
        let mut matched_promoted = false;
        for seg in segments {
            let seg_len = seg.reading.chars().count();
            if seg.kind == SegmentKind::Japanese {
                let raw = promoted
                    .as_deref()
                    .filter(|p| seg.surface == *p)
                    .map(str::to_string)
                    .or_else(|| {
                        (whole == sess.raw_map.reading)
                            .then(|| sess.raw_map.raw_for(offset, &seg.reading))
                            .flatten()
                    });
                if let Some(raw) = raw
                    && raw.len() >= 3
                    && raw.bytes().all(|b| b.is_ascii_lowercase())
                    && seg.surface == raw
                    && (seg.candidates.is_some() || promoted.as_deref() == Some(raw.as_str()))
                {
                    if promoted.as_deref() == Some(raw.as_str()) {
                        matched_promoted = true;
                    }
                    self.observe_auto_english(sess, &raw, true);
                }
            }
            offset += seg_len;
        }
        if let Some(promoted) = promoted
            && !matched_promoted
        {
            self.observe_auto_english(sess, &promoted, false);
        }
    }

    /// 変換を経て確定した文節を observer（学習など）へ通知する
    fn notify_commit(&self, sess: &mut Session, committed: &[Segment]) {
        // secure input 中の確定語は、直前の語としても学習としても残さない
        let secure = sess.effective_secure_input();
        if secure {
            sess.last_word = None;
            sess.next_words.clear();
        }
        // 次語予測の文脈: 最後の文節が日本語ならその表記（observer が無くても追う）
        let mut prev = sess.last_word.take().unwrap_or_default();
        let mut with_prev: Vec<String> = Vec::with_capacity(committed.len());
        for seg in committed {
            with_prev.push(if secure { String::new() } else { prev.clone() });
            prev = match seg.kind {
                SegmentKind::Japanese => seg.surface.clone(),
                _ => String::new(),
            };
        }
        sess.last_word = (!prev.is_empty() && !secure).then_some(prev);
        self.record_recent_commits(sess, committed);
        let Some(observer) = &self.observer else {
            return;
        };
        let mut left = sess.left_context.clone();
        let mut segments = Vec::with_capacity(committed.len());
        for (seg, prev_word) in committed.iter().zip(with_prev) {
            // 曖昧入力の補正候補を選んだ文節は、補正後の読みで学習する
            let chosen = seg
                .candidates
                .as_ref()
                .and_then(|set| set.items.iter().find(|c| c.surface == seg.surface));
            if let Some(c) = chosen
                && c.sources == [CandidateSource::Fuzzy]
                && let Some(corrected) = &c.reading
                && seg.kind == SegmentKind::Japanese
            {
                self.observe_fuzzy_adopted(sess, &seg.reading, corrected);
            }
            let reading = chosen
                .and_then(|c| c.reading.clone())
                .unwrap_or_else(|| seg.reading.clone());
            segments.push(CommittedSegment {
                reading,
                surface: seg.surface.clone(),
                kind: seg.kind,
                left_context: tail_chars(&left, LEFT_CONTEXT_CHARS),
                prev_word,
            });
            left.push_str(&seg.surface);
        }
        let ctx = CommitContext {
            session_id: &sess.id,
            app_id: sess.app_id.as_deref(),
            secure_input: sess.effective_secure_input(),
        };
        observer.on_commit(&ctx, &segments);
    }

    /// 注目文節の現在の表記の学習を忘れさせ、候補一覧を作り直す
    fn delete_learning(&self, sess: &mut Session) {
        let Some(observer) = self.observer.clone() else {
            return;
        };
        let auto_mode = self.converting_auto_english(sess);
        let Session {
            state,
            id,
            app_id,
            secure_input,
            left_context,
            raw_map,
            ..
        } = sess;
        let State::Converting(conv) = state else {
            return;
        };
        let f = conv.focus;
        if conv.segments[f].kind != SegmentKind::Japanese {
            return;
        }
        let ctx = CommitContext {
            session_id: id,
            app_id: app_id.as_deref(),
            secure_input: *secure_input,
        };
        let (reading, surface) = (
            conv.segments[f].reading.clone(),
            conv.segments[f].surface.clone(),
        );
        if observer.on_forget(&ctx, &reading, &surface) {
            conv.segments[f].candidates = None;
            self.ensure_candidates(left_context, raw_map, conv, f, auto_mode);
        }
    }

    /// `Tab`: Composing 中に学習キャッシュ・ユーザー辞書の前方一致（`ConversionBackend::predict`）
    /// から予測変換を行う。見つかれば Converting へ入り候補ウィンドウを開く
    /// （Mozc の `PredictAndConvert` と同じ考え方）。見つからなければ何もしない（Composing のまま）
    fn predict(&self, sess: &mut Session) {
        if !self.config.predict_enabled {
            return;
        }
        if !matches!(sess.state, State::Composing) {
            return;
        }
        sess.composer.flush_pending();
        let pieces = sess.composer.pieces();
        if pieces.is_empty() || pieces.iter().any(|p| p.kind != PieceKind::Japanese) {
            return;
        }
        let prefix: String = pieces.iter().map(|p| p.text.as_str()).collect();
        if prefix.chars().count() < self.config.predict_min_chars {
            return;
        }
        let left = tail_chars(&sess.left_context, LEFT_CONTEXT_CHARS);
        let ctx = CommitContext {
            session_id: &sess.id,
            app_id: sess.app_id.as_deref(),
            secure_input: sess.effective_secure_input(),
        };
        let backend_candidates = self.backend.predict(&ctx, &prefix, &left, CANDIDATE_LIMIT);
        if backend_candidates.is_empty() {
            return;
        }
        let mut items: Vec<Candidate> = Vec::new();
        for c in &backend_candidates {
            push_candidate(&mut items, &c.surface, &c.sources);
        }
        let surface = items[0].surface.clone();
        sess.composer.clear();
        sess.state = State::Converting(Conv {
            segments: vec![Segment {
                reading: prefix,
                surface,
                kind: SegmentKind::Japanese,
                candidates: Some(CandidateSet { items, selected: 0 }),
                chunk_id: 0,
                original: None,
            }],
            focus: 0,
            visible: true,
            range_anchor: None,
            sentence_alternatives: None,
        });
    }

    /// Composer の打鍵列から、読みの各部分を作ったローマ字の対応を作る（`flush_pending` 済みの前提）。
    /// 打鍵列を新しい Composer に打ち直し、1 打鍵ごとに増えた文字へ「その打鍵までに確定した打鍵」を
    /// 割り当てる。打鍵が記録されない Literal（数字・大文字・Shift 後の英字）は自身を元の打鍵とする。
    /// 打ち直した結果が元の入力と合わない（かな直接入力・フリック入力など）なら空の対応にする
    fn build_raw_map(&self, composer: &Composer) -> RawMap {
        let reading = composer.text();
        let strokes = composer.strokes();
        let mut replay = Composer::new(self.table.clone(), self.config.shift_letter);
        // 打ち直しの文字ごとのグループ: (文字数, 元の打鍵)
        let mut replayed: Vec<(usize, String)> = Vec::new();
        let (mut emitted, mut used) = (0, 0);
        let mut note = |replay: &Composer, upto: usize, used: &mut usize, emitted: &mut usize| {
            let n = replay.len();
            if n > *emitted {
                let raw: String = strokes[*used..upto].iter().map(|s| s.ch).collect();
                replayed.push((n - *emitted, raw));
                *used = upto;
                *emitted = n;
            }
        };
        for (i, stroke) in strokes.iter().enumerate() {
            replay.insert_char(stroke.ch);
            let upto = i + 1 - replay.pending().chars().count();
            note(&replay, upto, &mut used, &mut emitted);
        }
        replay.flush_pending();
        note(&replay, strokes.len(), &mut used, &mut emitted);

        // 元の入力との照合: 打ち直した文字列は、元の入力から Literal の文字を（打鍵が無いものとして）
        // 取り除いたものでなければならない
        let target: Vec<char> = replay.text().chars().collect();
        let kinds: Vec<PieceKind> = composer
            .pieces()
            .iter()
            .flat_map(|p| std::iter::repeat_n(p.kind, p.text.chars().count()))
            .collect();
        let original: Vec<char> = reading.chars().collect();
        let mut positions: Vec<usize> = Vec::new(); // 打ち直しの k 文字目 → 元の入力での位置
        for (j, c) in original.iter().enumerate() {
            if positions.len() < target.len() && target[positions.len()] == *c {
                positions.push(j);
            } else if kinds[j] != PieceKind::Literal {
                return RawMap::default();
            }
        }
        if positions.len() != target.len() {
            return RawMap::default();
        }
        // 元の入力を順にたどってグループを作る（打ち直しのグループの内側に取り除いた文字が
        // 挟まっていれば対応が取れない）
        let mut groups: Vec<(usize, String)> = Vec::new();
        let (mut j, mut k) = (0, 0);
        let mut it = replayed.iter();
        while j < original.len() {
            if k < positions.len() && positions[k] == j {
                let Some((count, raw)) = it.next() else {
                    return RawMap::default();
                };
                let span = positions[k + count - 1] - positions[k] + 1;
                if span != *count {
                    return RawMap::default();
                }
                groups.push((span, raw.clone()));
                j += span;
                k += count;
            } else {
                groups.push((1, original[j].to_string()));
                j += 1;
            }
        }
        RawMap { reading, groups }
    }

    /// 段階 3 入力中プレビューの英語表示から 1 文節のひらがな（元の読み）へ戻す
    fn revert_composing_english_to_hiragana(&self, sess: &mut Session) {
        sess.composer.flush_pending();
        sess.composer.end_literal_run();
        sess.raw_map = self.build_raw_map(&sess.composer);
        sess.origins.clear();
        sess.live_conversion = None;
        sess.auto_english_promoted = None;
        let reading = sess.composer.text();
        if reading.is_empty() {
            sess.composer.clear();
            sess.state = State::Direct;
            return;
        }
        sess.state = State::Converting(Conv {
            segments: vec![Segment::plain(&reading, SegmentKind::Japanese, 0)],
            focus: 0,
            visible: false,
            range_anchor: None,
            sentence_alternatives: None,
        });
    }

    fn start_converting(&self, sess: &mut Session, how: Start) {
        self.backend.cancel_pending();
        sess.composer.flush_pending();
        sess.composer.end_literal_run();
        let pieces = sess.composer.pieces();
        if pieces.is_empty() {
            sess.composer.clear();
            sess.state = State::Direct;
            return;
        }
        sess.raw_map = self.build_raw_map(&sess.composer);
        sess.origins.clear();
        sess.auto_english_promoted = None;
        // Space 変換は常に新しく変換する（古いライブ変換結果を持ち越さない。G-44）
        sess.live_conversion = None;
        if how == Start::Convert
            && let Some(conv) = self.start_converting_english(sess, false)
        {
            if conv.segments.len() == 1
                && sess
                    .raw_map
                    .raw_for(0, &conv.segments[0].reading)
                    .as_deref()
                    == Some(conv.segments[0].surface.as_str())
            {
                sess.auto_english_promoted = Some(conv.segments[0].surface.clone());
            }
            sess.state = State::Converting(conv);
            return;
        }
        if how == Start::Convert
            && self.config.fuzzy_input
            && let Some(conv) = self.start_converting_fuzzy_auto(sess)
        {
            sess.state = State::Converting(conv);
            return;
        }
        if how == Start::Convert
            && self.config.fuzzy_input
            && let Some(conv) = self.start_converting_fuzzy(sess)
        {
            sess.state = State::Converting(conv);
            return;
        }
        // 英語らしさは弱いが綴りの「もしかして」がある（`helo` → `hello`）。かなの補正を優先し、その後に試す
        if how == Start::Convert
            && let Some(conv) = self.start_converting_english(sess, true)
        {
            sess.state = State::Converting(conv);
            return;
        }
        if how == Start::Convert
            && self.config.initial_view == InitialView::Sentence
            && pieces.len() == 1
            && pieces[0].kind == PieceKind::Japanese
            && let Some(conv) = self.start_converting_sentence_n_best(sess, &pieces[0].text)
        {
            if sess.raw_map.raw_for(0, &pieces[0].text).as_deref()
                == Some(conv.segments[0].surface.as_str())
            {
                sess.auto_english_promoted = Some(conv.segments[0].surface.clone());
            } else {
                // メガ文節も他の文節と同じく非同期のLLM完了差し替えの対象にする（G-32 系の統合）。
                // 予算超過で最初は辞書寄りの表示になっていても、遅延結果が届き次第 replace_origins
                // で差し替えられる（英語が先頭に昇格済みの場合は上書きしない）
                sess.origins.push(Origin {
                    start: 0,
                    count: conv.segments.len(),
                    reading: pieces[0].text.clone(),
                    left: tail_chars(&sess.left_context, LEFT_CONTEXT_CHARS),
                });
            }
            sess.state = State::Converting(conv);
            return;
        }
        // 段階 2 以上: ローマ字として読める単一の英単語も、確信度が High なら 1 回目の Space で
        // 先頭（index 0）を ASCII にする（そのまま Enter で確定できる）
        let eff_mode = self.converting_auto_english(sess);
        if how == Start::Convert
            && eff_mode >= AutoEnglishMode::Standard
            && pieces.len() == 1
            && pieces[0].kind == PieceKind::Japanese
            && let Some(raw) = sess.raw_map.raw_for(0, &pieces[0].text)
            && self.backend.english_level(&raw, &pieces[0].text) == nagi_english::Level::High
        {
            let mut conv = Conv {
                segments: vec![Segment {
                    reading: pieces[0].text.clone(),
                    surface: raw.clone(),
                    kind: SegmentKind::Japanese,
                    candidates: None,
                    chunk_id: 0,
                    original: None,
                }],
                focus: 0,
                visible: false,
                range_anchor: None,
                sentence_alternatives: None,
            };
            self.ensure_candidates(&sess.left_context, &sess.raw_map, &mut conv, 0, eff_mode);
            sess.auto_english_promoted = Some(raw);
            sess.state = State::Converting(conv);
            return;
        }
        let mut segments: Vec<Segment> = Vec::new();
        let mut context = sess.left_context.clone();
        // 入力全体の読みの中での、いまの塊の先頭の位置（文字数。打ったローマ字の対応を引くため）
        let mut offset = 0usize;
        for piece in merge_math_pieces(pieces) {
            let piece_len = piece.text.chars().count();
            match (piece.kind, how) {
                (PieceKind::Japanese, Start::Convert) => {
                    let left_tail = tail_chars(&context, LEFT_CONTEXT_CHARS);
                    let (converted, valid) = self.convert_piece(&piece.text, &left_tail);
                    let start = segments.len();
                    let count = converted.len();
                    if valid {
                        sess.origins.push(Origin {
                            start,
                            count,
                            reading: piece.text.clone(),
                            left: left_tail,
                        });
                    }
                    for mut seg in converted {
                        context.push_str(&seg.surface);
                        seg.chunk_id = segments.len() as u32;
                        segments.push(seg);
                    }
                }
                (PieceKind::Japanese, Start::Katakana) => {
                    let surface = to_katakana(&piece.text);
                    context.push_str(&surface);
                    segments.push(Segment {
                        reading: piece.text,
                        surface,
                        kind: SegmentKind::Japanese,
                        candidates: None,
                        chunk_id: segments.len() as u32,
                        original: None,
                    });
                }
                (PieceKind::Japanese, Start::HankakuKana) => {
                    let surface = to_halfwidth_katakana(&to_katakana(&piece.text));
                    context.push_str(&surface);
                    segments.push(Segment {
                        reading: piece.text,
                        surface,
                        kind: SegmentKind::Japanese,
                        candidates: None,
                        chunk_id: segments.len() as u32,
                        original: None,
                    });
                }
                (kind, Start::ZenkakuAlnum | Start::HankakuAlnum) => {
                    // 打ったローマ字（Literal は入力そのもの）を全角・半角にする。最初は小文字
                    // （続けて押すと変換中の `set_focus_form` が 大文字 → 先頭大文字 と進める）。
                    // ローマ字との対応が取れない塊（かなの直接入力など）は、読みのまま
                    let raw = match kind {
                        PieceKind::Literal => Some(piece.text.clone()),
                        PieceKind::Japanese => sess.raw_map.raw_for(offset, &piece.text),
                    };
                    let surface = raw
                        .map(|raw| alnum_cycle(&raw, how == Start::ZenkakuAlnum, None))
                        .unwrap_or_else(|| piece.text.clone());
                    context.push_str(&surface);
                    segments.push(Segment {
                        reading: piece.text.clone(),
                        surface,
                        kind: match kind {
                            PieceKind::Japanese => SegmentKind::Japanese,
                            PieceKind::Literal => SegmentKind::Literal,
                        },
                        candidates: None,
                        chunk_id: segments.len() as u32,
                        original: None,
                    });
                }
                (PieceKind::Japanese, Start::Hiragana) | (PieceKind::Literal, _) => {
                    context.push_str(&piece.text);
                    let kind = match piece.kind {
                        PieceKind::Japanese => SegmentKind::Japanese,
                        PieceKind::Literal => SegmentKind::Literal,
                    };
                    let id = segments.len() as u32;
                    segments.push(Segment::plain(&piece.text, kind, id));
                }
            }
            offset += piece_len;
        }
        let mut conv = Conv {
            segments,
            focus: 0,
            visible: false,
            range_anchor: None,
            sentence_alternatives: None,
        };
        // Literal だけの入力（`1+2`・`abc`・`(`）の Space 変換は、1 回目から候補ウィンドウを開く。
        // 表記のほかに候補（電卓・記号の装飾・全角/半角など）が無ければ従来どおり開かない
        if how == Start::Convert
            && conv.segments.len() == 1
            && conv.segments[0].kind == SegmentKind::Literal
        {
            let mode = self.converting_auto_english(sess);
            self.ensure_candidates(&sess.left_context, &sess.raw_map, &mut conv, 0, mode);
            if conv.segments[0]
                .candidates
                .as_ref()
                .is_some_and(|set| set.items.len() > 1)
            {
                conv.visible = true;
            } else {
                conv.segments[0].candidates = None;
            }
        }
        sess.state = State::Converting(conv);
    }

    /// 英語の自動判定: ローマ字にならなかった英字が混ざる入力（`typescript` → `tyぺscりpt`
    /// のように、日本語の文字と素通しの英字が交互に並ぶ）の全体が英語らしい（中程度以上）ときだけ、
    /// 入力全体を 1 つの文節にして候補ウィンドウを開く。段階 2 以上かつ High なら ASCII を先頭に置く。
    /// 判定が弱ければ `None`（通常の変換）。`spelling_only` なら逆に、判定が弱く綴りの「もしかして」が
    /// あるときだけ開く
    fn start_converting_english(&self, sess: &Session, spelling_only: bool) -> Option<Conv> {
        let mode = self.converting_auto_english(sess);
        if mode == AutoEnglishMode::Off {
            return None;
        }
        let reading = sess.composer.leftover_reading()?;
        let raw = sess.raw_map.raw_for(0, &reading)?;
        let level = self.backend.english_level(&raw, &reading);
        let strong = level >= nagi_english::Level::Mid;
        if strong == spelling_only
            || (spelling_only && self.english_spellings_for(sess, &raw, &reading).is_empty())
        {
            return None;
        }
        let mut conv = Conv {
            segments: vec![Segment {
                reading: reading.clone(),
                surface: reading,
                kind: SegmentKind::Japanese,
                candidates: None,
                chunk_id: 0,
                original: None,
            }],
            focus: 0,
            visible: true,
            range_anchor: None,
            sentence_alternatives: None,
        };
        self.ensure_candidates(&sess.left_context, &sess.raw_map, &mut conv, 0, mode);
        Some(conv)
    }

    /// 英語の綴りの「もしかして」（`typscript` → `typescript`）: 入力全体が 1 文節のときだけ出す（文節に
    /// 割れた一部の打鍵列では意味が無い）。自動判定が切られていれば出さない
    fn english_spellings_for(&self, sess: &Session, raw: &str, reading: &str) -> Vec<String> {
        self.english_spellings(self.effective_auto_english(sess), raw, reading)
    }

    fn english_spellings(&self, mode: AutoEnglishMode, raw: &str, reading: &str) -> Vec<String> {
        if mode == AutoEnglishMode::Off {
            return Vec::new();
        }
        self.backend
            .english_spellings(raw, reading, ENGLISH_SPELLINGS_MAX)
    }

    /// 曖昧入力: ローマ字の取りこぼしが混ざる入力（`kamji` の m など）で、補正の候補があれば、
    /// 入力全体を 1 つの文節（表記は打った通りの読み）にして候補ウィンドウを開く。文節に割れると
    /// 補正は読み全体に対して働かないため。補正の候補が無ければ `None`（通常の変換に任せる）。
    /// 打った通りの読みが先頭の候補なので、そのまま確定すれば打った通りになる（自動置換はしない）
    fn start_converting_fuzzy(&self, sess: &Session) -> Option<Conv> {
        let left = tail_chars(&sess.left_context, LEFT_CONTEXT_CHARS);
        let (reading, fuzzy) = match sess.composer.leftover_reading() {
            Some(reading) => {
                let typing = TypingSnapshot::of(sess, &reading);
                let fuzzy = self.backend.fuzzy_candidates(
                    &reading,
                    &typing.hint(),
                    &left,
                    COMPOSING_CANDIDATES_LIMIT,
                );
                (reading, fuzzy)
            }
            // 上段の上フリックの数字誤爆（`5おうきょう`）: 復元した読みの変換が「もしかして」になる
            None => {
                let recovered = flick_recovered(sess)?;
                (
                    sess.composer.text(),
                    self.flick_digit_fuzzy_items(&recovered, &left),
                )
            }
        };
        if fuzzy.is_empty() {
            return None;
        }
        let mut conv = Conv {
            segments: vec![Segment {
                reading: reading.clone(),
                surface: reading,
                kind: SegmentKind::Japanese,
                candidates: None,
                chunk_id: 0,
                original: None,
            }],
            focus: 0,
            visible: true,
            range_anchor: None,
            sentence_alternatives: None,
        };
        let auto_mode = self.converting_auto_english(sess);
        self.ensure_candidates(&sess.left_context, &sess.raw_map, &mut conv, 0, auto_mode);
        // 文節の候補（打鍵列なしの推定）の補正候補を、実際の打鍵列・座標で求めたものに差し替える
        if let Some(set) = conv.segments[0].candidates.as_mut() {
            let fuzzy_only = |c: &Candidate| c.sources == [CandidateSource::Fuzzy];
            let selected_surface = set.items[set.selected].surface.clone();
            set.items.retain(|c| !fuzzy_only(c));
            for c in &fuzzy {
                push_candidate_with(&mut set.items, &c.surface, &c.sources, c.reading.as_deref());
            }
            set.selected = set
                .items
                .iter()
                .position(|c| c.surface == selected_surface)
                .unwrap_or(0);
        }
        Some(conv)
    }

    /// 曖昧入力の自動採用（`input.fuzzy.auto_apply`）: 入力全体が 1 つの日本語の読みで、バックエンドが
    /// 「入力そのままより明らかに尤もらしい補正」を返したとき、その補正を第 1 候補（表示される表記）に
    /// して候補ウィンドウを開く。入力全体を 1 文節にする（補正は読み全体に対して働くため）。
    /// 候補一覧には、通常の候補と元の読み（ひらがな・カタカナ）が残るので、選び直して元に戻せる。
    /// 確信が足りなければ `None`（通常の変換）
    fn start_converting_fuzzy_auto(&self, sess: &Session) -> Option<Conv> {
        let reading = match sess.composer.leftover_reading() {
            Some(r) => r,
            None => {
                let pieces = sess.composer.pieces();
                match pieces.as_slice() {
                    [p] if p.kind == PieceKind::Japanese => p.text.clone(),
                    _ => return None,
                }
            }
        };
        let left = tail_chars(&sess.left_context, LEFT_CONTEXT_CHARS);
        let typing = TypingSnapshot::of(sess, &reading);
        let auto = self
            .backend
            .fuzzy_auto_apply(&reading, &typing.hint(), &left)?;
        let mut conv = Conv {
            segments: vec![Segment {
                reading: reading.clone(),
                surface: reading,
                kind: SegmentKind::Japanese,
                candidates: None,
                chunk_id: 0,
                original: None,
            }],
            focus: 0,
            visible: true,
            range_anchor: None,
            sentence_alternatives: None,
        };
        let auto_mode = self.converting_auto_english(sess);
        self.ensure_candidates(&sess.left_context, &sess.raw_map, &mut conv, 0, auto_mode);
        let set = conv.segments[0].candidates.as_mut()?;
        // 補正を先頭に置く。同じ表記が通常の候補にあれば（出所は補正で上書きされる）統合する
        set.items.retain(|c| c.surface != auto.surface);
        set.items.insert(
            0,
            Candidate {
                surface: auto.surface.clone(),
                sources: vec![CandidateSource::Fuzzy],
                reading: auto.reading.clone(),
            },
        );
        set.selected = 0;
        conv.segments[0].surface = auto.surface;
        Some(conv)
    }

    /// `initial_view = sentence` かつ入力全体が1つの日本語 Piece のときに、文全体のN-bestを
    /// 候補ウィンドウに載せた単一の「メガ文節」を作る。候補が2件未満（多様性が無い）なら
    /// `None` を返し、呼び出し側は通常の（1-best・文節ごとの）変換にフォールバックする
    fn start_converting_sentence_n_best(&self, sess: &Session, reading: &str) -> Option<Conv> {
        let context = tail_chars(&sess.left_context, LEFT_CONTEXT_CHARS);
        let beam_width = self.config.beam_width.max(2);
        let candidates = self
            .backend
            .sentence_candidates(reading, &context, beam_width);
        let mut alternatives: Vec<Vec<Segment>> = Vec::new();
        let mut items: Vec<Candidate> = Vec::new();
        for bs in candidates {
            let joined_reading: String = bs.segments.iter().map(|s| s.reading.as_str()).collect();
            if joined_reading != reading {
                continue;
            }
            // 文節ごとに異なりうる出所（辞書のk-best・実LLMのビームサーチなど）の和集合を併記する
            let mut sources: Vec<CandidateSource> = Vec::new();
            for seg in &bs.segments {
                for s in &seg.sources {
                    if !sources.contains(s) {
                        sources.push(*s);
                    }
                }
            }
            if sources.is_empty() {
                sources.push(CandidateSource::SystemDict);
            }
            let segments: Vec<Segment> = bs
                .segments
                .into_iter()
                .enumerate()
                .map(|(i, s)| Segment {
                    reading: s.reading,
                    surface: s.surface,
                    kind: SegmentKind::Japanese,
                    candidates: None,
                    chunk_id: i as u32,
                    original: None,
                })
                .collect();
            let surface: String = segments.iter().map(|s| s.surface.as_str()).collect();
            // 同じ表記が既にあれば、行を増やさず出所だけを既存行へ併記する
            // （`items` と `alternatives` の添字対応を保つため、どちらにも追加しない）
            if items.iter().any(|i| i.surface == surface) {
                push_candidate_with(&mut items, &surface, &sources, None);
                continue;
            }
            items.push(Candidate {
                surface,
                sources,
                reading: None,
            });
            alternatives.push(segments);
        }
        // 曖昧入力: 文全体の補正の候補（補正後の読みと表記）を末尾に足す
        if self.config.fuzzy_input {
            let typing = TypingSnapshot::of(sess, reading);
            for c in self.backend.fuzzy_candidates(
                reading,
                &typing.hint(),
                &context,
                COMPOSING_CANDIDATES_LIMIT,
            ) {
                if items.iter().any(|i| i.surface == c.surface) {
                    continue;
                }
                items.push(Candidate {
                    surface: c.surface.clone(),
                    sources: vec![CandidateSource::Fuzzy],
                    reading: c.reading.clone(),
                });
                alternatives.push(vec![Segment {
                    reading: c.reading.unwrap_or_else(|| reading.to_string()),
                    surface: c.surface,
                    kind: SegmentKind::Japanese,
                    candidates: None,
                    chunk_id: 0,
                    original: None,
                }]);
            }
        }
        if alternatives.len() < 2 {
            return None;
        }
        // 読み全体に対する文節候補（学習・ユーザー辞書・システム辞書の同音異義語・かな・Rewriter）を
        // 末尾に足す。短い単語で N-best が似た表記ばかりでも、辞書の候補から選べるようにする。
        // 1 件目（N-best の先頭）は変えない。同じ表記は出所を併記してまとめる。
        // 選ぶと読み全体が 1 文節としてその表記になる（文節編集は N-best の候補と同じく可能）
        for c in self
            .backend
            .segment_candidates(reading, &context, CANDIDATE_LIMIT)
        {
            // 曖昧入力の補正は上で読み全体用に求めている（ここでは打鍵列が無いので重複させない）
            if c.sources == [CandidateSource::Fuzzy] {
                continue;
            }
            let exists = items.iter().any(|i| i.surface == c.surface);
            // 末尾の「形式の変換」の枠は残す
            if !exists && items.len() >= CANDIDATE_LIMIT - FORM_CANDIDATES_MAX {
                continue;
            }
            push_candidate_with(&mut items, &c.surface, &c.sources, None);
            if !exists {
                alternatives.push(vec![Segment {
                    reading: reading.to_string(),
                    surface: c.surface,
                    kind: SegmentKind::Japanese,
                    candidates: None,
                    chunk_id: 0,
                    original: None,
                }]);
            }
        }
        // 最後に「形式の変換」（ひらがな・カタカナ・全角英数・半角英数）を末尾に足す
        let raw = sess.raw_map.raw_for(0, reading);
        let main_len = items.len();
        for (surface, source) in form_candidates(reading, raw.as_deref()) {
            let exists = items.iter().any(|i| i.surface == surface);
            push_candidate_with(&mut items, &surface, &[source], None);
            if !exists {
                alternatives.push(vec![Segment {
                    reading: reading.to_string(),
                    surface,
                    kind: SegmentKind::Japanese,
                    candidates: None,
                    chunk_id: 0,
                    original: None,
                }]);
            }
        }
        if let Some(raw) = raw.as_deref() {
            let mode = self.converting_auto_english(sess);
            self.promote_english(
                &mut items,
                Some(&mut alternatives),
                raw,
                reading,
                main_len,
                mode,
            );
        }
        let mega = Segment {
            reading: reading.to_string(),
            surface: items[0].surface.clone(),
            kind: SegmentKind::Japanese,
            candidates: Some(CandidateSet { items, selected: 0 }),
            chunk_id: 0,
            original: None,
        };
        Some(Conv {
            segments: vec![mega],
            focus: 0,
            visible: true,
            range_anchor: None,
            sentence_alternatives: Some(alternatives),
        })
    }

    fn back_to_composing(&self, sess: &mut Session) {
        let State::Converting(conv) = &sess.state else {
            return;
        };
        let pieces: Vec<Piece> = Self::expand_styled(&conv.segments)
            .iter()
            .map(|s| Piece {
                kind: match s.kind {
                    SegmentKind::Literal => PieceKind::Literal,
                    _ => PieceKind::Japanese,
                },
                text: s.reading.clone(),
            })
            .collect();
        let len = pieces.iter().map(|p| p.text.chars().count()).sum();
        sess.composer.load_pieces(&pieces, len);
        // 変換の取り消し。以前のライブ変換結果が残っていると Composing で変換表示に戻ってしまうので、
        // 必ずひらがな表示にする（G-44）
        sess.live_conversion = None;
        sess.live_suppressed = true;
        sess.auto_english_promoted = None;
        sess.state = State::Composing;
    }

    // ---- 変換中の操作 ----

    /// `idx` 番目の文節より左の文脈（Surrounding Text + 前の文節の表記）
    fn left_context_for(surrounding: &str, conv: &Conv, idx: usize) -> String {
        let mut s = surrounding.to_string();
        for seg in &conv.segments[..idx] {
            s.push_str(&seg.surface);
        }
        tail_chars(&s, LEFT_CONTEXT_CHARS)
    }

    /// 英語の自動判定: 打鍵列 `raw` が英語らしいとき、その ASCII の候補を上位へ動かす。
    /// 段階 1 は先頭の次（2 番目）、段階 2 以上かつ High なら先頭（index 0）に置く。
    /// 日本語として引ける読みは、バックエンドが `english_level` の中で日本語を優先する。
    /// `alternatives` は `items` と添字が対応する並び（文全体 N-best の文節列）で、同じように動かす。
    /// 先頭（index 0）へ動かしたとき `true`
    fn promote_english(
        &self,
        items: &mut [Candidate],
        alternatives: Option<&mut Vec<Vec<Segment>>>,
        raw: &str,
        reading: &str,
        main_len: usize,
        mode: AutoEnglishMode,
    ) -> bool {
        if mode == AutoEnglishMode::Off {
            return false;
        }
        let level = self.backend.english_level(raw, reading);
        let Some(slot) = english_slot(level, main_len, mode) else {
            return false;
        };
        if let Some(pos) = move_candidate_forward(items, raw, slot)
            && let Some(alternatives) = alternatives
            && pos < alternatives.len()
        {
            alternatives[slot..=pos].rotate_right(1);
        }
        slot == 0
    }

    /// 文節の候補一覧を（未生成なら）作る。先頭は現在の表記。
    ///
    /// - 日本語: 辞書・LLM などの候補（入力全体が 1 文節なら、英語の綴りの「もしかして」をその後ろに）
    ///   のあと、末尾に「形式の変換」（ひらがな・カタカナ・全角英数・
    ///   半角英数）。全角英数・半角英数は、文節に対応するローマ字（`raws`）が分かるときだけ
    /// - Literal: Rewriter だけの候補（電卓・記号の装飾・日付など、全角/半角は末尾）
    ///
    /// 件数は `CANDIDATE_LIMIT` までで、末尾の「形式の変換」の枠は上限に達しても残す
    fn ensure_candidates(
        &self,
        surrounding: &str,
        raws: &RawMap,
        conv: &mut Conv,
        idx: usize,
        auto_english: AutoEnglishMode,
    ) {
        if conv.segments[idx].candidates.is_some() {
            return;
        }
        let left = Self::left_context_for(surrounding, conv, idx);
        let seg = &conv.segments[idx];
        let mut items: Vec<Candidate> = Vec::new();
        if seg.kind == SegmentKind::Japanese {
            let offset: usize = conv.segments[..idx]
                .iter()
                .map(|s| s.reading.chars().count())
                .sum();
            let whole: String = conv.segments.iter().map(|s| s.reading.as_str()).collect();
            let raw = (whole == raws.reading)
                .then(|| raws.raw_for(offset, &seg.reading))
                .flatten();
            let from_backend =
                self.backend
                    .segment_candidates(&seg.reading, &left, CANDIDATE_LIMIT);
            let katakana = to_katakana(&seg.reading);
            let current_sources = from_backend
                .iter()
                .find(|c| c.surface == seg.surface)
                .map(|c| c.sources.clone())
                .unwrap_or_else(|| {
                    if seg.surface == seg.reading || seg.surface == katakana {
                        vec![CandidateSource::Kana]
                    } else if raw.as_deref() == Some(seg.surface.as_str()) {
                        vec![CandidateSource::Rewriter]
                    } else {
                        vec![CandidateSource::SystemDict]
                    }
                });
            push_candidate(&mut items, &seg.surface, &current_sources);
            for c in &from_backend {
                push_candidate_with(&mut items, &c.surface, &c.sources, c.reading.as_deref());
            }
            let spellings = match raw.as_deref() {
                Some(raw) if conv.segments.len() == 1 => {
                    self.english_spellings(auto_english, raw, &seg.reading)
                }
                _ => Vec::new(),
            };
            items.truncate(CANDIDATE_LIMIT - FORM_CANDIDATES_MAX - spellings.len());
            for surface in &spellings {
                push_candidate(&mut items, surface, &[CandidateSource::Fuzzy]);
            }
            let main_len = items.len();
            for (surface, source) in form_candidates(&seg.reading, raw.as_deref()) {
                push_candidate(&mut items, &surface, &[source]);
            }
            if let Some(raw) = raw.as_deref()
                && self.promote_english(&mut items, None, raw, &seg.reading, main_len, auto_english)
            {
                conv.segments[idx].surface = items[0].surface.clone();
            }
        } else if seg.kind == SegmentKind::Literal {
            push_candidate(&mut items, &seg.surface, &[]);
            for c in self
                .backend
                .literal_candidates(&seg.reading, CANDIDATE_LIMIT)
            {
                push_candidate_with(&mut items, &c.surface, &c.sources, None);
            }
            items.truncate(CANDIDATE_LIMIT);
        } else {
            push_candidate(&mut items, &seg.surface, &[]);
        }
        conv.segments[idx].candidates = Some(CandidateSet { items, selected: 0 });
    }

    fn step_candidate(&self, sess: &mut Session, delta: isize) {
        let mode = self.converting_auto_english(sess);
        let State::Converting(conv) = &mut sess.state else {
            return;
        };
        let f = conv.focus;
        self.ensure_candidates(&sess.left_context, &sess.raw_map, conv, f, mode);
        conv.visible = true;
        if let Some(set) = conv.segments[f].candidates.as_mut() {
            let n = set.items.len() as isize;
            set.selected = ((set.selected as isize + delta).rem_euclid(n)) as usize;
            let surface = set.items[set.selected].surface.clone();
            conv.segments[f].surface = surface;
        }
    }

    fn move_focus(&self, sess: &mut Session, dir: Direction) {
        let State::Converting(conv) = &mut sess.state else {
            return;
        };
        conv.visible = false;
        conv.range_anchor = None;
        match dir {
            Direction::Left => conv.focus = conv.focus.saturating_sub(1),
            Direction::Right => conv.focus = (conv.focus + 1).min(conv.segments.len() - 1),
        }
    }

    /// `Action::SelectCand`（数字キー）: 候補ウィンドウ表示中のページ相対インデックス（1〜9）で選択する。
    /// `select_candidate`（public, RPC 用の絶対インデックス版）とは別物
    fn select_candidate_page_relative(&self, sess: &mut Session, n: usize, commit: &mut String) {
        let State::Converting(conv) = &mut sess.state else {
            return;
        };
        if !conv.visible {
            // 候補ウィンドウが出ていない間の数字キーは、確定して数字を入力する
            if let Some(c) = char::from_digit(n as u32, 10) {
                self.insert_char(sess, c, commit);
            }
            return;
        }
        let f = conv.focus;
        let page_size = self.config.page_size.max(1);
        if let Some(set) = conv.segments[f].candidates.as_mut() {
            let index = (set.selected / page_size) * page_size + n - 1;
            if index < set.items.len() {
                set.selected = index;
                let surface = set.items[index].surface.clone();
                conv.segments[f].surface = surface;
                conv.visible = false;
            }
        }
    }

    /// 未入力の Space / Shift+Space（`input.space_width`）。`None` はアプリへ素通し（半角スペース）。
    /// 英数・半角英数のモードは常に素通し（設定の対象外）
    fn direct_space_action(&self, sess: &Session, key: &KeyEvent) -> Option<Action> {
        let m = key.modifiers;
        if key.keysym != nagi_protocol::key::keysym::SPACE
            || m.ctrl
            || m.alt
            || m.meta
            || sess.mode.is_passthrough()
        {
            return None;
        }
        let full_by_setting = match self.config.space_width {
            SpaceWidth::Half => false,
            SpaceWidth::Full => true,
            SpaceWidth::FollowMode => sess.mode != InputMode::HankakuKatakana,
        };
        // Shift+Space は反対の幅
        let full = full_by_setting != m.shift;
        if full {
            Some(Action::CommitText("\u{3000}".to_string()))
        } else if m.shift {
            Some(Action::CommitText(" ".to_string()))
        } else {
            None
        }
    }

    /// 候補ウィンドウをページ単位で動かす（`NextPage` / `PrevPage`）。選ぶのはページの先頭。
    /// 最後のページの次は最初のページへ、最初のページの前は最後のページへ戻る。ウィンドウが出ていなければ開く
    fn page_candidates(&self, sess: &mut Session, delta: isize) {
        let mode = self.converting_auto_english(sess);
        let State::Converting(conv) = &mut sess.state else {
            return;
        };
        let f = conv.focus;
        self.ensure_candidates(&sess.left_context, &sess.raw_map, conv, f, mode);
        conv.visible = true;
        let page = self.config.page_size.max(1);
        if let Some(set) = conv.segments[f].candidates.as_mut() {
            let len = set.items.len();
            if len == 0 {
                return;
            }
            let pages = len.div_ceil(page) as isize;
            let current = (set.selected / page) as isize;
            let next = (current + delta).rem_euclid(pages) as usize;
            set.selected = (next * page).min(len - 1);
            let surface = set.items[set.selected].surface.clone();
            conv.segments[f].surface = surface;
        }
    }

    /// 注目文節（複数文節の選択中はその範囲）の表記を `key` の形にする。かな系（半角カナ）は日本語の文節だけ、
    /// 英数系は打ったローマ字が分かるときだけ（Literal はその文字そのもの）。できなければ何もしない
    fn set_focus_form(&self, sess: &mut Session, key: FormKey) {
        let mut reverted_raw: Option<String> = None;
        if let State::Converting(conv) = &mut sess.state {
            let range = Self::selection_range(conv).unwrap_or(conv.focus..conv.focus + 1);
            let Some(info) = form_range_info(conv, &sess.raw_map, &range) else {
                return;
            };
            let surface = match key {
                FormKey::HankakuKana => {
                    if !info.all_japanese {
                        return;
                    }
                    to_halfwidth_katakana(&to_katakana(&info.reading))
                }
                FormKey::ZenkakuAlnum | FormKey::HankakuAlnum => {
                    let Some(raw) = &info.raw else {
                        return;
                    };
                    alnum_cycle(raw, key == FormKey::ZenkakuAlnum, Some(&info.surface))
                }
            };
            if key == FormKey::HankakuKana
                && range.len() == 1
                && info.raw.as_deref() == Some(info.surface.as_str())
                && sess.auto_english_promoted.as_deref() == Some(info.surface.as_str())
            {
                reverted_raw = Some(info.surface.clone());
            }
            Self::apply_form_surface(conv, range, info, surface);
        }
        if let Some(raw) = reverted_raw {
            sess.auto_english_promoted = None;
            sess.english_suppressed = true;
            self.observe_auto_english(sess, &raw, false);
        }
    }

    /// `CycleForm`: ひらがな → 全角カタカナ → 半角カナ → 全角英数 → 半角英数 → ひらがな と進める
    /// （使えない形は飛ばす）。いまの表記がどの形でもなければ、ひらがなにする
    fn cycle_focus_form(&self, sess: &mut Session) {
        let mut reverted_raw: Option<String> = None;
        if let State::Converting(conv) = &mut sess.state {
            let range = Self::selection_range(conv).unwrap_or(conv.focus..conv.focus + 1);
            let Some(info) = form_range_info(conv, &sess.raw_map, &range) else {
                return;
            };
            let mut forms: Vec<(Vec<String>, String)> = Vec::new();
            if info.all_japanese {
                let kata = to_katakana(&info.reading);
                forms.push((vec![info.reading.clone()], info.reading.clone()));
                forms.push((vec![kata.clone()], kata.clone()));
                let half = to_halfwidth_katakana(&kata);
                forms.push((vec![half.clone()], half));
            }
            if let Some(raw) = &info.raw {
                forms.push((alnum_variants(raw, true), to_fullwidth_alnum(raw)));
                forms.push((alnum_variants(raw, false), raw.clone()));
            }
            let current = forms
                .iter()
                .position(|(variants, _)| variants.contains(&info.surface));
            let next = match current {
                Some(i) => (i + 1) % forms.len(),
                None => 0,
            };
            let Some((_, surface)) = forms.get(next).cloned() else {
                return;
            };
            if range.len() == 1
                && info.raw.as_deref() == Some(info.surface.as_str())
                && surface != info.surface
                && (sess.auto_english_promoted.as_deref() == Some(info.surface.as_str())
                    || surface == info.reading)
            {
                reverted_raw = Some(info.surface.clone());
            }
            Self::apply_form_surface(conv, range, info, surface);
        }
        if let Some(raw) = reverted_raw {
            sess.auto_english_promoted = None;
            sess.english_suppressed = true;
            self.observe_auto_english(sess, &raw, false);
        }
    }

    /// `range` の表記を `surface` にする。1 文節ならその場で（候補が計算済みなら選択を合わせる）、
    /// 複数文節の選択なら 1 つの文節にまとめる（選択は解除する）。候補ウィンドウは閉じる
    fn apply_form_surface(conv: &mut Conv, range: Range<usize>, info: FormRange, surface: String) {
        if range.len() == 1 {
            let f = range.start;
            if let Some(set) = conv.segments[f].candidates.as_mut() {
                match set.items.iter().position(|c| c.surface == surface) {
                    Some(pos) => set.selected = pos,
                    None => {
                        set.items.insert(
                            0,
                            Candidate {
                                surface: surface.clone(),
                                sources: vec![CandidateSource::Rewriter],
                                reading: None,
                            },
                        );
                        set.selected = 0;
                    }
                }
            }
            conv.segments[f].surface = surface;
        } else {
            let new_focus = range.start;
            let kind = if info.all_literal {
                SegmentKind::Literal
            } else {
                SegmentKind::Japanese
            };
            let new_segment = Segment {
                reading: info.reading,
                surface,
                kind,
                candidates: None,
                chunk_id: range.start as u32,
                original: None,
            };
            conv.segments.splice(range, [new_segment]);
            for (i, s) in conv.segments.iter_mut().enumerate() {
                s.chunk_id = i as u32;
            }
            conv.focus = new_focus;
            conv.range_anchor = None;
        }
        conv.visible = false;
    }

    fn set_focus_kana(&self, sess: &mut Session, katakana: bool) {
        let auto_mode = self.converting_auto_english(sess);
        let mut reverted_raw: Option<String> = None;
        if let State::Converting(conv) = &mut sess.state {
            if let Some(range) = Self::selection_range(conv) {
                self.set_range_kana(conv, range, katakana);
                return;
            }
            let f = conv.focus;
            if conv.segments[f].kind != SegmentKind::Japanese {
                return;
            }
            self.ensure_candidates(&sess.left_context, &sess.raw_map, conv, f, auto_mode);
            let reading = conv.segments[f].reading.clone();
            let target = if katakana {
                to_katakana(&reading)
            } else {
                reading.clone()
            };
            let old_surface = conv.segments[f].surface.clone();
            let offset: usize = conv.segments[..f]
                .iter()
                .map(|s| s.reading.chars().count())
                .sum();
            let whole: String = conv.segments.iter().map(|s| s.reading.as_str()).collect();
            let raw = (whole == sess.raw_map.reading)
                .then(|| sess.raw_map.raw_for(offset, &reading))
                .flatten();
            if raw.as_deref() == Some(old_surface.as_str())
                && target != old_surface
                && (sess.auto_english_promoted.as_deref() == Some(old_surface.as_str())
                    || !katakana)
            {
                reverted_raw = Some(old_surface);
            }
            if let Some(set) = conv.segments[f].candidates.as_mut()
                && let Some(pos) = set.items.iter().position(|c| c.surface == target)
            {
                set.selected = pos;
            }
            conv.segments[f].surface = target;
            conv.visible = false;
        }
        if let Some(raw) = reverted_raw {
            sess.auto_english_promoted = None;
            sess.english_suppressed = true;
            self.observe_auto_english(sess, &raw, false);
        }
    }

    /// 複数文節選択中の `ToKatakana`/`ToHiragana`: 選択範囲全体の reading をまとめてかな化し、
    /// 1つの文節に置き換える（選択は解除する。混在する非日本語文節があれば何もしない）
    fn set_range_kana(&self, conv: &mut Conv, range: Range<usize>, katakana: bool) {
        if conv.segments[range.clone()]
            .iter()
            .any(|s| s.kind != SegmentKind::Japanese)
        {
            return;
        }
        let merged_reading: String = conv.segments[range.clone()]
            .iter()
            .map(|s| s.reading.as_str())
            .collect();
        let surface = if katakana {
            to_katakana(&merged_reading)
        } else {
            merged_reading.clone()
        };
        let new_focus = range.start;
        let new_segment = Segment {
            reading: merged_reading,
            surface,
            kind: SegmentKind::Japanese,
            candidates: None,
            chunk_id: range.start as u32,
            original: None,
        };
        conv.segments.splice(range, [new_segment]);
        for (i, s) in conv.segments.iter_mut().enumerate() {
            s.chunk_id = i as u32;
        }
        conv.focus = new_focus;
        conv.range_anchor = None;
        conv.visible = false;
    }

    /// `ToHankaku`: 注目文節（複数文節選択中はその範囲）の表記を半角化する
    /// （カタカナ→半角カナ、または半角化可能な英数記号→半角。`nagi_rewriter` 経由）。
    /// どちらの変換も適用できなければ何もしない
    fn set_focus_hankaku(&self, sess: &mut Session) {
        let State::Converting(conv) = &mut sess.state else {
            return;
        };
        let range = Self::selection_range(conv).unwrap_or(conv.focus..conv.focus + 1);
        let merged_surface: String = conv.segments[range.clone()]
            .iter()
            .map(|s| s.surface.as_str())
            .collect();
        let merged_reading: String = conv.segments[range.clone()]
            .iter()
            .map(|s| s.reading.as_str())
            .collect();
        let hankaku = nagi_rewriter::HankakuKatakana
            .rewrite(&merged_surface)
            .into_iter()
            .next()
            .or_else(|| {
                nagi_rewriter::HankakuAlnum
                    .rewrite(&merged_surface)
                    .into_iter()
                    .next()
            });
        let Some(surface) = hankaku else {
            return;
        };
        let new_focus = range.start;
        let kind = conv.segments[range.start].kind;
        let new_segment = Segment {
            reading: merged_reading,
            surface,
            kind,
            candidates: None,
            chunk_id: range.start as u32,
            original: None,
        };
        conv.segments.splice(range, [new_segment]);
        for (i, s) in conv.segments.iter_mut().enumerate() {
            s.chunk_id = i as u32;
        }
        conv.focus = new_focus;
        conv.range_anchor = None;
        conv.visible = false;
    }

    /// 注目文節の区切りを reading 1 文字分だけ伸縮し、その文節と後続を再変換する
    fn resize_segment(&self, sess: &mut Session, dir: Direction) {
        let State::Converting(conv) = &mut sess.state else {
            return;
        };
        let f = conv.focus;
        if conv.segments[f].kind != SegmentKind::Japanese {
            return;
        }
        // focus を含む、Japanese セグメントの連続範囲 a..=b
        let mut a = f;
        while a > 0 && conv.segments[a - 1].kind == SegmentKind::Japanese {
            a -= 1;
        }
        let mut b = f;
        while b + 1 < conv.segments.len() && conv.segments[b + 1].kind == SegmentKind::Japanese {
            b += 1;
        }
        let run: Vec<char> = conv.segments[a..=b]
            .iter()
            .flat_map(|s| s.reading.chars())
            .collect();
        let head_len: usize = conv.segments[a..f]
            .iter()
            .map(|s| s.reading.chars().count())
            .sum();
        let cur_len = conv.segments[f].reading.chars().count();
        let new_len = match dir {
            Direction::Right => cur_len + 1,
            Direction::Left if cur_len > 1 => cur_len - 1,
            Direction::Left => return,
        };
        if head_len + new_len > run.len() {
            return;
        }
        let focus_reading: String = run[head_len..head_len + new_len].iter().collect();
        let tail: String = run[head_len + new_len..].iter().collect();

        let left = Self::left_context_for(&sess.left_context, conv, f);
        let focus_surface = self
            .backend
            .segment_candidates(&focus_reading, &left, 1)
            .into_iter()
            .next()
            .map(|c| c.surface)
            .unwrap_or_else(|| focus_reading.clone());
        let mut replacement = vec![Segment {
            reading: focus_reading,
            surface: focus_surface.clone(),
            kind: SegmentKind::Japanese,
            candidates: None,
            chunk_id: f as u32,
            original: None,
        }];
        if !tail.is_empty() {
            let tail_left = tail_chars(&format!("{left}{focus_surface}"), LEFT_CONTEXT_CHARS);
            let converted = self.backend.convert_sentence(&tail, &tail_left);
            let valid = !converted.is_empty()
                && converted
                    .iter()
                    .map(|s| s.reading.as_str())
                    .collect::<String>()
                    == tail;
            if valid {
                for bs in converted {
                    replacement.push(Segment {
                        reading: bs.reading,
                        surface: bs.surface,
                        kind: SegmentKind::Japanese,
                        candidates: None,
                        chunk_id: 0,
                        original: None,
                    });
                }
            } else {
                replacement.push(Segment::plain(&tail, SegmentKind::Japanese, 0));
            }
        }
        conv.segments.splice(f..=b, replacement);
        for (i, s) in conv.segments.iter_mut().enumerate() {
            s.chunk_id = i as u32;
        }
        conv.visible = false;
    }

    // ---- 表示の組み立て ----

    fn build_preedit(&self, sess: &Session) -> Preedit {
        match &sess.state {
            State::Direct => Preedit::default(),
            State::Composing => {
                if let Some((raw, japanese)) = self.composing_auto_english(sess) {
                    let offset = japanese.chars().count();
                    let mut seg = Segment::plain(&japanese, SegmentKind::Japanese, 0);
                    seg.surface = raw;
                    return Preedit {
                        segments: vec![seg],
                        cursor: CursorPos { segment: 0, offset },
                        pending: String::new(),
                        revision: sess.revision,
                        ..Default::default()
                    };
                }
                let pieces = sess.composer.pieces();
                let live = Self::live_view(sess, &pieces);
                let segments: Vec<Segment> = match live {
                    Some(mut v) => {
                        v.fixed.extend(v.tail);
                        v.fixed
                    }
                    None => pieces
                        .iter()
                        .enumerate()
                        .map(|(i, p)| {
                            let kind = match p.kind {
                                PieceKind::Japanese => SegmentKind::Japanese,
                                PieceKind::Literal => SegmentKind::Literal,
                            };
                            let mut seg = Segment::plain(&p.text, kind, i as u32);
                            // カタカナ・半角カナのモードでは、入力中からそのカナで見せる
                            if kind == SegmentKind::Japanese
                                && let Some(surface) = kana_mode_surface(sess.mode, &p.text)
                            {
                                seg.surface = surface;
                            }
                            seg
                        })
                        .collect(),
                };
                let mut remaining = sess.composer.cursor();
                let mut cursor = CursorPos::default();
                for (i, s) in segments.iter().enumerate() {
                    let len = s.reading.chars().count();
                    if remaining <= len {
                        cursor = CursorPos {
                            segment: i,
                            offset: remaining,
                        };
                        break;
                    }
                    remaining -= len;
                }
                Preedit {
                    segments,
                    cursor,
                    pending: sess.composer.pending().to_string(),
                    revision: sess.revision,
                    ..Default::default()
                }
            }
            State::Converting(conv) => Preedit {
                segments: conv.segments.clone(),
                focus: Some(conv.focus),
                selection: Self::selection_range(conv),
                revision: sess.revision,
                ..Default::default()
            },
        }
    }

    fn build_candidates(&self, sess: &Session) -> CandidatesView {
        let page_size = self.config.page_size as u32;
        // 確定直後（Direct）の次語候補
        if matches!(sess.state, State::Direct) && !sess.next_words.is_empty() {
            return CandidatesView {
                items: sess
                    .next_words
                    .iter()
                    .map(|c| CandidateView {
                        surface: c.surface.clone(),
                        sources: c.sources.clone(),
                        covers: None,
                        reading: None,
                    })
                    .collect(),
                selected: 0,
                page_size,
                visible: true,
                unselected: None,
            };
        }
        if let State::Converting(conv) = &sess.state
            && conv.visible
            && let Some(set) = &conv.segments[conv.focus].candidates
        {
            return CandidatesView {
                items: set
                    .items
                    .iter()
                    .map(|c| CandidateView {
                        surface: c.surface.clone(),
                        sources: c.sources.clone(),
                        covers: None,
                        reading: c.reading.clone(),
                    })
                    .collect(),
                selected: set.selected as u32,
                page_size,
                visible: true,
                unselected: None,
            };
        }
        // 入力中（変換前）の候補。現在の入力と対応しているものだけを出す
        if let Some((reading, cc)) = self.visible_suggest(sess) {
            let total = reading.chars().count();
            return CandidatesView {
                items: cc
                    .items
                    .iter()
                    .map(|i| CandidateView {
                        surface: i.surface.clone(),
                        sources: i.sources.clone(),
                        covers: (i.covers < total).then_some(i.covers as u32),
                        reading: i.reading.clone(),
                    })
                    .collect(),
                selected: sess.suggest_selected.unwrap_or(0) as u32,
                page_size,
                visible: true,
                // 未選択のあいだは強調する行を出さない（↓ / Tab で初めて先頭が選ばれる）
                unselected: sess.suggest_selected.is_none().then_some(true),
            };
        }
        CandidatesView {
            page_size,
            ..Default::default()
        }
    }

    /// 表示中のサジェスト（入力中の候補）: 現在の入力と対応している候補一覧と、その読み
    fn visible_suggest<'a>(&self, sess: &'a Session) -> Option<(String, &'a ComposingCands)> {
        let reading = self.candidate_reading(sess)?;
        let cc = sess
            .composing_cands
            .as_ref()
            .filter(|c| c.reading == reading)?;
        Some((reading, cc))
    }

    /// 確定直後の次語候補を更新する。Direct 以外（入力が始まった）・確定を伴わない操作・
    /// secure input・学習停止中では消す。確定があったときだけ、直前の語から作り直す
    fn refresh_next_words(&self, sess: &mut Session, consumed: bool, committed: bool) {
        if !matches!(sess.state, State::Direct) || !(committed || consumed) {
            sess.next_words.clear();
            sess.keep_next_words = false;
            return;
        }
        if !committed {
            // 確定のない消費のうち、モード切替だけは候補をそのまま保つ（それ以外は消す）
            if !std::mem::take(&mut sess.keep_next_words) {
                sess.next_words.clear();
            }
            return;
        }
        sess.keep_next_words = false;
        sess.next_words.clear();
        if !self.config.next_word_enabled || sess.effective_secure_input() {
            return;
        }
        let Some(prev) = sess.last_word.clone() else {
            return;
        };
        let ctx = CommitContext {
            session_id: &sess.id,
            app_id: sess.app_id.as_deref(),
            secure_input: sess.effective_secure_input(),
        };
        let limit = self.config.next_word_count.clamp(1, 10);
        let left = if sess.left_context.ends_with(&prev) {
            sess.left_context.clone()
        } else {
            let mut s = sess.left_context.clone();
            s.push_str(&prev);
            tail_chars(&s, LEFT_CONTEXT_CHARS)
        };
        sess.next_words = self
            .backend
            .predict_next_with_context(&ctx, &prev, &left, limit);
        sess.next_words.truncate(limit);
    }

    /// 曖昧入力の補正候補（出所が `Fuzzy` だけで補正後の読みを持つもの）が、いま利用者に提示されて
    /// いるものを observer へ通知する（観測の提示地点。入力中の候補・候補ウィンドウのどちらも
    /// ここを通る）。同じ入力エピソードの中では `(打った読み, 補正後の読み)` ごとに 1 回だけ。
    /// 入力が終わった（Direct）ら記録を空にする
    fn observe_fuzzy_shown(&self, sess: &mut Session, view: &CandidatesView) {
        if matches!(sess.state, State::Direct) {
            sess.fuzzy_shown.clear();
            return;
        }
        let Some(observer) = &self.observer else {
            return;
        };
        if !view.visible {
            return;
        }
        // 候補ウィンドウ（変換中）は注目文節の読みが打った読み。入力中の候補は、候補ごとの
        // 置き換え範囲（`covers`）の先頭部分が打った読み
        let typed_whole = match &sess.state {
            State::Converting(conv) => Some(conv.segments[conv.focus].reading.clone()),
            _ => self.candidate_reading(sess),
        };
        let Some(typed_whole) = typed_whole else {
            return;
        };
        let mut fresh: Vec<(String, String)> = Vec::new();
        for item in &view.items {
            if item.sources != [CandidateSource::Fuzzy] {
                continue;
            }
            let Some(corrected) = &item.reading else {
                continue;
            };
            let typed: String = match item.covers {
                Some(n) => typed_whole.chars().take(n as usize).collect(),
                None => typed_whole.clone(),
            };
            let pair = (typed, corrected.clone());
            if !sess.fuzzy_shown.contains(&pair) && !fresh.contains(&pair) {
                fresh.push(pair);
            }
        }
        let ctx = CommitContext {
            session_id: &sess.id,
            app_id: sess.app_id.as_deref(),
            secure_input: sess.effective_secure_input(),
        };
        for (typed, corrected) in &fresh {
            observer.on_fuzzy_shown(&ctx, typed, corrected);
        }
        sess.fuzzy_shown.extend(fresh);
    }

    /// 前回返した状態との差分を `ProcessKeyResult` にまとめる
    fn finish(&self, sess: &mut Session, consumed: bool, commit: String) -> ProcessKeyResult {
        // 記録を経ない確定（ひらがなのまま等）・モード切替は、直前の確定との隣接を崩す
        let recorded = std::mem::take(&mut sess.retro_fresh);
        if (!commit.is_empty() && !recorded) || sess.mode != sess.sent.mode {
            Self::discard_recent_commits(sess);
        }
        self.refresh_next_words(sess, consumed, !commit.is_empty());
        if matches!(sess.state, State::Direct) {
            sess.passthrough_run = false;
        }
        // Composing を抜けたら、入力中の候補は持ち越さない（同じ読みを入れ直したときに古い候補を
        // 出さない。作り直しはサーバーが入力のたびに予約する）
        if !matches!(sess.state, State::Composing) {
            sess.composing_cands = None;
            sess.glide = None;
        }
        // サジェストの選択は、表示中で範囲内のときだけ保つ
        if let Some(i) = sess.suggest_selected
            && self
                .visible_suggest(sess)
                .is_none_or(|(_, cc)| i >= cc.items.len())
        {
            sess.suggest_selected = None;
        }
        let preedit = self.build_preedit(sess).to_view();
        let candidates = self.build_candidates(sess);
        self.observe_fuzzy_shown(sess, &candidates);
        let mut result = ProcessKeyResult {
            consumed,
            commit: (!commit.is_empty()).then_some(commit),
            delete_before: sess.pending_delete_before.take(),
            reconvert_selection: std::mem::take(&mut sess.pending_reconvert).then_some(true),
            ..Default::default()
        };
        let mut changed = result.commit.is_some()
            || result.delete_before.is_some()
            || result.reconvert_selection.is_some();
        if preedit != sess.sent.preedit {
            sess.sent.preedit = preedit.clone();
            result.preedit = Some(preedit);
            changed = true;
        }
        if candidates != sess.sent.candidates {
            sess.sent.candidates = candidates.clone();
            result.candidates = Some(candidates);
            changed = true;
        }
        if sess.mode != sess.sent.mode {
            let wire_changed = self.wire_mode(sess.mode) != self.wire_mode(sess.sent.mode);
            sess.sent.mode = sess.mode;
            if wire_changed {
                result.mode = Some(self.wire_mode(sess.mode));
                changed = true;
            }
        }
        if changed {
            sess.revision += 1;
        }
        result.revision = sess.revision as u32;
        result
    }
}

/// カタカナ・半角カナの入力モードで、読み（ひらがな）をそのモードの表記にする。ひらがなのモード・
/// 英数系のモードでは `None`（読みのまま）
fn kana_mode_surface(mode: InputMode, reading: &str) -> Option<String> {
    match mode {
        InputMode::Katakana => Some(to_katakana(reading)),
        InputMode::HankakuKatakana => Some(to_halfwidth_katakana(&to_katakana(reading))),
        _ => None,
    }
}

/// 表記を切り替えるキー（F8 / F9 / F10）が目指す形
#[derive(Clone, Copy, PartialEq, Eq)]
enum FormKey {
    HankakuKana,
    ZenkakuAlnum,
    HankakuAlnum,
}

/// 表記を切り替える対象の範囲（注目文節、または選択した複数文節）の情報
struct FormRange {
    /// 読みの連結（Literal は入力した文字そのもの）
    reading: String,
    /// 現在の表記の連結
    surface: String,
    /// 打ったローマ字（Literal はその文字そのもの）。対応が取れなければ `None`
    raw: Option<String>,
    all_japanese: bool,
    all_literal: bool,
}

/// `range` の文節の読み・表記・打ったローマ字をまとめる。Fixed / Styled の文節を含むなら `None`
fn form_range_info(conv: &Conv, raws: &RawMap, range: &Range<usize>) -> Option<FormRange> {
    let whole: String = conv.segments.iter().map(|s| s.reading.as_str()).collect();
    let mut offset: usize = conv.segments[..range.start]
        .iter()
        .map(|s| s.reading.chars().count())
        .sum();
    let (mut reading, mut surface) = (String::new(), String::new());
    let mut raw = Some(String::new());
    let (mut all_japanese, mut all_literal) = (true, true);
    for seg in &conv.segments[range.clone()] {
        let seg_raw = match seg.kind {
            SegmentKind::Literal => {
                all_japanese = false;
                Some(seg.reading.clone())
            }
            SegmentKind::Japanese => {
                all_literal = false;
                (whole == raws.reading)
                    .then(|| raws.raw_for(offset, &seg.reading))
                    .flatten()
            }
            _ => return None,
        };
        raw = match (raw, seg_raw) {
            (Some(mut acc), Some(r)) => {
                acc.push_str(&r);
                Some(acc)
            }
            _ => None,
        };
        reading.push_str(&seg.reading);
        surface.push_str(&seg.surface);
        offset += seg.reading.chars().count();
    }
    Some(FormRange {
        reading,
        surface,
        raw,
        all_japanese,
        all_literal,
    })
}

/// 英字の表記の候補（小文字 → 大文字 → 先頭だけ大文字。重複は 1 つにする）を、全角または半角で
fn alnum_variants(raw: &str, wide: bool) -> Vec<String> {
    let lower = raw.to_ascii_lowercase();
    let upper = raw.to_ascii_uppercase();
    let mut chars = lower.chars();
    let capital: String = match chars.next() {
        Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
        None => String::new(),
    };
    let mut out: Vec<String> = Vec::new();
    for v in [lower, upper, capital] {
        let v = if wide { to_fullwidth_alnum(&v) } else { v };
        if !out.contains(&v) {
            out.push(v);
        }
    }
    out
}

/// F9 / F10（`wide` = 全角）の次の表記。`current`（いまの表記）が同じ幅の形のどれかなら次の形
/// （小文字 → 大文字 → 先頭大文字 → 小文字）、反対の幅の形なら同じ大文字小文字の形を `wide` の幅で、
/// どれでもなければ（かな・漢字・`None`）小文字
fn alnum_cycle(raw: &str, wide: bool, current: Option<&str>) -> String {
    let same = alnum_variants(raw, wide);
    let other = alnum_variants(raw, !wide);
    match current {
        Some(cur) => {
            if let Some(i) = same.iter().position(|v| v == cur) {
                same[(i + 1) % same.len()].clone()
            } else if let Some(i) = other.iter().position(|v| v == cur) {
                same[i.min(same.len() - 1)].clone()
            } else {
                same[0].clone()
            }
        }
        None => same[0].clone(),
    }
}

/// 英語の候補の表記か（ASCII だけで英字を含み、末尾が空白でない）。`input.auto_space_alpha` の判定
fn is_english_surface(surface: &str) -> bool {
    surface.is_ascii()
        && surface.bytes().any(|b| b.is_ascii_alphabetic())
        && !surface.ends_with(char::is_whitespace)
}

/// 自動スペースを消す句読点（文の区切りの記号）
fn is_sentence_punct(c: char) -> bool {
    matches!(
        c,
        '、' | '。' | '，' | '．' | '！' | '？' | ',' | '.' | '!' | '?'
    )
}

/// 数式の記号として扱う全角文字（ローマ字表で `(` `)` `+` などが変わったもの）
fn is_math_symbol(c: char) -> bool {
    matches!(
        c,
        '（' | '）' | '＋' | '－' | '＊' | '／' | '＝' | '×' | '÷'
    )
}

/// `(1+2)*3` のように、Literal と数式記号だけの Japanese Piece（`（` `）` など）が隣接し、
/// Literal に数字を含む連なりを 1 つの Literal Piece にまとめる。括弧が日本語扱いで
/// 文節が割れ、電卓候補が出ないのを防ぐ（H-49）。数字を含まない連なり（`(` 単体など）は従来どおり
fn merge_math_pieces(pieces: Vec<Piece>) -> Vec<Piece> {
    let joinable = |p: &Piece| match p.kind {
        PieceKind::Literal => true,
        PieceKind::Japanese => p.text.chars().all(is_math_symbol),
    };
    let mut out: Vec<Piece> = Vec::with_capacity(pieces.len());
    let mut i = 0;
    while i < pieces.len() {
        if !joinable(&pieces[i]) {
            out.push(pieces[i].clone());
            i += 1;
            continue;
        }
        let mut j = i;
        while j < pieces.len() && joinable(&pieces[j]) {
            j += 1;
        }
        let run = &pieces[i..j];
        let has_digit = run
            .iter()
            .any(|p| p.kind == PieceKind::Literal && p.text.chars().any(|c| c.is_numeric()));
        if has_digit && run.len() > 1 {
            out.push(Piece {
                kind: PieceKind::Literal,
                text: run.iter().map(|p| p.text.as_str()).collect(),
            });
        } else {
            out.extend(run.iter().cloned());
        }
        i = j;
    }
    out
}
