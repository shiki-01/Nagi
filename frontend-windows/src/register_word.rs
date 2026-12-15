//! 選択範囲からの単語登録（OS 非依存）。言語バーのメニュー「選択範囲を辞書に登録…」が、選択中の文字列を
//! 設定画面（`nagi-settings.exe --register-word <単語>`）へ渡し、ユーザー辞書の「単語を追加」を開く。
//! 設定画面側の検証（`core/settings-ui` の `--register-word`）と同じ条件で、ここでも渡す前に絞る。

/// 登録する単語の最大文字数（設定画面の `MAX_REGISTER_WORD_CHARS` と同じ）
pub const MAX_WORD_CHARS: usize = 64;

/// 選択された文字列から、辞書に登録する単語を取り出す。前後の空白は除く。
/// 空・長すぎる・改行などの制御文字を含むものは `None`（複数行や文章は単語ではない）
pub fn candidate_word(selected: &str) -> Option<String> {
    let word = selected.trim();
    let ok = !word.is_empty()
        && word.chars().count() <= MAX_WORD_CHARS
        && !word.chars().any(char::is_control);
    ok.then(|| word.to_owned())
}

/// `nagi-settings.exe` に渡すコマンドライン引数。Windows のコマンドライン規則
/// （`CommandLineToArgvW`）に従って引用する: 引用符の直前のバックスラッシュと引用符自体をエスケープする
pub fn arguments(word: &str) -> String {
    let mut out = String::from("--register-word \"");
    let mut backslashes = 0usize;
    for c in word.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                out.push_str(&"\\".repeat(backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                out.push_str(&"\\".repeat(backslashes));
                out.push(c);
                backslashes = 0;
            }
        }
    }
    // 閉じ引用符の直前のバックスラッシュは 2 倍にする
    out.push_str(&"\\".repeat(backslashes * 2));
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn candidate_word_trims_and_filters() {
        assert_eq!(candidate_word("  公園 ").as_deref(), Some("公園"));
        assert_eq!(candidate_word(""), None);
        assert_eq!(candidate_word("   "), None);
        assert_eq!(candidate_word("a\nb"), None);
        assert_eq!(candidate_word("a\tb"), None);
        assert!(candidate_word(&"あ".repeat(MAX_WORD_CHARS)).is_some());
        assert_eq!(candidate_word(&"あ".repeat(MAX_WORD_CHARS + 1)), None);
    }

    #[test]
    fn arguments_follow_command_line_quoting() {
        assert_eq!(arguments("公園"), "--register-word \"公園\"");
        assert_eq!(arguments("a b"), "--register-word \"a b\"");
        assert_eq!(arguments("a\"b"), "--register-word \"a\\\"b\"");
        // 末尾のバックスラッシュは閉じ引用符を守るため 2 倍
        assert_eq!(arguments("a\\"), "--register-word \"a\\\\\"");
        // 引用符の直前のバックスラッシュは 2n+1 個
        assert_eq!(arguments("a\\\"b"), "--register-word \"a\\\\\\\"b\"");
        // 途中のバックスラッシュはそのまま
        assert_eq!(arguments("a\\b"), "--register-word \"a\\b\"");
    }
}
