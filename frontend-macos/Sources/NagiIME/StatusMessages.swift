import Foundation
import NagiClient

/// スタイル変換の進行通知に応じたステータスパネル操作
public enum StyleBannerAction: Equatable {
    case show(String)
    case hide
}

/// 利用者に見せる状態の文言（OS 非依存。テスト可能）。入力内容は含めない
public enum StatusMessages {
    /// スタイル変換の進行通知（`style_pending` / `style_done`）に応じた表示操作。対象外なら nil
    public static func styleBanner(for event: EngineEvent) -> StyleBannerAction? {
        guard case .notify(let n) = event else { return nil }
        switch n.code {
        case "style_pending":
            let text = n.message.trimmingCharacters(in: .whitespacesAndNewlines)
            return .show(text.isEmpty ? "スタイル変換中…（Esc でキャンセル）" : text)
        case "style_done":
            return .hide
        default:
            return nil
        }
    }

    /// エンジンのイベントのうち、利用者に知らせるべきものの文言。nil なら知らせない
    public static func toast(for event: EngineEvent) -> String? {
        switch event {
        case .notify(let n):
            // 起動時のアップデート確認（コアの `update.auto_check`）は info でも知らせる
            if n.code == "update_available" {
                return "\(n.message)。入力メニューの「アップデートを確認…」から更新できます"
            }
            // スタイル変換の進行中（完了・キャンセル時は style_done で隠す）
            if n.code == "style_pending" {
                let text = n.message.trimmingCharacters(in: .whitespacesAndNewlines)
                return text.isEmpty ? "スタイル変換中…（Esc でキャンセル）" : text
            }
            if n.code == "style_done" {
                return nil
            }
            // スタイル変換の失敗（元の文字列はそのまま残っている）
            if n.code == "style_error" {
                return "スタイル変換に失敗しました: \(n.message)"
            }
            // ほかの info は頻繁に来うるため出さない（ログのみ）
            return n.level == .info ? nil : n.message
        case .crashed(let attempt, _):
            return attempt == 1 ? "変換エンジンが停止しました。再起動しています" : nil
        case .enteredMinimalMode(let restarts):
            return "変換エンジンが \(restarts) 回続けて停止したため、辞書のみで動作しています"
        case .launchFailed:
            return "変換エンジンを起動できません。再試行しています"
        case .restoreFailed:
            return "変換エンジンの再起動で入力中の文字列を復元できなかったため、そのまま確定しました"
        case .started, .restored, .updatePreedit, .updateCandidates, .retroReview:
            return nil
        }
    }

    /// 設定ウィンドウの「状態」に出す行
    public static func statusLines(for status: StatusResult) -> [String] {
        var lines = ["プロファイル: \(status.profile)（\(status.profile_reason)）"]
        lines.append(status.llm ? "変換: LLM + 辞書" : "変換: 辞書のみ")
        lines.append(status.learning ? "学習: 有効（\(status.learned_entries) 件）" : "学習: 無効")
        lines.append("ユーザー辞書: \(status.user_dict_entries) 語")
        if status.config_error {
            lines.append("設定ファイルの読み込みに失敗しました（以前の設定で動作中）")
        }
        return lines
    }

    /// 任意のデータ（英語の語彙・カタカナ語の原語）の導入状況。未導入なら入れ方を案内する（OS 非依存）
    public static func dataLines(hasEnglish: Bool, hasLoanword: Bool) -> [String] {
        var lines: [String] = []
        if !hasEnglish {
            lines.append("英語の語彙: 未導入（英語の自動判定が弱くなります。入力メニューの「辞書とモデルをダウンロード…」で入れられます）")
        }
        if !hasLoanword {
            lines.append("カタカナ語の原語データ: 未導入（原語の候補が出ません。入力メニューの「辞書とモデルをダウンロード…」で入れられます）")
        }
        return lines
    }

    /// ユーザー辞書の取り込み結果（件数とスキップの理由）。入力内容は含めない
    public static func importSummary(for result: ImportUserDictResult) -> String {
        var text = "\(result.imported) 件を取り込みました"
        if result.skipped > 0 {
            let reasons = result.skipped_reasons.map { "\($0.message): \($0.count) 件" }
            text += "（スキップ \(result.skipped) 件 — " + reasons.joined(separator: "、") + "）"
        }
        return text
    }

    /// 取り込みに失敗したときの文言（コアが理由を返していればそれを添える）
    public static func importFailure(_ error: Error) -> String {
        if case NagiClientError.rpc(_, let message) = error {
            return "取り込めませんでした: \(message)"
        }
        return "取り込めませんでした"
    }

    /// 設定画面の操作（キー割当・ユーザー辞書・抑制語）に失敗したときの文言。コアが理由を返していれば添える
    public static func operationFailure(_ action: String, _ error: Error) -> String {
        if case NagiClientError.rpc(_, let message) = error {
            return "\(action)できませんでした: \(message)"
        }
        if case NagiClientError.notConnected = error {
            return "\(action)できませんでした: エンジンに接続していません"
        }
        return "\(action)できませんでした"
    }

    /// 状態を取得できなかったときの行
    public static let unavailable = "変換エンジンに接続していません"
}

/// 同じ文言を短時間に繰り返し出さないための間引き（OS 非依存。テスト可能）
public struct ToastThrottle {
    public var interval: TimeInterval
    private var lastShown: [String: Date] = [:]

    public init(interval: TimeInterval = 30) {
        self.interval = interval
    }

    /// `message` を今出してよいか。出してよければ記録する
    public mutating func shouldShow(_ message: String, now: Date = Date()) -> Bool {
        if let last = lastShown[message], now.timeIntervalSince(last) < interval { return false }
        lastShown[message] = now
        return true
    }
}
