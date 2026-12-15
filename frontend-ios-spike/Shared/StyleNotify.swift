import Foundation

/// コアからの通知（`notify`）のうち、スタイル変換エラー（`style_error`）の表示文言を作る純粋ロジック。UIKit 非依存。
enum StyleNotify {
    /// キーボード上でエラーメッセージを表示し続ける秒数
    static let displayDuration: TimeInterval = 5

    /// `notify` 通知から表示すべき `style_error` の文言を取り出す。対象外なら nil
    static func errorMessage(from params: NotifyParams) -> String? {
        guard params.code == "style_error" else { return nil }
        let trimmed = params.message.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return "スタイル変換に失敗しました" }
        if trimmed.hasPrefix("スタイル変換") { return trimmed }
        return "スタイル変換に失敗しました: \(trimmed)"
    }
}
