import XCTest

final class AccentColorMathTests: XCTestCase {
    func testNormalizedHex() {
        XCTAssertEqual(AccentColorMath.normalizedHex("#007aff"), "#007AFF")
        XCTAssertEqual(AccentColorMath.normalizedHex(" abcdef "), "#ABCDEF")
        XCTAssertNil(AccentColorMath.normalizedHex(""))
        XCTAssertNil(AccentColorMath.normalizedHex("#12345"))
        XCTAssertNil(AccentColorMath.normalizedHex("#12345G"))
        XCTAssertNil(AccentColorMath.normalizedHex("1234567"))
    }

    func testRgbAndHexRoundTripAndClamping() {
        let c = AccentColorMath.rgb(hex: "#1A2B3C")
        XCTAssertEqual(c?.r, 0x1A)
        XCTAssertEqual(c?.g, 0x2B)
        XCTAssertEqual(c?.b, 0x3C)
        XCTAssertNil(AccentColorMath.rgb(hex: "invalid"))

        XCTAssertEqual(AccentColorMath.hex(r: 0, g: 122, b: 255), "#007AFF")
        XCTAssertEqual(AccentColorMath.hex(r: -10, g: 300, b: 15), "#00FF0F")
    }

    func testPrefersWhiteForegroundContrast() {
        XCTAssertTrue(AccentColorMath.prefersWhiteForeground(hex: "#000000"))
        XCTAssertTrue(AccentColorMath.prefersWhiteForeground(hex: "#007AFF"))
        XCTAssertFalse(AccentColorMath.prefersWhiteForeground(hex: "#FFFFFF"))
        XCTAssertFalse(AccentColorMath.prefersWhiteForeground(hex: "#FFFF00"))
        XCTAssertFalse(AccentColorMath.prefersWhiteForeground(hex: "#A8E6CF"))
        // 不正値は安全側で白文字（既定の濃い青向け）
        XCTAssertTrue(AccentColorMath.prefersWhiteForeground(hex: "bad"))
    }
}
