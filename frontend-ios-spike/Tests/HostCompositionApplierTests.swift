import UIKit
import XCTest

/// `UITextView`（UITextInput）を `KeyboardHost` として使うアダプタ。
/// 実機の `textDocumentProxy` と同じ操作（setMarkedText / unmarkText / insertText / deleteBackward /
/// adjustTextPosition 相当）を、UIKit の実際のテキスト入力の実装に対して行う
private final class TextViewHost: KeyboardHost {
    let window: UIWindow
    let textView: UITextView

    /// true なら adjustTextPosition 相当を無視する（実機で非同期のため確定に間に合わないホストの模擬）
    var ignoreAdjust = false

    init(initialText: String = "") {
        window = UIWindow(frame: CGRect(x: 0, y: 0, width: 320, height: 480))
        textView = UITextView(frame: window.bounds)
        window.addSubview(textView)
        window.makeKeyAndVisible()
        // first responder でないと marked text が動かないことがあるので、ウィンドウに載せて取得する
        _ = textView.becomeFirstResponder()
        if !initialText.isEmpty {
            textView.text = initialText
            textView.selectedRange = NSRange(location: initialText.utf16.count, length: 0)
        }
    }

    var text: String { textView.text ?? "" }
    var hasMarkedText: Bool { textView.markedTextRange != nil }

    /// 変換中の範囲の文字列（なければ nil）
    var markedString: String? {
        guard let range = textView.markedTextRange else { return nil }
        return textView.text(in: range)
    }

    /// キャレット位置（UTF-16）
    var caret: Int { textView.selectedRange.location }

    func hostInsertText(_ text: String) { textView.insertText(text) }
    func hostDeleteBackward() { textView.deleteBackward() }

    func hostSetMarkedText(_ text: String, cursor: Int) {
        let position = min(max(cursor, 0), text.utf16.count)
        textView.setMarkedText(text, selectedRange: NSRange(location: position, length: 0))
    }

    func hostClearMarkedText() {
        textView.setMarkedText("", selectedRange: NSRange(location: 0, length: 0))
        textView.unmarkText()
    }

    func hostUnmarkText() { textView.unmarkText() }

    func hostAdjustCursor(by offset: Int) {
        if ignoreAdjust { return }
        let length = (textView.text ?? "").utf16.count
        let target = min(max(textView.selectedRange.location + offset, 0), length)
        textView.selectedRange = NSRange(location: target, length: 0)
    }

    func hostAdvanceToNextInputMode() {}
    func hostDismissKeyboard() {}

    func hostContextBeforeInput() -> String? {
        if let override = contextOverride { return override }
        let utf16 = Array(text.utf16)
        let end = min(textView.selectedRange.location, utf16.count)
        return String(decoding: utf16[0..<end], as: UTF16.self)
    }

    func hostIsSecure() -> Bool { false }

    /// `textDocumentProxy.hasText` 相当。nil を返させて「取れない」を模擬できる
    var hasTextOverride: Bool??
    func hostHasText() -> Bool? {
        if let override = hasTextOverride { return override }
        return !text.isEmpty
    }

    /// `documentContextBeforeInput` を固定値にする（nil で「取れない」の模擬。未設定なら実際の本文）
    var contextOverride: String??

    /// Discord（React Native）のように、キーボードを介さずに入力欄の本文を書き換える・空にする
    func externalReplace(with newText: String) {
        textView.text = newText
        textView.selectedRange = NSRange(location: newText.utf16.count, length: 0)
    }
}

final class HostCompositionApplierTests: XCTestCase {
    /// 既存のテストは旧方式（`.delete`）の手順を確かめるもの。`.insert` / `.mark` は下の (e) で確かめる
    private func makeApplier(
        _ host: TextViewHost, deferResume: Bool = false, method: HostCompositionApplier.CommitMethod = .delete
    ) -> HostCompositionApplier {
        let applier = HostCompositionApplier(host: host, deferResumeAfterCommit: deferResume, verifyDelay: nil)
        applier.commitMethod = method
        return applier
    }

    /// 次のメインキューの周回まで進める（確定直後の再開の遅延を待つ）
    private func spinMainQueue() {
        // RunLoop.run(until:) はソースが無いとすぐ戻るため、メインキューへ積んだ式の完了を待つ。
        // キューは先入れ先出しなので、先に積まれた再開の処理が終わってから fulfill される
        let done = expectation(description: "main queue drained")
        DispatchQueue.main.async { done.fulfill() }
        wait(for: [done], timeout: 30)
    }

    // MARK: (a) 部分確定のあとの全文確定

    private func runPartialThenFullCommit(deferResume: Bool, initialText: String = "") {
        let host = TextViewHost(initialText: initialText)
        let applier = makeApplier(host, deferResume: deferResume)

        applier.setMarked("今日はいい天気ですね", cursor: 10)
        XCTAssertEqual(host.text, initialText + "今日はいい天気ですね")
        XCTAssertEqual(host.markedString, "今日はいい天気ですね")

        // 部分確定: 「今日は」を確定して、残りを変換中にする
        applier.commit("今日は")
        applier.setMarked("いいてんきですね", cursor: 8)
        if deferResume {
            spinMainQueue()
        }
        XCTAssertEqual(host.text, initialText + "今日はいいてんきですね")
        XCTAssertEqual(host.markedString, "いいてんきですね")
        XCTAssertTrue(applier.verifyTail(committed: "今日は"))

        // 全文確定: 残りを「いい天気ですね」に置き換えて確定する（実機で二重になった手順）
        applier.commit("いい天気ですね")
        XCTAssertEqual(host.text, initialText + "今日はいい天気ですね")
        XCTAssertFalse(host.hasMarkedText, "確定後に下線（変換中）が残らない")
        XCTAssertEqual(applier.shownMarked, "")
        XCTAssertEqual(host.caret, (initialText + "今日はいい天気ですね").utf16.count)
    }

    func testPartialCommitThenFullCommitDoesNotDuplicate() {
        runPartialThenFullCommit(deferResume: false)
    }

    func testPartialCommitThenFullCommitWithDeferredResume() {
        runPartialThenFullCommit(deferResume: true)
    }

    func testPartialCommitThenFullCommitAfterExistingText() {
        runPartialThenFullCommit(deferResume: false, initialText: "こんにちは。")
    }

    func testRepeatedPartialAndFullCommitsDoNotAccumulate() {
        let host = TextViewHost()
        let applier = makeApplier(host)
        for _ in 0..<3 {
            applier.setMarked("今日はいい天気ですね", cursor: 10)
            applier.commit("今日は")
            applier.setMarked("いいてんきですね", cursor: 8)
            applier.commit("いい天気ですね")
        }
        XCTAssertEqual(host.text, String(repeating: "今日はいい天気ですね", count: 3))
        XCTAssertFalse(host.hasMarkedText)
    }

    func testCommitBeforeDeferredResumeFlushesItFirst() {
        let host = TextViewHost()
        let applier = makeApplier(host, deferResume: true)
        applier.setMarked("今日はいい天気ですね", cursor: 10)
        applier.commit("今日は")
        applier.setMarked("いいてんきですね", cursor: 8) // 遅延される
        // メインキューが周回する前に次の確定が来ても、残りの変換中を先にホストへ反映してから消す
        applier.commit("いい天気ですね")
        XCTAssertEqual(host.text, "今日はいい天気ですね")
        XCTAssertFalse(host.hasMarkedText)
        spinMainQueue()
        XCTAssertEqual(host.text, "今日はいい天気ですね")
    }

    func testClearBeforeDeferredResumeDropsIt() {
        let host = TextViewHost()
        let applier = makeApplier(host, deferResume: true)
        applier.setMarked("あいう", cursor: 3)
        applier.commit("あ")
        applier.setMarked("いう", cursor: 2) // 遅延される
        applier.clear()
        spinMainQueue()
        XCTAssertEqual(host.text, "あ")
        XCTAssertFalse(host.hasMarkedText)
    }

    // MARK: (b) 全文確定のみ

    func testFullCommitOnly() {
        let host = TextViewHost()
        let applier = makeApplier(host)
        applier.setMarked("今日は天気", cursor: 5)
        applier.commit("今日は天気")
        XCTAssertEqual(host.text, "今日は天気")
        XCTAssertFalse(host.hasMarkedText)
        XCTAssertTrue(applier.verifyTail(committed: "今日は天気"))
    }

    func testFullCommitReplacesMarkedWithDifferentText() {
        let host = TextViewHost(initialText: "A")
        let applier = makeApplier(host)
        applier.setMarked("きょう", cursor: 3)
        applier.commit("今日")
        XCTAssertEqual(host.text, "A今日")
        XCTAssertFalse(host.hasMarkedText)
    }

    func testCommitWithoutMarkedTextJustInserts() {
        let host = TextViewHost(initialText: "A")
        let applier = makeApplier(host)
        applier.commit("B")
        XCTAssertEqual(host.text, "AB")
    }

    // MARK: (c) キャレットが変換中の途中にある部分確定

    func testPartialCommitWithCaretInsideMarkedText() {
        let host = TextViewHost(initialText: "こんにちは。")
        let applier = makeApplier(host)
        applier.setMarked("今日はいい天気ですね", cursor: 3)
        XCTAssertEqual(host.caret, "こんにちは。今日は".utf16.count, "キャレットが変換中の途中にある")

        applier.commit("今日は")
        applier.setMarked("いいてんきですね", cursor: 8)
        XCTAssertEqual(host.text, "こんにちは。今日はいいてんきですね")
        XCTAssertEqual(host.markedString, "いいてんきですね")

        applier.commit("いい天気ですね")
        XCTAssertEqual(host.text, "こんにちは。今日はいい天気ですね")
        XCTAssertFalse(host.hasMarkedText)
    }

    func testFullCommitWithCaretInsideMarkedText() {
        let host = TextViewHost(initialText: "前")
        let applier = makeApplier(host)
        applier.setMarked("きょうは", cursor: 1)
        applier.commit("今日は")
        XCTAssertEqual(host.text, "前今日は")
        XCTAssertFalse(host.hasMarkedText)
    }

    // MARK: (c2) 変換中のキャレットが先頭にある状態からの確定（adjustTextPosition が効かないホスト）

    func testCommitFromCaretAtStartDoesNotErasePrecedingText() {
        let host = TextViewHost(initialText: "前の文章。")
        host.ignoreAdjust = true
        let applier = makeApplier(host)
        applier.setMarked("きょうは", cursor: 0)
        XCTAssertEqual(host.caret, "前の文章。".utf16.count, "キャレットが変換中の先頭にある")

        applier.commit("今日は")
        XCTAssertEqual(host.text, "前の文章。今日は", "手前の文字が消えない")
        XCTAssertFalse(host.hasMarkedText)
        XCTAssertEqual(host.caret, "前の文章。今日は".utf16.count)
        XCTAssertTrue(applier.verifyTail(committed: "今日は"))
    }

    func testPartialCommitFromCaretAtStartDoesNotErasePrecedingText() {
        let host = TextViewHost(initialText: "前")
        host.ignoreAdjust = true
        let applier = makeApplier(host)
        applier.setMarked("今日はいい天気", cursor: 0)
        applier.commit("今日は")
        applier.setMarked("いいてんき", cursor: 0)
        applier.commit("いい天気")
        XCTAssertEqual(host.text, "前今日はいい天気")
        XCTAssertFalse(host.hasMarkedText)
    }

    func testMarkedCursorIsAlwaysAtEndWhileConverting() {
        XCTAssertEqual(HostCompositionApplier.markedCursor(coreCursor: 0, text: "きょう", converting: true), 3)
        XCTAssertEqual(HostCompositionApplier.markedCursor(coreCursor: 1, text: "きょう", converting: true), 3)
        XCTAssertEqual(HostCompositionApplier.markedCursor(coreCursor: 1, text: "きょう", converting: false), 1)
        XCTAssertEqual(HostCompositionApplier.markedCursor(coreCursor: 99, text: "きょう", converting: false), 3)
        XCTAssertEqual(HostCompositionApplier.markedCursor(coreCursor: -2, text: "きょう", converting: false), 0)
    }

    // MARK: (d) 連続する setMarked の更新

    func testConsecutiveMarkedUpdatesReplaceTheMarkedRange() {
        let host = TextViewHost(initialText: "前")
        let applier = makeApplier(host)
        for (text, expected) in [("k", "前k"), ("き", "前き"), ("きょ", "前きょ"), ("きょう", "前きょう")] {
            applier.setMarked(text, cursor: text.utf16.count)
            XCTAssertEqual(host.text, expected)
            XCTAssertEqual(host.markedString, text)
        }
        // カーソル位置だけの更新
        applier.setMarked("きょう", cursor: 1)
        XCTAssertEqual(host.text, "前きょう")
        applier.clear()
        XCTAssertEqual(host.text, "前")
        XCTAssertFalse(host.hasMarkedText)
        applier.setMarked("あ", cursor: 1)
        XCTAssertEqual(host.text, "前あ")
    }

    func testKeepInHostLeavesTextWithoutUnderline() {
        let host = TextViewHost()
        let applier = makeApplier(host)
        applier.setMarked("かな", cursor: 2)
        applier.keepInHost()
        XCTAssertEqual(host.text, "かな")
        XCTAssertFalse(host.hasMarkedText)
        XCTAssertEqual(applier.shownMarked, "")
    }

    // MARK: (e) 確定の方式 `.insert` / `.mark`

    private let replacingMethods: [HostCompositionApplier.CommitMethod] = [.insert, .mark]

    func testDefaultCommitMethodIsInsert() {
        XCTAssertEqual(HostCompositionApplier().commitMethod, .insert)
    }

    func testFullCommitOnlyWithReplacingMethods() {
        for method in replacingMethods {
            let host = TextViewHost()
            let applier = makeApplier(host, method: method)
            applier.setMarked("きょうはてんき", cursor: 7)
            applier.commit("今日は天気")
            XCTAssertEqual(host.text, "今日は天気", method.rawValue)
            XCTAssertFalse(host.hasMarkedText, method.rawValue)
            XCTAssertEqual(host.caret, "今日は天気".utf16.count, method.rawValue)
            XCTAssertTrue(applier.verifyTail(committed: "今日は天気"), method.rawValue)
        }
    }

    func testPartialThenFullCommitWithReplacingMethodsDoesNotDuplicate() {
        for method in replacingMethods {
            let host = TextViewHost()
            let applier = makeApplier(host, method: method)
            applier.setMarked("今日はいい天気ですね", cursor: 10)
            applier.commit("今日は")
            applier.setMarked("いいてんきですね", cursor: 8)
            XCTAssertEqual(host.text, "今日はいいてんきですね", method.rawValue)
            XCTAssertEqual(host.markedString, "いいてんきですね", method.rawValue)
            applier.commit("いい天気ですね")
            XCTAssertEqual(host.text, "今日はいい天気ですね", method.rawValue)
            XCTAssertFalse(host.hasMarkedText, method.rawValue)
        }
    }

    func testCommitAfterExistingTextWithReplacingMethodsKeepsPrecedingText() {
        for method in replacingMethods {
            let host = TextViewHost(initialText: "こんにちは。")
            let applier = makeApplier(host, method: method)
            applier.setMarked("きょう", cursor: 3)
            applier.commit("今日")
            XCTAssertEqual(host.text, "こんにちは。今日", method.rawValue)
            XCTAssertFalse(host.hasMarkedText, method.rawValue)
            XCTAssertEqual(host.caret, "こんにちは。今日".utf16.count, method.rawValue)
        }
    }

    func testCommitFromCaretAtStartWithReplacingMethodsKeepsPrecedingText() {
        for method in replacingMethods {
            let host = TextViewHost(initialText: "前の文章。")
            host.ignoreAdjust = true
            let applier = makeApplier(host, method: method)
            applier.setMarked("きょうは", cursor: 0)
            XCTAssertEqual(host.caret, "前の文章。".utf16.count, "キャレットが変換中の先頭にある (\(method.rawValue))")
            applier.commit("今日は")
            XCTAssertEqual(host.text, "前の文章。今日は", "手前の文字が消えない (\(method.rawValue))")
            XCTAssertFalse(host.hasMarkedText, method.rawValue)
        }
    }

    func testVerifyTailReportsMismatch() {
        let host = TextViewHost()
        let applier = makeApplier(host)
        applier.commit("今日は")
        host.textView.insertText("余分") // 想定外の本文の変化
        XCTAssertFalse(applier.verifyTail(committed: "今日は"))
    }

    // MARK: (f) 本文との食い違いの検出と破棄（Discord で送信後に入力欄が空にされる）

    private func evaluate(
        marked: String = "w", cursor: Int? = nil, before: String?, hasText: Bool?,
        pending: Bool = false, since: TimeInterval = 10
    ) -> HostDivergence.Verdict {
        HostDivergence.evaluate(
            shownMarked: marked, shownCursor: cursor ?? marked.utf16.count, before: before, hasText: hasText,
            hasPending: pending, sinceLastOperation: since
        )
    }

    func testDivergenceDetectsEmptiedHost() {
        XCTAssertTrue(evaluate(before: "", hasText: false).isDiverged)
        XCTAssertTrue(evaluate(before: nil, hasText: false).isDiverged)
        // 本文が残っている（hasText=true）なら、文脈が食い違って見えても破棄しない
        XCTAssertFalse(evaluate(before: "", hasText: true).isDiverged)
        XCTAssertFalse(evaluate(marked: "わたし", before: "こんにちは", hasText: true).isDiverged)
    }

    func testDivergenceConsistentCases() {
        XCTAssertEqual(evaluate(before: "w", hasText: true), .consistent)
        XCTAssertEqual(evaluate(before: "こんにちはw", hasText: true), .consistent)
        // キャレットが変換中の途中なら、キャレットまでが手前の末尾になる
        XCTAssertEqual(evaluate(marked: "きょう", cursor: 1, before: "今日き", hasText: true), .consistent)
        // 切り詰められた短い文脈でも、変換中の末尾と一致していれば矛盾しない
        XCTAssertEqual(evaluate(marked: "きょうはいい", before: "いい", hasText: true), .consistent)
    }

    func testDivergenceUndecidableCases() {
        // 反映待ち・自分の操作の直後・文脈が取れない・キャレットが先頭では破棄しない
        XCTAssertEqual(evaluate(before: "", hasText: false, pending: true), .undecidable("pending"))
        XCTAssertEqual(evaluate(before: "", hasText: false, since: 0.05), .undecidable("grace"))
        XCTAssertEqual(evaluate(before: nil, hasText: nil), .undecidable("hasText=nil"))
        XCTAssertEqual(evaluate(before: "", hasText: nil), .undecidable("hasText=nil"))
        XCTAssertEqual(evaluate(before: nil, hasText: true), .undecidable("hasText=true before=nil"))
        XCTAssertEqual(evaluate(before: "", hasText: true), .undecidable("hasText=true before does not end with shownMarked"))
        XCTAssertEqual(evaluate(marked: "き", cursor: 0, before: "", hasText: true), .undecidable("caret at start"))
        // 変換中が無ければ常に矛盾しない
        XCTAssertEqual(evaluate(marked: "", before: "", hasText: false), .consistent)
        // 猶予の境界
        XCTAssertTrue(evaluate(before: "", hasText: false, since: HostDivergence.graceInterval).isDiverged)
    }

    private var later: Date { Date().addingTimeInterval(HostDivergence.graceInterval + 1) }

    /// textDidChange 経由: 本文が外部から空にされたら applier の状態だけを破棄し、ホストには何もしない
    func testExternalClearDiscardsApplierState() {
        let host = TextViewHost()
        let applier = makeApplier(host, method: .insert)
        applier.setMarked("w", cursor: 1)
        host.externalReplace(with: "")
        XCTAssertTrue(applier.discardIfDiverged(trigger: "textDidChange", now: later))
        XCTAssertEqual(applier.shownMarked, "")
        XCTAssertEqual(host.text, "", "ホストには何も挿入しない")
        // 次の入力は新しい変換中として入る（前の「w」が残らない）
        applier.setMarked("あ", cursor: 1)
        XCTAssertEqual(host.text, "あ")
        XCTAssertEqual(applier.shownMarked, "あ")
        // 破棄済みなので、もう一度確かめても何も起きない
        XCTAssertFalse(applier.discardIfDiverged(trigger: "key", now: later))
    }

    /// textDidChange が来ないケース: キー入力直前の確認でも同じく破棄される（同じ関数を直前に呼ぶ）
    func testExternalClearDiscardedBeforeNextKeyWithoutTextDidChange() {
        let host = TextViewHost()
        host.externalReplace(with: "前の文")
        let applier = makeApplier(host, method: .mark)
        applier.setMarked("w", cursor: 1)
        host.externalReplace(with: "")
        host.hasTextOverride = .some(false)
        XCTAssertTrue(applier.discardIfDiverged(trigger: "key", now: later))
        XCTAssertEqual(applier.shownMarked, "")
        XCTAssertEqual(host.text, "")
    }

    func testNoDiscardWhilePendingOrRightAfterOwnOperation() {
        let host = TextViewHost()
        let applier = HostCompositionApplier(host: host, deferResumeAfterCommit: true, verifyDelay: nil)
        applier.commitMethod = .insert
        applier.setMarked("きょう", cursor: 3)
        applier.commit("今日")
        // 確定直後の再開待ち（pending）: ホストの本文が確定した文字だけでも破棄しない
        applier.setMarked("は", cursor: 1)
        XCTAssertFalse(applier.discardIfDiverged(trigger: "key", now: later))
        applier.flushPending()
        let rightAfter = Date()
        // 自分の操作の直後（猶予中）は、本文が空に見えても破棄しない
        host.externalReplace(with: "")
        XCTAssertFalse(applier.discardIfDiverged(trigger: "textDidChange", now: rightAfter))
        XCTAssertEqual(applier.shownMarked, "は")
    }

    func testNoDiscardWhenContextUndecidable() {
        let host = TextViewHost()
        let applier = makeApplier(host, method: .insert)
        applier.setMarked("w", cursor: 1)
        host.contextOverride = .some(nil)
        host.hasTextOverride = .some(nil)
        XCTAssertFalse(applier.discardIfDiverged(trigger: "key", now: later))
        XCTAssertEqual(applier.shownMarked, "w")
    }

    /// 回帰（Build 86）: 長い未確定文字列の入力中、文脈が空・マーク抜き・切り詰め・古い値でも破棄しない
    func testLongCompositionIsNeverDiscardedWhenHostHasText() {
        let long = String(repeating: "きょうはいいてんきですね", count: 3) // 36 文字
        let contexts = ["", "前の文章。", String(long.prefix(10)), "ふるいぶんしょう"]
        for context in contexts {
            let host = TextViewHost(initialText: "前文")
            let applier = makeApplier(host, method: .insert)
            applier.setMarked(long, cursor: long.utf16.count)
            let textBefore = host.text
            host.contextOverride = .some(context)
            host.hasTextOverride = .some(true)
            XCTAssertFalse(applier.discardIfDiverged(trigger: "key", now: later), "context=\(context)")
            XCTAssertFalse(applier.discardIfDiverged(trigger: "textDidChange", now: later), "context=\(context)")
            XCTAssertEqual(applier.shownMarked, long)
            XCTAssertEqual(host.text, textBefore)
            XCTAssertEqual(host.markedString, long)
        }
    }

    /// Discord 送信で欄が空になったケース: textDidChange の有無によらず破棄され、次の入力に前の文字が混ざらない
    func testEmptiedHostIsDiscardedAndNextInputIsClean() {
        for trigger in ["textDidChange", "key"] {
            let host = TextViewHost()
            let applier = makeApplier(host, method: .insert)
            applier.setMarked("w", cursor: 1)
            host.externalReplace(with: "")
            XCTAssertTrue(applier.discardIfDiverged(trigger: trigger, now: later), trigger)
            XCTAssertEqual(applier.shownMarked, "", trigger)
            applier.setMarked("あ", cursor: 1)
            XCTAssertEqual(host.text, "あ", trigger)
        }
    }

    func testNormalContinuousInputAndPartialCommitStayConsistent() {
        for method in [HostCompositionApplier.CommitMethod.insert, .mark, .delete] {
            let host = TextViewHost(initialText: "前文")
            let applier = makeApplier(host, method: method)
            applier.setMarked("k", cursor: 1)
            XCTAssertFalse(applier.discardIfDiverged(trigger: "key", now: later))
            applier.setMarked("きょうはいいてんき", cursor: 9)
            XCTAssertFalse(applier.discardIfDiverged(trigger: "textDidChange", now: later))
            // 部分確定（残りは変換中のまま）
            applier.commit("今日は")
            applier.setMarked("いいてんき", cursor: 5)
            XCTAssertFalse(applier.discardIfDiverged(trigger: "key", now: later), "\(method)")
            XCTAssertEqual(applier.shownMarked, "いいてんき")
            XCTAssertEqual(host.text, "前文今日はいいてんき", "\(method)")
            // 候補選択（変換中の文字列の差し替え）
            applier.setMarked("いい天気", cursor: 4)
            XCTAssertFalse(applier.discardIfDiverged(trigger: "textDidChange", now: later))
            applier.commit("いい天気")
            XCTAssertEqual(host.text, "前文今日はいい天気", "\(method)")
            XCTAssertEqual(applier.shownMarked, "")
        }
    }
}
