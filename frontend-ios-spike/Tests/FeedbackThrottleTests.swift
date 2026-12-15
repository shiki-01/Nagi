import XCTest

/// 触覚・クリック音のスロットル判定（速打ちで後続タップを落とさない）
final class FeedbackThrottleTests: XCTestCase {
    func testFirstRequestFires() {
        var throttle = FeedbackThrottle()
        XCTAssertEqual(throttle.decide(requestedAt: 10, now: 10.001), .fire)
    }

    func testFastTypingAtFortyMillisecondsAlwaysFires() {
        // 再生の完了を待たないので、40ms 間隔の打鍵はすべて鳴る
        var throttle = FeedbackThrottle()
        for i in 0..<20 {
            let t = 10 + Double(i) * 0.04
            XCTAssertEqual(throttle.decide(requestedAt: t, now: t + 0.001), .fire, "tap \(i)")
        }
    }

    func testRequestWithinMinIntervalIsThrottled() {
        var throttle = FeedbackThrottle(minInterval: 0.02, maxAge: 0.08)
        XCTAssertEqual(throttle.decide(requestedAt: 10, now: 10), .fire)
        XCTAssertEqual(throttle.decide(requestedAt: 10.005, now: 10.005), .tooSoon)
        // 間隔を空ければまた鳴る（捨てた要求は最後の再生時刻を進めない）
        XCTAssertEqual(throttle.decide(requestedAt: 10.021, now: 10.021), .fire)
    }

    func testStaleRequestIsDroppedAndDoesNotAdvanceLastFired() {
        var throttle = FeedbackThrottle(minInterval: 0.02, maxAge: 0.08)
        XCTAssertEqual(throttle.decide(requestedAt: 10, now: 10.2), .stale)
        // 古い要求を捨てても、直後の最新の要求は鳴る
        XCTAssertEqual(throttle.decide(requestedAt: 10.2, now: 10.2), .fire)
    }

    func testResetForgetsLastFired() {
        var throttle = FeedbackThrottle()
        XCTAssertEqual(throttle.decide(requestedAt: 10, now: 10), .fire)
        throttle.reset()
        XCTAssertEqual(throttle.decide(requestedAt: 10.001, now: 10.001), .fire)
    }
}
