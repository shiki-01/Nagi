import Foundation
import NagiClient

/// ユーザー辞書画面の状態（AppKit / SwiftUI 非依存）。形式・重複・上限の判定はコアが行い、
/// ここでは一覧の保持と、送信前の入力の整形・検査だけを行う。
public struct UserDictSettingsState {
    /// スニペットの品詞名（コアの `pos_options` と同じ）
    public static let snippetPos = "スニペット"
    public static let defaultPos = "名詞"
    public static let pageSize: UInt32 = 100

    /// 追加・編集フォームの入力
    public struct Draft: Equatable {
        public var reading = ""
        public var surface = ""
        public var pos = UserDictSettingsState.defaultPos
        public var comment = ""

        public init() {}

        public init(item: UserDictListItem) {
            reading = item.reading
            surface = item.surface
            pos = item.pos
            comment = item.comment
        }

        /// 送信前の検査。問題があれば理由を返す（スニペットの単語は改行を含められる）
        public func validate() -> String? {
            let r = reading.trimmingCharacters(in: .whitespacesAndNewlines)
            if r.isEmpty { return "読みを入力してください" }
            if surface.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                return "単語を入力してください"
            }
            if reading.contains(where: \.isNewline) || reading.contains("\t") { return "読みに改行・タブは使えません" }
            if surface.contains("\t") { return "単語にタブは使えません" }
            if comment.contains(where: \.isNewline) || comment.contains("\t") {
                return "コメントに改行・タブは使えません"
            }
            return nil
        }

        /// プロトコルの登録内容。空の品詞・コメントは省略する（品詞はコアが `名詞` にする）
        public func makeEntry() -> UserDictEntry {
            let p = pos.trimmingCharacters(in: .whitespaces)
            let c = comment.trimmingCharacters(in: .whitespaces)
            return UserDictEntry(
                reading: reading.trimmingCharacters(in: .whitespacesAndNewlines), surface: surface,
                pos: p.isEmpty ? nil : p, comment: c.isEmpty ? nil : c)
        }
    }

    public var query: String = ""
    public var sort: UserDictSort = .registered
    public var descending = false
    public private(set) var items: [UserDictListItem] = []
    /// 登録語の総数
    public private(set) var total: UInt32 = 0
    /// 検索に一致した件数
    public private(set) var matched: UInt32 = 0
    public private(set) var maxEntries: UInt32 = 0
    public private(set) var posOptions: [String] = []
    public private(set) var offset: UInt32 = 0
    /// 選択中の行（`rowID`）
    public var selection: Set<String> = []

    public init() {}

    public mutating func apply(_ result: ListUserDictResult) {
        items = result.items
        total = result.total
        matched = result.matched
        maxEntries = result.max_entries
        posOptions = result.pos_options
        offset = result.offset
        let live = Set(items.map(Self.rowID))
        selection = selection.intersection(live)
    }

    /// 一覧の要求（`query` の空白は除く）
    public func listParams() -> ListUserDictParams {
        let q = query.trimmingCharacters(in: .whitespaces)
        return ListUserDictParams(
            query: q.isEmpty ? nil : q, sort: sort, descending: descending, offset: offset,
            limit: Self.pageSize)
    }

    /// 検索語・並べ替えを変えたら先頭へ戻る
    public mutating func resetPaging() {
        offset = 0
    }

    public var hasPrevious: Bool { offset > 0 }
    public var hasNext: Bool { offset + UInt32(items.count) < matched }

    public mutating func nextPage() {
        if hasNext { offset += Self.pageSize }
    }

    public mutating func previousPage() {
        offset = offset >= Self.pageSize ? offset - Self.pageSize : 0
    }

    /// 行の識別子（同じ読み・単語が複数ファイルにあり得るのでファイル名を含める）
    public static func rowID(_ item: UserDictListItem) -> String {
        [item.file, item.reading, item.surface].joined(separator: "\u{1F}")
    }

    /// 編集・削除の対象（ファイルまで指定して、別ファイルの同じ語を巻き込まない）
    public static func key(for item: UserDictListItem) -> UserDictKey {
        UserDictKey(reading: item.reading, surface: item.surface, file: item.file)
    }

    public var selectedKeys: [UserDictKey] {
        items.filter { selection.contains(Self.rowID($0)) }.map(Self.key(for:))
    }

    public static func isSnippet(_ item: UserDictListItem) -> Bool {
        item.pos == snippetPos
    }

    /// 登録数の表示（例: `12 / 1000 語`。検索中は一致件数も出す）
    public var countSummary: String {
        let base = "\(total) / \(maxEntries) 語"
        let q = query.trimmingCharacters(in: .whitespaces)
        return q.isEmpty ? base : "\(matched) 件一致（\(base)）"
    }

    /// 品詞の選択肢（コアの一覧が未取得でも `名詞` と `スニペット` は選べる。編集中の語の品詞も保つ）
    public func posChoices(including current: String? = nil) -> [String] {
        var result = posOptions.isEmpty ? [Self.defaultPos, Self.snippetPos] : posOptions
        if let current, !current.isEmpty, !result.contains(current) { result.append(current) }
        return result
    }
}
