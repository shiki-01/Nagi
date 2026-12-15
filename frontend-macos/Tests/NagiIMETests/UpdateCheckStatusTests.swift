import XCTest

@testable import NagiIME

final class UpdateCheckStatusTests: XCTestCase {
    func testMessages() {
        XCTAssertNil(UpdateCheckStatus.idle.message)
        XCTAssertEqual(UpdateCheckStatus.checking.message, "確認しています…")
        XCTAssertEqual(UpdateCheckStatus.upToDate(current: "0.1.31").message, "最新版です（0.1.31）")
        XCTAssertEqual(
            UpdateCheckStatus.available(version: "0.2.0", current: "0.1.31").message,
            "Nagi 0.2.0 があります（現在 0.1.31）")
        XCTAssertEqual(UpdateCheckStatus.failed("アップデートを確認できませんでした").message, "アップデートを確認できませんでした")
    }

    func testFlags() {
        XCTAssertTrue(UpdateCheckStatus.checking.isChecking)
        XCTAssertFalse(UpdateCheckStatus.idle.isChecking)
        XCTAssertTrue(UpdateCheckStatus.failed("x").isFailure)
        XCTAssertFalse(UpdateCheckStatus.upToDate(current: "1").isFailure)
    }
}
