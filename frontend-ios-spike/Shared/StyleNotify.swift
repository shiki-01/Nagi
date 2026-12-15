import Foundation

/// コアからの通知（`notify`）のうち、スタイル変換（`style_pending` / `style_done` / `style_error`）の表示制御を作る純粋ロジック。UIKit 非依存。
enum StyleNotify {
    /// キーボード上でエラーメッセージを表示し続ける秒数
    static let displayDuration: TimeInterval = 5
    /// 進行中バナーの安全側タイムアウト秒数（通常は `style_done` で即消去する）
    static let pendingDisplayDuration: TimeInterval = 60

    enum BannerAction: Equatable {
        case showPending(String)
        case clearPending
        case showError(String)
    }

    /// `notify` 通知からバナーの更新内容を取り出す。対象外なら nil
    static func bannerAction(from params: NotifyParams) -> BannerAction? {
        switch params.code {
        case "style_pending":
            let trimmed = params.message.trimmingCharacters(in: .whitespacesAndNewlines)
            return .showPending(trimmed.isEmpty ? "スタイル変換中…（Esc でキャンセル）" : trimmed)
        case "style_done":
            return .clearPending
        case "style_error":
            return errorMessage(from: params).map { .showError($0) }
        default:
            return nil
        }
    }

    /// `notify` 通知から表示すべき `style_error` の文言を取り出す。対象外なら nil
    static func errorMessage(from params: NotifyParams) -> String? {
        guard params.code == "style_error" else { return nil }
        let trimmed = params.message.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return "スタイル変換に失敗しました" }
        if trimmed.hasPrefix("スタイル変換") { return trimmed }
        return "スタイル変換に失敗しました: \(trimmed)"
    }
}
