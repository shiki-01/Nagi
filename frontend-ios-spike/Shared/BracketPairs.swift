import Foundation

/// 括弧の自動閉じ（`autoCloseBrackets`）の対応表（純粋関数）。
enum BracketPairs {
    private static let pairs: [String: String] = [
        "「": "」", "『": "』", "（": "）", "【": "】", "(": ")",
    ]

    /// `text` が開き括弧 1 文字なら、対応する閉じ括弧
    static func closing(for text: String) -> String? { pairs[text] }

    /// 自動閉じ（`enabled == true` かつ未確定文字列が空）の対象なら、挿入する文字列（開き + 閉じ）とカーソル移動量（-1）を返す
    static func insertion(for text: String, enabled: Bool, hasPreedit: Bool) -> (text: String, cursorOffset: Int)? {
        guard enabled, !hasPreedit, let close = closing(for: text) else { return nil }
        return (text + close, -1)
    }
}
