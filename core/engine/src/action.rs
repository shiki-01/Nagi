//! キー入力から得られるアクション（Action enum）

use nagi_protocol::view::InputMode;
use std::fmt;

/// 移動方向
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// 左
    Left,
    /// 右
    Right,
}

/// キー入力のアクション
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// 文字を挿入
    Insert(char),
    /// 複数の Unicode スカラーから成るテキストを挿入（絵文字の ZWJ 列や、配列が生成した合成文字）
    InsertText(String),
    /// 変換開始（Space）
    StartConvert,
    /// 予測変換（Tab。Composing 中のみ有効。学習キャッシュ・ユーザー辞書の前方一致）
    Predict,
    /// 次の候補へ（Space / Down / Ctrl+n）
    NextCand,
    /// 前の候補へ（Shift+Space / Up / Ctrl+p）
    PrevCand,
    /// 特定の候補を選択（1-based インデックス）
    SelectCand(usize),
    /// 確定（Enter）
    Commit,
    /// 変換中は先頭から注目文節（複数文節の選択中は選択範囲の末尾）までを確定し、残りは変換中の
    /// まま続ける。入力中は `Commit` と同じ。既定のキー割当は無く、キーマップで明示的に割り当てる
    CommitFocused,
    /// 取消（Escape）
    Cancel,
    /// バックスペース
    Backspace,
    /// 削除（Delete）
    DeleteForward,
    /// カーソル移動
    MoveCursor(Direction),
    /// カーソルをホームへ（Home / Ctrl+a）
    MoveCursorHome,
    /// カーソルを末尾へ（End / Ctrl+e）
    MoveCursorEnd,
    /// フォーカス（注目文節）を移動
    MoveFocus(Direction),
    /// 文節の区切りを伸縮（Shift+Left/Right）
    ResizeSegment(Direction),
    /// 複数文節を選択（Ctrl+Shift+Left/Right）
    ExtendSelection(Direction),
    /// 注目文節の学習を削除（Ctrl+Delete。誤学習の削除）
    DeleteLearning,
    /// カタカナに変換（Ctrl+K / F7）
    ToKatakana,
    /// ひらがなに変換（F6）
    ToHiragana,
    /// 半角化（カタカナ→半角カナ、または半角化可能な英数記号→半角。`nagi_rewriter` 経由）。
    /// 既定のキー割当は無く、キーマップ（`[keymap.converting]`）で明示的に割り当てる
    ToHankaku,
    /// 半角カナに変換（F8。入力中は全体、変換中は注目文節。同じキーを続けても半角カナのまま）
    ToHankakuKana,
    /// 全角英数に変換（F9。打ったローマ字を全角にする。続けて押すと 小文字 → 大文字 → 先頭大文字）
    ToZenkakuAlnum,
    /// 半角英数に変換（F10。打ったローマ字をそのまま半角で。続けて押すと 小文字 → 大文字 → 先頭大文字）
    ToHankakuAlnum,
    /// 表記を順に切り替える（無変換キー。ひらがな → 全角カタカナ → 半角カナ → 全角英数 → 半角英数 → ひらがな）
    CycleForm,
    /// 候補の次のページへ（PageDown。ページの先頭の候補を選ぶ。末尾の次は先頭へ戻る）
    NextPage,
    /// 候補の前のページへ（PageUp。ページの先頭の候補を選ぶ。先頭の前は末尾へ戻る）
    PrevPage,
    /// ライブ変換のオン/オフを切り替える（実行中のエンジンの間だけ有効。設定ファイルは書き換えない。
    /// 設定（`conversion.live_conversion`）や環境プロファイルがオフのときは、オンにはならない）
    ToggleLive,
    /// 手動シークレットモードのオン/オフ（実行中のエンジンのセッションだけ。secure input とは独立）。
    /// オンの間は、確定を学習に記録せず、学習・次語予測・遡及再評価も secure input と同じく止める
    ToggleSecret,
    /// 複数文節を選択中なら、その範囲を 1 つの読みとして再変換して候補を開く（選択が無ければ `NextCand` と同じ）
    ConvertSelection,
    /// 文字列をそのまま確定する（全角スペースなど。変換中・入力中の内容は先に確定する）。内部用で、
    /// キーマップでは割り当てられない
    CommitText(String),
    /// 入力モードを設定
    SetMode(InputMode),
    /// 入力モードをトグル
    ToggleMode,
    /// 確定して キーを素通し（Ctrl/Alt/Meta 付き文字キー）
    CommitAndPassThrough,
    /// 直前の確定を取り消し、確定前の状態に戻す（Ctrl+Backspace。確定直後のみ有効）
    UndoCommit,
    /// 選択中の確定済みテキストの再変換をフロントに要求する（未入力のみ。ひらがなモードでのかなキー・変換キー）
    Reconvert,
    /// 入力中のサジェストの次の候補を選ぶ（Composing でサジェスト表示中の ↓ / Tab。末尾の次は先頭へ戻る）
    SuggestNext,
    /// 入力中のサジェストの前の候補を選ぶ（Composing でサジェスト表示中の ↑。先頭の前は未選択）
    SuggestPrev,
    /// スタイル変換（範囲 × LLM。設計書 §4.12）を、`[[style.actions]]` の `id` で指定して実行する。
    /// 設定の書式は `StyleAction(formalize)`（`StyleAction:formalize` も受け付ける）
    StyleAction(String),
    /// キーを消費するだけで何もしない
    NoOp,
}

impl fmt::Display for Action {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Action::Insert(ch) => write!(f, "Insert({:?})", ch),
            Action::InsertText(t) => write!(f, "InsertText({:?})", t),
            Action::StartConvert => write!(f, "StartConvert"),
            Action::Predict => write!(f, "Predict"),
            Action::NextCand => write!(f, "NextCand"),
            Action::PrevCand => write!(f, "PrevCand"),
            Action::SelectCand(n) => write!(f, "SelectCand({})", n),
            Action::Commit => write!(f, "Commit"),
            Action::CommitFocused => write!(f, "CommitFocused"),
            Action::Cancel => write!(f, "Cancel"),
            Action::Backspace => write!(f, "Backspace"),
            Action::DeleteForward => write!(f, "DeleteForward"),
            Action::MoveCursor(Direction::Left) => write!(f, "MoveCursor(Left)"),
            Action::MoveCursor(Direction::Right) => write!(f, "MoveCursor(Right)"),
            Action::MoveCursorHome => write!(f, "MoveCursorHome"),
            Action::MoveCursorEnd => write!(f, "MoveCursorEnd"),
            Action::MoveFocus(Direction::Left) => write!(f, "MoveFocus(Left)"),
            Action::MoveFocus(Direction::Right) => write!(f, "MoveFocus(Right)"),
            Action::ResizeSegment(Direction::Left) => write!(f, "ResizeSegment(Left)"),
            Action::ResizeSegment(Direction::Right) => write!(f, "ResizeSegment(Right)"),
            Action::ExtendSelection(Direction::Left) => write!(f, "ExtendSelection(Left)"),
            Action::ExtendSelection(Direction::Right) => write!(f, "ExtendSelection(Right)"),
            Action::DeleteLearning => write!(f, "DeleteLearning"),
            Action::ToKatakana => write!(f, "ToKatakana"),
            Action::ToHiragana => write!(f, "ToHiragana"),
            Action::ToHankaku => write!(f, "ToHankaku"),
            Action::ToHankakuKana => write!(f, "ToHankakuKana"),
            Action::ToZenkakuAlnum => write!(f, "ToZenkakuAlnum"),
            Action::ToHankakuAlnum => write!(f, "ToHankakuAlnum"),
            Action::CycleForm => write!(f, "CycleForm"),
            Action::NextPage => write!(f, "NextPage"),
            Action::PrevPage => write!(f, "PrevPage"),
            Action::ToggleLive => write!(f, "ToggleLive"),
            Action::ToggleSecret => write!(f, "ToggleSecret"),
            Action::ConvertSelection => write!(f, "ConvertSelection"),
            Action::CommitText(t) => write!(f, "CommitText({:?})", t),
            Action::SetMode(mode) => write!(f, "SetMode({:?})", mode),
            Action::ToggleMode => write!(f, "ToggleMode"),
            Action::CommitAndPassThrough => write!(f, "CommitAndPassThrough"),
            Action::UndoCommit => write!(f, "UndoCommit"),
            Action::Reconvert => write!(f, "Reconvert"),
            Action::SuggestNext => write!(f, "SuggestNext"),
            Action::SuggestPrev => write!(f, "SuggestPrev"),
            Action::StyleAction(id) => write!(f, "StyleAction({id})"),
            Action::NoOp => write!(f, "NoOp"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_action_display() {
        assert_eq!(Action::Insert('a').to_string(), "Insert('a')");
        assert_eq!(Action::StartConvert.to_string(), "StartConvert");
        assert_eq!(Action::Commit.to_string(), "Commit");
        assert_eq!(
            Action::StyleAction("formalize".into()).to_string(),
            "StyleAction(formalize)"
        );
    }

    #[test]
    fn test_direction() {
        assert_eq!(Direction::Left, Direction::Left);
        assert_ne!(Direction::Left, Direction::Right);
    }
}
