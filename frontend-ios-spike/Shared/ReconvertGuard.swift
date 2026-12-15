import Foundation

/// 確定済みテキストの再変換（`exp.reconvert`）の対象にしてよい選択文字列かの検証（純粋関数）。
enum ReconvertGuard {
    /// 再変換できる最大の長さ（文字数）
    static let maxLength = 64

    /// 選択文字列が再変換の対象なら、そのまま返す。対象外（空・長すぎる・改行を含む・日本語でない）は nil。
    /// 前後の空白は対象外とせず、そのまま返す（置換時に選択範囲と一致させるため）
    static func eligibleText(_ selected: String?) -> String? {
        guard let text = selected, !text.isEmpty else { return nil }
        guard text.count <= maxLength else { return nil }
        guard !text.contains(where: { $0.isNewline }) else { return nil }
        guard text.contains(where: { isJapanese($0) }) else { return nil }
        return text
    }

    /// 再変換チップを出すかの判定。設定がオン・未確定文字列が空・パスワード欄でない・選択文字列が対象内のときだけその文字列を返す
    static func targetText(enabled: Bool, hasPreedit: Bool, isSecure: Bool, selected: String?) -> String? {
        guard enabled, !hasPreedit, !isSecure else { return nil }
        return eligibleText(selected)
    }

    /// ひらがな・カタカナ・漢字（CJK 統合漢字）を含むか
    private static func isJapanese(_ character: Character) -> Bool {
        character.unicodeScalars.contains { scalar in
            switch scalar.value {
            case 0x3040...0x309F, 0x30A0...0x30FF, 0x3400...0x4DBF, 0x4E00...0x9FFF, 0xF900...0xFAFF, 0xFF66...0xFF9F:
                return true
            default:
                return false
            }
        }
    }
}
