import Foundation
import NagiClient

/// 確定後の見直し（`retro_review`）の提示状態。純粋ロジック（OS 非依存・時刻は注入）。
/// 通知が届くと「もしかして: <修正案>」を一定時間だけ出し、採用・期限切れ・次の確定などで消す。
public struct RetroReviewState {
    /// 表示を続ける時間（秒）
    public static let lifetime: TimeInterval = 8

    private struct Offer {
        let surfaces: [String]
        let original: String
        let expiresAt: Date
    }

    private var offer: Offer?

    public init() {}

    /// 通知を受けて提示を始める。候補が空・修正案が元の表記と同じなら出さない（既存の提示は消す）
    public mutating func show(_ params: RetroReviewParams, now: Date) {
        let surfaces = params.candidates.map(\.surface).filter { !$0.isEmpty && $0 != params.original_surface }
        guard !surfaces.isEmpty else {
            offer = nil
            return
        }
        offer = Offer(
            surfaces: surfaces, original: params.original_surface,
            expiresAt: now.addingTimeInterval(Self.lifetime))
    }

    /// 表示する文言。無い・期限切れなら nil
    public func prompt(now: Date) -> String? {
        guard let offer, now < offer.expiresAt else { return nil }
        return "もしかして: \(offer.surfaces[0])"
    }

    public func isVisible(now: Date) -> Bool { prompt(now: now) != nil }

    /// 期限切れなら消す。消したら true
    @discardableResult
    public mutating func expireIfNeeded(now: Date) -> Bool {
        guard let offer, now >= offer.expiresAt else { return false }
        self.offer = nil
        return true
    }

    /// 次の確定・確定取消・フォーカス喪失など、候補が無効になる出来事で消す
    public mutating func clear() { offer = nil }

    /// 採用する候補のインデックス（最良の 1 件。表示中のみ）
    public func acceptIndex(now: Date) -> UInt32? { isVisible(now: now) ? 0 : nil }

    /// `accept_retro_review` の応答から、ホストで行う置換を求める。空文字・長さ 0 は何もしない
    public static func replacement(from result: AcceptRetroReviewResult) -> (length: Int, text: String)? {
        guard !result.text.isEmpty, result.replace_len_utf16 > 0 else { return nil }
        return (Int(result.replace_len_utf16), result.text)
    }
}
