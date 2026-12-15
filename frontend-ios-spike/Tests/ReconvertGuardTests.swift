import XCTest

final class ReconvertGuardTests: XCTestCase {
    func testRejectsEmptyNilTooLongNewlineAndNonJapanese() {
        XCTAssertNil(ReconvertGuard.eligibleText(nil))
        XCTAssertNil(ReconvertGuard.eligibleText(""))
        XCTAssertNil(ReconvertGuard.eligibleText("hello world"))
        XCTAssertNil(ReconvertGuard.eligibleText("12345"))
        XCTAssertNil(ReconvertGuard.eligibleText("   "))
        XCTAssertNil(ReconvertGuard.eligibleText("今日\n天気"))
        XCTAssertNil(ReconvertGuard.eligibleText("今日\r天気"))

        let overLimit = String(repeating: "あ", count: ReconvertGuard.maxLength + 1)
        XCTAssertNil(ReconvertGuard.eligibleText(overLimit))
    }

    func testAcceptsJapaneseScriptsWithinLimitAndPreservesSpaces() {
        XCTAssertEqual(ReconvertGuard.eligibleText("きょう"), "きょう")
        XCTAssertEqual(ReconvertGuard.eligibleText("カタカナ"), "カタカナ")
        XCTAssertEqual(ReconvertGuard.eligibleText("ｶﾀｶﾅ"), "ｶﾀｶﾅ")
        XCTAssertEqual(ReconvertGuard.eligibleText("漢字"), "漢字")
        XCTAssertEqual(ReconvertGuard.eligibleText(" 東京 "), " 東京 ")
        XCTAssertEqual(ReconvertGuard.eligibleText("令和7年"), "令和7年")

        let exactLimit = String(repeating: "漢", count: ReconvertGuard.maxLength)
        XCTAssertEqual(ReconvertGuard.eligibleText(exactLimit), exactLimit)
    }

    func testTargetTextChecksSettingsPreeditAndSecure() {
        XCTAssertEqual(
            ReconvertGuard.targetText(enabled: true, hasPreedit: false, isSecure: false, selected: "変換"),
            "変換"
        )
        XCTAssertNil(ReconvertGuard.targetText(enabled: false, hasPreedit: false, isSecure: false, selected: "変換"))
        XCTAssertNil(ReconvertGuard.targetText(enabled: true, hasPreedit: true, isSecure: false, selected: "変換"))
        XCTAssertNil(ReconvertGuard.targetText(enabled: true, hasPreedit: false, isSecure: true, selected: "変換"))
        XCTAssertNil(ReconvertGuard.targetText(enabled: true, hasPreedit: false, isSecure: false, selected: "abc"))
    }
}
