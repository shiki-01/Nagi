import SwiftUI
import UIKit

/// 候補バーに出す候補 1 つ
struct CandidateItem: Identifiable {
    let id: Int
    let surface: String
    /// 入力中（変換前）の候補で、先頭の何文字分の読みを置き換えるか。nil は読み全体
    let covers: Int?
    /// 曖昧入力（タイプミス補正）の候補の「もしかして: かんじ」表示。補正候補でなければ nil
    var hint: String? = nil
    /// グライド入力（なぞり入力）の候補の「なぞり: かんじ」表示。なぞりの候補でなければ nil
    var glideHint: String? = nil
    /// 英字入力の予測候補（H-146）のとき、選んだら入れる語（`surface` は表示用で、引用符が付くことがある）
    var englishText: String? = nil
}

/// グライド入力の軌跡の描画用の状態。軌跡の更新だけで再描画が起きるよう、`KeyboardModel` とは別の ObservableObject にする
/// （キー全体のビューを毎フレーム作り直さない）。座標はキー領域のローカル座標
final class GlideTrailState: ObservableObject {
    @Published private(set) var points: [CGPoint] = []

    func set(_ samples: [GlideSample]) {
        points = samples.map { CGPoint(x: $0.x, y: $0.y) }
    }

    func clear() {
        if !points.isEmpty { points = [] }
    }
}

/// 英字のシフトの状態
enum ShiftState {
    /// 小文字
    case off
    /// 次の 1 文字だけ大文字
    case once
    /// Caps Lock（解除するまで大文字）
    case caps
}

/// キーボードの状態と操作。ロジック（文字の決定・変換・確定）はコアが持ち、ここはキー操作をコアへ送り、
/// 返ってきた描画差分（確定・プリエディット・候補）をホストと画面に反映するだけにする
final class KeyboardModel: ObservableObject {
    /// プロセスで 1 つのモデル（とコア）。同じプロセス内で `UIInputViewController` が作り直されても、
    /// コア（LLM 込み）を新しく作らずにこれを引き継ぐ（旧インスタンスと二重に持たない）。メインスレッドからのみ読み書きする
    nonisolated(unsafe) static var processShared: KeyboardModel?

    /// 変換中の文字列（候補バーの左に出す）
    @Published private(set) var preedit = ""
    /// 変換中の文節 1 つ（候補バーで注目文節を区別して出す）
    struct PreeditPart: Identifiable {
        let id: Int
        let text: String
        let focused: Bool
        /// 複数文節の選択範囲（`PreeditView.selection`）に含まれるか
        var selected: Bool = false
    }
    /// 変換中（注目文節あり）の文節列。変換中でなければ空
    @Published private(set) var preeditParts: [PreeditPart] = []
    /// 候補
    @Published private(set) var candidates: [CandidateItem] = []
    /// 候補が確定直後の次語予測か（候補バーで薄く区別し、展開パネルは開かない）
    @Published private(set) var isNextWordCandidates = false
    /// 候補の一覧を広げているか（候補が無くなれば自動で閉じる）
    @Published var isExpanded = false
    /// 選択中の候補（なければ -1）
    @Published private(set) var selectedCandidate = -1
    /// 候補バーの候補が英字入力の予測候補か（H-146。展開パネルは使わない）
    @Published private(set) var isEnglishSuggestions = false
    /// 英字入力: 自分で入れた文字から追った、カーソル直前のテキストの末尾（ホストの文脈は遅れることがあるため。
    /// 外部の変更・入力欄の切替のたびにホストの文脈から取り直す。入力内容なのでログには出さない）
    private var englishBuffer = ""
    /// 英字入力: 候補を出している語と、その自動修正の対象
    private var englishWord = ""
    private var englishAutocorrectTarget: String?
    /// 英字入力: 直前に適用した自動修正（直後の ⌫ で取り消す）
    private var englishUndo: EnglishAutocorrectUndo?
    /// 表示中のレイアウト（JSON から読んだもの。`Shared/KeyboardLayout.swift`）
    @Published private(set) var layoutDef: KeyboardLayoutDef {
        didSet {
            // 見た目の解決結果はレイアウトごと。入れ替わったら捨て、スペースのドラッグ移動の状態も解除する
            lookCache.reset()
            visual.setSpaceDragOrigin(nil)
            // 背景画像の元データ（assets）。変わったときだけキャッシュを捨てる
            KeyImageCache.shared.setAssets(layoutDef.assets)
        }
    }
    /// 見た目の解決結果のメモ化（`Shared/KeyLookState.swift`）
    let lookCache = LookCache()
    /// キーボード全体で共有する見た目の状態（スペースのドラッグ移動の起点など）
    let visual = KeyboardVisualState()
    /// キー間・行間・外周の余白。設定 `keyboard.key_spacing_pt` を、レイアウトの `metrics` が上書きする
    var metrics: ResolvedMetrics {
        ResolvedMetrics.make(layoutDef.metrics, settingSpacing: NagiKeyMetrics.keySpacing)
    }
    /// グライド入力（なぞり入力）の軌跡の描画用の状態
    let glideTrail = GlideTrailState()
    /// コアの設定 `input.glide`（既定 false）。`refreshGlideSettingIfNeeded` が `get_settings` で読む
    @Published private(set) var glideSetting = false
    /// グライド入力の索引ファイル（`data/dict/nagi-glide.bin`）があるか。索引はホストアプリが作り、拡張は
    /// 読むだけでメモリ上には作らない（コアは `glideIndexFileOnly`。decisions.md H-84）。
    /// 無い間は `input.glide` がオンでもなぞりのジェスチャを無効のままにする（focusIn のたびに確かめる）
    @Published private(set) var glideIndexAvailable = false
    /// `glideSetting` を読み直す必要があるか（セッションを作り直した・`config.toml` を読み直したとき）
    private var glideSettingStale = true
    /// 進行中のストローク（指を置いてから離すまで）の軌跡。なぞりの対象でなければ nil
    private var glideTracker: GlideStrokeTracker?
    /// 進行中のストロークのレイアウト（軌跡を取ったレイアウトの識別子。`glide_input` の `layout_id`）
    private var glideLayoutId: String?
    /// 直近のストロークがなぞりと判定された。キー側の「離したときのタップ・ポップアップ選択」を 1 回だけ取り消す印
    /// （`takeGlideSwallowsRelease`）。次のストロークの開始でも降ろす
    private var glideSwallowsRelease = false
    /// 日本語入力の流れか（かなから数字・記号へ切り替えて来た間は true。数字・記号をコアに通すかの判定に使う）
    private var japaneseContext = true
    /// 英字のシフト（1 回で次の 1 文字、2 回連続で Caps Lock）
    @Published private(set) var shiftState: ShiftState = .off
    /// 画面に出すメッセージ（辞書が無いなど）
    @Published private(set) var message: String?
    /// 動作はするが画面に出しておきたい注意（設定の保存先を作れないなど）
    @Published private(set) var warning: String?
    /// 確定後の見直し（`retro_review`）の「もしかして: <修正案>」の提示。表示中でなければ nil
    @Published private(set) var retroReviewSurface: String?
    /// 再変換（`exp.reconvert`）の対象になっているホストの選択文字列。チップを出さないときは nil
    @Published private(set) var reconvertTarget: String?
    /// 単語登録の対象になっているホストの選択文字列。チップを出さないときは nil
    @Published private(set) var registerWordCandidate: String?
    /// 単語登録ビューを開いているか
    @Published private(set) var isRegisteringWord = false
    /// 単語登録ビューの内容（表記・読み・品詞）と結果の表示
    @Published var wordRegisterDraft = WordRegisterDraft()
    /// 単語登録ビューの結果（成功は緑、失敗は赤で出す）
    @Published private(set) var wordRegisterResult: WordRegisterResult?
    /// スタイル変換モデルが配置されているか（候補バーの ✨ の表示判定。focusIn で確かめ直す）
    @Published private(set) var styleModelAvailable = false
    /// スタイルのプリセット列（候補バーの ✨ で切り替える）を出しているか
    @Published var showingStylePicker = false
    /// コアが返した現在の入力モード（`extended_input_modes` を宣言しているので 6 種すべてが来る）
    @Published private(set) var currentInputMode: InputMode = .hiragana
    /// スタイル変換の進行中（`notify` の `style_pending`）。`style_done` で即消去する
    @Published private(set) var stylePendingMessage: String?
    /// スタイル変換の失敗（`notify` の `style_error`）など、一時的なエラーバナー。自動消去後は nil
    @Published private(set) var styleErrorMessage: String?
    /// iOS 固有の設定（`ios-settings.json`。focusIn のたびに読み直す）。
    /// 描画が参照する寸法は `NagiKeyMetrics.current` にも同じ値を入れる
    @Published private(set) var ios = NagiIOSSettings()

    /// クリップボードに文字列があるか（候補バーの「貼り付け」ボタンの表示判定）。
    /// 判定は `hasStrings` だけで行い、中身は読まない（読むとペーストの許可確認が出るため、タップ時のみ読む）
    @Published private(set) var clipboardHasText = false
    /// 改行キーに出す文字（入力欄の `returnKeyType` から。既定の改行なら nil でレイアウトのラベルのまま）
    @Published private(set) var returnKeyLabel: String?
    private var pasteboardObserver: NSObjectProtocol?

    // クリップボード履歴（docs/decisions.md H-69）。ページの表示内容はキー領域を置き換えて出す
    /// 履歴ページを開いているか
    @Published private(set) var isClipboardHistoryOpen = false
    /// 履歴ページの表示内容の種別（設定オフ・パスワード欄・空・項目あり）
    @Published private(set) var clipboardPageState = ClipboardPageState.empty
    /// 履歴ページに出す項目（`clipboardPageState == .items` のときだけ入る。パスワード欄・オフでは空）
    @Published private(set) var clipboardItems: [ClipboardItem] = []
    private let clipboardStore = ClipboardHistoryStore()

    weak var host: KeyboardHost? {
        didSet { applier.host = host }
    }
    /// ホストの変換中の文字列と確定の手順（`HostCompositionApplier`）。表示中の変換中の文字列もここが持つ
    private let applier = HostCompositionApplier()

    /// コアのセッション。メモリ警告やコアの異常で作り直す・手放すことがあるので var。nil のときはキーを直接ホストへ入れる
    private var session: NagiSession?
    private let store = SharedStore.shared
    /// OS の電源・熱・メモリ逼迫の状態をコアへ渡す
    private let environment = NagiEnvironmentReporter()
    /// コアを作り直すときに LLM を読み込まない（メモリ警告でコアが LLM を解放しなかった場合の最後の手段。
    /// このプロセスの間は辞書のみで動く）
    private var dictionaryOnly = false
    /// メモリ警告でコアが LLM を解放した（逼迫が解けて再読み込みされるまで、辞書のみ表示の注意を出す）
    private var llmReleasedByMemory = false
    /// 起動時に空きメモリが足りず、LLM を読み込まずに辞書のみで始めた（空きができたらコアを作り直して読み込む。H-26）
    private var llmDeferred = false
    /// キーボードを閉じる（`viewWillDisappear`）ときに `unload_model` で LLM を手放した（再表示で `reload_model`）
    private var llmSuspended = false
    /// キーボードが表示中か（`focusIn` で true、`suspendLLM` で false）
    private var isVisible = false
    /// LLM の復帰を試みる予約が済んでいるか
    private var llmRestoreScheduled = false
    /// `reload_model` を最後に送った時刻（読み込み中に重ねて送らない）
    private var lastReloadRequest: Date?
    /// 辞書のみの状態になった時刻（表示中のみ。簡易モードの注意を出すまでの猶予の起点）
    private var dictionaryOnlySince: Date?
    private var noticeCheckScheduled = false
    /// 生成時の注意（設定の保存先を作れないなど）。メモリの注意は別に重ねて出す
    private var baseWarning: String?
    /// コアが続けて応答しなかった回数（応答すれば 0 に戻る）
    private var consecutiveFailures = 0
    /// コアを作り直した回数（上限を超えたら直接入力に倒す）
    private var coreRestarts = 0
    /// 同じキーの連続タップでトグル入力にするか（false ならフリック入力で、タップは常に先頭の文字）。
    /// 設定（`input.toggle_input`）で決まる
    private var toggleInput: Bool
    /// コアの `config.toml`。focusIn で更新時刻が変わっていたら `reload_config` を送る
    private var configURL: URL?
    private var lastConfigStamp: Date?
    /// 前回起動・同期時のスタイル変換モデルのパス（`focusIn` で新規配置・切替・削除を検知する）
    private var lastStyleModelPath: String?
    /// 学習データの全削除の合図（ホストアプリが更新する）を最後に処理した値
    private var lastLearningClearSignal: String?
    /// 直前に反映した、かな・英字モードのレイアウトの割り当て（変わったら表示中のレイアウトを切り替える）
    private var appliedAssignment: (kana: String, alpha: String)
    private var lastRevision: UInt32 = 0
    /// 直近の変換中の文字列の文節数と注目文節（候補を選んだあと、その文節までを確定するかの判定に使う）
    private var segmentCount = 0
    private var focusIndex: Int?
    /// キー領域の直近の大きさ（view が報告する）と、コアへ最後に送ったレイアウト幾何（曖昧入力用。同じ内容は送り直さない）
    private var layoutGeometrySize: CGSize?
    private var lastSentGeometry: LayoutGeometry.Snapshot?
    /// 自分のホスト操作（挿入・削除・マーク）の直近の時刻。`textDidChange` が自分の操作の結果か外部の変更かの判定に使う
    private var lastOwnHostOperation = Date.distantPast
    /// 自分の操作の結果とみなす猶予（秒）
    private let ownOperationWindow: TimeInterval = 0.5
    /// ホストに表示している変換中の文字列とカーソル位置
    private var shownMarked: String { applier.shownMarked }
    private var shownCursor: Int { applier.shownCursor }
    /// 読み込み済みレイアウトの控え（id → 定義）。フォーカスが戻るたびに破棄して読み直す
    private var layoutCache: [String: KeyboardLayoutDef] = [:]
    /// 表示中のレイアウトが入力欄の種類による自動選択か（指定のない欄に移ったら、かなへ戻す）。
    /// ユーザーが自分で切り替えたら false にし、その選択を変えない
    private var autoSelectedLayout = false
    /// 直近に反映した入力欄の種類（keyboardType・returnKeyType の rawValue）。入力欄が替わっても
    /// documentIdentifier の変化や viewWillAppear が来ないことがあるため、textDidChange でも見比べて変われば反映し直す
    private var lastAppliedTraits: (keyboard: Int, returnKey: Int)?
    /// シフトを直前に押した時刻（2 回連続の判定）
    private var lastShiftTap: Date?
    /// 2 回連続とみなす間隔（秒）
    private let doubleTapInterval: TimeInterval = 0.5

    /// 直前のトグルキー（`toggle`）の押下。同じキーを時間内に続けて押すと、直前の文字を次の候補に置き換える。
    /// 他のキー操作・レイアウト切替・フォーカス変化で破棄する（= 確定）
    private struct ToggleState {
        let keyId: String
        let layoutId: String
        var index: Int
        /// 直前に入れた文字列（置き換えで消す文字数の元）
        var last: String
        /// 英字で大文字にして入れたか（置き換えでも同じ大文字・小文字にする）
        var upper: Bool
        var at: Date
    }
    private var toggleState: ToggleState?

    // 文脈（set_context）
    private var contextScheduled = false
    /// 最後にコアへ送った文脈（同じ内容を送り直さない）。nil は未送信
    private var lastSentContext: String?
    /// コアに渡す文脈の最大文字数
    private let contextLength = 20

    /// - toggleInput: 設定ファイルが読めないときの既定（通常は設定 `input.toggle_input` で上書きされる）
    /// - llmDeferred: 空きメモリが足りず LLM を読み込まずに作ったセッションか（`ProductSession.shouldDeferLLM`）
    init(outcome: ProductSession.Outcome, toggleInput: Bool = false, llmDeferred: Bool = false) {
        self.session = outcome.session
        self.llmDeferred = llmDeferred && outcome.session != nil
        self.message = outcome.message
        self.warning = outcome.warning
        self.baseWarning = outcome.warning
        self.toggleInput = toggleInput
        self.configURL = outcome.configURL
        self.lastConfigStamp = Self.modificationDate(outcome.configURL)
        self.lastStyleModelPath = ProductSession.preferredStyleModelPath(store: store)
        self.lastLearningClearSignal = NagiLearningClearSignal.current()
        self.appliedAssignment = (kana: LayoutAssignment.id(for: .kana), alpha: LayoutAssignment.id(for: .alpha))
        self.layoutDef = LayoutLoader.loadAssigned(mode: .kana)
        KeyImageCache.shared.setAssets(layoutDef.assets)
        attachSession()
        environment.onChange = { [weak self] in self?.reportEnvironment(reason: "os change") }
        environment.start()
        reloadIOSSettings()
        pasteboardObserver = NotificationCenter.default.addObserver(
            forName: UIPasteboard.changedNotification, object: nil, queue: .main
        ) { [weak self] _ in
            self?.refreshClipboardState()
            self?.captureClipboardHistory()
        }
    }

    deinit {
        if let observer = pasteboardObserver { NotificationCenter.default.removeObserver(observer) }
        retroExpireWorkItem?.cancel()
        stylePendingWorkItem?.cancel()
        styleErrorWorkItem?.cancel()
    }

    private var retroOffer = RetroReviewOffer()
    private var retroExpireWorkItem: DispatchWorkItem?
    private var stylePendingWorkItem: DispatchWorkItem?
    private var styleErrorWorkItem: DispatchWorkItem?

    /// 現在のセッションに通知の受け取りを付け、実行環境を報告する（生成時・作り直し時）。
    /// 12 キーの文字表は、まだ取得を試みていなければここで 1 回だけ取得する
    private func attachSession() {
        session?.onPreeditUpdate = { [weak self] update in self?.applyPreeditUpdate(update) }
        session?.onCandidatesUpdate = { [weak self] update in self?.applyCandidatesUpdate(update) }
        session?.onRetroReview = { [weak self] params in self?.applyRetroReview(params) }
        session?.onNotify = { [weak self] params in self?.handleNotify(params) }
        session?.startNotifications()
        reportEnvironment(reason: "attach")
        // 新しいセッションは設定 `input.glide` も知らない（次の focusIn で読み直す）
        glideSettingStale = true
        // 新しいセッションは幾何を知らないので、送り直す
        lastSentGeometry = nil
        sendLayoutGeometry()
        if let session = session, !KanaKeyTable.fetchAttempted {
            let table = session.getKeyTable()
            KanaKeyTable.install(table)
            DiagLog.log("get_key_table ok=\(table != nil)")
        }
    }

    /// 旧セッションの通知を止めて、コールバックを外す（手放したあとに古い通知が届いて状態を壊さないように）
    private func detach(_ old: NagiSession) {
        old.stopNotifications()
        old.onPreeditUpdate = nil
        old.onCandidatesUpdate = nil
        old.onRetroReview = nil
        old.onNotify = nil
    }

    /// 電源・熱・メモリ逼迫の状態をコアへ渡す（focusIn、OS の変化通知、メモリ警告、セッション生成時）
    private func reportEnvironment(reason: String) {
        guard let session = session else { return }
        let params = environment.snapshot()
        session.setEnvironment(params)
        DiagLog.log("set_environment (\(reason)) \(NagiEnvironmentReporter.describe(params))")
        // 逼迫が解けたら、コアの自動再読み込み（約 30 秒後）を待たず、空きメモリを確かめて読み込む
        if params.memory_pressure == .normal { scheduleLLMRestore(after: 0.5) }
    }

    // MARK: - 堅牢性（メモリ警告・コアの異常）

    private static let memoryNotice = "メモリ不足のため、変換を簡易モード（辞書のみ）に切り替えました"

    /// 辞書のみで動いている（LLM を読み込んでいない・手放している）か
    private var isDictionaryOnly: Bool { llmReleasedByMemory || llmDeferred || llmSuspended }

    /// 簡易モードの注意は、辞書のみの状態が `dictionaryOnlyNoticeDelay` 秒を超えて続いたときだけ出す
    /// （別アプリへの切替直後などの一時的な辞書のみでは出さない。閉じている間は数えない。H-26）
    private func updateWarning() {
        if isDictionaryOnly && isVisible {
            if dictionaryOnlySince == nil { dictionaryOnlySince = Date() }
        } else {
            dictionaryOnlySince = nil
        }
        let show = NagiModelRecommendation.shouldShowDictionaryOnlyNotice(since: dictionaryOnlySince, now: Date())
        warning = show ? Self.memoryNotice : baseWarning
        if dictionaryOnlySince != nil, !show, !noticeCheckScheduled {
            noticeCheckScheduled = true
            DispatchQueue.main.asyncAfter(deadline: .now() + NagiModelRecommendation.dictionaryOnlyNoticeDelay + 0.1) { [weak self] in
                guard let self = self else { return }
                self.noticeCheckScheduled = false
                self.updateWarning()
            }
        }
    }

    /// OS のメモリ警告（`didReceiveMemoryWarning`）。拡張はメモリ上限を超えると強制終了されるので、
    /// `set_environment` の `memory_pressure: critical` でコアに LLM を解放させ（入力中の状態は保たれる。H-16）、
    /// 画面側のキャッシュを捨てる。逼迫が解けると（一定時間後に normal を送る）コアが LLM を読み直す。
    /// 解放を `get_status` で確認できなかったときだけ、最後の手段として辞書のみのコアに作り直す
    func handleMemoryWarning() {
        let stats = MemoryProbe.getStats()
        DiagLog.log("memory warning footprint=\(Int(stats.physFootprintMB))MB available=\(Int(stats.availableMemoryMB))MB dictOnly=\(dictionaryOnly)")
        // 画面側のキャッシュ（読み込み済みレイアウト・展開中の候補一覧）を捨てる。
        // 入力中の候補はコアの状態と対応しているので消さない
        layoutCache.removeAll()
        isExpanded = false
        closeClipboardHistory()
        guard let session = session else { return }
        // LLM を使っていないなら解放するものがない（状態が取れなければ使っているとみなす）
        let usedLLM = session.getStatus()?.llm ?? true
        environment.noteMemoryWarning()
        reportEnvironment(reason: "memory warning")
        guard usedLLM else { return }
        if let status = session.getStatus(), !status.llm {
            llmReleasedByMemory = true
            updateWarning()
            DiagLog.log("llm released by core (get_status llm=false)")
        } else {
            DiagLog.log("llm still active after memory_pressure=critical: fallback to restart core")
            scheduleRestartCore(noLLM: true, reason: "memory warning (llm not released)")
        }
    }

    /// 辞書のみの状態から LLM を復帰させる必要があるか（永続的な辞書のみ `dictionaryOnly` は対象外）
    private var needsLLMRestore: Bool { !dictionaryOnly && isDictionaryOnly && isVisible && session != nil }

    /// LLM の復帰を試みる予約（空きメモリが足りるまで 2 秒おきに繰り返す）
    private func scheduleLLMRestore(after delay: TimeInterval = 2) {
        guard !llmRestoreScheduled, needsLLMRestore else { return }
        llmRestoreScheduled = true
        DispatchQueue.main.asyncAfter(deadline: .now() + delay) { [weak self] in
            guard let self = self else { return }
            self.llmRestoreScheduled = false
            self.tryRestoreLLM()
        }
    }

    /// LLM を復帰させる。読み込み済みなら注意を消す。メモリ逼迫が続いている間・空きメモリが足りない間は待つ。
    /// コアがモデルを持っている（解放しただけ）なら `reload_model`、起動時に読み込まなかった（モデルを持たない）なら
    /// コアを作り直す（入力中の文字列があれば確定してしまうので、入力が終わるまで待つ）
    private func tryRestoreLLM() {
        guard needsLLMRestore, let session = session else { return }
        defer { scheduleLLMRestore() }
        if !llmDeferred, let status = session.getStatus(), status.llm {
            llmReleasedByMemory = false
            llmSuspended = false
            updateWarning()
            DiagLog.log("llm restored")
            return
        }
        guard environment.snapshot().memory_pressure == .normal else { return }
        guard !ProductSession.shouldDeferLLM(store: store) else { return }
        if llmDeferred {
            guard !hasPreedit else { return }
            DiagLog.log("llm deferred: memory available, restart core")
            scheduleRestartCore(noLLM: false, reason: "llm deferred (memory available)")
        } else if lastReloadRequest.map({ Date().timeIntervalSince($0) > 15 }) ?? true {
            lastReloadRequest = Date()
            DiagLog.log("reload_model ok=\(session.reloadModel()) available=\(Int(MemoryProbe.getAvailableMemoryMB()))MB")
        }
    }

    /// キーボードを閉じるとき（`viewWillDisappear`）: LLM を速やかに手放す。別アプリへ切り替えた先のキーボードが
    /// LLM を読み込む間、旧インスタンスがメモリを持ち続けて一時的に倍になるのを避ける（H-26）。再表示（`focusIn`）で読み直す
    func suspendLLM() {
        isVisible = false
        updateWarning()
        guard let session = session, !dictionaryOnly, !llmDeferred else { return }
        llmSuspended = true
        DiagLog.log("unload_model (keyboard hidden) ok=\(session.unloadModel())")
    }

    /// 作り直しの予約が済んでいるか
    private var restartScheduled = false

    /// コアの作り直しを、呼び出し元（`send` や `handleMemoryWarning`）が戻ったあとに行う。
    /// 呼び出し元は旧セッションをローカル変数で持っているため、その場で作り直すと旧コア（LLM 入り）が
    /// 解放されないまま新しいコアを作ってしまい、メモリの上限を超えやすい
    private func scheduleRestartCore(noLLM: Bool, reason: String) {
        guard !restartScheduled else { return }
        restartScheduled = true
        DispatchQueue.main.async { [weak self] in
            guard let self = self else { return }
            self.restartScheduled = false
            self.restartCore(noLLM: noLLM, reason: reason)
        }
    }

    /// コアを作り直す（呼び出し元が旧セッションを持っていないこと。持ちうる場合は `scheduleRestartCore`）。入力中の文字列はホストの入力欄に残した上で（失わない）、古いセッションを手放してから
    /// 新しく作る（二重に持ってメモリを増やさない）。作り直せなければ session は nil になり、
    /// キーは直接ホストへ入る
    private func restartCore(noLLM: Bool, reason: String) {
        DiagLog.log("restart core noLLM=\(noLLM) reason=\(reason)")
        if let old = session {
            // 応答するなら、focusOut で入力中の文字列を確定する（学習の書き出しもここで行われる）
            if let result = old.focusOut() { apply(result, origin: "response(focus_out before restart)") }
            detach(old)
        }
        keepPreeditInHost()
        session = nil
        if noLLM { dictionaryOnly = true }
        // 空きメモリが足りなければ辞書のみで始め、空きができてから読み込む（旧コアは上で手放し済み）
        let deferNow = !dictionaryOnly && ProductSession.shouldDeferLLM(store: store)
        let outcome = ProductSession.make(store: store, noLLM: dictionaryOnly || deferNow)
        session = outcome.session
        configURL = outcome.configURL
        lastConfigStamp = Self.modificationDate(outcome.configURL)
        lastStyleModelPath = ProductSession.preferredStyleModelPath(store: store)
        message = outcome.message
        baseWarning = outcome.warning
        // 新しいコアの revision は 0 から数え直す（旧コアの値を持ち越すと、新しい通知を古いと誤って捨てる）
        lastRevision = 0
        llmReleasedByMemory = dictionaryOnly && outcome.session != nil
        llmSuspended = false
        lastReloadRequest = nil
        llmDeferred = deferNow && outcome.session != nil
        updateWarning()
        consecutiveFailures = 0
        lastSentContext = nil
        attachSession()
        if let session = session {
            // 新セッションのモードは既定のひらがなに戻るため、保持中の入力モードを同期し直す
            if currentInputMode != .hiragana, let result = session.perform(.setMode(currentInputMode)) {
                apply(result, origin: "response(set_mode after restart)")
            }
            scheduleContextUpdate(delay: 0.1)
        }
    }

    /// 同じプロセスで新しいキーボードのインスタンス（VC）がこのモデルを引き継ぐ。
    /// 旧ホストに変換中の文字列を下線を外して残し（失わない）、コアの入力中の状態を片付ける。
    /// 文脈・幾何は新しいホストで送り直す。`host` の差し替えは呼び出し側が行う
    func handOverToNewHost() {
        DiagLog.log("model handed over to new keyboard instance hadPreedit=\(hasPreedit)")
        toggleState = nil
        closeClipboardHistory()
        keepPreeditInHost()
        if let session = session, let result = session.focusOut() {
            // 確定した文字列は旧ホストに入れない（上で残した）。revision だけ進める
            lastRevision = max(lastRevision, result.revision)
        }
        lastSentContext = nil
        lastSentGeometry = nil
        layoutGeometrySize = nil
    }

    /// 変換中の文字列をホストの入力欄に残す（下線を外して確定扱いにする）。表示も空にする
    private func keepPreeditInHost() {
        dismissRetroReview()
        applier.keepInHost()
        preedit = ""
        preeditParts = []
        isConverting = false
        candidates = []
        isNextWordCandidates = false
        selectedCandidate = -1
        isExpanded = false
        refreshReconvertTarget()
    }

    /// コアが応答しなかった。続けて失敗したらコアを作り直す（2 回まで）。それでも直らなければ直接入力に倒す
    private func noteCoreFailure(_ label: String) {
        consecutiveFailures += 1
        guard consecutiveFailures >= 3 else { return }
        consecutiveFailures = 0
        if coreRestarts < 2 {
            coreRestarts += 1
            scheduleRestartCore(noLLM: dictionaryOnly, reason: "no response x3 (\(label))")
        } else {
            DiagLog.log("core unavailable: direct input mode")
            if let old = session { detach(old) }
            keepPreeditInHost()
            session = nil
            message = "変換エンジンが応答しません。直接入力に切り替えました"
        }
    }

    private static func modificationDate(_ url: URL?) -> Date? {
        guard let url = url else { return nil }
        return (try? FileManager.default.attributesOfItem(atPath: url.path))?[.modificationDate] as? Date
    }

    /// `ios-settings.json` を読み直して反映する（不正な値は既定に丸められている）
    func reloadIOSSettings() {
        let settings = NagiIOSSettingsStore.load()
        // 描画が参照する値を先に更新してから、@Published で再描画を起こす
        NagiKeyMetrics.current = settings
        DiagLog.setMaxBytes(kbText: settings.string(NagiIOSSettings.Key.diagMaxSizeKB))
        toggleInput = settings.toggleInput
        applier.commitMethod = HostCompositionApplier.CommitMethod(rawValue: settings.commitMethod) ?? .insert
        if settings != ios { ios = settings }
        refreshClipboardState()
        refreshReconvertTarget()
    }

    private var isSecureInputActive: Bool {
        ios.isSecureInput(fieldIsSecure: host?.hostIsSecure() ?? false)
    }

    /// 「貼り付け」ボタンを出すか更新する。`UIPasteboard.hasStrings` は中身を読まず、貼り付け許可の確認も出さない
    func refreshClipboardState() {
        let has = ios.pasteButton && UIPasteboard.general.hasStrings
        if has != clipboardHasText { clipboardHasText = has }
    }

    /// 「貼り付け」ボタン: タップされたときだけクリップボードの文字列を読んで入れる。
    /// フルアクセスが無い・許可されなかった場合は nil になるので、何も入れずにボタンを隠す
    func pasteFromClipboard() {
        toggleState = nil
        dismissRetroReview()
        // 入力中は出さないボタンだが、押す直前に入力が始まっていた場合に備えて確定してから入れる
        commitPreedit()
        if let text = UIPasteboard.general.string, !text.isEmpty {
            // クリップボードの内容は診断ログに出さない
            hostInsert(text, log: false)
            // 読んだ文字列は履歴にも記録する（履歴がオンのときだけ）
            ClipboardCapture.recordPasted(
                text, config: ios.clipboardHistory, hasFullAccess: host?.hostHasFullAccess() ?? false,
                isSecure: isSecureInputActive, store: clipboardStore)
        } else {
            DiagLog.log("paste: clipboard empty or denied")
        }
        refreshClipboardState()
    }

    // MARK: - クリップボード履歴

    /// 履歴の取り込み（キーボードの表示時・クリップボードの変化通知）。履歴がオフ・フルアクセスなし・パスワード欄では読まない。
    /// 履歴ページを開いていれば表示も更新する
    func captureClipboardHistory() {
        let config = ios.clipboardHistory
        guard config.enabled else { return }
        let recorded = ClipboardCapture.captureIfChanged(
            config: config, hasFullAccess: host?.hostHasFullAccess() ?? false,
            isSecure: isSecureInputActive, store: clipboardStore)
        if recorded && isClipboardHistoryOpen { reloadClipboardPage() }
    }

    /// 履歴ページを開く（開いていれば閉じる）。入力中の文字列があれば先に確定する
    func toggleClipboardHistory() {
        if isClipboardHistoryOpen {
            closeClipboardHistory()
            return
        }
        commitPreedit()
        isExpanded = false
        isClipboardHistoryOpen = true
        reloadClipboardPage()
    }

    func closeClipboardHistory() {
        guard isClipboardHistoryOpen else { return }
        isClipboardHistoryOpen = false
        clipboardItems = []
    }

    /// 履歴ページの内容を読み直す。パスワード欄・設定オフのときは項目を持たない（内容を出さない）
    func reloadClipboardPage() {
        let config = ios.clipboardHistory
        let secure = isSecureInputActive
        var items: [ClipboardItem] = []
        if config.enabled && !secure {
            let now = Date()
            clipboardStore.prune(now: now, settings: config)
            items = clipboardStore.items(now: now, settings: config)
        }
        let state = ClipboardPageState.state(enabled: config.enabled, secure: secure, itemCount: items.count)
        if state != clipboardPageState { clipboardPageState = state }
        if items != clipboardItems { clipboardItems = items }
    }

    /// 履歴のカードのタップ: 入力中の文字列を確定してから入れ、ページを閉じる
    func insertClipboardItem(_ item: ClipboardItem) {
        // パスワード欄では履歴を使わない（ページの状態が古くても入れない）
        guard !isSecureInputActive else {
            reloadClipboardPage()
            return
        }
        toggleState = nil
        dismissRetroReview()
        commitPreedit()
        hostInsert(item.text, log: false)
        closeClipboardHistory()
    }

    func toggleClipboardPin(_ item: ClipboardItem) {
        clipboardStore.togglePin(id: item.id)
        reloadClipboardPage()
    }

    func deleteClipboardItem(_ item: ClipboardItem) {
        clipboardStore.delete(id: item.id)
        reloadClipboardPage()
    }

    func clearClipboardHistory() {
        clipboardStore.clear()
        reloadClipboardPage()
    }

    var isAvailable: Bool { session != nil }

    /// 入力中（変換前のかな、または変換中）か
    var hasPreedit: Bool { !preedit.isEmpty }
    /// 変換中（注目文節がある）か。←/→ は、変換前はカーソル、変換中は注目文節の移動になる
    @Published private(set) var isConverting = false

    // MARK: - キー操作（レイアウトのキー）

    /// `text` キー: 文字を送る。かなモードはコアのローマ字変換に、それ以外はホストへそのまま入れる
    /// - touch: QWERTY の押下位置（キーの矩形内の相対位置）。曖昧入力の手がかりで、かなモードのローマ字入力にだけ使う
    func inputText(_ text: String, shift: String?, touch: TouchPoint? = nil) {
        toggleState = nil
        let output: String
        if layoutDef.mode == .kana {
            output = text
        } else {
            switch shiftState {
            case .off: output = text
            case .once, .caps: output = shift ?? text.uppercased()
            }
        }
        let directOutput = (!composesNumbers && !composesEnglish)
            ? InputModeLogic.transformDirectInput(output, layoutMode: layoutDef.mode, inputMode: currentInputMode)
            : output
        if BracketPairs.insertion(for: directOutput, enabled: ios.autoCloseBrackets, hasPreedit: hasPreedit) != nil {
            dismissRetroReview()
            hostInsertDirect(directOutput)
            englishUndo = nil
            refreshEnglishSuggestions()
            if layoutDef.mode != .kana && shiftState == .once { shiftState = .off }
            return
        }
        if layoutDef.mode == .kana {
            insertReading(text, touch: touch)
            return
        }
        if composesNumbers {
            insertReading(text)
            return
        }
        if composesEnglish {
            insertReading(output)
        } else if englishSuggestActive, EnglishAssistPolicy.isTrigger(output) {
            dismissRetroReview()
            insertEnglishDelimiter(output)
        } else {
            if !hasPreedit { dismissRetroReview() }
            hostInsertDirect(directOutput)
            englishUndo = nil
            refreshEnglishSuggestions()
        }
        if shiftState == .once { shiftState = .off }
    }

    /// 数字・記号のレイアウトの文字を、入力中の文字列（コアの composing）に入れるか。
    /// 設定 `input.compose_numbers` がオン、パスワード欄でなく、日本語入力の流れ（かなから切り替えた・入力中）のときだけ
    private var composesNumbers: Bool {
        NumberCompose.shouldCompose(
            mode: layoutDef.mode, setting: ios.composeNumbers, isSecure: isSecureInputActive,
            japaneseContext: japaneseContext, hasPreedit: hasPreedit
        )
    }

    /// 英字のレイアウトの文字を、入力中の文字列（コアの composing）に続けるか。
    /// 設定 `input.keep_preedit_on_english` がオンで、入力中の文字列があり、パスワード欄でないときだけ
    private var composesEnglish: Bool {
        EnglishCompose.shouldCompose(
            mode: layoutDef.mode, keepSetting: ios.keepPreeditOnEnglish, isSecure: isSecureInputActive,
            hasPreedit: hasPreedit
        )
    }

    /// かなモードの文字入力: かな直接 / ASCII（ローマ字）はコアが解決する。コアが無い・消費しないときはそのまま入れる
    private func insertReading(_ text: String, touch: TouchPoint? = nil) {
        if !hasPreedit { dismissRetroReview() }
        // 座標は英字 1 文字の押下にだけ意味がある。パスワード欄などでは送らない（ログにも出さない）
        let sentTouch = isSingleLetter(text) && !isSecureInputActive ? touch : nil
        if !send("text \(logText(text))", { $0.insert(.text(text), touch: sentTouch) }) {
            hostInsertDirect(text)
        }
    }

    private func isSingleLetter(_ text: String) -> Bool {
        let scalars = text.unicodeScalars
        guard scalars.count == 1, let scalar = scalars.first else { return false }
        return (0x41...0x5A).contains(scalar.value) || (0x61...0x7A).contains(scalar.value)
    }

    /// `toggle` キー（ガラケー式）: 押すたびに `cycle` の次の文字に切り替わる。
    /// 時間内（設定 `input.toggle_timeout_ms`、無ければ 1000ms）に同じキーをもう一度押すと、直前の文字を消して次を入れる。
    /// かなモードは、直前の文字をコアの backspace で消してから `insert_reading(text)` を送る
    /// （`ReadingInput.key12` のトグルはコアが 12 キーの行の表で解決するので、任意の cycle には使えない）。
    /// かな以外はホストの deleteBackward + insertText
    func toggle(_ key: LayoutKeyDef) {
        toggle(keyId: key.id, cycle: key.cycle ?? [])
    }

    /// トグル入力の本体（`toggle` キーと、`kana` 指定の無い flick キーのトグル入力で共有する）。
    /// `keyId` が直前と同じで時間内なら、直前の文字を `cycle` の次の文字に置き換える
    private func toggle(keyId: String, cycle: [String]) {
        guard !cycle.isEmpty else { return }
        let now = Date()
        var index = 0
        var replaceCount = 0
        var upper = false
        var continued = false
        if let state = toggleState, state.keyId == keyId, state.layoutId == layoutDef.id,
           ToggleCycle.isContinuation(
               cycleCount: cycle.count, elapsedMs: now.timeIntervalSince(state.at) * 1000, timeoutMs: ios.toggleTimeoutMs
           ) {
            index = ToggleCycle.nextIndex(previous: state.index, cycleCount: cycle.count)
            replaceCount = state.last.count
            upper = state.upper
            continued = true
        } else if layoutDef.mode != .kana {
            upper = shiftState != .off
            if shiftState == .once { shiftState = .off }
        }
        DiagLog.log("toggle key=\(keyId) index=\(index) continued=\(continued) hadState=\(toggleState != nil) timeout=\(ios.toggleTimeoutMs)")
        let base = cycle[index]
        let rawText = (layoutDef.mode != .kana && upper) ? base.uppercased() : base
        let inserted: String
        if layoutDef.mode == .kana || composesNumbers || composesEnglish {
            for _ in 0..<replaceCount {
                if !send("backspace(toggle)", { $0.perform(.backspace) }) { hostDeleteBackward(1) }
            }
            insertReading(rawText)
            inserted = rawText
        } else {
            let text = InputModeLogic.transformDirectInput(rawText, layoutMode: layoutDef.mode, inputMode: currentInputMode)
            if !hasPreedit { dismissRetroReview() }
            hostDeleteBackward(replaceCount)
            hostInsert(text)
            inserted = text
        }
        toggleState = ToggleState(keyId: keyId, layoutId: layoutDef.id, index: index, last: inserted, upper: upper, at: now)
    }

    /// 入力中の文字列を確定する（なければ何もしない）
    private func commitPreedit() {
        if hasPreedit, let session = session, let result = session.perform(.commit) {
            apply(result, origin: "response(commit)")
        }
    }

    /// 片手モードの左右切替（キーボード上のボタン）。`side` は `left` / `right` / `off`。
    /// 書くのは本来ホストアプリだが、キーボード上のボタンなので拡張から App Group の設定ファイルへ書く
    func setOneHanded(_ side: String) {
        var latest = NagiIOSSettingsStore.load()
        latest.set(NagiIOSSettings.Key.keyboardOneHanded, .string(side))
        do {
            try NagiIOSSettingsStore.save(latest)
        } catch {
            DiagLog.log("setOneHanded save failed: \(error.localizedDescription)")
        }
        NagiKeyMetrics.current = latest
        ios = latest
    }

    /// `flick` キーの操作。`kana` 指定ならコアに任せ、文字を直接指定したキーはその文字を送る。
    /// 文字を直接指定したキーも、トグル入力（設定 `input.toggle_input`）ならタップで
    /// center → left → up → right → down の順に回す（2 文字以上あるときだけ。1 文字なら center を入れる）
    /// - detail: フリックの角度・距離（曖昧入力の手がかり。`kana` 指定のキーにだけ使う）
    func flick(_ key: LayoutKeyDef, _ gesture: KeyGesture, detail: FlickDetail? = nil) {
        if let kana = key.kana {
            toggleState = nil
            guard let entry = KanaKeyTable.entry(forName: kana) else { return }
            self.key(entry.key, gesture, flick: detail)
            return
        }
        if gesture == .tap && toggleInput {
            let cycle = ToggleCycle.flickCycle(
                center: key.center, left: key.left, up: key.up, right: key.right, down: key.down
            )
            if cycle.count > 1 {
                // toggleState は共通関数が続きかどうかの判定に使うので、ここでは破棄しない
                toggle(keyId: key.id, cycle: cycle)
                return
            }
        }
        toggleState = nil
        let char: FlickChar?
        switch gesture {
        case .tap, .toggle: char = key.center
        case .flickLeft: char = key.left
        case .flickUp: char = key.up
        case .flickRight: char = key.right
        case .flickDown: char = key.down
        }
        guard let text = char?.text else { return }
        inputText(text, shift: nil)
    }

    /// `action` として実行できる名前（`perform(action:)` と同じ）
    private static let knownActions: Set<String> = [
        "space", "enter", "backspace", "shift", "capslock", "convert", "moveLeft", "moveRight",
        "dakuten", "smallKana", "modeSwitch", "globe", "dismiss", "paste", "deleteWord", "history",
    ]

    /// `shortcut` キー: 入力中の文字列を確定してから、手順を順に実行する。
    /// `text` はコアに通さずそのままホストへ入れる（定型文の挿入）。
    /// 未知の action や、action も text も無い手順があれば、そこで中断する（それまでの手順は実行済み）
    func shortcut(_ steps: [ShortcutStep]) {
        toggleState = nil
        commitPreedit()
        for (index, step) in steps.enumerated() {
            if let action = step.action {
                guard Self.knownActions.contains(action) else {
                    DiagLog.log("shortcut aborted at step \(index + 1): unknown action \(action)")
                    return
                }
                perform(action: action)
            } else if let text = step.text, !text.isEmpty {
                dismissRetroReview()
                hostInsert(text)
            } else {
                DiagLog.log("shortcut aborted at step \(index + 1): empty step")
                return
            }
        }
    }

    /// `action` キー。未知の名前は無視する（将来の拡張で壊れないように）
    func perform(action: String) {
        toggleState = nil
        switch action {
        case "space": space()
        case "enter": enter()
        case "backspace": backspace()
        case "shift": tapShift()
        case "capslock": toggleCapsLock()
        case "convert": send("start_convert") { $0.perform(.startConvert) }
        case "moveLeft": arrow(.left)
        case "moveRight": arrow(.right)
        case "dakuten", "smallKana": variant()
        case "modeSwitch": switchMode()
        case "globe": nextKeyboard()
        case "dismiss": host?.hostDismissKeyboard()
        case "paste": pasteFromClipboard()
        case "deleteWord": deleteWordBackward()
        case "history": toggleClipboardHistory()
        default:
            DiagLog.log("unknown action \(action)")
        }
    }

    /// ツールバーのキーのタップ（タップだけ。長押し・フリックは使わない）。ツールバーは入力中でないときだけ出るが、
    /// 押す直前に入力が始まっていた場合に備えて、文字を入れる操作は入力中の文字列を確定してから行う
    /// （`paste` は `pasteFromClipboard` が確定する）。既存のキー操作・機能をそのまま呼ぶ。
    /// `space` だけは rows のキーと違い、入力中の文字列を確定して半角スペースを入れる（コアを通さない）
    func activateToolbarKey(_ key: LayoutKeyDef) {
        toggleState = nil
        switch key.kind {
        case .action:
            guard let action = key.action else { return }
            if action == "space" {
                commitPreedit()
                hostInsert(" ")
            } else {
                perform(action: action)
            }
        case .layout:
            if let target = key.target { switchLayout(target: target) }
        case .text:
            inputText(key.text ?? key.label ?? "", shift: key.shift)
        case .shortcut:
            shortcut(key.steps ?? [])
        case .toggle:
            toggle(key)
        case .flick, .spacer:
            break
        }
    }

    // MARK: - キー操作（コアへ）

    func key(_ key: KanaKey, _ gesture: KeyGesture, flick: FlickDetail? = nil) {
        toggleState = nil
        if !hasPreedit { dismissRetroReview() }
        // フリック入力では、タップは常に先頭の文字。トグル入力では連続タップを置き換えにする
        let effective: KeyGesture = (gesture == .tap && toggleInput) ? .toggle : gesture
        if ios.autoCloseBrackets, !hasPreedit,
           let ch = KanaKeyTable.char(for: key, gesture: effective),
           BracketPairs.insertion(for: ch, enabled: true, hasPreedit: false) != nil {
            hostInsertDirect(ch)
            return
        }
        // フリックの角度は方向のあるフリックにだけ付ける。パスワード欄などでは送らない
        let sentFlick = (effective == .tap || effective == .toggle || isSecureInputActive) ? nil : flick
        let consumed = send("key12 \(key.rawValue) \(effective.rawValue)") {
            $0.insert(.key12(ReadingInputKey12Inner(key: key, gesture: effective)), flick: sentFlick)
        }
        // コアが使えないときは、押されたキーの文字をそのままホストへ入れる（入力を失わない）
        if !consumed, let char = KanaKeyTable.char(for: key, gesture: effective) {
            hostInsertDirect(char)
        }
    }

    func variant() {
        toggleState = nil
        send("variant") { $0.insert(.variant) }
    }

    func space() {
        toggleState = nil
        if !hasPreedit { dismissRetroReview() }
        if !send("space", { $0.perform(.space) }) {
            if englishSuggestActive {
                insertEnglishDelimiter(" ")
            } else {
                hostInsert(InputModeLogic.transformDirectInput(" ", layoutMode: layoutDef.mode, inputMode: currentInputMode))
            }
        }
    }

    func enter() {
        toggleState = nil
        if !hasPreedit { dismissRetroReview() }
        if !send("enter", { $0.perform(.enter) }) {
            // 改行では直さない（検索欄などで送信になるため）。打った語は学習する
            if englishSuggestActive { learnEnglishWord(EnglishWord.current(before: englishBuffer), source: .typed) }
            hostInsert("\n")
            englishUndo = nil
            clearEnglishSuggestions()
        }
    }

    /// ⌫: 入力中ならコアの backspace、未入力ならホストの 1 文字削除（長押しの連打でも 1 回ごとにこれを呼ぶ）。
    /// 英字の自動修正の直後なら、修正を取り消して打った綴りに戻す（H-146）
    func backspace() {
        toggleState = nil
        if !hasPreedit { dismissRetroReview() }
        if !send("backspace", { $0.perform(.backspace) }) {
            if revertEnglishAutocorrect() { return }
            hostDeleteBackward(1)
            refreshEnglishSuggestions()
        }
    }

    /// ←/→: 変換中は注目文節、変換前の入力中はカーソル、未入力ならホストの入力欄のカーソルを動かす
    func arrow(_ direction: TouchDirection) {
        toggleState = nil
        if isConverting {
            send("move_focus \(direction.rawValue)") { $0.perform(.moveFocus(direction)) }
        } else if hasPreedit {
            send("move_cursor \(direction.rawValue)") { $0.perform(.moveCursor(direction)) }
        } else {
            dismissRetroReview()
            DiagLog.log("host adjustCursor \(direction == .left ? -1 : 1)")
            host?.hostAdjustCursor(by: direction == .left ? -1 : 1)
        }
    }

    /// 確定直後の次語候補を破棄する（候補バー右端の ×）。コアが次語候補を捨て、候補バーを閉じる差分を返す
    func dismissNextWordCandidates() {
        guard isNextWordCandidates else { return }
        toggleState = nil
        send("cancel") { $0.perform(.cancel) }
    }

    /// スペースキーのスワイプによるカーソル移動。`steps` は右が正。
    /// 変換中は注目文節、入力中はプリエディット内のカーソルを、`arrow` と同じ Action で 1 つずつ動かす。
    /// 未入力ならホストの入力欄のカーソルをまとめて動かす（`adjustTextPosition`）
    /// 加速オン（`accel`）のときは 1 回の上限を緩める（高速スライドで切り捨てて、指の位置とずれないように）
    func spaceSwipeMove(_ steps: Int, accel: Bool = false) {
        guard steps != 0 else { return }
        toggleState = nil
        if hasPreedit {
            let direction: TouchDirection = steps < 0 ? .left : .right
            for _ in 0..<min(abs(steps), accel ? 200 : 20) { arrow(direction) }
        } else {
            dismissRetroReview()
            DiagLog.log("host adjustCursor \(steps)")
            host?.hostAdjustCursor(by: steps)
        }
    }

    /// ⌫の左スワイプ: カーソル手前の単語を消す。入力中（プリエディットあり）は何もしない
    /// （押した瞬間の 1 文字削除はコアの backspace で済んでいる）。文脈が取れない入力欄でも何もしない
    func deleteWordBackward() {
        toggleState = nil
        guard !hasPreedit, let context = host?.hostContextBeforeInput() else { return }
        dismissRetroReview()
        let count = WordBoundary.deleteCount(before: context)
        guard count > 0 else { return }
        hostDeleteBackward(count)
    }

    // MARK: - レイアウトの切替

    /// 切替キー（`modeSwitch`）: 設定 `keyboard.switch_order` の順に次のレイアウトへ切り替える
    func switchMode() {
        let targets = LayoutSwitchOrder.candidates(order: ios.switchOrder, mode: layoutDef.mode, id: layoutDef.id)
        let current = LayoutSwitchOrder.element(mode: layoutDef.mode, id: layoutDef.id)
        if targets.count == 1, targets[0] == current { return }
        for target in targets {
            if changeLayout(target: target) {
                autoSelectedLayout = false
                return
            }
        }
    }

    /// ユーザーの操作（レイアウトキー・モード切替）による切替。以後は入力欄の種類による自動選択で戻さない
    func switchLayout(target: String) {
        autoSelectedLayout = false
        changeLayout(target: target)
    }

    /// 別のレイアウトへ。`target` は `kana` / `alpha`（各モードに割り当てたレイアウト）またはレイアウトの id。
    /// 入力中の文字列は確定してから切り替える（設定 `input.keep_preedit_on_symbols` / `input.keep_preedit_on_english` で
    /// 保つ場合を除く。保てば切替先でも同じ入力中の文字列に続く）。切り替えたら true（自動選択・割り当ての反映からも使う）
    @discardableResult
    private func changeLayout(target: String) -> Bool {
        let next: KeyboardLayoutDef?
        switch target {
        case "kana": next = cachedLayout(assigned: .kana)
        case "alpha": next = cachedLayout(assigned: .alpha)
        default: next = cachedLayout(id: target)
        }
        guard let next = next else {
            DiagLog.log("layout target not found: \(target)")
            return false
        }
        toggleState = nil
        dismissRetroReview()
        let keep = LayoutSwitchKeep.shouldKeep(
            from: layoutDef.mode, to: next.mode, hasPreedit: hasPreedit, isSecure: isSecureInputActive,
            keepOnSymbols: ios.keepPreeditOnSymbols, keepOnEnglish: ios.keepPreeditOnEnglish,
            composeNumbers: ios.composeNumbers
        )
        if hasPreedit, !keep, let session = session, let result = session.perform(.commit) {
            apply(result, origin: "response(commit before layout switch)")
        }
        japaneseContext = NumberCompose.nextContext(
            previousMode: layoutDef.mode, previousContext: japaneseContext, nextMode: next.mode
        )
        layoutDef = next
        // かなレイアウトへ戻したときに英数系モードが残っていれば、コアと表示をひらがなへ戻す
        if next.mode == .kana && !InputModeLogic.isKana(currentInputMode) {
            if session != nil {
                send("set_mode") { $0.perform(.setMode(.hiragana)) }
            }
            if currentInputMode != .hiragana { currentInputMode = .hiragana }
        }
        shiftState = .off
        lastShiftTap = nil
        isExpanded = false
        englishUndo = nil
        DiagLog.log("layout -> \(next.id) mode=\(next.mode.rawValue)")
        // 英字のレイアウトに入ったら直前の語の候補を出し、ほかのレイアウトでは引っ込める
        refreshEnglishSuggestions()
        return true
    }

    /// 入力欄の種類（`keyboardType` / `returnKeyType`）を表示に反映する（focusIn・入力欄の切替のたび）。
    /// レイアウトの指定がある欄（メール・URL・数字など）ではそのレイアウトへ自動で切り替え、指定のない欄に移ったら
    /// 自動で切り替えていた場合だけかなへ戻す（ユーザーが選んだレイアウトは変えない）。
    /// 設定 `keyboard.layout_by_field` がオフなら、レイアウトは自動で選ばず、改行キーもレイアウトのラベルのままにする
    /// （オフにする前に自動で切り替えていた場合は、かなへ戻して印を消す）
    private func applyInputTraits() {
        let type = host?.hostKeyboardType()
        lastAppliedTraits = (type?.rawValue ?? -1, host?.hostReturnKeyType()?.rawValue ?? -1)
        let typeName = type.map { String($0.rawValue) } ?? "-"
        guard ios.layoutByField else {
            returnKeyLabel = nil
            if autoSelectedLayout {
                autoSelectedLayout = false
                if layoutDef.mode != .kana { changeLayout(target: "kana") }
                DiagLog.log("input traits keyboardType=\(typeName) -> kana (restore, layout_by_field=off)")
            } else {
                DiagLog.log("input traits keyboardType=\(typeName) -> none (layout_by_field=off)")
            }
            return
        }
        returnKeyLabel = host?.hostReturnKeyType().flatMap { InputTraitsMapping.returnLabel(for: $0) }
        if let preferred = type.flatMap({ InputTraitsMapping.preferredLayout(for: $0) }) {
            // 既にそのモードのレイアウトなら何もしない（ユーザーが選んだ同じモードの別レイアウトも含めて変えない）
            guard layoutDef.mode != preferred.mode else {
                DiagLog.log("input traits keyboardType=\(typeName) -> \(preferred.target) (already)")
                return
            }
            if changeLayout(target: preferred.target) {
                autoSelectedLayout = true
                // 入力欄の種類による自動選択は日本語入力の流れではない（電話番号などの数字欄で変換候補を出さない）
                japaneseContext = false
            }
            DiagLog.log("input traits keyboardType=\(typeName) -> \(preferred.target)")
        } else if autoSelectedLayout {
            autoSelectedLayout = false
            if layoutDef.mode != .kana { changeLayout(target: "kana") }
            DiagLog.log("input traits keyboardType=\(typeName) -> kana (restore)")
        } else {
            DiagLog.log("input traits keyboardType=\(typeName) -> none (keep \(layoutDef.id))")
        }
    }

    private func cachedLayout(id: String) -> KeyboardLayoutDef? {
        if let cached = layoutCache[id] { return cached }
        guard let def = LayoutLoader.load(id: id) else { return nil }
        layoutCache[id] = def
        return def
    }

    private func cachedLayout(assigned mode: LayoutMode) -> KeyboardLayoutDef {
        let id = LayoutAssignment.id(for: mode)
        if let cached = layoutCache[id] { return cached }
        let def = LayoutLoader.loadAssigned(mode: mode)
        layoutCache[id] = def
        return def
    }

    /// シフトキー: 1 回で次の 1 文字のみ大文字、0.5 秒以内の 2 回連続で Caps Lock、Caps Lock 中の 1 回で解除
    func tapShift() {
        // シフトは英字などの大文字化のためのもの。かなのレイアウトでは意味を持たないので無視する
        guard layoutDef.mode != .kana else { return }
        let now = Date()
        switch shiftState {
        case .off:
            shiftState = .once
            lastShiftTap = now
        case .once:
            if let last = lastShiftTap, now.timeIntervalSince(last) < doubleTapInterval {
                shiftState = .caps
            } else {
                shiftState = .off
            }
            lastShiftTap = nil
        case .caps:
            shiftState = .off
            lastShiftTap = nil
        }
    }

    func toggleCapsLock() {
        guard layoutDef.mode != .kana else { return }
        shiftState = (shiftState == .caps) ? .off : .caps
        lastShiftTap = nil
    }

    func nextKeyboard() {
        host?.hostAdvanceToNextInputMode()
    }

    /// 候補を選ぶ。変換中は選んだあと、後ろに文節が残っていればその文節までを確定して残りの変換を続け、最後の文節（または文節が 1 つ）なら確定する。
    /// 入力中（変換前）は選んだ候補が置き換える読みの部分をコアが確定する（部分変換。残りは入力中のまま続く）
    func selectCandidate(_ index: Int) {
        guard let session = session else { return }
        toggleState = nil
        if isEnglishSuggestions {
            selectEnglishSuggestion(index)
            return
        }
        let converting = isConverting
        // 選ぶ前の注目文節と文節数で判定する（選んだ結果で文節が変わっても、選んだ文節の後ろが残っているかで決める）
        let focusBefore = focusIndex
        let countBefore = segmentCount
        isExpanded = false
        DiagLog.log("select_candidate index=\(index) converting=\(converting) focus=\(focusBefore.map { String($0) } ?? "-")/\(countBefore)")
        if let result = session.selectCandidate(index) { apply(result, origin: "response(select_candidate)") }
        guard converting else { return }
        if let focus = focusBefore, focus < countBefore - 1 {
            // 選んだ文節までを確定し、残りは変換中のまま続ける（iOS 標準の日本語キーボードと同じ。H-34）
            send("commit_focused") { $0.perform(.commitFocused) }
        } else if let result = session.perform(.commit) {
            apply(result, origin: "response(commit)")
        }
    }

    func focusIn() {
        toggleState = nil
        isVisible = true
        // 直接入力に倒れている（コアが作れていない・応答しなかった）ときは、フォーカスのたびに作り直しを試みる
        if session == nil {
            restartCore(noLLM: dictionaryOnly, reason: "focusIn: no session")
        }
        reloadIOSSettings()
        let styleModelPath = ProductSession.preferredStyleModelPath(store: store)
        styleModelAvailable = styleModelPath != nil
        var styleModelChanged = false
        if styleModelPath != lastStyleModelPath {
            let budgetMB = MemoryProbe.processBudgetMB()
            let prepared = ProductSession.prepareUserDir(
                store: store,
                modelPath: ProductSession.preferredModelPath(store: store, budgetMB: budgetMB),
                styleModelPath: styleModelPath
            )
            if let path = prepared.path {
                lastStyleModelPath = styleModelPath
                styleModelChanged = true
                if configURL == nil {
                    configURL = URL(fileURLWithPath: path).appendingPathComponent("config.toml")
                }
            }
            DiagLog.log("style model changed -> prepareUserDir ok=\(prepared.path != nil)")
        }
        showingStylePicker = false
        closeWordRegister()
        // 表示のたびに履歴ページは閉じた状態から始め、クリップボードが変わっていれば履歴に取り込む
        closeClipboardHistory()
        captureClipboardHistory()
        applyCoreSettingsChanges(forceReload: styleModelChanged)
        refreshGlideSettingIfNeeded()
        refreshGlideIndexAvailability()
        glideSwallowsRelease = false
        reportEnvironment(reason: "focusIn")
        // レイアウトのファイルが変わっていても追随する（ホストアプリでの割り当て・取り込み）
        layoutCache.removeAll()
        if let fresh = cachedLayout(id: layoutDef.id) { layoutDef = fresh }
        applyLayoutAssignment()
        lastSentContext = nil
        DiagLog.log("focusIn layout=\(layoutDef.id)")
        sendLayoutGeometry()
        if let result = session?.focusIn() { apply(result, origin: "response(focus_in)") }
        scheduleContextUpdate(delay: 0)
        // 閉じている間に手放した LLM、または起動時に待たせた LLM を、空きメモリを確かめて読み込む
        updateWarning()
        scheduleLLMRestore(after: 0.3)
        // 入力欄の種類によるレイアウトの自動選択（割り当ての反映 `applyLayoutAssignment` より後）
        applyInputTraits()
        englishUndo = nil
        resyncEnglishBuffer()
        refreshEnglishSuggestions()
        refreshReconvertTarget()
    }

    /// ホストアプリでの変更をコアに反映する。`config.toml` の更新時刻が変わっていれば `reload_config`
    /// （コアも要求のたびに更新を見て自動で読み直すが、focusIn の時点で確実に反映する）。
    /// 学習データの全削除の合図が変わっていれば `clear_learning`（拡張のメモリ上の学習データが、
    /// 削除済みのファイルへ書き戻されて復活しないようにする）
    private func applyCoreSettingsChanges(forceReload: Bool = false) {
        guard let session = session else { return }
        if NagiLearningClearSignal.current() != lastLearningClearSignal {
            lastLearningClearSignal = NagiLearningClearSignal.current()
            _ = session.clearLearning()
            DiagLog.log("clear_learning (signal from host app)")
        }
        let stamp = Self.modificationDate(configURL)
        if forceReload || stamp != lastConfigStamp {
            lastConfigStamp = stamp
            if let result = session.reloadConfig() {
                DiagLog.log("reload_config ok=\(result.ok) errors=\(result.errors.count)")
            }
            glideSettingStale = true
        }
    }

    /// かな・英字の割り当てが変わっていたら、表示中のレイアウトをその新しい割り当てに切り替える
    private func applyLayoutAssignment() {
        let kana = LayoutAssignment.id(for: .kana)
        let alpha = LayoutAssignment.id(for: .alpha)
        let kanaChanged = kana != appliedAssignment.kana
        let alphaChanged = alpha != appliedAssignment.alpha
        guard kanaChanged || alphaChanged else { return }
        appliedAssignment = (kana: kana, alpha: alpha)
        // 割り当ての反映はユーザーの選択ではないので、自動選択の印は残す
        if kanaChanged && layoutDef.mode == .kana {
            changeLayout(target: "kana")
        } else if alphaChanged && layoutDef.mode == .alpha {
            changeLayout(target: "alpha")
        }
    }

    /// フォーカスを失うとき: 変換中の文字列を確定する
    func focusOut() {
        toggleState = nil
        dismissRetroReview()
        dismissStylePending()
        dismissStyleError()
        DiagLog.log("focusOut")
        // 操作の途中で離れたとき、状態が残らないようにする
        visual.setSpaceDragOrigin(nil)
        if let result = session?.focusOut() { apply(result, origin: "response(focus_out)") }
    }

    // MARK: - レイアウト幾何（set_layout_geometry）

    /// キー領域の大きさが分かった・変わった（表示後・レイアウト切替・向き・高さの変更）。
    /// 描画中のレイアウトのキー矩形をコアへ渡す。前回と同じ内容なら送らない
    func updateLayoutGeometry(size: CGSize) {
        layoutGeometrySize = size
        sendLayoutGeometry()
    }

    private func sendLayoutGeometry() {
        guard let session = session, let size = layoutGeometrySize else { return }
        let spacing = metrics
        guard let snapshot = LayoutGeometry.snapshot(
            layout: layoutDef, size: size, keySpacing: spacing.keySpacing, rowSpacing: spacing.rowSpacing
        ),
              snapshot != lastSentGeometry else { return }
        lastSentGeometry = snapshot
        let ok = session.setLayoutGeometry(snapshot)
        // キーの座標は入力内容ではないが、ログには数だけ残す
        DiagLog.log("set_layout_geometry layout=\(snapshot.layoutId) keys=\(snapshot.keys.count) ok=\(ok)")
    }

    // MARK: - グライド入力（なぞり入力。docs/glide-input.md）

    /// コアの設定 `input.glide` を読み直す（セッションの作り直し・設定の再読み込みのあとだけ。`get_settings` を毎回呼ばない）。
    /// 読めなかったとき（設定ファイルの構文エラーなど）は直前の値のまま
    private func refreshGlideSettingIfNeeded() {
        guard glideSettingStale else { return }
        guard let session = session else {
            glideSetting = false
            return
        }
        glideSettingStale = false
        guard let snapshot = session.getSettings(), snapshot.error == nil else {
            DiagLog.log("glide setting: get_settings failed")
            return
        }
        var enabled = false
        if let item = snapshot.items.first(where: { $0.key == "input.glide" }), case .bool(let on)? = item.value {
            enabled = on
        }
        if enabled != glideSetting { glideSetting = enabled }
        DiagLog.log("glide setting enabled=\(enabled)")
    }

    /// 索引ファイルの有無を読み直す。設定がオンのときだけ見る（オフなら stat もしない）。
    /// コアも認識のたびに（索引が無い間だけ）ファイルを探し直すので、ホストアプリが後から置いた索引は
    /// キーボードを開き直さなくても次のなぞりから使える
    private func refreshGlideIndexAvailability() {
        guard glideSetting, let dir = store.dataDir().path else {
            if glideIndexAvailable { glideIndexAvailable = false }
            return
        }
        let available = GlideIndexStatus.indexExists(dataDir: URL(fileURLWithPath: dir, isDirectory: true))
        if available != glideIndexAvailable {
            glideIndexAvailable = available
            DiagLog.log("glide index available=\(available)")
        }
    }

    /// 表示中のレイアウトでなぞり入力を受け付けるか。設定 `input.glide` がオン、索引ファイルがある、
    /// かなモードの QWERTY、コアあり、パスワード欄でないときだけ。それ以外は従来のタップ・長押し・フリックのまま
    var isGlideAvailable: Bool {
        glideSetting && glideIndexAvailable && session != nil && LayoutGeometry.supportsGlide(layout: layoutDef) && !isSecureInputActive
    }

    /// ストローク中の指の位置（キー領域のローカル座標 = `set_layout_geometry` のキー矩形と同じ座標系）。
    /// 最初の呼び出しでストロークが始まる
    func glideTouchChanged(x: Double, y: Double, timeMs: Double) {
        if glideTracker == nil {
            // 新しいストロークの開始（前のストロークの印は降ろす）
            glideSwallowsRelease = false
            glideLayoutId = nil
            guard isGlideAvailable, let size = layoutGeometrySize else { return }
            let spacing = metrics
            guard let snapshot = LayoutGeometry.snapshot(
                layout: layoutDef, size: size, keySpacing: spacing.keySpacing, rowSpacing: spacing.rowSpacing
            ) else { return }
            glideLayoutId = snapshot.layoutId
            glideTracker = GlideStrokeTracker(keys: snapshot.keys, width: snapshot.width, height: snapshot.height)
        }
        guard var tracker = glideTracker else { return }
        let started = tracker.add(x: x, y: y, timeMs: timeMs)
        glideTracker = tracker
        if started {
            // なぞりと判定: 以後、離したときのタップを取り消し、軌跡を描く
            glideSwallowsRelease = true
            toggleState = nil
        }
        if tracker.isGlide { glideTrail.set(tracker.trail) }
    }

    /// 指を離した。なぞりと判定済みなら、軌跡を `glide_input` で送って結果を反映する。
    /// 判定はストローク中（`glideTouchChanged`）に済ませる（キー側の離したときの処理より前に印を立てるため）。
    /// 離した位置は点列に加えるだけで、ここで初めてなぞりになることはない
    func glideTouchEnded(x: Double, y: Double, timeMs: Double) {
        guard var tracker = glideTracker else { return }
        glideTracker = nil
        glideTrail.clear()
        let wasGlide = tracker.isGlide
        tracker.add(x: x, y: y, timeMs: timeMs)
        guard wasGlide, let samples = tracker.finish(), let session = session else { return }
        let points = GlideGesture.points(samples)
        let layoutId = glideLayoutId
        toggleState = nil
        var consumed = false
        if let result = session.glideInput(points: points, layoutId: layoutId) {
            consecutiveFailures = 0
            apply(result, origin: "response(glide_input)")
            consumed = result.consumed
        } else if !session.lastRequestWasRPCError {
            noteCoreFailure("glide_input")
        }
        DiagLog.log("glide_input points=\(points.count) consumed=\(consumed)")
        // 認識できたときだけ、確定の触覚を 1 回
        if consumed { NagiKeyFeedback.keyDown() }
    }

    /// ジェスチャが `onEnded` なしで取り消された（システムのジェスチャに奪われたなど）。軌跡を捨てる（送らない）
    func glideTouchCancelled() {
        glideTracker = nil
        glideTrail.clear()
    }

    /// なぞりと判定されているか（キー側が、押している間のポップアップなどを止めるのに見る）
    var isGlideStroke: Bool { glideSwallowsRelease }

    /// キーを離したとき、直近のストロークがなぞりだったか。true なら、そのキーのタップ・ポップアップ選択を取り消す。
    /// 呼ぶと印を降ろす（次のタップを巻き込まないよう、1 回だけ有効）
    func takeGlideSwallowsRelease() -> Bool {
        let swallows = glideSwallowsRelease
        glideSwallowsRelease = false
        return swallows
    }

    // MARK: - 文脈（set_context）

    /// ホストの入力欄が変わった（外部からの変更・カーソル移動・自分の操作の結果）
    func hostTextChanged() {
        applier.logSnapshot("textDidChange")
        // 外部から本文が書き換えられ・空にされたのに未確定の文字列だけが残っていれば破棄する
        reconcileWithHost(trigger: "textDidChange")
        // 入力欄の種類が変わっていれば（同じ VC のまま別の欄へ移った場合など）、レイアウトと改行キーを反映し直す
        let traits = (host?.hostKeyboardType()?.rawValue ?? -1, host?.hostReturnKeyType()?.rawValue ?? -1)
        if let last = lastAppliedTraits, last.keyboard != traits.0 || last.returnKey != traits.1 {
            applyInputTraits()
        }
        // 自分の操作の結果ではない変更（カーソル移動・他アプリによる書き換え）が起きたら、
        // 直前のトグル入力の「置き換え」は続けない
        // （ホストからの通知は遅れて届くことがある。本文の末尾が直前に入れた文字のままなら、続きとみなして残す）
        // ホストの文脈は非同期で古いこと・取れないことがあるので、nil のときは捨てない
        // （末尾が直前の文字と一致しないことを確認できたときだけ捨てる）
        if let state = toggleState, Date().timeIntervalSince(lastOwnHostOperation) > ownOperationWindow,
           let context = host?.hostContextBeforeInput(), !context.hasSuffix(state.last) {
            DiagLog.log("toggleState dropped by external text change tail=\(logText(String(context.suffix(4)))) last=\(logText(state.last))")
            toggleState = nil
        }
        // 自分の操作の結果でない変更（カーソル移動・ほかの入力）なら、英字入力の語を取り直し、見直し候補も消す
        if Date().timeIntervalSince(lastOwnHostOperation) > ownOperationWindow {
            dismissRetroReview()
            resyncEnglishBuffer()
            englishUndo = nil
            refreshEnglishSuggestions()
        }
        refreshReconvertTarget()
        scheduleContextUpdate(delay: 0.05)
        refreshClipboardState()
        // 履歴ページを開いたまま入力欄がパスワード欄に替わったら、内容を引っ込める
        if isClipboardHistoryOpen { reloadClipboardPage() }
    }

    /// 入力欄そのものが切り替わった（`textDocumentProxy.documentIdentifier` が変わった）。
    /// 入力中の文字は前の欄に入っている（確定扱い）ので、新しい欄には何も反映せず、コアの状態だけを初期化し、
    /// 新しい欄の secure 判定を含む文脈をコアへ必ず送り直す
    func hostDocumentChanged() {
        DiagLog.log("document changed")
        dismissRetroReview()
        dismissStylePending()
        dismissStyleError()
        applier.reset()
        discardCompositionState(contextDelay: 0)
        closeClipboardHistory()
        // 新しい欄の種類に合わせてレイアウトと改行キーの表示を選び直す
        applyInputTraits()
    }

    /// 未確定の文字列がホストの本文と食い違っている（Discord などが送信時に入力欄を空にした等）なら、
    /// ホストには何もせず applier・コア・表示の状態を破棄する。
    /// `textDidChange` が届かないことがあるため、キーをコアへ送る直前（`send`）でも呼ぶ
    private func reconcileWithHost(trigger: String) {
        guard applier.discardIfDiverged(trigger: trigger) else { return }
        discardCompositionState(contextDelay: 0.05)
    }

    /// コア（focus_out / focus_in で入力中の状態を捨てる。ホストへの副作用は無い）と、表示の状態を初期化する。
    /// applier の状態は呼び出し側が先に破棄しておく
    private func discardCompositionState(contextDelay: TimeInterval) {
        toggleState = nil
        dismissRetroReview()
        if let session = session {
            if let result = session.focusOut() { lastRevision = max(lastRevision, result.revision) }
            if let result = session.focusIn() { lastRevision = max(lastRevision, result.revision) }
        }
        preedit = ""
        preeditParts = []
        isConverting = false
        segmentCount = 0
        focusIndex = nil
        candidates = []
        isNextWordCandidates = false
        isEnglishSuggestions = false
        selectedCandidate = -1
        isExpanded = false
        englishUndo = nil
        resyncEnglishBuffer()
        refreshReconvertTarget()
        lastSentContext = nil
        scheduleContextUpdate(delay: contextDelay)
    }

    /// 文脈の送信を予約する。連続した変更は 1 回にまとめる
    private func scheduleContextUpdate(delay: TimeInterval) {
        guard session != nil, !contextScheduled else { return }
        contextScheduled = true
        DispatchQueue.main.asyncAfter(deadline: .now() + delay) { [weak self] in
            guard let self = self else { return }
            self.contextScheduled = false
            self.sendContext()
        }
    }

    /// カーソル手前の末尾（最大 `contextLength` 文字）をコアに渡す。変換中の入力は含めない
    /// （ホストの文脈には変換中の文字列も入るため、入力中は送らず、確定・消去のあとで送る）。
    /// パスワード欄などでは文脈を送らず、secure であることだけ伝える
    private func sendContext() {
        guard let session = session, let host = host else { return }
        guard shownMarked.isEmpty, !hasPreedit else { return }
        let secure = isSecureInputActive
        let tail: String? = secure ? nil : String((host.hostContextBeforeInput() ?? "").suffix(contextLength))
        let signature = secure ? "\u{0}secure" : (tail ?? "")
        guard signature != lastSentContext else { return }
        lastSentContext = signature
        session.setContext(before: tail, secure: secure)
        DiagLog.log("set_context secure=\(secure) tail=\(DiagLog.quote(tail ?? "", redact: secure))")
    }

    // MARK: - コアとのやり取り

    /// コアに要求を送り、結果を反映する。コアが操作を消費したら true（セッションが無ければ false）
    @discardableResult
    private func send(_ label: String, _ call: (NagiSession) -> ProcessKeyResult?) -> Bool {
        guard let session = session else {
            DiagLog.log("send \(label) -> no session")
            return false
        }
        // textDidChange が来ないまま本文が空にされたケースを拾うため、キーをコアへ送る直前にも確かめる
        applier.logSnapshot("before key \(loggedLabel(label))")
        reconcileWithHost(trigger: "key")
        let shown = loggedLabel(label)
        guard let result = call(session) else {
            if session.lastRequestWasRPCError {
                // コアは生きていて要求を拒んだ（JSON-RPC のエラー応答）。無応答ではないので失敗には数えない
                DiagLog.log("send \(shown) -> rpc error")
            } else {
                DiagLog.log("send \(shown) -> no result")
                noteCoreFailure(shown)
            }
            return false
        }
        consecutiveFailures = 0
        DiagLog.log("send \(shown)")
        apply(result, origin: "response")
        return result.consumed
    }

    private func apply(_ result: ProcessKeyResult, origin: String) {
        lastOwnHostOperation = Date()
        if DiagLog.isEnabled {
            var parts: [String] = ["\(origin) consumed=\(result.consumed) rev=\(result.revision)"]
            if let commit = result.commit { parts.append("commit=\(logText(commit))") }
            if let n = result.delete_before { parts.append("delete_before=\(n)") }
            if let preedit = result.preedit {
                parts.append("preedit=\(logText(preedit.text)) cursor=\(preedit.cursor) focus=\(preedit.focus != nil)")
            }
            if let candidates = result.candidates { parts.append("candidates=\(candidates.items.count)") }
            DiagLog.log(parts.joined(separator: " "))
        }
        lastRevision = max(lastRevision, result.revision)
        if let mode = result.mode, mode != currentInputMode { currentInputMode = mode }
        if let n = result.delete_before, n > 0 {
            dismissRetroReview()
            hostDeleteBackward(Int(n))
        }
        if let commit = result.commit, !commit.isEmpty {
            dismissRetroReview()
            // 部分確定・全文確定とも同じ決定的な手順（範囲を確定扱い → 表示中の文字数だけ消す → 挿入）。
            // ホスト側の変換中の範囲の追跡に頼る置換は、実機で範囲がずれて二重になる。
            // 残りの変換中は、直後の showPreedit が新しい変換中として入れる
            lastOwnHostOperation = Date()
            applier.commit(commit)
            noteEnglishInserted(commit)
            // 確定した文字列を文脈に含めるため、ホストが反映したあとに送る
            scheduleContextUpdate(delay: 0.15)
        }
        if let preedit = result.preedit { showPreedit(preedit) }
        if let candidates = result.candidates { showCandidates(candidates) }
        refreshReconvertTarget()
        DiagLog.log("shownMarked=\(logText(shownMarked)) cursor=\(shownCursor)")
    }

    private func applyPreeditUpdate(_ update: UpdatePreeditParams) {
        // 古い通知は捨てる
        guard update.revision >= lastRevision else {
            DiagLog.log("notify update_preedit dropped rev=\(update.revision) < \(lastRevision)")
            return
        }
        DiagLog.log("notify update_preedit rev=\(update.revision) text=\(logText(update.preedit.text))")
        lastRevision = update.revision
        showPreedit(update.preedit)
        DiagLog.log("shownMarked=\(logText(shownMarked)) cursor=\(shownCursor)")
    }

    private func applyCandidatesUpdate(_ update: UpdateCandidatesParams) {
        guard update.revision >= lastRevision else {
            DiagLog.log("notify update_candidates dropped rev=\(update.revision) < \(lastRevision)")
            return
        }
        DiagLog.log("notify update_candidates rev=\(update.revision) candidates=\(update.candidates.items.count)")
        lastRevision = update.revision
        showCandidates(update.candidates)
    }

    private func showPreedit(_ view: PreeditView) {
        // 注目文節の表示（候補バー）。ホストの変換中の表示とは別に、毎回更新する
        if let focus = view.focus {
            let focused = Int(focus)
            preeditParts = view.segments.enumerated().map { index, segment in
                // 選択範囲（UTF-16）と文節の範囲が重なれば選択中
                let selected = view.selection.map {
                    segment.range.start < $0.end && $0.start < segment.range.end
                } ?? false
                return PreeditPart(id: index, text: segment.surface, focused: index == focused, selected: selected)
            }
        } else {
            preeditParts = []
            showingStylePicker = false
        }
        segmentCount = view.segments.count
        focusIndex = view.focus.map { Int($0) }
        preedit = view.text
        isConverting = view.focus != nil
        refreshReconvertTarget()
        let cursor = HostCompositionApplier.markedCursor(
            coreCursor: Int(view.cursor), text: view.text, converting: view.focus != nil
        )
        guard view.text != shownMarked || cursor != shownCursor else { return }
        lastOwnHostOperation = Date()
        if view.text.isEmpty {
            applier.clear()
            scheduleContextUpdate(delay: 0.15)
        } else {
            applier.setMarked(view.text, cursor: cursor)
        }
    }

    private func showCandidates(_ view: CandidatesView) {
        // コアの候補（変換・次語予測）が来たら、英字入力の予測候補は引っ込める
        isEnglishSuggestions = false
        let kind = classifyCandidates(view, hasPreedit: hasPreedit)
        if kind == .hidden {
            // visible = false（次語候補が入力の開始などで消える）も、候補なしと同じに片付ける
            candidates = []
        } else {
            candidates = view.items.enumerated().map { index, item in
                CandidateItem(
                    id: index, surface: item.surface, covers: item.covers.map { Int($0) },
                    hint: fuzzyHint(sources: item.sources, reading: item.reading),
                    glideHint: glideHint(sources: item.sources, surface: item.surface, reading: item.reading)
                )
            }
        }
        isNextWordCandidates = (kind == .nextWord)
        selectedCandidate = candidates.isEmpty ? -1 : Int(view.selected)
        // 次語候補は選ぶまで確定しない候補ではないので、展開パネルは開かない
        if candidates.isEmpty || isNextWordCandidates { isExpanded = false }
    }

    // MARK: - ホストへの操作（ログ付き）

    /// 直接テキストを挿入する（括弧の自動閉じ対応）
    private func hostInsertDirect(_ text: String) {
        if let pair = BracketPairs.insertion(for: text, enabled: ios.autoCloseBrackets, hasPreedit: hasPreedit) {
            hostInsert(pair.text)
            lastOwnHostOperation = Date()
            DiagLog.log("host adjustCursor \(pair.cursorOffset)")
            host?.hostAdjustCursor(by: pair.cursorOffset)
        } else {
            hostInsert(text)
        }
    }

    /// - log: false なら内容をログに出さない（クリップボードの内容など）
    private func hostInsert(_ text: String, log: Bool = true) {
        applier.flushPending()
        // applier を通らない操作なので、古い照合を走らせないよう applier に知らせる
        applier.noteExternalOperation()
        lastOwnHostOperation = Date()
        DiagLog.log(log ? "host insertText \(logText(text))" : "host insertText (内容は記録しない)")
        host?.hostInsertText(text)
        noteEnglishInserted(text)
    }

    private func hostDeleteBackward(_ count: Int) {
        applier.flushPending()
        applier.noteExternalOperation()
        lastOwnHostOperation = Date()
        DiagLog.log("host deleteBackward x\(count)")
        for _ in 0..<count { host?.hostDeleteBackward() }
        englishBuffer = String(englishBuffer.dropLast(count))
    }

    /// ログに出す操作名。パスワード欄などでは、押したキーが分かる（かな 12 キーの行・方向など）ので伏せる
    private func loggedLabel(_ label: String) -> String {
        guard DiagLog.isEnabled, isSecureInputActive else { return label }
        return "<secure>"
    }

    /// ログ用の文字列。パスワード欄などでは内容を伏せる
    private func logText(_ text: String) -> String {
        DiagLog.quote(text, redact: isSecureInputActive)
    }
}

// MARK: - 確定後の見直し（retro_review）・再変換（exp.reconvert）・通知（style_error）

extension KeyboardModel {
    private func applyRetroReview(_ params: RetroReviewParams) {
        guard params.revision >= lastRevision else {
            DiagLog.log("notify retro_review dropped rev=\(params.revision) < \(lastRevision)")
            return
        }
        guard !isSecureInputActive else {
            dismissRetroReview()
            return
        }
        let now = Date()
        retroOffer.show(
            originalSurface: params.original_surface,
            candidateSurfaces: params.candidates.map(\.surface),
            now: now
        )
        syncRetroReview(now: now)
    }

    private func syncRetroReview(now: Date = Date()) {
        retroExpireWorkItem?.cancel()
        retroExpireWorkItem = nil
        let surface = retroOffer.surface(now: now)
        if retroReviewSurface != surface { retroReviewSurface = surface }
        if let remaining = retroOffer.remainingLifetime(now: now) {
            let item = DispatchWorkItem { [weak self] in
                guard let self = self else { return }
                let current = Date()
                _ = self.retroOffer.expireIfNeeded(now: current)
                self.syncRetroReview(now: current)
            }
            retroExpireWorkItem = item
            DispatchQueue.main.asyncAfter(deadline: .now() + remaining + 0.05, execute: item)
        }
    }

    /// 確定後の見直し（「もしかして: …」）を閉じる
    func dismissRetroReview() {
        retroExpireWorkItem?.cancel()
        retroExpireWorkItem = nil
        retroOffer.clear()
        if retroReviewSurface != nil { retroReviewSurface = nil }
    }

    /// 確定後の見直し（「もしかして: …」）を採用して、直前の確定文字列を置き換える
    func acceptRetroReview() {
        let now = Date()
        guard let index = retroOffer.acceptIndex(now: now), let session = session else {
            dismissRetroReview()
            return
        }
        let original = retroOffer.originalSurface(now: now)
        dismissRetroReview()
        guard let result = session.acceptRetroReview(index: index) else { return }
        let savedMarked = shownMarked
        let savedCursor = shownCursor
        let before = RetroReviewOffer.committedBefore(
            contextBefore: host?.hostContextBeforeInput(),
            markedText: savedMarked,
            markedCursor: savedCursor,
            originalSurface: original
        )
        guard let edit = RetroReviewOffer.replacement(
            replaceLenUTF16: result.replace_len_utf16,
            text: result.text,
            before: before,
            originalSurface: original
        ) else {
            DiagLog.log("accept_retro_review skipped (context mismatch)")
            return
        }
        DiagLog.log("accept_retro_review delete=\(edit.deleteCount) len=\(edit.text.utf16.count)")
        if !savedMarked.isEmpty { applier.clear() }
        hostDeleteBackward(edit.deleteCount)
        hostInsert(edit.text)
        if !savedMarked.isEmpty { applier.setMarked(savedMarked, cursor: savedCursor) }
    }

    /// 選択中のテキストが再変換・単語登録の対象になるかを更新する（ホストの選択は 1 回だけ読む）
    func refreshReconvertTarget() {
        let selected = !hasPreedit && !isSecureInputActive ? host?.hostSelectedText() : nil
        let target = ReconvertGuard.targetText(
            enabled: ios.reconvertEnabled,
            hasPreedit: hasPreedit,
            isSecure: isSecureInputActive,
            selected: ios.reconvertEnabled ? selected : nil
        )
        if reconvertTarget != target { reconvertTarget = target }
        let word = WordRegisterLogic.candidate(selected: selected, hasPreedit: hasPreedit, isSecure: isSecureInputActive)
        if registerWordCandidate != word { registerWordCandidate = word }
    }

    // MARK: - 単語登録（選択範囲 → ユーザー辞書）

    /// 登録ビューを開く。読みは、かなだけの表記ならそのまま、漢字などを含むならコアの再変換で得た読みを初期値にする
    /// （拡張の中では読みを自由に打てないため。得られなければ空のままで登録できない）
    func openWordRegister() {
        guard let surface = registerWordCandidate, !hasPreedit, !isSecureInputActive else { return }
        toggleState = nil
        wordRegisterResult = nil
        wordRegisterDraft = WordRegisterDraft(surface: surface, reading: wordReading(of: surface) ?? "")
        isRegisteringWord = true
        isExpanded = false
    }

    func closeWordRegister() {
        guard isRegisteringWord || wordRegisterResult != nil else { return }
        isRegisteringWord = false
        wordRegisterResult = nil
    }

    /// 入力内容でユーザー辞書へ保存し、成功したらコアに読み直させる
    func submitWordRegister() {
        let draft = wordRegisterDraft
        let result = NagiUserDictStore.registerWord(surface: draft.surface, reading: draft.reading, pos: draft.pos)
        wordRegisterResult = result
        guard result == .saved else {
            DiagLog.log("word register failed")
            return
        }
        DiagLog.log("word register saved")
        if let session = session, session.reloadConfig() == nil, !session.lastRequestWasRPCError {
            noteCoreFailure("reload_config")
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + 1.2) { [weak self] in
            guard let self = self, self.wordRegisterResult == .saved else { return }
            self.closeWordRegister()
        }
    }

    /// 表記の読み。かなだけなら表記から、そうでなければコアの再変換の文節の読みをつなげる（ホストには反映しない）
    private func wordReading(of surface: String) -> String? {
        if let kana = WordRegisterLogic.kanaReading(of: surface) { return kana }
        guard let session = session, let result = session.reconvert(text: surface) else { return nil }
        lastRevision = max(lastRevision, result.revision)
        let reading = result.preedit?.segments.map { $0.reading }.joined()
        // 再変換で始まった状態は、ホストへ反映せずに捨てる
        if let resetResult = session.reset() {
            lastRevision = max(lastRevision, resetResult.revision)
        }
        guard let reading = reading else { return nil }
        return WordRegisterLogic.kanaReading(of: reading)
    }

    // MARK: - スタイル変換・範囲操作・モード

    /// 候補バーの ✨ で出したプリセットを実行する（入力中・変換中の文字列全体が対象。結果は通知で反映される）
    func runStyle(_ id: String) {
        showingStylePicker = false
        toggleState = nil
        send("style_action") { $0.perform(.styleAction(id)) }
    }

    /// 変換中の注目文節を `index` の文節へ移す（現在の注目との差だけ ←/→ を送り、最後の応答だけ反映する）
    func moveFocus(to index: Int) {
        guard isConverting, let current = focusIndex, index != current, (0..<segmentCount).contains(index),
              let session = session else { return }
        toggleState = nil
        let direction: TouchDirection = index > current ? .right : .left
        let steps = abs(index - current)
        let label = loggedLabel("move_focus \(direction.rawValue) x\(steps)")
        applier.logSnapshot("before key \(label)")
        reconcileWithHost(trigger: "key")
        guard isConverting else { return }
        var merged: ProcessKeyResult?
        for _ in 0..<steps {
            guard let result = session.perform(.moveFocus(direction)) else {
                if !session.lastRequestWasRPCError {
                    noteCoreFailure(label)
                }
                break
            }
            consecutiveFailures = 0
            if let prev = merged {
                merged = ProcessKeyResult(
                    consumed: prev.consumed || result.consumed,
                    commit: result.commit ?? prev.commit,
                    preedit: result.preedit ?? prev.preedit,
                    candidates: result.candidates ?? prev.candidates,
                    mode: result.mode ?? prev.mode,
                    delete_before: result.delete_before ?? prev.delete_before,
                    reconvert_selection: result.reconvert_selection ?? prev.reconvert_selection,
                    revision: max(prev.revision, result.revision)
                )
            } else {
                merged = result
            }
        }
        if let result = merged {
            DiagLog.log("send \(label)")
            apply(result, origin: "response")
        }
    }

    func moveFocus(_ direction: TouchDirection) {
        guard isConverting else { return }
        toggleState = nil
        send("move_focus \(direction.rawValue)") { $0.perform(.moveFocus(direction)) }
    }

    func resizeSegment(_ direction: TouchDirection) {
        guard isConverting else { return }
        toggleState = nil
        send("resize_segment \(direction.rawValue)") { $0.perform(.resizeSegment(direction)) }
    }

    func extendSelection(_ direction: TouchDirection) {
        guard isConverting else { return }
        toggleState = nil
        send("extend_selection \(direction.rawValue)") { $0.perform(.extendSelection(direction)) }
    }

    func convertSelection() {
        guard isConverting else { return }
        toggleState = nil
        send("convert_selection") { $0.perform(.convertSelection) }
    }

    func toKatakana() { performConversionAction("to_katakana", .toKatakana) }
    func toHiragana() { performConversionAction("to_hiragana", .toHiragana) }
    func toHalfwidth() { performConversionAction("to_hankaku", .toHankaku) }

    private func performConversionAction(_ label: String, _ action: TouchAction) {
        guard hasPreedit else { return }
        toggleState = nil
        send(label) { $0.perform(action) }
    }

    /// 入力モードを切り替える（コアへ通知し、かな系 / 英数系に合わせてレイアウトも連動させる）
    func setInputMode(_ mode: InputMode) {
        toggleState = nil
        if session != nil {
            send("set_mode") { $0.perform(.setMode(mode)) }
        }
        if currentInputMode != mode { currentInputMode = mode }
        let expected = InputModeLogic.targetLayout(for: mode)
        if layoutDef.mode != expected.mode {
            autoSelectedLayout = false
            changeLayout(target: expected.target)
        } else {
            refreshEnglishSuggestions()
        }
    }

    /// 選択中のテキストを再変換する（`reconvert` RPC → 変換中状態と候補表示へ移行）
    func performReconvert() {
        guard let target = reconvertTarget, !hasPreedit, !isSecureInputActive, let session = session else { return }
        toggleState = nil
        dismissRetroReview()
        reconvertTarget = nil
        DiagLog.log("reconvert len=\(target.utf16.count)")
        guard let result = session.reconvert(text: target) else {
            if !session.lastRequestWasRPCError { noteCoreFailure("reconvert") }
            return
        }
        consecutiveFailures = 0
        apply(result, origin: "response(reconvert)")
        if hasPreedit && candidates.isEmpty {
            send("start_convert(reconvert)") { $0.perform(.startConvert) }
        }
    }

    private func handleNotify(_ params: NotifyParams) {
        switch StyleNotify.bannerAction(from: params) {
        case .showPending(let message):
            DiagLog.log("notify style_pending")
            showStylePending(message)
        case .clearPending:
            DiagLog.log("notify style_done")
            dismissStylePending()
        case .showError(let message):
            DiagLog.log("notify style_error: \(message)")
            dismissStylePending()
            showStyleError(message)
        case nil:
            if params.level != .info {
                DiagLog.log("notify code=\(params.code ?? "-") level=\(params.level.rawValue)")
            }
        }
    }

    func showStylePending(_ message: String) {
        stylePendingWorkItem?.cancel()
        stylePendingMessage = message
        let item = DispatchWorkItem { [weak self] in
            self?.stylePendingWorkItem = nil
            self?.stylePendingMessage = nil
        }
        stylePendingWorkItem = item
        DispatchQueue.main.asyncAfter(deadline: .now() + StyleNotify.pendingDisplayDuration, execute: item)
    }

    func dismissStylePending() {
        stylePendingWorkItem?.cancel()
        stylePendingWorkItem = nil
        if stylePendingMessage != nil { stylePendingMessage = nil }
    }

    func cancelStyle() {
        dismissStylePending()
        send("cancelStyle") { $0.perform(.cancel) }
    }

    func showStyleError(_ message: String) {
        styleErrorWorkItem?.cancel()
        styleErrorMessage = message
        let item = DispatchWorkItem { [weak self] in
            self?.styleErrorWorkItem = nil
            self?.styleErrorMessage = nil
        }
        styleErrorWorkItem = item
        DispatchQueue.main.asyncAfter(deadline: .now() + StyleNotify.displayDuration, execute: item)
    }

    func dismissStyleError() {
        styleErrorWorkItem?.cancel()
        styleErrorWorkItem = nil
        if styleErrorMessage != nil { styleErrorMessage = nil }
    }
}

// MARK: - 英字入力の予測候補・スペル訂正（H-146）

extension KeyboardModel {
    /// 英字入力の予測候補を出す状況か（英字のレイアウト・全角英数以外・入力中の文字列なし・パスワード欄でない・設定オン）
    var englishSuggestActive: Bool {
        session != nil && currentInputMode != .zenkakuAlnum && EnglishAssistPolicy.shouldSuggest(
            mode: layoutDef.mode, setting: ios.englishSuggest, isSecure: isSecureInputActive,
            hasPreedit: hasPreedit
        )
    }

    /// 自動修正してよい状況か（候補を出す状況で、設定オン・入力欄が断っていない・URL やメールの欄でない）
    private var englishAutocorrectActive: Bool {
        EnglishAssistPolicy.shouldAutocorrect(
            suggest: englishSuggestActive, setting: ios.englishAutocorrect,
            hostDisabled: host?.hostAutocorrectionDisabled() ?? false, keyboardType: host?.hostKeyboardType()
        )
    }

    /// 自分で入れた文字を、追っている末尾のテキストに足す（長くなりすぎないよう末尾だけ残す）
    func noteEnglishInserted(_ text: String) {
        englishBuffer = String((englishBuffer + text).suffix(64))
    }

    /// 追っている末尾のテキストを、ホストの文脈から取り直す（取れなければ空）
    func resyncEnglishBuffer() {
        englishBuffer = String((host?.hostContextBeforeInput() ?? "").suffix(64))
    }

    /// カーソル直前の語の候補を取り直して候補バーに出す。出す状況でなければ引っ込める
    func refreshEnglishSuggestions() {
        guard englishSuggestActive, let session = session else {
            clearEnglishSuggestions()
            return
        }
        let word = EnglishWord.current(before: englishBuffer)
        guard !word.isEmpty, let result = session.englishSuggest(word) else {
            clearEnglishSuggestions()
            return
        }
        englishWord = word
        englishAutocorrectTarget = englishAutocorrectActive ? result.autocorrect : nil
        // 打ったままの語しか無ければ、候補バーの代わりにツールバーを出す
        guard result.suggestions.count > 1 else {
            clearEnglishSuggestions()
            return
        }
        let target = englishAutocorrectTarget
        candidates = result.suggestions.enumerated().map { index, s in
            // 直す対象があるときは、打ったままの語を引用符で囲んで「このまま」と分かるようにする
            let display = (s.kind == .typed && target != nil) ? "“\(s.text)”" : s.text
            return CandidateItem(id: index, surface: display, covers: nil, englishText: s.text)
        }
        isEnglishSuggestions = true
        isNextWordCandidates = false
        isExpanded = false
        // 自動修正の対象（スペースで入る語）を選択中の色で示す
        selectedCandidate = target.flatMap { t in result.suggestions.firstIndex { $0.text == t } } ?? -1
    }

    /// 英字入力の予測候補を引っ込める（コアの候補は触らない）
    func clearEnglishSuggestions() {
        englishAutocorrectTarget = nil
        englishWord = ""
        guard isEnglishSuggestions else { return }
        isEnglishSuggestions = false
        candidates = []
        selectedCandidate = -1
        isExpanded = false
    }

    /// 語の区切り（スペース・句読点）を入れる。直前の語に自動修正の対象があれば、先に直す
    func insertEnglishDelimiter(_ delimiter: String) {
        let word = EnglishWord.current(before: englishBuffer)
        englishUndo = nil
        if !word.isEmpty, word == englishWord, let target = englishAutocorrectTarget, target != word,
           englishAutocorrectActive {
            hostDeleteBackward(word.count)
            hostInsert(target + delimiter)
            englishUndo = EnglishAutocorrectUndo(original: word, replacement: target, trailing: delimiter)
            DiagLog.log("english autocorrect applied")
            learnEnglishWord(target, source: .typed)
        } else {
            hostInsert(delimiter)
            learnEnglishWord(word, source: .typed)
        }
        clearEnglishSuggestions()
    }

    /// 直前の自動修正を取り消す（⌫）。取り消したら `true`
    func revertEnglishAutocorrect() -> Bool {
        guard let undo = englishUndo else { return false }
        englishUndo = nil
        guard englishSuggestActive, undo.matches(context: englishBuffer) else { return false }
        let edit = undo.revert
        hostDeleteBackward(edit.delete)
        hostInsert(edit.insert)
        DiagLog.log("english autocorrect reverted")
        // 打った綴りを正しい語として覚える（次からは直さない）
        learnEnglishWord(undo.original, source: .reverted)
        refreshEnglishSuggestions()
        return true
    }

    /// 英字入力の候補を選ぶ: 打っている途中の語を候補に置き換えて、後ろにスペースを入れる
    func selectEnglishSuggestion(_ index: Int) {
        guard candidates.indices.contains(index), let text = candidates[index].englishText else { return }
        let word = EnglishWord.current(before: englishBuffer)
        let nextIsSpace = host?.hostContextAfterInput()?.first == " "
        let edit = EnglishSelection.edit(word: word, suggestion: text, nextIsSpace: nextIsSpace)
        DiagLog.log("english select index=\(index)")
        englishUndo = nil
        if edit.delete > 0 { hostDeleteBackward(edit.delete) }
        hostInsert(edit.insert)
        learnEnglishWord(text, source: .suggestion)
        clearEnglishSuggestions()
    }

    /// 確定した語を学習する（英字入力の候補を出す状況のときだけ。パスワード欄では呼ばれない）
    func learnEnglishWord(_ word: String, source: EnglishCommitSource) {
        guard !word.isEmpty, englishSuggestActive, let session = session else { return }
        session.englishCommit(word, source: source)
    }
}
