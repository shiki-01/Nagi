import Foundation
import NagiClient
import XCTest

@testable import NagiIME

final class BackupSettingsStateTests: XCTestCase {
    private func file() -> BackupFile {
        BackupFile(version: 1, created_at: "2026-12-15T00:00:00", app_version: "0.1.31",
                   platform: "macos", included: ["settings"], entries: [])
    }

    private func item(_ kind: BackupItem, present: Bool = true, applicable: Bool = true,
                      errors: [BackupIssue] = [], changes: [BackupSettingDiff] = []) -> BackupItemPreview {
        BackupItemPreview(kind: kind, present: present, applicable: applicable, count: 5, current: 3,
                          added: 2, same: 1, changed: 1, removed: 0, changes: changes, errors: errors, warnings: [])
    }

    private func preview(_ items: [BackupItemPreview]) -> PreviewBackupResult {
        PreviewBackupResult(version: 1, created_at: "t", app_version: "0.1.31", platform: "macos",
                            same_platform: true, items: items, warnings: [])
    }

    func testExportDefaultsExcludeLearningAndKeepOrder() {
        var s = BackupSettingsState()
        XCTAssertEqual(s.exportItems, [.settings, .userDict, .suppressed])
        XCTAssertNil(s.exportWarning)
        s.setExport(.learning, true)
        XCTAssertEqual(s.exportItems.last, .learning)
        XCTAssertNotNil(s.exportWarning)
        for i in BackupSettingsState.allItems { s.setExport(i, false) }
        XCTAssertFalse(s.canExport)
    }

    func testDecodeRoundTripAndInvalid() throws {
        let data = try BackupSettingsState.encode(file())
        guard case .success(let f) = BackupSettingsState.decode(data) else { return XCTFail() }
        XCTAssertEqual(f.version, 1)
        XCTAssertEqual(f.platform, "macos")
        guard case .failure(let e) = BackupSettingsState.decode(Data("not json".utf8)) else { return XCTFail() }
        XCTAssertFalse(e.message.isEmpty)
    }

    func testBeginImportPreselectsApplicableOnly() {
        var s = BackupSettingsState()
        s.beginImport(fileName: "a.json", file: file(), preview: preview([
            item(.settings), item(.userDict, applicable: false), item(.suppressed, present: false), item(.learning),
        ]))
        XCTAssertEqual(s.applyItems, [.settings, .learning])
        XCTAssertTrue(s.canApply)
        s.setApply(.userDict, true)  // 適用できない項目は選べない
        XCTAssertFalse(s.isApplySelected(.userDict))
        s.setApply(.learning, false)
        XCTAssertEqual(s.applyItems, [.settings])
        XCTAssertTrue(s.confirmMessage.contains("設定"))
        XCTAssertFalse(s.confirmMessage.contains("学習データ"))
    }

    func testCancelAndFinishClearPending() {
        var s = BackupSettingsState()
        s.beginImport(fileName: "a", file: file(), preview: preview([item(.settings)]))
        s.cancelImport()
        XCTAssertNil(s.pending)
        XCTAssertFalse(s.canApply)
        s.beginImport(fileName: "a", file: file(), preview: preview([item(.settings)]))
        s.finishApply()
        XCTAssertNil(s.pending)
    }

    func testPreviewLines() {
        XCTAssertEqual(BackupSettingsState.previewLine(item(.suppressed, present: false)), "抑制語: ファイルに含まれていません")
        XCTAssertTrue(BackupSettingsState.previewLine(
            item(.userDict, applicable: false, errors: [BackupIssue(line: 3, message: "壊れた行")])).contains("3 行目"))
        XCTAssertTrue(BackupSettingsState.previewLine(item(.userDict)).contains("追加 2"))
        let diff = BackupSettingDiff(key: "k", label: "ラベル", before: nil, after: "on")
        XCTAssertEqual(BackupSettingsState.diffLine(diff), "ラベル: （既定） → on")
        XCTAssertEqual(BackupSettingsState.previewLine(item(.settings, changes: [diff])), "設定: 変更 1 件")
    }

    func testAppliedSummaryAndList() {
        let r = ApplyBackupResult(applied: [BackupApplied(kind: .settings, count: 4)], auto_backup: "x.json", warnings: [])
        XCTAssertEqual(BackupSettingsState.appliedSummary(r), "設定 4 件 を適用しました（適用前の内容は x.json に保存）")
        var s = BackupSettingsState()
        XCTAssertNil(s.latestBackupName)
        s.apply(list: ListBackupsResult(
            backups: [BackupListItem(name: "n1", created_at: "c", app_version: "1", kinds: [.settings, .learning], size: 2048)],
            dir: "/d", keep: 5))
        XCTAssertEqual(s.latestBackupName, "n1")
        XCTAssertEqual(s.keep, 5)
        XCTAssertEqual(BackupSettingsState.listLine(s.backups[0]), "c  設定・学習データ（2 KB・v1）")
        XCTAssertEqual(BackupSettingsState.formatSize(10), "10 B")
    }
}
