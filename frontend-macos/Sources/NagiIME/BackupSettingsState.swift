import Foundation
import NagiClient

/// バックアップと移行の画面の状態（AppKit / SwiftUI 非依存）。
/// 検証・差分・書き込みはコアが行い、ここは選択・確認の段階・表示の整形だけを持つ。
public struct BackupSettingsState {
    /// 画面に並べる項目の順序
    public static let allItems: [BackupItem] = [.settings, .userDict, .suppressed, .learning]

    /// 読み込んだファイルのプレビューと、適用する項目の選択
    public struct PendingImport {
        public let fileName: String
        public let file: BackupFile
        public let preview: PreviewBackupResult
        public fileprivate(set) var selected: Set<BackupItem>
    }

    /// 書き出す項目。学習データは入力内容の履歴を含むので既定では含めない
    public private(set) var exportSelection: Set<BackupItem> = [.settings, .userDict, .suppressed]
    public private(set) var pending: PendingImport?
    public private(set) var backups: [BackupListItem] = []
    public private(set) var backupDir: String?
    public private(set) var keep: UInt32 = 0

    public init() {}

    // MARK: 書き出し

    public func isExportSelected(_ item: BackupItem) -> Bool { exportSelection.contains(item) }

    public mutating func setExport(_ item: BackupItem, _ on: Bool) {
        if on { exportSelection.insert(item) } else { exportSelection.remove(item) }
    }

    public var exportItems: [BackupItem] { Self.allItems.filter(exportSelection.contains) }
    public var canExport: Bool { !exportSelection.isEmpty }

    /// 学習データを含めて書き出すとき、ファイルに入力した内容の履歴が入ることの注意
    public var exportWarning: String? {
        exportSelection.contains(.learning) ? "学習データには入力した内容の履歴が含まれます。ファイルの扱いにご注意ください" : nil
    }

    // MARK: 読み込み → プレビュー → 適用

    /// ファイルの中身を `BackupFile` に読む。読めなければ利用者向けの理由を返す
    public static func decode(_ data: Data) -> Result<BackupFile, BackupDecodeError> {
        do {
            return .success(try JSONDecoder().decode(BackupFile.self, from: data))
        } catch {
            return .failure(BackupDecodeError())
        }
    }

    public static func encode(_ file: BackupFile) throws -> Data {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
        return try encoder.encode(file)
    }

    /// プレビューを受け取って確認の段階へ進む。適用できる項目（含まれていて検査に通ったもの）を初期選択にする
    public mutating func beginImport(fileName: String, file: BackupFile, preview: PreviewBackupResult) {
        let ok = Set(preview.items.filter { $0.present && $0.applicable }.map(\.kind))
        pending = PendingImport(fileName: fileName, file: file, preview: preview, selected: ok)
    }

    public mutating func cancelImport() { pending = nil }

    /// 適用できる項目だけ切り替えられる
    public mutating func setApply(_ item: BackupItem, _ on: Bool) {
        guard var p = pending, isApplicable(item) else { return }
        if on { p.selected.insert(item) } else { p.selected.remove(item) }
        pending = p
    }

    public func isApplicable(_ item: BackupItem) -> Bool {
        pending?.preview.items.contains { $0.kind == item && $0.present && $0.applicable } ?? false
    }

    public func isApplySelected(_ item: BackupItem) -> Bool { pending?.selected.contains(item) ?? false }

    public var applyItems: [BackupItem] {
        guard let p = pending else { return [] }
        return Self.allItems.filter(p.selected.contains)
    }

    public var canApply: Bool { !applyItems.isEmpty }

    /// 適用の確認ダイアログの本文
    public var confirmMessage: String {
        let names = applyItems.map(Self.label).joined(separator: "・")
        return "\(names) を現在の内容に上書きします。適用の直前に現在の内容を自動でバックアップします"
    }

    /// 適用が済んだら確認の段階を閉じる
    public mutating func finishApply() { pending = nil }

    // MARK: 自動バックアップ

    public mutating func apply(list: ListBackupsResult) {
        backups = list.backups
        backupDir = list.dir
        keep = list.keep
    }

    /// 復元の対象。名前を渡さなければコアが最新を選ぶ
    public var latestBackupName: String? { backups.first?.name }

    // MARK: 表示の整形

    public static func label(_ item: BackupItem) -> String {
        switch item {
        case .settings: return "設定"
        case .userDict: return "ユーザー辞書"
        case .suppressed: return "抑制語"
        case .learning: return "学習データ"
        }
    }

    /// プレビューの 1 項目の要約（件数の内訳か、含まれない/適用できない理由）
    public static func previewLine(_ p: BackupItemPreview) -> String {
        let name = label(p.kind)
        if !p.present { return "\(name): ファイルに含まれていません" }
        if !p.errors.isEmpty {
            let first = p.errors[0]
            return "\(name): 適用できません（\(first.line) 行目: \(first.message)）"
        }
        if !p.applicable { return "\(name): 適用できません" }
        if p.kind == .settings {
            return "\(name): 変更 \(p.changes.count) 件"
        }
        return "\(name): \(p.count) 件（現在 \(p.current) 件・追加 \(p.added)・変更 \(p.changed)・同じ \(p.same)・削除 \(p.removed)）"
    }

    /// 設定項目の差分の 1 行
    public static func diffLine(_ d: BackupSettingDiff) -> String {
        "\(d.label): \(d.before ?? "（既定）") → \(d.after ?? "（既定）")"
    }

    public static func appliedSummary(_ r: ApplyBackupResult) -> String {
        let parts = r.applied.map { "\(label($0.kind)) \($0.count) 件" }
        let body = parts.isEmpty ? "適用した項目はありません" : parts.joined(separator: "、") + " を適用しました"
        return body + "（適用前の内容は \(r.auto_backup) に保存）"
    }

    /// 自動バックアップ 1 件の表示行
    public static func listLine(_ b: BackupListItem) -> String {
        let kinds = b.kinds.map(label).joined(separator: "・")
        return "\(b.created_at)  \(kinds)（\(formatSize(b.size))・v\(b.app_version)）"
    }

    public static func formatSize(_ bytes: UInt32) -> String {
        if bytes < 1024 { return "\(bytes) B" }
        if bytes < 1024 * 1024 { return "\(bytes / 1024) KB" }
        return String(format: "%.1f MB", Double(bytes) / 1_048_576)
    }
}

public struct BackupDecodeError: Error, Equatable {
    public var message: String { "バックアップファイルとして読めませんでした" }
}
