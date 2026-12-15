import Foundation

/// 手動のアップデート確認の結果（入力メニューと設定画面で共通。純粋ロジック）
public enum UpdateCheckStatus: Equatable {
    case idle
    case checking
    /// 最新版（現在のバージョン）
    case upToDate(current: String)
    /// 新しい版がある（更新の確認ダイアログは別に出る）
    case available(version: String, current: String)
    /// 取得に失敗した（理由は利用者向けの文言）
    case failed(String)

    /// 利用者に見せる 1 行。idle は nil
    public var message: String? {
        switch self {
        case .idle: return nil
        case .checking: return "確認しています…"
        case .upToDate(let current): return "最新版です（\(current)）"
        case .available(let version, let current): return "Nagi \(version) があります（現在 \(current)）"
        case .failed(let reason): return reason
        }
    }

    public var isChecking: Bool { self == .checking }
    public var isFailure: Bool {
        if case .failed = self { return true }
        return false
    }
}
