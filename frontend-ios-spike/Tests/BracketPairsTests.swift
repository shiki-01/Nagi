import XCTest

final class BracketPairsTests: XCTestCase {
    func testClosingForSupportedOpeningBrackets() {
        XCTAssertEqual(BracketPairs.closing(for: "「"), "」")
        XCTAssertEqual(BracketPairs.closing(for: "『"), "』")
        XCTAssertEqual(BracketPairs.closing(for: "（"), "）")
        XCTAssertEqual(BracketPairs.closing(for: "【"), "】")
        XCTAssertEqual(BracketPairs.closing(for: "("), ")")
    }

    func testClosingReturnsNilForNonOpeners() {
        XCTAssertNil(BracketPairs.closing(for: "」"))
        XCTAssertNil(BracketPairs.closing(for: "a"))
        XCTAssertNil(BracketPairs.closing(for: ""))
        XCTAssertNil(BracketPairs.closing(for: "(("))
    }

    func testInsertionRequiresEnabledAndEmptyPreedit() {
        let pair = BracketPairs.insertion(for: "「", enabled: true, hasPreedit: false)
        XCTAssertEqual(pair?.text, "「」")
        XCTAssertEqual(pair?.cursorOffset, -1)

        let ascii = BracketPairs.insertion(for: "(", enabled: true, hasPreedit: false)
        XCTAssertEqual(ascii?.text, "()")
        XCTAssertEqual(ascii?.cursorOffset, -1)

        XCTAssertNil(BracketPairs.insertion(for: "「", enabled: false, hasPreedit: false))
        XCTAssertNil(BracketPairs.insertion(for: "「", enabled: true, hasPreedit: true))
        XCTAssertNil(BracketPairs.insertion(for: "あ", enabled: true, hasPreedit: false))
    }
}
