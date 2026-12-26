import Foundation
import NagiClient

/// 学習と抑制語の画面の状態（AppKit / SwiftUI 非依存）。学習した語・入力内容は扱わない（件数と時刻だけ）。
public struct LearningSettingsState {
    public private(set) var stats: GetLearningStatsResult?
    public private(set) var suppressed: [SuppressedItem] = []

    /// 学習済みの語の一覧（利用者が一覧を開いている間だけ保持する）
    public private(set) var learnedWords: [LearnedWordItem] = []
    public private(set) var learnedTotal = 0
    public var learnedQuery = ""

    public mutating func apply(learned result: ListLearnedWordsResult, append: Bool) {
        learnedWords = append ? learnedWords + result.items : result.items
        learnedTotal = Int(result.total)
    }

    /// 一覧を閉じたときに内容を捨てる
    public mutating func clearLearnedWords() {
        learnedWords = []
        learnedTotal = 0
    }

    /// 抑制語の追加フォームの入力
    public var newReading = ""
    public var newSurface = ""

    public init() {}

    public mutating func apply(stats: GetLearningStatsResult) {
        self.stats = stats
    }

    public mutating func apply(suppressed result: ListSuppressedResult) {
        suppressed = result.items.sorted { a, b in
            a.reading == b.reading ? a.surface < b.surface : a.reading < b.reading
        }
    }

    /// 統計の表示行（学習の有効/無効・件数・最終保存）。`locale` / `timeZone` は表示の固定用
    public func summaryLines(
        locale: Locale = Locale(identifier: "ja_JP"), timeZone: TimeZone = .current
    ) -> [String] {
        guard let s = stats else { return [] }
        var lines = [
            s.enabled ? "学習: 有効" : "学習: 無効",
            "学習した語: \(s.learned_entries) 件",
            "ユーザー辞書: \(s.user_dict_entries) 件",
            "抑制語: \(s.suppressed_entries) 件",
        ]
        if let t = s.last_saved_unix {
            let f = DateFormatter()
            f.locale = locale
            f.timeZone = timeZone
            f.dateFormat = "yyyy/MM/dd HH:mm"
            lines.append("最終保存: \(f.string(from: Date(timeIntervalSince1970: TimeInterval(t))))")
        } else {
            lines.append("最終保存: まだありません")
        }
        return lines
    }

    /// 追加フォームの検査。問題があれば理由を返す
    public func validateNew() -> String? {
        let r = newReading.trimmingCharacters(in: .whitespacesAndNewlines)
        let s = newSurface.trimmingCharacters(in: .whitespacesAndNewlines)
        if r.isEmpty { return "読みを入力してください" }
        if s.isEmpty { return "表記を入力してください" }
        if r.contains(where: \.isNewline) || s.contains(where: \.isNewline) || r.contains("\t") || s.contains("\t") {
            return "改行・タブは使えません"
        }
        if isSuppressed(reading: r, surface: s) { return "すでに抑制語に登録されています" }
        return nil
    }

    /// 追加する語（前後の空白を除く）
    public func newItem() -> SuppressedItem {
        SuppressedItem(
            reading: newReading.trimmingCharacters(in: .whitespacesAndNewlines),
            surface: newSurface.trimmingCharacters(in: .whitespacesAndNewlines))
    }

    public func isSuppressed(reading: String, surface: String) -> Bool {
        suppressed.contains { $0.reading == reading && $0.surface == surface }
    }

    public mutating func clearNewForm() {
        newReading = ""
        newSurface = ""
    }
}
