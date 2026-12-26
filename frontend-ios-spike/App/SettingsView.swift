import SwiftUI
import UIKit

// 設定タブ（docs/ios-settings.md）。コアの設定項目（`get_settings` の記述子）と iOS 固有の項目
// （`Shared/IOSSettings.swift`）を、同じ見た目の汎用フォームで出す。項目ごとの知識（範囲・既定値・検証）は
// コアと `NagiIOSSettings.definitions` にあり、ここでは記述子から行を組み立てて描くだけにする。

/// 設定画面の表示モード。切り替えても設定値は変わらない（表示する項目が変わるだけ）
enum NagiUIMode: String {
    case simple
    case detail
}

/// 設定画面の 1 行（コアの項目・iOS 固有の項目・レイアウトの割り当てのいずれか）
struct NagiSettingRow: Identifiable {
    enum Origin {
        /// コアの `config.toml`（`update_settings`）
        case core
        /// `ios-settings.json`
        case ios
        /// かな・英字モードのレイアウトの割り当て（`LayoutAssignment`）
        case layout
    }

    struct Option {
        let value: String
        let label: String
    }

    enum Control {
        case toggle
        case intStepper(min: Int, max: Int, step: Int)
        case floatStepper(min: Double, max: Double, step: Double)
        case choice([Option])
        /// 選択肢の部分集合を順序つきで選ぶ（ツールバーの項目など）
        case list([Option])
        /// 選択肢から複数を選ぶ（種類の選択など。それぞれオン/オフ）
        case multi([Option])
        case text
        /// 色（`#RRGGBB`。ColorPicker）
        case color
    }

    let key: String
    let origin: Origin
    var group: String
    let label: String
    let description: String
    let control: Control
    /// true ならシンプルモードにも出す
    let isSimple: Bool
    /// 反映にキーボードの開き直し（エンジンの再起動）が要る
    let requiresRestart: Bool
    /// 開発者向けの項目（開発者モードがオフのときは出さない）
    var isDeveloper = false

    var id: String { key }
}

struct NagiSettingSection: Identifiable {
    let title: String
    let rows: [NagiSettingRow]

    var id: String { title }
}

/// 設定画面の状態。コアの呼び出しはすべて専用の直列キューで行い、結果をメインキューで反映する
/// （`NagiEngine` / `NagiSession` はスレッドを跨いで同時に触れない）
final class NagiSettingsModel: ObservableObject {
    private static let uiModeKey = "ui.mode"
    static let learningGroup = "学習と辞書"
    static let clipboardGroup = "クリップボード履歴"
    static let developerGroup = "開発者"
    /// セクションの並び（無い名前は最後に、出てきた順で並ぶ）。コアの記述子の `group` はデスクトップと共通なので、
    /// iOS の設定画面では `displayGroup(for:)` で組み直して、用途ごとの画面に分ける
    private static let groupOrder = ["かな入力", "英字入力", "タッチとキー操作", "変換", "候補と予測", "誤入力の補正", "学習と辞書", "外観とレイアウト", "クリップボード履歴", "性能とモード", "プライバシー", "アップデート", "実験的", "開発者"]
    private static let touchKeys: Set<String> = [NagiIOSSettings.Key.flickSensitivity, NagiIOSSettings.Key.flickThresholdPt, NagiIOSSettings.Key.flickPopup, NagiIOSSettings.Key.flickHints, NagiIOSSettings.Key.flickLongPressMs, NagiIOSSettings.Key.keyRepeatDelayMs, NagiIOSSettings.Key.keyRepeatMs, NagiIOSSettings.Key.spaceSwipe, NagiIOSSettings.Key.spaceSwipeStepPt, NagiIOSSettings.Key.spaceSwipeAccel, NagiIOSSettings.Key.spaceSwipeAccelStrength, NagiIOSSettings.Key.backspaceSwipe, NagiIOSSettings.Key.keyboardHaptic, NagiIOSSettings.Key.keyboardSound]
    private static let englishKeys: Set<String> = [NagiIOSSettings.Key.englishSuggest, NagiIOSSettings.Key.englishAutocorrect, NagiIOSSettings.Key.keepPreeditOnEnglish, "input.auto_space_alpha", "input.shift_letter"]
    /// セクション内の行の並び（ここに無い項目は後ろに、元の順で並ぶ）
    private static let rowOrder: [String] = [
        // かな入力
        NagiIOSSettings.Key.toggleInput,
        "input.punctuation",
        "input.dakuten_cycle",
        "input.romaji_carryover",
        "input.glide",
        NagiIOSSettings.Key.autoCloseBrackets,
        NagiIOSSettings.Key.composeNumbers,
        NagiIOSSettings.Key.keepPreeditOnSymbols,
        "input.show_reading",
        "input.space_width",
        // 英字入力
        "input.auto_english.mode",
        NagiIOSSettings.Key.englishSuggest,
        NagiIOSSettings.Key.englishAutocorrect,
        "input.english.literal_correction",
        "input.english.learn",
        NagiIOSSettings.Key.keepPreeditOnEnglish,
        "input.auto_space_alpha",
        "input.shift_letter",
        // タッチとキー操作
        NagiIOSSettings.Key.keyboardHaptic,
        NagiIOSSettings.Key.keyboardSound,
        NagiIOSSettings.Key.flickSensitivity,
        NagiIOSSettings.Key.flickHints,
        NagiIOSSettings.Key.flickPopup,
        NagiIOSSettings.Key.flickThresholdPt,
        NagiIOSSettings.Key.flickLongPressMs,
        NagiIOSSettings.Key.spaceSwipe,
        NagiIOSSettings.Key.spaceSwipeStepPt,
        NagiIOSSettings.Key.spaceSwipeAccel,
        NagiIOSSettings.Key.spaceSwipeAccelStrength,
        NagiIOSSettings.Key.backspaceSwipe,
        NagiIOSSettings.Key.keyRepeatDelayMs,
        NagiIOSSettings.Key.keyRepeatMs,
        // 外観とレイアウト
        "keyboard.layout_kana",
        "keyboard.layout_alpha",
        NagiIOSSettings.Key.keyboardTheme,
        NagiIOSSettings.Key.keyboardAccent,
        NagiIOSSettings.Key.keyboardAccentCustomHex,
        NagiIOSSettings.Key.keyboardHeight,
        NagiIOSSettings.Key.keyboardHeightScale,
        NagiIOSSettings.Key.keyboardOneHanded,
        NagiIOSSettings.Key.keyboardOneHandedWidth,
        NagiIOSSettings.Key.keyboardKeySpacingPt,
        NagiIOSSettings.Key.keyboardKeyCornerPt,
        NagiIOSSettings.Key.keyboardLayoutByField,
        NagiIOSSettings.Key.keyboardSwitchOrder,
        NagiIOSSettings.Key.toolbarItems,
        NagiIOSSettings.Key.candbarPasteButton,
        // 候補と予測
        "predict.enabled",
        "predict.min_chars",
        "predict.next_word",
        "predict.next_word_count",
        "predict.next_word_llm",
        "rewriter.emoji",
        "rewriter.kaomoji",
        "convert.calculator",
        "convert.date_time",
        "convert.time_zone",
        "convert.half_width_alnum",
        "convert.loanword.enabled",
        "convert.symbol_position",
        "rerank.enabled",
        // 誤入力の補正
        "input.fuzzy.enabled",
        "input.fuzzy.strength",
        "input.fuzzy.kinds",
        "input.fuzzy.max_candidates",
        "input.fuzzy.use_touch_coords",
        "input.fuzzy.misspellings",
        "input.fuzzy.personalize",
        "input.fuzzy.retro_review",
        // 学習と辞書
        "learning.enabled",
        "learning.strength",
        "learning.forget_days",
        "learning.max_entries",
        "userdict.enabled",
        "userdict.max_entries",
        "snippet.enabled",
    ]

    /// 行が属する設定画面のセクション名
    static func displayGroup(for row: NagiSettingRow) -> String {
        let key = row.key
        if touchKeys.contains(key) { return "タッチとキー操作" }
        if englishKeys.contains(key) || key.hasPrefix("input.english.") || key.hasPrefix("input.auto_english.") { return "英字入力" }
        if key.hasPrefix("input.fuzzy.") { return "誤入力の補正" }
        if key == NagiIOSSettings.Key.keyboardCommitMethod { return "実験的" }
        switch row.group {
        case "入力": return "かな入力"
        case "動作モード": return "性能とモード"
        case "予測変換", "表記の候補", "候補の再ランク": return "候補と予測"
        case "学習", "ユーザー辞書": return learningGroup
        case "キーボード": return "外観とレイアウト"
        default: return row.group
        }
    }

    private static func rowRank(_ key: String) -> Int {
        rowOrder.firstIndex(of: key) ?? rowOrder.count
    }

    /// コアの項目のうち、iOS では出さないもの。`conversion.model` はモデルのファイルのパスで、
    /// キーボードが配置済みのモデルから自動で決める（手で書き換えると読み込めなくなる）
    private static let hiddenCoreKeys: Set<String> = ["conversion.model"]

    private static var defaults: UserDefaults? {
        UserDefaults(suiteName: SharedStore.shared.appGroupId)
    }

    /// 表示モード（App Group の UserDefaults `ui.mode`。既定はシンプル）
    @Published var mode: NagiUIMode {
        didSet { Self.defaults?.set(mode.rawValue, forKey: Self.uiModeKey) }
    }
    @Published private(set) var coreItems: [SettingItem] = []
    @Published private(set) var coreLoaded = false
    /// コアに接続できない・保存できないなどの理由
    @Published private(set) var coreMessage: String?
    /// 設定ファイルが壊れている等で値を読めなかった理由（このとき変更は保存されない）
    @Published private(set) var snapshotError: String?
    @Published private(set) var fieldErrors: [String: String] = [:]
    @Published private(set) var ios = NagiIOSSettings()
    @Published private(set) var layoutRows: [NagiSettingRow] = []
    @Published private(set) var iosSaveError: String?
    @Published private(set) var learningNotice: String?
    @Published private(set) var clipboardNotice: String?

    private let coreQueue = DispatchQueue(label: "com.shiki.nagi.settings.core")
    /// 以下 2 つは coreQueue の上でだけ触る
    private var session: NagiSession?
    private var userDirPath: String?
    /// 送信中の update_settings の数（メインキューでだけ触る）。0 になったときだけ最新の状態で上書きする
    private var inFlight = 0

    init() {
        let raw = Self.defaults?.string(forKey: Self.uiModeKey) ?? ""
        mode = NagiUIMode(rawValue: raw) ?? .simple
    }

    // MARK: - 読み込み

    /// 画面を開いたときに呼ぶ。キーボードや他の操作で変わった値を読み直す
    func start() {
        ios = NagiIOSSettingsStore.load()
        DiagLog.setMaxBytes(kbText: ios.string(NagiIOSSettings.Key.diagMaxSizeKB))
        NagiDeveloperMode.shared.update(ios.developerMode)
        layoutRows = buildLayoutRows()
        reloadCore()
    }

    /// - keepingMessage: 読み直しのあとにも残したい注意（保存の失敗など）。読み直しは成功すると
    ///   `coreMessage` を消すので、その後に設定する
    func reloadCore(keepingMessage: String? = nil) {
        coreQueue.async { [weak self] in
            guard let self = self else { return }
            let opened = self.ensureSession()
            let snapshot = opened.session?.getSettings()
            DispatchQueue.main.async {
                self.coreLoaded = true
                if let snapshot = snapshot {
                    Self.syncGlideIndex(items: snapshot.items)
                    self.coreItems = snapshot.items
                    self.snapshotError = snapshot.error
                    self.coreMessage = nil
                } else {
                    self.coreMessage = opened.message ?? "コアから設定を読めませんでした"
                }
                if let keep = keepingMessage { self.coreMessage = keep }
            }
        }
    }

    /// `input.glide`（なぞり入力）の値を記録し、オンなら索引を作る（無い・古いときだけ。`GlideIndexBuilder`）。
    /// 索引はホストアプリが辞書から作り、拡張は読むだけ（decisions.md H-84）
    private static func syncGlideIndex(items: [SettingItem]) {
        guard let item = items.first(where: { $0.key == "input.glide" }),
              case .bool(let on)? = item.value else { return }
        GlideIndexPreference.record(enabled: on)
        if on {
            Task { @MainActor in GlideIndexBuilder.shared.ensureBuiltIfWanted() }
        }
    }

    /// 設定の読み書き用のコア（変換モデルは読み込まない）を用意する。キーボード拡張と同じ `<App Group>/user`
    /// を使うので、書いた `config.toml` を拡張が読む。coreQueue の上で呼ぶ
    private func ensureSession() -> (session: NagiSession?, message: String?) {
        if let session = session { return (session, nil) }
        let store = SharedStore.shared
        let prepared = ProductSession.prepareUserDir(
            store: store,
            modelPath: ProductSession.preferredModelPath(store: store)
        )
        guard let userDir = prepared.path else {
            return (nil, "設定の保存先を作れません（\(prepared.detail)）")
        }
        userDirPath = userDir
        // 辞書が無くても設定は読み書きできる（コアは辞書が無ければ読みそのまま返す縮退で起動する）
        let dataDir = store.dataDir().path ?? (userDir as NSString).appendingPathComponent("data")
        guard let engine = NagiEngine(dataDir: dataDir, userDir: userDir, noLLM: true),
              let created = NagiSession(engine: engine, sessionId: "settings") else {
            return (nil, "設定を扱うエンジンを起動できませんでした")
        }
        session = created
        return (created, nil)
    }

    // MARK: - 表示する行

    var sections: [NagiSettingSection] {
        let all = (coreRows() + iosRows() + layoutRows)
            .filter { mode == .detail || $0.isSimple }
            .map { row -> NagiSettingRow in
                var moved = row
                moved.group = Self.displayGroup(for: row)
                return moved
            }
            .enumerated()
            .sorted { (Self.rowRank($0.element.key), $0.offset) < (Self.rowRank($1.element.key), $1.offset) }
            .map { $0.element }
            // 開発者向けの項目は、開発者モードがオンのときだけ
            .filter { !$0.isDeveloper || ios.developerMode }
        var titles: [String] = []
        for row in all where !titles.contains(row.group) {
            titles.append(row.group)
        }
        // 学習データの削除ボタンの置き場として、項目が無くても学習セクションは出す
        if !titles.contains(Self.learningGroup) { titles.append(Self.learningGroup) }
        // 履歴の全削除ボタンと説明の置き場として、項目が無くても（シンプルモードでも）クリップボード履歴のセクションは出す
        if !titles.contains(Self.clipboardGroup) { titles.append(Self.clipboardGroup) }
        // 開発者モードがオンなら、シンプルモードでも「開発者」画面への入口を出す
        if ios.developerMode && !titles.contains(Self.developerGroup) { titles.append(Self.developerGroup) }
        let ranked = titles.enumerated()
            .map { (offset, title) -> (Int, Int, String) in (Self.groupOrder.firstIndex(of: title) ?? Self.groupOrder.count, offset, title) }
            .sorted { ($0.0, $0.1) < ($1.0, $1.1) }
        return ranked.map { entry in
            NagiSettingSection(title: entry.2, rows: all.filter { $0.group == entry.2 })
        }
    }

    private func coreRows() -> [NagiSettingRow] {
        coreItems.compactMap { item -> NagiSettingRow? in
            if item.platforms == .desktop || Self.hiddenCoreKeys.contains(item.key) { return nil }
            let control: NagiSettingRow.Control
            switch item.kind {
            case .bool:
                control = .toggle
            case .int(let range):
                control = .intStepper(min: Int(range.min), max: Int(range.max), step: max(Int(range.step), 1))
            case .float(let range):
                control = .floatStepper(min: range.min, max: range.max, step: range.step > 0 ? range.step : 0.1)
            case .choice(let choices):
                control = .choice(choices.options.map { NagiSettingRow.Option(value: $0.value, label: $0.label) })
            case .text:
                control = .text
            }
            return NagiSettingRow(
                key: item.key, origin: .core, group: item.group, label: item.label,
                description: item.description, control: control,
                isSimple: item.level == .simple, requiresRestart: item.requires_restart)
        }
    }

    private func iosRows() -> [NagiSettingRow] {
        NagiIOSSettings.definitions.map { def -> NagiSettingRow in
            let control: NagiSettingRow.Control
            switch def.kind {
            case .bool:
                control = .toggle
            case .int(let lo, let hi, let step):
                control = .intStepper(min: lo, max: hi, step: step)
            case .float(let lo, let hi, let step):
                control = .floatStepper(min: lo, max: hi, step: step)
            case .choice(let choices):
                control = .choice(choices.map { NagiSettingRow.Option(value: $0.value, label: $0.label) })
            case .list(let choices):
                control = .list(choices.map { NagiSettingRow.Option(value: $0.value, label: $0.label) })
            case .multi(let choices):
                control = .multi(choices.map { NagiSettingRow.Option(value: $0.value, label: $0.label) })
            case .color:
                control = .color
            }
            return NagiSettingRow(
                key: def.key, origin: .ios, group: def.group, label: def.label,
                description: def.description, control: control,
                isSimple: def.isSimple, requiresRestart: false, isDeveloper: def.isDeveloper)
        }
    }

    /// かな・英字モードのレイアウトの選択肢（同梱の既定とユーザーのレイアウトから、そのモードのもの）
    private func buildLayoutRows() -> [NagiSettingRow] {
        func row(key: String, label: String, mode: LayoutMode, fallbackId: String) -> NagiSettingRow {
            var options: [NagiSettingRow.Option] = []
            var seen = Set<String>()
            for id in LayoutLoader.bundledIds() + LayoutLoader.userLayoutIds() where !seen.contains(id) {
                seen.insert(id)
                guard let def = LayoutLoader.load(id: id), def.mode == mode else { continue }
                options.append(NagiSettingRow.Option(value: id, label: def.name == id ? id : "\(def.name)（\(id)）"))
            }
            // 同梱の読み込みに失敗しても、既定と現在の割り当ては選べるようにする
            for id in [fallbackId, LayoutAssignment.id(for: mode)] where !options.contains(where: { $0.value == id }) {
                options.append(NagiSettingRow.Option(value: id, label: id))
            }
            return NagiSettingRow(
                key: key, origin: .layout, group: "キーボード", label: label,
                description: "使うレイアウトです。ローマ字入力にするには、かなに qwerty-kana を選びます。",
                control: .choice(options), isSimple: true, requiresRestart: false)
        }
        return [
            row(key: "keyboard.layout_kana", label: "かなモードのレイアウト", mode: .kana, fallbackId: LayoutLoader.defaultKanaId),
            row(key: "keyboard.layout_alpha", label: "英字モードのレイアウト", mode: .alpha, fallbackId: LayoutLoader.defaultAlphaId),
        ]
    }

    // MARK: - 値の読み出し

    private func coreItem(_ key: String) -> SettingItem? {
        coreItems.first { $0.key == key }
    }

    private func layoutMode(_ row: NagiSettingRow) -> LayoutMode {
        row.key == "keyboard.layout_alpha" ? .alpha : .kana
    }

    func boolValue(_ row: NagiSettingRow) -> Bool {
        switch row.origin {
        case .core:
            if case .bool(let value)? = coreItem(row.key)?.value { return value }
            return false
        case .ios: return ios.bool(row.key)
        case .layout: return false
        }
    }

    func intValue(_ row: NagiSettingRow) -> Int {
        guard case .intStepper(let lo, _, _) = row.control else { return 0 }
        switch row.origin {
        case .core:
            if case .int(let value)? = coreItem(row.key)?.value { return Int(value) }
            return lo
        default: return ios.int(row.key)
        }
    }

    func floatValue(_ row: NagiSettingRow) -> Double {
        guard case .floatStepper(let lo, _, _) = row.control else { return 0 }
        switch row.origin {
        case .core:
            if case .float(let value)? = coreItem(row.key)?.value { return value }
            return lo
        default: return ios.double(row.key)
        }
    }

    func choiceValue(_ row: NagiSettingRow) -> String {
        switch row.origin {
        case .core:
            if case .text(let value)? = coreItem(row.key)?.value { return value }
            return ""
        case .ios: return ios.string(row.key)
        case .layout: return LayoutAssignment.id(for: layoutMode(row))
        }
    }

    /// 順序つきの選択（`.list`）の現在の値
    func listValue(_ row: NagiSettingRow) -> [String] {
        row.origin == .ios ? ios.stringList(row.key) : []
    }

    /// 複数選択（`.multi`）の 1 つを入れる/外す。保存は選択肢の並びに正規化される
    func setMulti(_ row: NagiSettingRow, option: String, on: Bool) {
        var values = Set(listValue(row))
        if on { values.insert(option) } else { values.remove(option) }
        setList(row, Array(values))
    }

    func setList(_ row: NagiSettingRow, _ values: [String]) {
        if row.origin == .ios { editIOS(row.key, .array(values.map { .string($0) })) }
    }

    /// 色（`#RRGGBB`）の現在の値
    func colorHex(_ row: NagiSettingRow) -> String {
        row.origin == .ios ? ios.string(row.key) : AccentColorMath.defaultHex
    }

    func setColorHex(_ row: NagiSettingRow, _ hex: String) {
        if row.origin == .ios { editIOS(row.key, .string(hex)) }
    }

    func textValue(_ row: NagiSettingRow) -> String {
        if row.origin == .core, case .text(let value)? = coreItem(row.key)?.value { return value }
        return ""
    }

    /// 数値の表示。コアの項目で「未指定でプロファイルが決める」ものは「自動」と出す
    func valueLabel(_ row: NagiSettingRow) -> String {
        if row.origin == .core, let item = coreItem(row.key), item.value == nil { return "自動" }
        switch row.control {
        case .intStepper: return "\(intValue(row))"
        case .floatStepper: return String(format: "%g", floatValue(row))
        default: return ""
        }
    }

    func canReset(_ row: NagiSettingRow) -> Bool {
        switch row.origin {
        case .core: return coreItem(row.key)?.explicit ?? false
        case .ios: return ios.isExplicit(row.key)
        case .layout: return LayoutAssignment.isExplicit(for: layoutMode(row))
        }
    }

    func error(for row: NagiSettingRow) -> String? {
        row.origin == .core ? fieldErrors[row.key] : nil
    }

    // MARK: - 編集

    func setBool(_ row: NagiSettingRow, _ value: Bool) {
        switch row.origin {
        case .core: editCore(row.key, .bool(value))
        case .ios: editIOS(row.key, .bool(value))
        case .layout: break
        }
    }

    func setInt(_ row: NagiSettingRow, _ value: Int) {
        if row.origin == .core {
            editCore(row.key, .int(Int32(clamping: value)))
        } else {
            editIOS(row.key, .number(Double(value)))
        }
    }

    func setFloat(_ row: NagiSettingRow, _ value: Double) {
        // Stepper の加減で 0.30000000000000004 のような値が出るので、刻みに合わせて丸めて送る
        let snapped = Self.snapped(value, for: row)
        if row.origin == .core {
            editCore(row.key, .float(snapped))
        } else {
            editIOS(row.key, .number(snapped))
        }
    }

    /// 刻みの倍数に寄せ、刻みの小数の桁で丸める（範囲内に収める）
    static func snapped(_ value: Double, for row: NagiSettingRow) -> Double {
        guard case .floatStepper(let lo, let hi, let step) = row.control, step > 0 else { return value }
        let digits = max(decimalPlaces(step), decimalPlaces(lo))
        let scale = pow(10.0, Double(digits))
        let raw = lo + ((value - lo) / step).rounded() * step
        let rounded = (raw * scale).rounded() / scale
        return min(max(rounded, lo), max(hi, lo))
    }

    /// 小数の桁数（最大 6）。0.05 なら 2
    private static func decimalPlaces(_ value: Double) -> Int {
        var scale = 1.0
        for digits in 0...6 {
            if abs(value * scale - (value * scale).rounded()) < 1e-9 { return digits }
            scale *= 10
        }
        return 6
    }

    func setChoice(_ row: NagiSettingRow, _ value: String) {
        switch row.origin {
        case .core: editCore(row.key, .text(value))
        case .ios: editIOS(row.key, .string(value))
        case .layout:
            LayoutAssignment.set(id: value, for: layoutMode(row))
            objectWillChange.send()
        }
    }

    func setText(_ row: NagiSettingRow, _ value: String) {
        if row.origin == .core { editCore(row.key, .text(value)) }
    }

    /// 「既定に戻す」
    func reset(_ row: NagiSettingRow) {
        switch row.origin {
        case .core: editCore(row.key, nil)
        case .ios: editIOS(row.key, nil)
        case .layout:
            LayoutAssignment.set(id: nil, for: layoutMode(row))
            objectWillChange.send()
        }
    }

    /// iOS 固有の設定を保存する。保存の直前に読み直し、知らないキーも含めて書き戻す
    private func editIOS(_ key: String, _ value: NagiJSONValue?) {
        var latest = NagiIOSSettingsStore.load()
        latest.set(key, value)
        DiagLog.setMaxBytes(kbText: latest.string(NagiIOSSettings.Key.diagMaxSizeKB))
        do {
            try NagiIOSSettingsStore.save(latest)
            iosSaveError = nil
        } catch {
            iosSaveError = "設定を保存できませんでした: \(error.localizedDescription)"
        }
        ios = latest
        NagiDeveloperMode.shared.update(latest.developerMode)
    }

    /// コアの設定を書く（`update_settings`）。画面にはすぐ反映し、結果で確定（範囲外などは項目の下に出す）
    private func editCore(_ key: String, _ value: SettingValue?) {
        fieldErrors[key] = nil
        coreItems = coreItems.map { item -> SettingItem in
            guard item.key == key else { return item }
            return SettingItem(
                key: item.key, group: item.group, label: item.label, description: item.description,
                kind: item.kind, value: value ?? item.default, default: item.default,
                explicit: value != nil, requires_restart: item.requires_restart,
                level: item.level, platforms: item.platforms)
        }
        inFlight += 1
        let changes = [SettingChange(key: key, value: value)]
        coreQueue.async { [weak self] in
            guard let self = self else { return }
            let opened = self.ensureSession()
            let result = opened.session?.updateSettings(changes)
            DispatchQueue.main.async {
                self.inFlight -= 1
                guard let result = result else {
                    // 読み直し（画面を実際の値に戻す）が終わったあとにメッセージを出す
                    self.reloadCore(keepingMessage: opened.message ?? "設定を保存できませんでした")
                    return
                }
                self.coreMessage = nil
                for error in result.errors {
                    self.fieldErrors[error.key] = error.message
                }
                // 続けて操作した場合は、最後の応答のときだけ最新の状態で置き換える
                if self.inFlight == 0 {
                    Self.syncGlideIndex(items: result.snapshot.items)
                    self.coreItems = result.snapshot.items
                    self.snapshotError = result.snapshot.error
                }
            }
        }
    }

    // MARK: - クリップボード履歴の削除

    /// 履歴をすべて削除する（ピン留めも）。キーボードが開いていれば、次に履歴ページを開いたときに反映される
    func clearClipboardHistory() {
        let store = ClipboardHistoryStore()
        guard store.isAvailable else {
            clipboardNotice = "履歴の保存先（App Group）がないため、削除するものがありません"
            return
        }
        store.clear()
        clipboardNotice = "クリップボード履歴を削除しました"
    }

    // MARK: - 学習済みの語の確認・個別削除

    /// 学習済みの語を取得する（`completion` はメインスレッド。コアに繋がらなければ nil）
    func listLearnedWords(
        query: String, offset: Int, limit: Int,
        completion: @escaping (ListLearnedWordsResult?) -> Void
    ) {
        coreQueue.async { [weak self] in
            guard let self = self else { return }
            let result = self.ensureSession().session?.listLearnedWords(
                query: query.isEmpty ? nil : query, offset: UInt32(offset), limit: UInt32(limit))
            DispatchQueue.main.async { completion(result) }
        }
    }

    /// 学習済みの語を 1 つ忘れさせる（`completion` はメインスレッド。成功なら true）
    func forgetLearnedWord(reading: String, surface: String, completion: @escaping (Bool) -> Void) {
        coreQueue.async { [weak self] in
            guard let self = self else { return }
            let ok = self.ensureSession().session?.forgetLearnedWord(reading: reading, surface: surface) != nil
            DispatchQueue.main.async { completion(ok) }
        }
    }

    // MARK: - 学習データの削除

    /// 学習データをすべて削除する。キーボード拡張がメモリ上に持つ学習データも消えるよう、
    /// 合図（`NagiLearningClearSignal`）を出して次の focusIn で `clear_learning` を呼ばせる
    func clearLearning() {
        learningNotice = nil
        coreQueue.async { [weak self] in
            guard let self = self else { return }
            let opened = self.ensureSession()
            var ok = false
            if let session = opened.session, session.clearLearning() != nil {
                ok = true
            } else if let dir = self.userDirPath {
                // コアに繋がらないときは、学習ファイルを直接消す。通常の学習（learning.tsv）と
                // 確定直後の次語予測（learning-next.tsv）は別ファイルで、ロックもそれぞれ別（`<名前>.lock`）
                ok = true
                for name in ["learning", "learning-next"] {
                    let path = (dir as NSString).appendingPathComponent("\(name).tsv")
                    // コアの flush / load と同じロック（flock）を取ってから消す。
                    // 拡張が書き出している最中に消して、書きかけのファイルが残るのを避ける
                    let removed = NagiFileLock.withExclusive(path: (dir as NSString).appendingPathComponent("\(name).lock")) {
                        if FileManager.default.fileExists(atPath: path) {
                            return (try? FileManager.default.removeItem(atPath: path)) != nil
                        }
                        return true
                    }
                    if !removed { ok = false }
                }
            }
            if ok { NagiLearningClearSignal.raise() }
            DispatchQueue.main.async {
                self.learningNotice = ok ? "学習データを削除しました" : "学習データを削除できませんでした"
            }
        }
    }
}

// MARK: - 画面

struct SettingsView<Developer: View>: View {
    @StateObject private var model = NagiSettingsModel()
    /// 「開発者」画面の中の、端末情報・Probes・結果の画面（開発者モードがオンのときだけ開ける）
    private let developer: Developer

    init(@ViewBuilder developer: () -> Developer) {
        self.developer = developer()
    }

    var body: some View {
        NavigationStack {
            List {
                Section {
                    Picker("表示", selection: $model.mode) {
                        Text("シンプル").tag(NagiUIMode.simple)
                        Text("詳細").tag(NagiUIMode.detail)
                    }
                    .pickerStyle(.segmented)
                } footer: {
                    Text("詳細にすると項目が増えます。切り替えても設定値は変わりません。")
                }

                if SharedStore.shared.containerURL == nil {
                    banner("共有領域を使えないため、ここで変えた設定はキーボードに届きません。", color: .orange)
                }
                if let message = model.coreMessage {
                    banner(message, color: .red)
                }
                if let error = model.snapshotError {
                    banner("設定ファイルを読み込めませんでした（既定値を表示中・変更は保存されません）: \(error)", color: .orange)
                }
                if let error = model.iosSaveError {
                    banner(error, color: .red)
                }

                Section {
                    ForEach(model.sections) { section in
                        NavigationLink {
                            NagiSettingSectionPage(model: model, title: section.title, developer: developer)
                        } label: {
                            HStack {
                                Text(section.title)
                                Spacer()
                                Text("\(section.rows.count)")
                                    .font(.caption)
                                    .foregroundColor(.secondary)
                            }
                        }
                    }
                } header: {
                    Text("項目")
                }

                Section {
                    Text("変更はキーボードを次に開いたときに反映されます。「キーボードを開き直すと反映」と出ている項目は、いったんキーボードを閉じて開き直してください。")
                        .font(.footnote)
                        .foregroundColor(.secondary)
                }
            }
            .navigationTitle("設定")
            .onAppear { model.start() }
        }
    }

    private func banner(_ text: String, color: Color) -> some View {
        Text(text)
            .font(.footnote)
            .foregroundColor(color)
    }
}

/// 設定の 1 セクション分の画面（トップの一覧から開く）。このセクションに固有の説明・削除ボタンもここで出す
private struct NagiSettingSectionPage<Developer: View>: View {
    @ObservedObject var model: NagiSettingsModel
    let title: String
    let developer: Developer
    @State private var confirmingClear = false
    @State private var confirmingClipboardClear = false

    var body: some View {
        List {
            if let section = model.sections.first(where: { $0.title == title }) {
                Section {
                    ForEach(section.rows) { row in
                        NagiSettingRowView(model: model, row: row)
                        // なぞり入力の索引（拡張はこのファイルがあるときだけなぞり入力を受け付ける）
                        if row.key == "input.glide" && row.origin == .core {
                            NagiGlideIndexNote()
                        }
                    }
                    if section.title == NagiSettingsModel.developerGroup && model.ios.developerMode {
                        NavigationLink("開発者ツール（診断ログ・計測・テスト）") {
                            NagiDeveloperView { developer }
                        }
                    }
                    if section.title == NagiSettingsModel.clipboardGroup {
                        Text("履歴はキーボードが動いている間と、このアプリが前面にある間にコピーしたものだけが残ります。iOS の制限で、キーボードもアプリも動いていない間にコピーしたものは記録できません。フルアクセスの許可が必要で、パスワード欄では取り込みも表示もしません。1 件が 1 万文字を超えるものは記録しません。履歴はこの端末内にだけ保存し、iCloud には保存しません。内容は診断ログにも出しません。オフの間はクリップボードを読みません。")
                            .font(.caption)
                            .foregroundColor(.secondary)
                        Button("履歴をすべて削除", role: .destructive) {
                            confirmingClipboardClear = true
                        }
                        .buttonStyle(.borderless)
                        if let notice = model.clipboardNotice {
                            Text(notice).font(.caption).foregroundColor(.secondary)
                        }
                    }
                    if section.title == NagiSettingsModel.learningGroup {
                        NavigationLink("学習済みの語を管理") {
                            NagiLearnedWordsView(model: model)
                        }
                        Button("学習データをすべて削除", role: .destructive) {
                            confirmingClear = true
                        }
                        .buttonStyle(.borderless)
                        if let notice = model.learningNotice {
                            Text(notice).font(.caption).foregroundColor(.secondary)
                        }
                    }
                }
            }
        }
        .navigationTitle(title)
        .navigationBarTitleDisplayMode(.inline)
        .confirmationDialog(
            "クリップボード履歴をすべて削除しますか？",
            isPresented: $confirmingClipboardClear,
            titleVisibility: .visible
        ) {
            Button("削除", role: .destructive) { model.clearClipboardHistory() }
            Button("キャンセル", role: .cancel) {}
        } message: {
            Text("ピン留めした項目も含め、履歴がすべて消えます。元に戻せません。")
        }
        .confirmationDialog(
            "学習データをすべて削除しますか？",
            isPresented: $confirmingClear,
            titleVisibility: .visible
        ) {
            Button("削除", role: .destructive) { model.clearLearning() }
            Button("キャンセル", role: .cancel) {}
        } message: {
            Text("確定した変換結果の記録がすべて消えます。元に戻せません。")
        }
}
}

/// 設定項目 1 行。型ごとに Toggle / Stepper / Picker / TextField で描く
private struct NagiSettingRowView: View {
    @ObservedObject var model: NagiSettingsModel
    let row: NagiSettingRow

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            control
            Text(row.description)
                .font(.caption)
                .foregroundColor(.secondary)
            if row.key == NagiIOSSettings.Key.privacySecureFieldOff, !model.boolValue(row) {
                Text("注意: パスワード欄でも学習・記録が行われます。入力した内容がログや学習データに残るおそれがあります。")
                    .font(.caption)
                    .foregroundColor(.red)
            }
            if row.requiresRestart {
                Text("キーボードを開き直すと反映されます")
                    .font(.caption)
                    .foregroundColor(.orange)
            }
            if let message = model.error(for: row) {
                Text(message)
                    .font(.caption)
                    .foregroundColor(.red)
            }
            if model.canReset(row) {
                Button("既定に戻す") { model.reset(row) }
                    .buttonStyle(.borderless)
                    .font(.caption)
            }
        }
        .padding(.vertical, 2)
    }

    @ViewBuilder
    private var control: some View {
        switch row.control {
        case .toggle:
            Toggle(row.label, isOn: Binding(
                get: { model.boolValue(row) },
                set: { model.setBool(row, $0) }
            ))
        case .intStepper(let lo, let hi, let step):
            HStack {
                Text(row.label)
                Spacer()
                Text(model.valueLabel(row)).foregroundColor(.secondary)
                Stepper("", value: Binding(
                    get: { model.intValue(row) },
                    set: { model.setInt(row, $0) }
                ), in: lo...max(hi, lo), step: step)
                .labelsHidden()
            }
        case .floatStepper(let lo, let hi, let step):
            HStack {
                Text(row.label)
                Spacer()
                Text(model.valueLabel(row)).foregroundColor(.secondary)
                Stepper("", value: Binding(
                    get: { model.floatValue(row) },
                    set: { model.setFloat(row, $0) }
                ), in: lo...max(hi, lo), step: step)
                .labelsHidden()
            }
        case .choice(let options):
            Picker(row.label, selection: Binding(
                get: { model.choiceValue(row) },
                set: { model.setChoice(row, $0) }
            )) {
                ForEach(options, id: \.value) { option in
                    Text(option.label).tag(option.value)
                }
            }
            .pickerStyle(.menu)
        case .list(let options):
            NavigationLink {
                NagiListSettingEditor(model: model, row: row, options: options)
            } label: {
                HStack {
                    Text(row.label)
                    Spacer()
                    Text("\(model.listValue(row).count) 項目").foregroundColor(.secondary)
                }
            }
        case .multi(let options):
            VStack(alignment: .leading, spacing: 2) {
                Text(row.label)
                ForEach(options, id: \.value) { option in
                    Toggle(option.label, isOn: Binding(
                        get: { model.listValue(row).contains(option.value) },
                        set: { model.setMulti(row, option: option.value, on: $0) }
                    ))
                    .font(.subheadline)
                }
            }
        case .text:
            NagiTextSettingRow(model: model, row: row)
        case .color:
            NagiColorSettingRow(model: model, row: row)
        }
    }
}

/// 順序つきの選択の編集画面: 上に今の項目（並べ替え・削除）、下に追加できる項目
private struct NagiListSettingEditor: View {
    @ObservedObject var model: NagiSettingsModel
    let row: NagiSettingRow
    let options: [NagiSettingRow.Option]

    private var selected: [String] { model.listValue(row) }

    private func label(_ value: String) -> String {
        options.first { $0.value == value }?.label ?? value
    }

    var body: some View {
        List {
            Section {
                ForEach(selected, id: \.self) { value in
                    Text(label(value))
                }
                .onMove { from, to in
                    var values = selected
                    values.move(fromOffsets: from, toOffset: to)
                    model.setList(row, values)
                }
                .onDelete { offsets in
                    var values = selected
                    values.remove(atOffsets: offsets)
                    model.setList(row, values)
                }
            } header: {
                Text("表示する項目（上から順）")
            } footer: {
                Text("右端のつまみで並べ替え、左の − で外します。")
            }
            Section("追加できる項目") {
                ForEach(options.filter { !selected.contains($0.value) }, id: \.value) { option in
                    Button {
                        model.setList(row, selected + [option.value])
                    } label: {
                        Label(option.label, systemImage: "plus.circle")
                    }
                }
            }
        }
        // 並べ替えのつまみと削除ボタンを常に出す
        .environment(\.editMode, .constant(.active))
        .navigationTitle(row.label)
        .navigationBarTitleDisplayMode(.inline)
    }
}

/// 文字列の項目。入力中は手元の下書きに持ち、確定（Return）で書き込む（1 文字ごとに保存しない）
private struct NagiTextSettingRow: View {
    @ObservedObject var model: NagiSettingsModel
    let row: NagiSettingRow
    @State private var draft = ""
    @FocusState private var focused: Bool

    var body: some View {
        HStack {
            Text(row.label)
            TextField("", text: $draft)
                .multilineTextAlignment(.trailing)
                .focused($focused)
                .onSubmit { commit() }
        }
        .onAppear { draft = model.textValue(row) }
        // フォーカスを失ったとき（他の項目・タブへの移動）も確定する。Return を押さずに離れても値を失わない
        .onChange(of: focused) { isFocused in
            if !isFocused { commit() }
        }
        // 「既定に戻す」・再読み込みで値が変わったら下書きも追随する（入力中は邪魔しない）
        .onChange(of: model.textValue(row)) { newValue in
            if !focused { draft = newValue }
        }
    }

    private func commit() {
        if draft != model.textValue(row) { model.setText(row, draft) }
    }
}

/// カスタムアクセント色（ColorPicker と `#RRGGBB` HEX 入力の併用）
private struct NagiColorSettingRow: View {
    @ObservedObject var model: NagiSettingsModel
    let row: NagiSettingRow
    @State private var hexDraft = ""
    @FocusState private var focused: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            ColorPicker(row.label, selection: Binding(
                get: { Color(hex: model.colorHex(row)) },
                set: {
                    let hex = $0.hexString ?? AccentColorMath.defaultHex
                    hexDraft = hex
                    if hex != model.colorHex(row) { model.setColorHex(row, hex) }
                }
            ), supportsOpacity: false)
            HStack {
                Text("HEX")
                    .font(.caption)
                    .foregroundColor(.secondary)
                TextField("#007AFF", text: $hexDraft)
                    .font(.caption.monospaced())
                    .textInputAutocapitalization(.characters)
                    .autocorrectionDisabled()
                    .multilineTextAlignment(.trailing)
                    .focused($focused)
                    .onSubmit { commitHex() }
            }
        }
        .onAppear { hexDraft = model.colorHex(row) }
        .onChange(of: focused) { isFocused in
            if !isFocused { commitHex() }
        }
        .onChange(of: model.colorHex(row)) { newHex in
            if !focused { hexDraft = newHex }
        }
    }

    private func commitHex() {
        if let normalized = AccentColorMath.normalizedHex(hexDraft) {
            hexDraft = normalized
            if normalized != model.colorHex(row) { model.setColorHex(row, normalized) }
        } else {
            hexDraft = model.colorHex(row)
        }
    }
}

/// ColorPicker と `#RRGGBB` の相互変換
private extension Color {
    init(hex: String) {
        let c = AccentColorMath.rgb(hex: hex) ?? AccentColorMath.rgb(hex: AccentColorMath.defaultHex) ?? (0, 122, 255)
        self.init(.sRGB, red: Double(c.r) / 255, green: Double(c.g) / 255, blue: Double(c.b) / 255, opacity: 1)
    }

    /// sRGB の `#RRGGBB`。変換できなければ nil
    var hexString: String? {
        var r: CGFloat = 0, g: CGFloat = 0, b: CGFloat = 0, a: CGFloat = 0
        guard UIColor(self).getRed(&r, green: &g, blue: &b, alpha: &a) else { return nil }
        return AccentColorMath.hex(r: Int((r * 255).rounded()), g: Int((g * 255).rounded()), b: Int((b * 255).rounded()))
    }
}

#Preview {
    SettingsView { EmptyView() }
}
