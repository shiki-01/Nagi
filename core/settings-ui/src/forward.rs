//! 開いている設定ウィンドウへ、2 つ目の起動の開始位置（URL の断片）を渡すためのメッセージ
//! （`WM_COPYDATA` の本文）の符号化と検証（OS 非依存）。
//!
//! 受け手は同じ利用者の任意のプロセスから `WM_COPYDATA` を受け取りうるので、復号は許可する形だけを通す:
//! `update` / `update-check` / `register=<パーセントエンコードされた単語>`（単語は最大 64 文字 = 192 バイト、
//! エンコード後は最大 576 文字）。

/// `COPYDATASTRUCT::dwData` に載せる識別子（"NGSF"）
pub const COPYDATA_ID: usize = 0x4E47_5346;

/// `register=` の後ろの最大長（64 文字 × UTF-8 で最大 3 バイト × `%XX` 3 文字。余裕を見て 4 バイト）
const MAX_REGISTER_VALUE: usize = 64 * 4 * 3;

/// 断片を `WM_COPYDATA` の本文にする。許可しない形なら `None`（送らない）
pub fn encode(fragment: &str) -> Option<Vec<u8>> {
    allowed(fragment).then(|| fragment.as_bytes().to_vec())
}

/// 受け取った本文から断片を取り出す。許可しない形（不正な UTF-8・未知の断片・制御文字など）は `None`
pub fn decode(bytes: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(bytes).ok()?;
    allowed(text).then(|| text.to_owned())
}

fn allowed(fragment: &str) -> bool {
    match fragment {
        "update" | "update-check" => true,
        _ => fragment.strip_prefix("register=").is_some_and(|v| {
            !v.is_empty()
                && v.len() <= MAX_REGISTER_VALUE
                && v.bytes().all(|b| {
                    b.is_ascii_alphanumeric() || matches!(b, b'%' | b'-' | b'_' | b'.' | b'~')
                })
        }),
    }
}

/// 既存のウィンドウのページ（`?t=<token>` までの URL）に断片をつけた移動先
pub fn target_url(base: &str, fragment: &str) -> String {
    let base = base.split('#').next().unwrap_or(base);
    format!("{base}#{fragment}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_allowed_fragments() {
        for f in [
            "update",
            "update-check",
            "register=%E5%85%AC%E5%9C%92",
            "register=abc-_.~",
        ] {
            assert_eq!(decode(&encode(f).unwrap()).as_deref(), Some(f));
        }
    }

    #[test]
    fn rejects_unknown_or_unsafe_fragments() {
        for f in [
            "",
            "other",
            "register=",
            "register=a b",
            "register=a&b",
            "register=<x>",
            "register=a#b",
            "update ",
            "javascript:1",
        ] {
            assert!(encode(f).is_none(), "{f}");
            assert!(decode(f.as_bytes()).is_none(), "{f}");
        }
        assert!(decode(&[0xff, 0xfe]).is_none());
        let long = format!("register={}", "a".repeat(MAX_REGISTER_VALUE + 1));
        assert!(decode(long.as_bytes()).is_none());
        assert!(
            decode(format!("register={}", "a".repeat(MAX_REGISTER_VALUE)).as_bytes()).is_some()
        );
    }

    #[test]
    fn target_url_replaces_any_existing_fragment() {
        assert_eq!(
            target_url("http://127.0.0.1:1/?t=x", "update"),
            "http://127.0.0.1:1/?t=x#update"
        );
        assert_eq!(
            target_url("http://127.0.0.1:1/?t=x#old", "update"),
            "http://127.0.0.1:1/?t=x#update"
        );
    }
}
