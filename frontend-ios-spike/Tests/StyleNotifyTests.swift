import XCTest

final class StyleNotifyTests: XCTestCase {
    func testStyleErrorProducesMessageAndIgnoresOtherCodes() {
        let err = NotifyParams(level: .warning, message: "モデルが見つかりません", code: "style_error")
        XCTAssertEqual(StyleNotify.errorMessage(from: err), "スタイル変換に失敗しました: モデルが見つかりません")

        let alreadyPrefixed = NotifyParams(level: .warning, message: "スタイル変換のモデルが設定されていません", code: "style_error")
        XCTAssertEqual(StyleNotify.errorMessage(from: alreadyPrefixed), "スタイル変換のモデルが設定されていません")

        let empty = NotifyParams(level: .error, message: "   ", code: "style_error")
        XCTAssertEqual(StyleNotify.errorMessage(from: empty), "スタイル変換に失敗しました")

        let other = NotifyParams(level: .info, message: "更新があります", code: "update_available")
        XCTAssertNil(StyleNotify.errorMessage(from: other))

        let noCode = NotifyParams(level: .warning, message: "何か", code: nil)
        XCTAssertNil(StyleNotify.errorMessage(from: noCode))
    }

    func testBannerActionHandlesPendingDoneAndError() {
        let pending = NotifyParams(level: .info, message: "スタイル変換中…（Esc でキャンセル）", code: "style_pending")
        XCTAssertEqual(StyleNotify.bannerAction(from: pending), .showPending("スタイル変換中…（Esc でキャンセル）"))

        let pendingEmpty = NotifyParams(level: .info, message: "  ", code: "style_pending")
        XCTAssertEqual(StyleNotify.bannerAction(from: pendingEmpty), .showPending("スタイル変換中…（Esc でキャンセル）"))

        let done = NotifyParams(level: .info, message: "", code: "style_done")
        XCTAssertEqual(StyleNotify.bannerAction(from: done), .clearPending)

        let err = NotifyParams(level: .warning, message: "モデルが見つかりません", code: "style_error")
        XCTAssertEqual(StyleNotify.bannerAction(from: err), .showError("スタイル変換に失敗しました: モデルが見つかりません"))

        let other = NotifyParams(level: .info, message: "更新があります", code: "update_available")
        XCTAssertNil(StyleNotify.bannerAction(from: other))
    }
}
