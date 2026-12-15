import Foundation
import NagiClient
import XCTest

@testable import NagiIME

final class UserDictSettingsStateTests: XCTestCase {
    private func item(_ reading: String, _ surface: String, pos: String = "名詞", comment: String = "", file: String = "a.tsv")
        -> UserDictListItem
    {
        UserDictListItem(reading: reading, surface: surface, pos: pos, comment: comment, file: file)
    }

    private func list(_ items: [UserDictListItem], total: UInt32 = 3, matched: UInt32 = 3, offset: UInt32 = 0)
        -> ListUserDictResult
    {
        ListUserDictResult(
            items: items, total: total, matched: matched, offset: offset, max_entries: 1000,
            pos_options: ["名詞", "スニペット"])
    }

    func testDraftValidation() {
        var draft = UserDictSettingsState.Draft()
        XCTAssertNotNil(draft.validate())
        draft.reading = "なぎ"
        XCTAssertNotNil(draft.validate())
        draft.surface = "凪"
        XCTAssertNil(draft.validate())
        draft.reading = "な\tぎ"
        XCTAssertNotNil(draft.validate())
        draft.reading = "なぎ"
        draft.comment = "a\nb"
        XCTAssertNotNil(draft.validate())
    }

    func testSnippetSurfaceMayContainNewline() {
        var draft = UserDictSettingsState.Draft()
        draft.reading = "しめい"
        draft.pos = UserDictSettingsState.snippetPos
        draft.surface = "山田\n太郎"
        XCTAssertNil(draft.validate())
        draft.surface = "山田\t太郎"
        XCTAssertNotNil(draft.validate())
    }

    func testMakeEntryOmitsBlankPosAndComment() {
        var draft = UserDictSettingsState.Draft()
        draft.reading = " なぎ "
        draft.surface = "凪"
        draft.pos = " "
        draft.comment = ""
        let entry = draft.makeEntry()
        XCTAssertEqual(entry.reading, "なぎ")
        XCTAssertEqual(entry.surface, "凪")
        XCTAssertNil(entry.pos)
        XCTAssertNil(entry.comment)
        draft.comment = " メモ "
        XCTAssertEqual(draft.makeEntry().comment, "メモ")
    }

    func testDraftFromItemRoundTrips() {
        let draft = UserDictSettingsState.Draft(item: item("なぎ", "凪", pos: "固有名詞", comment: "人名"))
        XCTAssertEqual(draft.reading, "なぎ")
        XCTAssertEqual(draft.pos, "固有名詞")
        XCTAssertEqual(draft.comment, "人名")
    }

    func testListParamsTrimQueryAndCarryPaging() {
        var state = UserDictSettingsState()
        XCTAssertNil(state.listParams().query)
        state.query = "  なぎ "
        state.sort = .reading
        state.descending = true
        let p = state.listParams()
        XCTAssertEqual(p.query, "なぎ")
        XCTAssertEqual(p.sort, .reading)
        XCTAssertEqual(p.descending, true)
        XCTAssertEqual(p.offset, 0)
        XCTAssertEqual(p.limit, UserDictSettingsState.pageSize)
    }

    func testPaging() {
        var state = UserDictSettingsState()
        state.apply(list([item("あ", "亜")], total: 250, matched: 250, offset: 0))
        XCTAssertFalse(state.hasPrevious)
        XCTAssertTrue(state.hasNext)
        state.nextPage()
        XCTAssertEqual(state.offset, 100)
        state.previousPage()
        XCTAssertEqual(state.offset, 0)
        state.previousPage()
        XCTAssertEqual(state.offset, 0)
        state.apply(list([item("あ", "亜")], total: 101, matched: 101, offset: 100))
        XCTAssertFalse(state.hasNext)
        state.query = "x"
        state.resetPaging()
        XCTAssertEqual(state.offset, 0)
    }

    func testSelectionKeysIncludeFileAndDropMissingRows() {
        var state = UserDictSettingsState()
        let a = item("なぎ", "凪", file: "a.tsv")
        let b = item("なぎ", "凪", file: "b.tsv")
        state.apply(list([a, b]))
        XCTAssertNotEqual(UserDictSettingsState.rowID(a), UserDictSettingsState.rowID(b))
        state.selection = [UserDictSettingsState.rowID(b), "gone"]
        state.apply(list([a, b]))
        XCTAssertEqual(state.selection, [UserDictSettingsState.rowID(b)])
        XCTAssertEqual(state.selectedKeys.map(\.file), ["b.tsv"])
        state.apply(list([a]))
        XCTAssertTrue(state.selection.isEmpty)
    }

    func testCountSummaryAndPosChoices() {
        var state = UserDictSettingsState()
        XCTAssertEqual(state.posChoices(), ["名詞", "スニペット"])
        XCTAssertEqual(state.posChoices(including: "固有名詞"), ["名詞", "スニペット", "固有名詞"])
        state.apply(list([item("あ", "亜")], total: 12, matched: 2))
        XCTAssertEqual(state.countSummary, "12 / 1000 語")
        state.query = "あ"
        XCTAssertEqual(state.countSummary, "2 件一致（12 / 1000 語）")
        XCTAssertTrue(UserDictSettingsState.isSnippet(item("a", "b", pos: "スニペット")))
    }
}
