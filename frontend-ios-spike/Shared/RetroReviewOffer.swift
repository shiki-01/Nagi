import Foundation

/// 確定後の見直し（`retro_review`）の提示状態。純粋ロジック（UIKit 非依存・時刻は注入）。
/// 通知が届くと「もしかして: <修正案>」を一定時間だけ出し、採用・却下・期限切れ・次の入力などで消す。
/// macOS の `RetroReviewState` と同じ規則
struct RetroReviewOffer {
    /// 表示を続ける時間（秒）
    static let lifetime: TimeInterval = 8

    private struct Offer {
        let originalSurface: String
        let surfaces: [String]
        let expiresAt: Date
    }

    private var offer: Offer?

    /// 通知を受けて提示を始める。修正案が無い・元の表記と同じなら出さない（既存の提示は消す）
    mutating func show(originalSurface: String, candidateSurfaces: [String], now: Date) {
        let surfaces = candidateSurfaces.filter { !$0.isEmpty && $0 != originalSurface }
        guard !surfaces.isEmpty else {
            offer = nil
            return
        }
        offer = Offer(
            originalSurface: originalSurface,
            surfaces: surfaces,
            expiresAt: now.addingTimeInterval(Self.lifetime)
        )
    }

    /// 提示する修正案（最良の 1 件）。無い・期限切れなら nil
    func surface(now: Date) -> String? {
        guard let offer = offer, now < offer.expiresAt else { return nil }
        return offer.surfaces[0]
    }

    /// 提示中の対象になっている直前の確定表記。無い・期限切れなら nil
    func originalSurface(now: Date) -> String? {
        guard let offer = offer, now < offer.expiresAt else { return nil }
        return offer.originalSurface
    }

    /// 提示の残り時間（秒）。無い・期限切れなら nil
    func remainingLifetime(now: Date) -> TimeInterval? {
        guard let offer = offer, now < offer.expiresAt else { return nil }
        return offer.expiresAt.timeIntervalSince(now)
    }

    /// 採用する候補のインデックス（最良の 1 件。表示中のみ）
    func acceptIndex(now: Date) -> UInt32? { surface(now: now) == nil ? nil : 0 }

    /// 次の入力・カーソル移動・却下・フォーカス喪失など、候補が無効になる出来事で消す
    mutating func clear() { offer = nil }

    /// 期限切れなら消す。消したら true
    @discardableResult
    mutating func expireIfNeeded(now: Date) -> Bool {
        guard let offer = offer, now >= offer.expiresAt else { return false }
        self.offer = nil
        return true
    }

    /// `accept_retro_review` の応答（置換する長さ UTF-16・文字列）から、ホストで行う置換を求める。
    /// 空文字・長さ 0 は何もしない。`originalSurface` が渡されたときは直前文脈の末尾一致も確かめる。
    /// `deleteCount` は `textDocumentProxy.deleteBackward()` の回数
    /// （Swift の Character 単位。直前の確定文字列の末尾 `replaceLenUTF16` 分に当たる文字数）
    static func replacement(
        replaceLenUTF16: UInt32, text: String, before: String?, originalSurface: String? = nil
    ) -> (deleteCount: Int, text: String)? {
        guard !text.isEmpty, replaceLenUTF16 > 0, let before else { return nil }
        if let original = originalSurface, !original.isEmpty {
            guard before.hasSuffix(original) else { return nil }
        }
        var units = 0
        var count = 0
        for character in before.reversed() {
            if units >= Int(replaceLenUTF16) { break }
            units += String(character).utf16.count
            count += 1
        }
        // 直前の文字列が取れない・足りないときは、安全のため何もしない（別の文字を消さない）
        guard units == Int(replaceLenUTF16) else { return nil }
        return (count, text)
    }

    /// ホストの文脈（`documentContextBeforeInput`）から、入力中（変換中）の文字列を除いた直前の確定文脈を取り出す。
    /// iOS の一部アプリは変換中の文字列を `documentContextBeforeInput` に含めないため、`originalSurface` との一致も見る
    static func committedBefore(
        contextBefore: String?, markedText: String, markedCursor: Int, originalSurface: String?
    ) -> String? {
        guard let contextBefore else { return nil }
        guard !markedText.isEmpty else { return contextBefore }
        let units = Array(markedText.utf16)
        let upTo = min(max(markedCursor, 0), units.count)
        let markedBefore = String(decoding: units[0..<upTo], as: UTF16.self)
        if !markedBefore.isEmpty && contextBefore.hasSuffix(markedBefore) {
            return String(contextBefore.dropLast(markedBefore.count))
        }
        if let original = originalSurface, !original.isEmpty, contextBefore.hasSuffix(original) {
            return contextBefore
        }
        return nil
    }
}
