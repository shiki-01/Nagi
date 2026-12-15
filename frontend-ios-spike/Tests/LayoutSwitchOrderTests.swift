import XCTest

final class LayoutSwitchOrderTests: XCTestCase {
    func testDefaultOrderTogglesKanaAndAlpha() {
        XCTAssertEqual(LayoutSwitchOrder.next(order: [], mode: .kana, id: "flick-kana"), "alpha")
        XCTAssertEqual(LayoutSwitchOrder.next(order: [], mode: .alpha, id: "qwerty-alpha"), "kana")
        // 並び外のレイアウト（数字など）からは先頭（かな）に戻る
        XCTAssertEqual(LayoutSwitchOrder.next(order: [], mode: .number, id: "numbers"), "kana")
    }

    func testCustomOrderCyclesAndWraps() {
        let order = ["kana", "numbers", "alpha", "emoji"]
        XCTAssertEqual(LayoutSwitchOrder.next(order: order, mode: .kana, id: "qwerty-kana"), "numbers")
        XCTAssertEqual(LayoutSwitchOrder.next(order: order, mode: .number, id: "numbers"), "alpha")
        XCTAssertEqual(LayoutSwitchOrder.next(order: order, mode: .alpha, id: "flick-alpha"), "emoji")
        XCTAssertEqual(LayoutSwitchOrder.next(order: order, mode: .emoji, id: "emoji"), "kana")
        // 並びに含まれない symbols からは先頭へ
        XCTAssertEqual(LayoutSwitchOrder.next(order: order, mode: .symbol, id: "symbols"), "kana")
    }

    func testSingleItemOrderAndCandidateFallbackList() {
        XCTAssertEqual(LayoutSwitchOrder.next(order: ["kana"], mode: .kana, id: "flick-kana"), "kana")
        XCTAssertEqual(LayoutSwitchOrder.next(order: ["kana"], mode: .alpha, id: "qwerty-alpha"), "kana")
        XCTAssertEqual(
            LayoutSwitchOrder.candidates(order: ["kana", "numbers", "alpha"], mode: .kana, id: "flick-kana"),
            ["numbers", "alpha", "kana"]
        )
        XCTAssertEqual(
            LayoutSwitchOrder.candidates(order: ["kana", "numbers", "alpha"], mode: .symbol, id: "symbols"),
            ["kana", "numbers", "alpha"]
        )
    }

    func testElementMatchesModeAndBundledIds() {
        XCTAssertEqual(LayoutSwitchOrder.element(mode: .kana, id: "custom-kana"), "kana")
        XCTAssertEqual(LayoutSwitchOrder.element(mode: .alpha, id: "custom-alpha"), "alpha")
        XCTAssertEqual(LayoutSwitchOrder.element(mode: .number, id: "numbers"), "numbers")
        XCTAssertEqual(LayoutSwitchOrder.element(mode: .symbol, id: "symbols"), "symbols")
        XCTAssertEqual(LayoutSwitchOrder.element(mode: .emoji, id: "emoji"), "emoji")
        XCTAssertNil(LayoutSwitchOrder.element(mode: .custom, id: "my-custom"))
    }
}
