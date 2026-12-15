import NagiClient
import XCTest

@testable import NagiIME

final class RetroReviewStateTests: XCTestCase {
    private let t0 = Date(timeIntervalSince1970: 1_000)

    private func params(_ surfaces: [String], original: String = "元") -> RetroReviewParams {
        RetroReviewParams(
            session_id: "s", revision: 1, original_surface: original, replace_len_utf16: 1,
            candidates: surfaces.map { RetroReviewCandidate(reading: "よみ", surface: $0) })
    }

    func testShowAndPrompt() {
        var s = RetroReviewState()
        XCTAssertNil(s.prompt(now: t0))
        s.show(params(["修正", "別案"]), now: t0)
        XCTAssertEqual(s.prompt(now: t0), "もしかして: 修正")
        XCTAssertEqual(s.acceptIndex(now: t0), 0)
    }

    func testExpiresAfterLifetime() {
        var s = RetroReviewState()
        s.show(params(["修正"]), now: t0)
        let late = t0.addingTimeInterval(RetroReviewState.lifetime)
        XCTAssertNil(s.prompt(now: late))
        XCTAssertNil(s.acceptIndex(now: late))
        XCTAssertFalse(s.expireIfNeeded(now: t0.addingTimeInterval(1)))
        XCTAssertTrue(s.expireIfNeeded(now: late))
        XCTAssertNil(s.prompt(now: t0))  // 消えたあとは戻らない
    }

    func testEmptyOrSameSurfaceIsNotShownAndClearsPrevious() {
        var s = RetroReviewState()
        s.show(params(["修正"]), now: t0)
        s.show(params(["元"], original: "元"), now: t0)
        XCTAssertNil(s.prompt(now: t0))
        s.show(params([]), now: t0)
        XCTAssertNil(s.prompt(now: t0))
    }

    func testClear() {
        var s = RetroReviewState()
        s.show(params(["修正"]), now: t0)
        s.clear()
        XCTAssertFalse(s.isVisible(now: t0))
    }

    func testReplacement() {
        let ok = RetroReviewState.replacement(from: AcceptRetroReviewResult(replace_len_utf16: 2, text: "修正"))
        XCTAssertEqual(ok?.length, 2)
        XCTAssertEqual(ok?.text, "修正")
        XCTAssertNil(RetroReviewState.replacement(from: AcceptRetroReviewResult(replace_len_utf16: 2, text: "")))
        XCTAssertNil(RetroReviewState.replacement(from: AcceptRetroReviewResult(replace_len_utf16: 0, text: "x")))
    }
}
