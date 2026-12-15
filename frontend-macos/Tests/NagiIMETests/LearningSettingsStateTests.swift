import Foundation
import NagiClient
import XCTest

@testable import NagiIME

final class LearningSettingsStateTests: XCTestCase {
    func testSummaryLinesShowCountsAndSaveTime() {
        var state = LearningSettingsState()
        XCTAssertTrue(state.summaryLines().isEmpty)
        state.apply(
            stats: GetLearningStatsResult(
                enabled: true, learned_entries: 42, user_dict_entries: 5, suppressed_entries: 1,
                last_saved_unix: 0))
        let lines = state.summaryLines(
            locale: Locale(identifier: "ja_JP"), timeZone: TimeZone(secondsFromGMT: 0)!)
        XCTAssertEqual(
            lines,
            [
                "学習: 有効", "学習した語: 42 件", "ユーザー辞書: 5 件", "抑制語: 1 件",
                "最終保存: 1970/01/01 00:00",
            ])
    }

    func testSummaryWithoutSaveTimeAndDisabled() {
        var state = LearningSettingsState()
        state.apply(
            stats: GetLearningStatsResult(
                enabled: false, learned_entries: 0, user_dict_entries: 0, suppressed_entries: 0,
                last_saved_unix: nil))
        let lines = state.summaryLines()
        XCTAssertEqual(lines.first, "学習: 無効")
        XCTAssertEqual(lines.last, "最終保存: まだありません")
    }

    func testSuppressedAreSortedAndAddValidation() {
        var state = LearningSettingsState()
        state.apply(
            suppressed: ListSuppressedResult(items: [
                SuppressedItem(reading: "かんじ", surface: "感じ"),
                SuppressedItem(reading: "あい", surface: "愛"),
                SuppressedItem(reading: "あい", surface: "哀"),
            ]))
        XCTAssertEqual(state.suppressed.map(\.reading), ["あい", "あい", "かんじ"])
        XCTAssertNotNil(state.validateNew())
        state.newReading = "あい"
        XCTAssertNotNil(state.validateNew())
        state.newSurface = "愛"
        XCTAssertEqual(state.validateNew(), "すでに抑制語に登録されています")
        state.newSurface = "藍"
        XCTAssertNil(state.validateNew())
        state.newSurface = "a\tb"
        XCTAssertNotNil(state.validateNew())
    }

    func testNewItemTrimsAndClearResetsForm() {
        var state = LearningSettingsState()
        state.newReading = " あい "
        state.newSurface = " 藍 "
        let item = state.newItem()
        XCTAssertEqual(item.reading, "あい")
        XCTAssertEqual(item.surface, "藍")
        state.clearNewForm()
        XCTAssertEqual(state.newReading, "")
        XCTAssertEqual(state.newSurface, "")
        XCTAssertFalse(state.isSuppressed(reading: "あい", surface: "藍"))
    }
}
