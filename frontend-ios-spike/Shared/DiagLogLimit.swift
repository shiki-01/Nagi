import Foundation

/// 診断ログの上限サイズ（設定 `diag.max_size_kb`）の対応表。純粋関数。
enum DiagLogLimit {
    static let defaultKB = 64
    static let choicesKB = [64, 256, 1024]

    /// 設定値（KB の文字列）から上限（バイト）。選択肢にない値は既定
    static func maxBytes(kbText: String) -> Int {
        let kb = Int(kbText).flatMap { choicesKB.contains($0) ? $0 : nil } ?? defaultKB
        return kb * 1024
    }

    /// 切り詰めたあとに残す量（上限の半分）
    static func keepBytes(maxBytes: Int) -> Int { maxBytes / 2 }
}
