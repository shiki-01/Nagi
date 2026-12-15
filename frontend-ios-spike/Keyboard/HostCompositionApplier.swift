import Foundation
import UIKit

/// ホストアプリのテキスト入力欄への操作（`UIInputViewController` が実装する）
protocol KeyboardHost: AnyObject {
    func hostInsertText(_ text: String)
    func hostDeleteBackward()
    /// 変換中の文字列（下線付き）を表示する。`cursor` はその中のカーソル位置（UTF-16）
    func hostSetMarkedText(_ text: String, cursor: Int)
    /// 変換中の表示を消す（確定した文字列は別に `hostInsertText` で入れる）
    func hostClearMarkedText()
    /// 変換中の範囲を確定扱いにする（文字は消さない）
    func hostUnmarkText()
    /// カーソル移動（文字数単位）
    func hostAdjustCursor(by offset: Int)
    func hostAdvanceToNextInputMode()
    /// キーボードを閉じる
    func hostDismissKeyboard()
    /// カーソル手前のテキスト（`documentContextBeforeInput`。変換中の文字列を含みうる）
    func hostContextBeforeInput() -> String?
    /// カーソル後ろのテキスト（`documentContextAfterInput`。診断ログ用。取れなければ nil）
    func hostContextAfterInput() -> String?
    /// 入力欄で選択中のテキスト（`selectedText`、iOS 16+。再変換に使う。取れなければ nil）
    func hostSelectedText() -> String?
    /// 入力欄に本文があるか（`textDocumentProxy.hasText`。取れなければ nil）
    func hostHasText() -> Bool?
    /// パスワード欄など、学習・文脈の送信・ログを止めるべき入力欄か
    func hostIsSecure() -> Bool
    /// 入力欄のキーボードの種類（`keyboardType`。レイアウトの自動選択に使う。取れなければ nil）
    func hostKeyboardType() -> UIKeyboardType?
    /// 入力欄の改行キーの種類（`returnKeyType`。改行キーの表示に使う。取れなければ nil）
    func hostReturnKeyType() -> UIReturnKeyType?
    /// フルアクセス（`hasFullAccess`）が有効か。クリップボードを読めるかの前提
    func hostHasFullAccess() -> Bool
    /// 入力欄が自動修正を断っているか（`autocorrectionType == .no`。英字の自動修正を止める。H-146）
    func hostAutocorrectionDisabled() -> Bool
}

extension KeyboardHost {
    /// 既定は取れない（テスト用のホストなど）
    func hostContextAfterInput() -> String? { nil }
    func hostSelectedText() -> String? { nil }
    func hostHasText() -> Bool? { nil }
    func hostKeyboardType() -> UIKeyboardType? { nil }
    func hostReturnKeyType() -> UIReturnKeyType? { nil }
    func hostHasFullAccess() -> Bool { false }
    func hostAutocorrectionDisabled() -> Bool { false }
}

/// 変換中の文字列（`shownMarked`）とホストの本文の食い違いの判定（純粋関数）。
///
/// Discord（React Native）などは、送信時に入力欄を空にしたり書き換えたりするが、`textDidChange` が届かない
/// ことがあり、キーボード側（コア・applier）に未確定の文字列だけが残る（「w」を送信した後に「a」を打つと「わ」になる）。
/// 本文が空であると確認できたときだけ破棄する。それ以外（本文が残っている・確認できない）は安全側で破棄しない。
enum HostDivergence {
    /// 自分のホスト操作（setMarkedText / insertText 等）の直後に、本文の反映を待つ猶予（秒）。
    /// ホストへの反映と `documentContextBeforeInput` / `hasText` の更新は非同期の XPC で、数十 ms〜百数十 ms 遅れる
    /// （既存の `scheduleVerify` は 0.3 秒後に確かめる）。この間は「本文が空に見える」のが自分の操作の途中経過でありうるので判定しない。
    /// 一方、送信ボタンなどの外部操作のあと次のキーを打つまでは通常これより長いので、次のキーでは確実に効く。
    static let graceInterval: TimeInterval = 0.4

    enum Verdict: Equatable {
        /// ホストの本文と矛盾しない
        case consistent
        /// 判断できない（猶予中・反映待ち・文脈が取れない）。破棄しない。理由はログ用
        case undecidable(String)
        /// 食い違いを確認できた。理由はログ用
        case diverged(String)

        var isDiverged: Bool {
            if case .diverged = self { return true }
            return false
        }
    }

    /// - Parameters:
    ///   - shownMarked / shownCursor: applier が表示している（べき）変換中の文字列とカーソル位置（UTF-16）
    ///   - before: `documentContextBeforeInput`（取れなければ nil）
    ///   - hasText: `hasText`（取れなければ nil）
    ///   - hasPending: 反映待ちの setMarkedText があるか
    ///   - sinceLastOperation: 自分の最後のホスト操作からの経過秒
    static func evaluate(
        shownMarked: String, shownCursor: Int, before: String?, hasText: Bool?,
        hasPending: Bool, sinceLastOperation: TimeInterval
    ) -> Verdict {
        if shownMarked.isEmpty { return .consistent }
        // 反映待ちの間は、ホストにまだ送っていない（本文に無くて当然）
        if hasPending { return .undecidable("pending") }
        if sinceLastOperation < graceInterval { return .undecidable("grace") }
        // 破棄してよいのは、ホストの入力欄に 1 文字も本文が無いと確認できたときだけ（変換中の文字列は残りえない）。
        // それ以外は、`documentContextBeforeInput` が変換中の文字列を含まない・空・古い・切り詰められた値を返しうる
        // （長文・行の折り返し・非同期の更新）ので、食い違いに見えても破棄しない。
        // 破棄してホスト側の markedTextRange だけが残ると、次の setMarkedText が長文ごと上書きして本文が消える。
        switch hasText {
        case false?: return .diverged("hasText=false")
        case nil: return .undecidable("hasText=nil")
        case true?: break
        }
        guard let before = before else { return .undecidable("hasText=true before=nil") }
        // キャレットまでの変換中の文字列。キャレットが先頭（0）なら手前には何も要求されないので判断できない
        let units = Array(shownMarked.utf16)
        let upTo = min(max(shownCursor, 0), units.count)
        let expected = String(decoding: units[0..<upTo], as: UTF16.self)
        if expected.isEmpty { return .undecidable("caret at start") }
        if before.hasSuffix(expected) { return .consistent }
        // 文脈が切り詰められて expected より短いときは、文脈が expected の末尾と一致していれば矛盾しない
        if !before.isEmpty, before.count < expected.count, expected.hasSuffix(before) { return .consistent }
        return .undecidable("hasText=true before does not end with shownMarked")
    }
}

/// 変換中の文字列（マーク）と確定の手順をホストへ適用する。
///
/// `textDocumentProxy.setMarkedText` は非同期の XPC で、直前の `unmarkText` / `deleteBackward` / `insertText`
/// の直後に作った変換中の範囲をホスト側が追跡できず、次の `setMarkedText` による置換が効かないことが実機で起きた
/// （部分確定のあとの全文確定で、変換中のはずの文字が平文で残って二重になる）。
/// その対策として確定を「範囲を確定扱いにする → 表示中の文字数だけ deleteBackward → insertText」の決定的な手順
/// （`.delete`）にしたが、実機では手前の本文を消すことがあった（UITextView のテストでは再現しない）。
/// 失敗しても本文を消さない `.insert`（insertText だけで変換中の範囲を置き換える）を既定にし、
/// 方式は設定 `keyboard.commit_method` で切り替えられるようにする（診断用）。
final class HostCompositionApplier {
    /// 変換中の文字列がある状態での確定の方式
    enum CommitMethod: String {
        /// `insertText` だけ（UITextInput の insertText は変換中の範囲を置き換えて確定する）
        case insert
        /// 確定文字列を `setMarkedText`（キャレットは末尾）で入れてから `unmarkText`
        case mark
        /// 範囲を確定扱いにしてから表示中の文字数だけ消して入れる（旧方式）
        case delete
    }

    weak var host: KeyboardHost?
    /// 確定の方式（`KeyboardModel` が設定から入れる）
    var commitMethod: CommitMethod = .insert

    /// ホストに表示している（べき）変換中の文字列とカーソル位置（UTF-16）。
    /// 確定直後の再開を遅らせている間は、ホストへの反映が済んでいなくてもこの値が最新
    private(set) var shownMarked = ""
    private(set) var shownCursor = 0

    /// 確定の直後に変換中を再開する `setMarkedText` を、メインキューを 1 周遅らせてから送るか
    private let deferResumeAfterCommit: Bool
    /// 確定後に本文の末尾を確かめるまでの時間（秒）。nil なら確かめない
    private let verifyDelay: TimeInterval?

    /// 反映待ちの `setMarkedText`
    private var pending: (text: String, cursor: Int)?
    /// 確定の直後（同じメインキューの 1 周の間）か
    private var justCommitted = false
    /// 操作の通し番号。遅延した検証が、その後の操作で無効になったかの判定に使う
    private var operationCount = 0
    /// 自分の最後のホスト操作の時刻（食い違い判定の猶予に使う）
    private var lastOperationAt = Date.distantPast
    /// 直近の確定（診断ログ用。`commit_method` ごとの挙動の比較）
    private var lastCommitInfo: (method: CommitMethod, length: Int, at: Date)?

    private func noteOperation() {
        operationCount += 1
        lastOperationAt = Date()
    }

    init(host: KeyboardHost? = nil, deferResumeAfterCommit: Bool = true, verifyDelay: TimeInterval? = 0.3) {
        self.host = host
        self.deferResumeAfterCommit = deferResumeAfterCommit
        self.verifyDelay = verifyDelay
    }

    private var isSecure: Bool { host?.hostIsSecure() ?? false }

    /// ログ用の `hasText`（取れなければ "?"）
    private var hasTextLabel: String {
        switch host?.hostHasText() {
        case .some(true): return "true"
        case .some(false): return "false"
        default: return "?"
        }
    }

    private func quote(_ text: String) -> String {
        DiagLog.quote(text, redact: isSecure)
    }

    // MARK: - 変換中の表示

    /// ホストへ渡す `setMarkedText` のキャレット位置（UTF-16）。
    /// 変換中（注目文節あり）はコアの cursor に関わらず常に末尾（確定時にキャレットが手前に残らないように）。
    /// 入力中は、コアの cursor を編集カーソルとして使う
    static func markedCursor(coreCursor: Int, text: String, converting: Bool) -> Int {
        let end = text.utf16.count
        return converting ? end : min(max(coreCursor, 0), end)
    }

    /// 変換中の文字列を表示・更新する
    func setMarked(_ text: String, cursor: Int) {
        noteOperation()
        if deferResumeAfterCommit && justCommitted {
            // 確定（unmark / delete / insert）の直後の最初の setMarked は、ホストが範囲を追跡できず不安定になりうる。
            // メインキューを 1 周遅らせて送る（その間に別の操作が来たら flush で先に反映する）
            DiagLog.log("host setMarked deferred \(quote(text)) cursor=\(cursor)")
            pending = (text, cursor)
            DispatchQueue.main.async { [weak self] in self?.flushPending() }
        } else {
            pending = nil
            DiagLog.log("host setMarked \(quote(text)) cursor=\(cursor)")
            host?.hostSetMarkedText(text, cursor: cursor)
        }
        shownMarked = text
        shownCursor = cursor
    }

    /// 変換中の表示を消す（変換中の文字列が空になった）
    func clear() {
        noteOperation()
        if pending != nil {
            // まだホストに送っていないので、捨てるだけでよい
            DiagLog.log("host clearMarked (pending dropped)")
            pending = nil
        } else {
            DiagLog.log("host clearMarked")
            host?.hostClearMarkedText()
        }
        shownMarked = ""
        shownCursor = 0
    }

    /// 変換中の文字列を、下線を外して本文に残す（確定扱い。文字は消さない）
    func keepInHost() {
        flushPending()
        guard !shownMarked.isEmpty else { return }
        noteOperation()
        DiagLog.log("keep preedit in host len=\(shownMarked.count)")
        host?.hostUnmarkText()
        shownMarked = ""
        shownCursor = 0
    }

    /// 入力欄そのものが切り替わった。前の欄に入っている文字は確定扱いなので、ホストには何もしない
    func reset() {
        noteOperation()
        if pending != nil { DiagLog.log("host pending dropped (document changed)") }
        pending = nil
        shownMarked = ""
        shownCursor = 0
    }

    // MARK: - 確定

    /// `text` を確定する。変換中の文字列があれば、それを `text` に置き換える（部分確定・全文確定とも同じ手順。方式は `commitMethod`）。
    /// 呼び出し側は、残りの変換中があれば確定の後に `setMarked` で入れる
    func commit(_ text: String) {
        guard !text.isEmpty else { return }
        flushPending()
        noteOperation()
        if shownMarked.isEmpty {
            DiagLog.log("host insertText \(quote(text))")
            host?.hostInsertText(text)
        } else {
            let end = shownMarked.utf16.count
            if DiagLog.isEnabled {
                // 確定前のホストの文脈（手前の本文が消える不具合の切り分け用）
                let before = String((host?.hostContextBeforeInput() ?? "").suffix(8))
                let after = String((host?.hostContextAfterInput() ?? "").prefix(4))
                DiagLog.log("host commit \(quote(text)) method=\(commitMethod.rawValue) delete=\(shownMarked.count) hasText=\(hasTextLabel) cursor=\(shownCursor)/\(end) shownMarked=\(quote(shownMarked)) before=\(quote(before)) after=\(quote(after))")
            }
            switch commitMethod {
            case .insert:
                // 変換中の範囲を確定文字列で置き換えて確定する。失敗しても手前の本文は消さない
                host?.hostInsertText(text)
            case .mark:
                // 確定文字列を変換中として入れ（キャレットは末尾）、下線を外す
                host?.hostSetMarkedText(text, cursor: text.utf16.count)
                host?.hostUnmarkText()
            case .delete:
                // キャレットが変換中の文字列の途中（先頭など）にあると、後ろへ消すと手前の本文を削ってしまう。
                // adjustTextPosition は実機で非同期に効くため頼らず、同じ文字列の setMarkedText（置換範囲が同じ）で
                // キャレットを末尾へ置いてから確定する
                if shownCursor != end {
                    host?.hostSetMarkedText(shownMarked, cursor: end)
                }
                // 範囲を確定扱いにして平文にする
                host?.hostUnmarkText()
                for _ in 0..<shownMarked.count { host?.hostDeleteBackward() }
                host?.hostInsertText(text)
            }
        }
        let hadMarked = !shownMarked.isEmpty
        shownMarked = ""
        shownCursor = 0
        lastCommitInfo = (commitMethod, text.utf16.count, Date())
        if DiagLog.isEnabled {
            logSnapshot("host commit done hadMarked=\(hadMarked) len=\(text.utf16.count)")
        }
        justCommitted = true
        DispatchQueue.main.async { [weak self] in self?.justCommitted = false }
        scheduleVerify(committed: text)
    }

    /// 反映待ちの `setMarked` があれば今すぐホストへ送る
    func flushPending() {
        guard let p = pending else { return }
        pending = nil
        lastOperationAt = Date()
        DiagLog.log("host setMarked (flushed) \(quote(p.text)) cursor=\(p.cursor)")
        host?.hostSetMarkedText(p.text, cursor: p.cursor)
    }

    /// applier を通らずにホストを操作した（`KeyboardModel` の直接の insertText / deleteBackward）。
    /// 確定後の照合を、その後の操作で無効になったものとして扱わせる
    func noteExternalOperation() {
        noteOperation()
    }

    // MARK: - 本文の整合の確認

    /// 変換中の文字列がホストの本文と食い違っていれば（外部から本文が書き換えられた・空にされた）、
    /// **ホストには何もせず**この applier の内部状態だけを破棄して true を返す。コアの破棄は呼び出し側が行う。
    /// 判定は `HostDivergence.evaluate`（反映待ち・自分の操作の直後・判断不能のときは破棄しない）。
    /// - Parameter trigger: ログ用（`textDidChange` / `key`）
    @discardableResult
    func discardIfDiverged(trigger: String, now: Date = Date()) -> Bool {
        guard !shownMarked.isEmpty, let host = host else { return false }
        let verdict = HostDivergence.evaluate(
            shownMarked: shownMarked, shownCursor: shownCursor,
            before: host.hostContextBeforeInput(), hasText: host.hostHasText(),
            hasPending: pending != nil, sinceLastOperation: now.timeIntervalSince(lastOperationAt)
        )
        switch verdict {
        case .consistent:
            return false
        case .undecidable(let reason):
            if DiagLog.isEnabled { logSnapshot("host divergence check trigger=\(trigger) skipped(\(reason))", now: now) }
            return false
        case .diverged(let reason):
            if DiagLog.isEnabled { logSnapshot("host DIVERGED trigger=\(trigger) reason=\(reason) -> discard state", now: now) }
            // ホストには触らない（本文は既に外部が書き換えている）
            pending = nil
            shownMarked = ""
            shownCursor = 0
            justCommitted = false
            lastCommitInfo = nil
            return true
        }
    }

    /// 診断ログ: 確定・`textDidChange`・食い違い検出・キー処理直前の状態（`commit_method` の `insert` / `mark` の比較用）。
    /// パスワード欄などでは `shownMarked` と本文の内容を伏せる（長さだけ）
    func logSnapshot(_ label: String, now: Date = Date()) {
        guard DiagLog.isEnabled else { return }
        let hasText = hasTextLabel
        let before = host?.hostContextBeforeInput()
        let beforeText = before.map { "\(quote(String($0.suffix(8)))) beforeLen=\($0.utf16.count)" } ?? "nil"
        let pendingLabel = pending.map { "\($0.text.utf16.count)u16" } ?? "none"
        var commit = ""
        if let info = lastCommitInfo {
            commit = " lastCommit(method=\(info.method.rawValue) len=\(info.length) ago=\(Int(now.timeIntervalSince(info.at) * 1000))ms)"
        }
        DiagLog.log("\(label) commit_method=\(commitMethod.rawValue) shownMarked=\(quote(shownMarked)) cursor=\(shownCursor) pending=\(pendingLabel) hasText=\(hasText) before=\(beforeText)\(commit)")
    }

    private func scheduleVerify(committed: String) {
        guard let delay = verifyDelay else { return }
        let count = operationCount
        DispatchQueue.main.asyncAfter(deadline: .now() + delay) { [weak self] in
            guard let self = self, self.operationCount == count else { return }
            self.logSnapshot("host verify")
            _ = self.verifyTail(committed: committed)
        }
    }

    /// 確定の直後に、ホストの本文の末尾が期待どおり（確定した文字列 + キャレットまでの変換中の文字列）かを確かめる。
    /// ずれていれば `host MISMATCH` を記録して false を返す。確かめられない（文脈が取れない・反映待ちがある）ときは true
    @discardableResult
    func verifyTail(committed: String) -> Bool {
        guard pending == nil, let host = host, let context = host.hostContextBeforeInput() else { return true }
        let units = Array(shownMarked.utf16)
        let upTo = min(max(shownCursor, 0), units.count)
        let expected = committed + String(decoding: units[0..<upTo], as: UTF16.self)
        if context.hasSuffix(expected) {
            DiagLog.log("host verify ok tail=\(quote(expected))")
            return true
        }
        let actual = String(context.suffix(max(expected.count, 1) + 4))
        DiagLog.log("host MISMATCH expected tail=\(quote(expected)) actual tail=\(quote(actual)) shownMarked=\(quote(shownMarked))")
        return false
    }
}
