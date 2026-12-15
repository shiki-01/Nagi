import XCTest

final class DiagLogLimitTests: XCTestCase {
    func testChoicesAndMaxBytes() {
        XCTAssertEqual(DiagLogLimit.choicesKB, [64, 256, 1024])
        XCTAssertEqual(DiagLogLimit.maxBytes(kbText: "64"), 64 * 1024)
        XCTAssertEqual(DiagLogLimit.maxBytes(kbText: "256"), 256 * 1024)
        XCTAssertEqual(DiagLogLimit.maxBytes(kbText: "1024"), 1024 * 1024)
        // 選択肢以外は既定 64KB に戻る
        XCTAssertEqual(DiagLogLimit.maxBytes(kbText: "512"), 64 * 1024)
        XCTAssertEqual(DiagLogLimit.maxBytes(kbText: "abc"), 64 * 1024)
        XCTAssertEqual(DiagLogLimit.maxBytes(kbText: ""), 64 * 1024)
    }

    func testKeepBytesIsHalfOfMax() {
        XCTAssertEqual(DiagLogLimit.keepBytes(maxBytes: 64 * 1024), 32 * 1024)
        XCTAssertEqual(DiagLogLimit.keepBytes(maxBytes: 1024 * 1024), 512 * 1024)
    }
}
