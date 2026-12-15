import Foundation

/// 触覚・クリック音を鳴らすかの判定（純粋ロジック。時刻は呼び出し側が渡す）。
///
/// 以前は「再生中なら次の要求を捨てる」方式で、システムサウンドの再生が終わる（完了ハンドラ）まで
/// 後続のタップが鳴らなかった。速打ちでは再生時間（触覚は数十ミリ秒）より打鍵の間隔のほうが短いので、
/// 2 打鍵に 1 回しか鳴らず途切れて聞こえた。
/// 再生の完了を待たず、次の 2 つだけで判定する:
/// - 同じ種類の直前の再生から `minInterval` 未満なら鳴らさない（同じ振動・音を重ねすぎない最小スロットル）
/// - 要求してから `maxAge` を超えて古い要求（キューが詰まっていた）は鳴らさない。遅れて鳴るより、最新の打鍵だけ鳴らす
struct FeedbackThrottle {
    /// 同じ種類を続けて鳴らす最小の間隔（秒）
    let minInterval: TimeInterval
    /// 要求から鳴らすまでに許す最大の遅れ（秒）
    let maxAge: TimeInterval

    private var lastFired: TimeInterval?

    init(minInterval: TimeInterval = 0.02, maxAge: TimeInterval = 0.08) {
        self.minInterval = minInterval
        self.maxAge = maxAge
    }

    enum Decision: Equatable {
        case fire
        /// 直前の再生に近すぎる
        case tooSoon
        /// 要求が古い（キューの詰まり）
        case stale
    }

    /// `requestedAt` に要求され、`now` に判定する。鳴らすと決めたら `now` を再生時刻として覚える
    mutating func decide(requestedAt: TimeInterval, now: TimeInterval) -> Decision {
        if now - requestedAt > maxAge { return .stale }
        if let last = lastFired, now - last < minInterval { return .tooSoon }
        lastFired = now
        return .fire
    }

    /// 画面の表示のたびなどに、前回の再生の記録を捨てる
    mutating func reset() { lastFired = nil }
}
