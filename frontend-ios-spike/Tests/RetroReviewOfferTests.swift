import XCTest

final class RetroReviewOfferTests: XCTestCase {
    private let t0 = Date(timeIntervalSinceReferenceDate: 1000)

    func testShowAndExpiry() {
        var offer = RetroReviewOffer()
        XCTAssertNil(offer.surface(now: t0))
        XCTAssertNil(offer.acceptIndex(now: t0))

        offer.show(originalSurface: "覚醒", candidateSurfaces: ["学生", "楽生"], now: t0)
        XCTAssertEqual(offer.surface(now: t0), "学生")
        XCTAssertEqual(offer.originalSurface(now: t0), "覚醒")
        XCTAssertEqual(offer.acceptIndex(now: t0), 0)

        let justBefore = t0.addingTimeInterval(RetroReviewOffer.lifetime - 0.1)
        XCTAssertEqual(offer.surface(now: justBefore), "学生")
        XCTAssertEqual(offer.remainingLifetime(now: justBefore) ?? 0, 0.1, accuracy: 1e-6)
        XCTAssertFalse(offer.expireIfNeeded(now: justBefore))

        let atExpiry = t0.addingTimeInterval(RetroReviewOffer.lifetime)
        XCTAssertNil(offer.surface(now: atExpiry))
        XCTAssertNil(offer.remainingLifetime(now: atExpiry))
        XCTAssertNil(offer.acceptIndex(now: atExpiry))
        XCTAssertTrue(offer.expireIfNeeded(now: atExpiry))
        XCTAssertFalse(offer.expireIfNeeded(now: atExpiry))
    }

    func testFiltersEmptyAndSameAsOriginalAndClearsPrevious() {
        var offer = RetroReviewOffer()
        offer.show(originalSurface: "覚醒", candidateSurfaces: ["学生"], now: t0)
        XCTAssertEqual(offer.surface(now: t0), "学生")

        // 元の表記と同じ・空文字しか無ければ、既存の提示を消す
        offer.show(originalSurface: "覚醒", candidateSurfaces: ["", "覚醒"], now: t0)
        XCTAssertNil(offer.surface(now: t0))

        // 先頭の候補が元の表記と同じなら、次の有効な候補を出す
        offer.show(originalSurface: "覚醒", candidateSurfaces: ["覚醒", "学生"], now: t0)
        XCTAssertEqual(offer.surface(now: t0), "学生")

        offer.clear()
        XCTAssertNil(offer.surface(now: t0))
    }

    func testReplacementCalculatesDeleteCountInCharactersForUTF16Length() {
        let r1 = RetroReviewOffer.replacement(replaceLenUTF16: 2, text: "学生", before: "今日は覚醒")
        XCTAssertEqual(r1?.deleteCount, 2)
        XCTAssertEqual(r1?.text, "学生")

        // サロゲートペア（😀 は UTF-16 で 2 単位だが Character は 1 文字）
        let r2 = RetroReviewOffer.replacement(replaceLenUTF16: 3, text: "笑顔", before: "あ😀x")
        XCTAssertEqual(r2?.deleteCount, 2)
        XCTAssertEqual(r2?.text, "笑顔")

        // 直前文脈の末尾が元の確定表記と一致しないときは安全のため nil
        XCTAssertEqual(
            RetroReviewOffer.replacement(replaceLenUTF16: 2, text: "学生", before: "今日は覚醒", originalSurface: "覚醒")?.text,
            "学生"
        )
        XCTAssertNil(
            RetroReviewOffer.replacement(replaceLenUTF16: 2, text: "学生", before: "今日は覚醒（）", originalSurface: "覚醒")
        )

        // テキストが足りない・空・nil・置換後が空なら安全のため nil
        XCTAssertNil(RetroReviewOffer.replacement(replaceLenUTF16: 5, text: "学生", before: "覚醒"))
        XCTAssertNil(RetroReviewOffer.replacement(replaceLenUTF16: 2, text: "学生", before: nil))
        XCTAssertNil(RetroReviewOffer.replacement(replaceLenUTF16: 0, text: "学生", before: "覚醒"))
        XCTAssertNil(RetroReviewOffer.replacement(replaceLenUTF16: 2, text: "", before: "覚醒"))
    }

    func testCommittedBeforeStripsMarkedTextSafely() {
        XCTAssertEqual(
            RetroReviewOffer.committedBefore(
                contextBefore: "今日は覚醒", markedText: "", markedCursor: 0, originalSurface: "覚醒"
            ),
            "今日は覚醒"
        )
        XCTAssertEqual(
            RetroReviewOffer.committedBefore(
                contextBefore: "今日は覚醒する", markedText: "する", markedCursor: 2, originalSurface: "覚醒"
            ),
            "今日は覚醒"
        )
        // カーソルが変換中の途中にあるときはカーソル位置までのマーク文字を除く
        XCTAssertEqual(
            RetroReviewOffer.committedBefore(
                contextBefore: "今日は覚醒す", markedText: "する", markedCursor: 1, originalSurface: "覚醒"
            ),
            "今日は覚醒"
        )
        // documentContextBeforeInput に変換中の文字列を含めないアプリでも元の確定語と一致すれば使える
        XCTAssertEqual(
            RetroReviewOffer.committedBefore(
                contextBefore: "今日は覚醒", markedText: "する", markedCursor: 2, originalSurface: "覚醒"
            ),
            "今日は覚醒"
        )
        XCTAssertNil(
            RetroReviewOffer.committedBefore(
                contextBefore: "別の文章", markedText: "する", markedCursor: 2, originalSurface: "覚醒"
            )
        )
        XCTAssertNil(
            RetroReviewOffer.committedBefore(
                contextBefore: nil, markedText: "", markedCursor: 0, originalSurface: "覚醒"
            )
        )
    }
}
