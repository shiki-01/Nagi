import Foundation

// iOS 固有の設定（docs/ios-settings.md §3）。コアの `config.toml` に無い、キーボード UI 側で完結する項目を
// App Group の `ios-settings.json` に持つ。ホストアプリ（設定画面）だけが書き、キーボード拡張は focusIn のたびに読む。
//
// - 形式は平らな JSON: `{"schema":1,"flick.threshold_pt":14,...}`。キーは docs/ios-settings.md の ID と同じ
// - 範囲外・型違いの値は読むときに既定へ丸める（入力を失わない）
// - 知らないキーは捨てずに保持して書き戻す（新しい版のアプリが書いた項目を壊さない）
// - 明示指定された項目だけを書く。無い項目は既定値（既定を後から変えても、触っていない人には追随する）

/// JSON の値。`ios-settings.json` の未知のキーを、中身を解釈せずに保持するための型
enum NagiJSONValue: Codable, Equatable {
    case null
    case bool(Bool)
    case number(Double)
    case string(String)
    case array([NagiJSONValue])
    case object([String: NagiJSONValue])

    init(from decoder: Decoder) throws {
        let container = try decoder.singleValueContainer()
        if container.decodeNil() {
            self = .null
        } else if let value = try? container.decode(Bool.self) {
            self = .bool(value)
        } else if let value = try? container.decode(Double.self) {
            self = .number(value)
        } else if let value = try? container.decode(String.self) {
            self = .string(value)
        } else if let value = try? container.decode([NagiJSONValue].self) {
            self = .array(value)
        } else if let value = try? container.decode([String: NagiJSONValue].self) {
            self = .object(value)
        } else {
            throw DecodingError.dataCorruptedError(in: container, debugDescription: "対応していない JSON の値")
        }
    }

    func encode(to encoder: Encoder) throws {
        var container = encoder.singleValueContainer()
        switch self {
        case .null: try container.encodeNil()
        case .bool(let value): try container.encode(value)
        case .number(let value): try container.encode(value)
        case .string(let value): try container.encode(value)
        case .array(let value): try container.encode(value)
        case .object(let value): try container.encode(value)
        }
    }
}

/// iOS 固有の設定項目 1 件の定義。既定値・範囲・設定画面での表示を 1 か所で持つ
struct NagiIOSSettingDef {
    struct Choice {
        let value: String
        let label: String
    }

    enum Kind {
        case bool
        case int(min: Int, max: Int, step: Int)
        case float(min: Double, max: Double, step: Double)
        case choice([Choice])
        /// 選択肢の部分集合を順序つきで持つ（ツールバーの項目など）。値は文字列の配列
        case list([Choice])
        /// 選択肢から複数を選ぶ（順序は選択肢の並び）。値は文字列の配列
        case multi([Choice])
        /// 色（`#RRGGBB` の文字列。ホストアプリは ColorPicker で選ぶ）
        case color
    }

    let key: String
    /// 設定画面のセクション名（コアの記述子の `group` と同じ名前なら同じセクションに並ぶ）
    let group: String
    let label: String
    let description: String
    let kind: Kind
    /// true ならシンプルモードにも出す（false は詳細モードのみ）
    let isSimple: Bool
    let defaultValue: NagiJSONValue
    /// 開発者向け（診断・デバッグ）の項目か。開発者モード（`developer.mode`）がオフのとき、設定画面に出さない
    var isDeveloper = false

    /// 保存された値を検証して返す。型違い・範囲外は既定に丸める（数値は範囲内に収め、刻みに揃える）
    func normalize(_ raw: NagiJSONValue?) -> NagiJSONValue {
        switch kind {
        case .bool:
            if case .bool(let value)? = raw { return .bool(value) }
            return defaultValue
        case .int(let lo, let hi, let step):
            guard case .number(let number)? = raw, number.isFinite else { return defaultValue }
            let clamped = Int(min(max(number, Double(lo)), Double(hi)).rounded())
            var value = clamped
            if step > 1 {
                let snapped = lo + Int((Double(clamped - lo) / Double(step)).rounded()) * step
                value = min(snapped, hi)
            }
            return .number(Double(value))
        case .float(let lo, let hi, let step):
            guard case .number(let number)? = raw, number.isFinite else { return defaultValue }
            var value = min(max(number, lo), hi)
            if step > 0 {
                let snapped = lo + ((value - lo) / step).rounded() * step
                // 浮動小数点の誤差（0.30000000000000004 など）を落とす
                value = min((snapped * 1_000_000).rounded() / 1_000_000, hi)
            }
            return .number(value)
        case .choice(let choices):
            if case .string(let text)? = raw, choices.contains(where: { $0.value == text }) {
                return .string(text)
            }
            return defaultValue
        case .list(let choices):
            guard case .array(let items)? = raw else { return defaultValue }
            // 知らない名前・重複は捨てる（並びは保つ）。空の配列は「何も出さない」という明示の指定
            var seen = Set<String>()
            var result: [NagiJSONValue] = []
            for item in items {
                guard case .string(let text) = item, choices.contains(where: { $0.value == text }),
                      seen.insert(text).inserted else { continue }
                result.append(.string(text))
            }
            return .array(result)
        case .color:
            if case .string(let text)? = raw, let hex = AccentColorMath.normalizedHex(text) { return .string(hex) }
            return defaultValue
        case .multi(let choices):
            guard case .array(let items)? = raw else { return defaultValue }
            // 知らない名前は捨て、選択肢の並びで返す。空の配列は「何も選ばない」という明示の指定
            let chosen = Set(items.compactMap { item -> String? in
                if case .string(let text) = item { return text }
                return nil
            })
            return .array(choices.filter { chosen.contains($0.value) }.map { .string($0.value) })
        }
    }
}

/// `ios-settings.json` の内容。値の読み出しは常に検証済み（不正な値は既定）
struct NagiIOSSettings: Codable, Equatable {
    static let currentSchema = 1

    /// 書き込まれていたキーと値（未知のキーを含む。`schema` は含まない）
    private(set) var stored: [String: NagiJSONValue] = [:]
    private(set) var schema = NagiIOSSettings.currentSchema

    init() {}

    init(from decoder: Decoder) throws {
        var all = try decoder.singleValueContainer().decode([String: NagiJSONValue].self)
        if case .number(let number)? = all.removeValue(forKey: "schema"), number.isFinite,
           number >= 0, number < 1_000_000 {
            schema = Int(number)
        }
        stored = all
    }

    func encode(to encoder: Encoder) throws {
        var all = stored
        // 読んだ版が新しければそのまま書き戻す（新しい版の項目の意味を変えない）
        all["schema"] = .number(Double(max(schema, NagiIOSSettings.currentSchema)))
        var container = encoder.singleValueContainer()
        try container.encode(all)
    }

    // MARK: 定義

    private static func choice(_ pairs: [(String, String)]) -> NagiIOSSettingDef.Kind {
        .choice(pairs.map { NagiIOSSettingDef.Choice(value: $0.0, label: $0.1) })
    }

    /// 項目の定義（設定画面の表示順）。docs/ios-settings.md の ID と同じキー
    static let definitions: [NagiIOSSettingDef] = [
        NagiIOSSettingDef(
            key: Key.toggleInput, group: "入力", label: "トグル入力",
            description: "同じキーを続けて押すと次の文字（あ→い→う）になります。オフのときはフリックで入力し、タップは常に先頭の文字です。",
            kind: .bool, isSimple: true, defaultValue: .bool(false)),
        NagiIOSSettingDef(
            key: Key.composeNumbers, group: "入力", label: "数字・記号も入力中の文字列にする",
            description: "かなから数字・記号のキーボードに切り替えて入力した文字を、入力中の文字列に入れます。スペースで電卓の答え・全角・記号の候補が出ます。何も選ばずに確定すれば半角のままです。オフにすると直接入力します。パスワード欄では常に直接入力です。",
            kind: .bool, isSimple: false, defaultValue: .bool(true)),
        NagiIOSSettingDef(
            key: Key.keepPreeditOnSymbols, group: "入力", label: "数字・記号への切替で入力中の文字列を保つ",
            description: "かなと数字・記号のキーボードを切り替えても、入力中の文字列を確定せずに続けます（1+2 のような式を続けて打てます）。オフにすると切り替えるときに確定します。「数字・記号も入力中の文字列にする」がオフのときは確定します。パスワード欄では常に確定します。",
            kind: .bool, isSimple: false, defaultValue: .bool(true)),
        NagiIOSSettingDef(
            key: Key.keepPreeditOnEnglish, group: "入力", label: "英字への切替で入力中の文字列を保つ",
            description: "かなと英字のキーボードを切り替えても、入力中の文字列を確定せずに続けます（英字は入力中の文字列に入ります）。オフにすると切り替えるときに確定します。パスワード欄では常に確定します。",
            kind: .bool, isSimple: false, defaultValue: .bool(false)),
        NagiIOSSettingDef(
            key: Key.englishSuggest, group: "入力", label: "英字入力の予測候補",
            description: "英字のキーボードで打っている英単語の続き（補完）と、打ち間違いの直し先を候補バーに出します。候補を選ぶと語を置き換えて、後ろにスペースを入れます。パスワード欄では出しません。",
            kind: .bool, isSimple: true, defaultValue: .bool(true)),
        NagiIOSSettingDef(
            key: Key.englishAutocorrect, group: "入力", label: "英字の自動修正",
            description: "英字のキーボードで、はっきりした打ち間違い（recieve → receive、i → I など）を、スペースや句読点を入れたときに直します。直した直後に ⌫ を押すと元の綴りに戻り、その綴りを覚えて次からは直しません。URL・メールアドレスの欄や、自動修正を断っている入力欄では直しません。「英字入力の予測候補」がオフのときは働きません。",
            kind: .bool, isSimple: true, defaultValue: .bool(true)),
        NagiIOSSettingDef(
            key: Key.autoCloseBrackets, group: "入力", label: "括弧を自動で閉じる",
            description: "「 『 （ 【 ( を入力すると、対応する閉じ括弧も入れて、カーソルを括弧の間に置きます。入力中の文字列があるときは働きません。",
            kind: .bool, isSimple: false, defaultValue: .bool(false)),
        NagiIOSSettingDef(
            key: Key.flickSensitivity, group: "入力", label: "フリック感度",
            description: "値が大きいほど、短い移動でフリックと判定します。",
            kind: .float(min: 0.5, max: 2.0, step: 0.1), isSimple: true, defaultValue: .number(1.0)),
        NagiIOSSettingDef(
            key: Key.flickThresholdPt, group: "入力", label: "フリックの判定距離（pt）",
            description: "指をこの距離より動かすとフリックと判定します。感度の倍率で割った値が実際の距離です。",
            kind: .float(min: 4, max: 40, step: 1), isSimple: false, defaultValue: .number(14)),
        NagiIOSSettingDef(
            key: Key.flickPopup, group: "入力", label: "フリックの案内を表示",
            description: "キーを押している間、上下左右の文字をポップアップで見せます。オフにすると描画が軽くなります。",
            kind: .bool, isSimple: true, defaultValue: .bool(true)),
        NagiIOSSettingDef(
            key: Key.flickHints, group: "入力", label: "フリック先の文字をキーに表示",
            description: "かなのキーの上下左右に、フリックで入る文字を小さく表示します。",
            kind: .bool, isSimple: true, defaultValue: .bool(true)),
        NagiIOSSettingDef(
            key: Key.flickLongPressMs, group: "入力", label: "長押しの判定時間（ミリ秒）",
            description: "長押しと判定するまでの時間です。レイアウトの longPress を持つキーを、この時間押し続けると候補のポップアップが出ます。",
            kind: .int(min: 150, max: 1000, step: 50), isSimple: false, defaultValue: .number(350)),
        NagiIOSSettingDef(
            key: Key.keyRepeatDelayMs, group: "入力", label: "⌫の連打を始めるまで（ミリ秒）",
            description: "⌫を押し続けてから、連続して消し始めるまでの時間です。",
            kind: .int(min: 200, max: 1000, step: 50), isSimple: false, defaultValue: .number(450)),
        NagiIOSSettingDef(
            key: Key.keyRepeatMs, group: "入力", label: "⌫の連打の間隔（ミリ秒）",
            description: "連打の最初の間隔です。押し続けると少しずつ短くなります。",
            kind: .int(min: 30, max: 300, step: 10), isSimple: false, defaultValue: .number(110)),
        NagiIOSSettingDef(
            key: Key.spaceSwipe, group: "入力", label: "スペースキーのスワイプでカーソル移動",
            description: "スペースキーを押したまま左右に動かすと、カーソルを動かします（離してもスペースは入りません）。入力中は文節・カーソルの移動になります。タップは通常のスペースです。",
            kind: .bool, isSimple: false, defaultValue: .bool(true)),
        NagiIOSSettingDef(
            key: Key.spaceSwipeStepPt, group: "入力", label: "カーソル移動 1 文字あたりの距離（pt）",
            description: "スペースキーをスワイプしたとき、この距離ごとにカーソルが 1 つ動きます。小さいほど速く動きます。",
            kind: .float(min: 4, max: 40, step: 1), isSimple: false, defaultValue: .number(14)),
        NagiIOSSettingDef(
            key: Key.spaceSwipeAccel, group: "入力", label: "大きくスライドするほど速く動かす",
            description: "スペースキーのスワイプで、押し始めから大きく動かすほどカーソルを速く動かします。近い距離では上の「1 文字あたりの距離」のままなので、1 文字だけずらすのも正確です。指を戻せば元の位置に戻ります。",
            kind: .bool, isSimple: false, defaultValue: .bool(false)),
        NagiIOSSettingDef(
            key: Key.spaceSwipeAccelStrength, group: "入力", label: "加速の強さ",
            description: "「大きくスライドするほど速く動かす」がオンのときの、速くなる度合いです。値が大きいほど急に速くなります。",
            kind: .float(min: 0.5, max: 3.0, step: 0.1), isSimple: false, defaultValue: .number(1.0)),
        NagiIOSSettingDef(
            key: Key.backspaceSwipe, group: "入力", label: "⌫の左スワイプで単語を削除",
            description: "⌫を押したまま左へ大きく動かすと、カーソル手前の単語（同じ種類の文字の連なり）をまとめて消します。入力中は働きません。",
            kind: .bool, isSimple: false, defaultValue: .bool(false)),

        NagiIOSSettingDef(
            key: Key.keyboardHeight, group: "キーボード", label: "キーボードの高さ",
            description: "キー全体の高さです。細かく調整するときは「高さの倍率」を使います。",
            kind: NagiIOSSettings.choice([("compact", "低め"), ("standard", "標準"), ("tall", "高め")]),
            isSimple: true, defaultValue: .string("standard")),
        NagiIOSSettingDef(
            key: Key.keyboardHeightScale, group: "キーボード", label: "高さの倍率",
            description: "「キーボードの高さ」にさらに掛ける倍率です。",
            kind: .float(min: 0.8, max: 1.3, step: 0.05), isSimple: false, defaultValue: .number(1.0)),
        NagiIOSSettingDef(
            key: Key.keyboardOneHanded, group: "キーボード", label: "片手モード",
            description: "キー部分を画面の左または右に寄せます。",
            kind: NagiIOSSettings.choice([("off", "オフ"), ("left", "左に寄せる"), ("right", "右に寄せる")]),
            isSimple: true, defaultValue: .string("off")),
        NagiIOSSettingDef(
            key: Key.keyboardOneHandedWidth, group: "キーボード", label: "片手モードの幅",
            description: "片手モードのとき、キー部分が画面の幅に占める割合です。",
            kind: .float(min: 0.6, max: 0.9, step: 0.05), isSimple: false, defaultValue: .number(0.8)),
        NagiIOSSettingDef(
            key: Key.keyboardKeySpacingPt, group: "キーボード", label: "キーの間隔（pt）",
            description: "キーとキーのあいだの余白です。",
            kind: .float(min: 0, max: 8, step: 0.5), isSimple: false, defaultValue: .number(6)),
        NagiIOSSettingDef(
            key: Key.keyboardKeyCornerPt, group: "キーボード", label: "キーの角丸（pt）",
            description: "キーの角の丸さです。",
            kind: .float(min: 0, max: 16, step: 1), isSimple: false, defaultValue: .number(6)),
        NagiIOSSettingDef(
            key: Key.keyboardLayoutByField, group: "キーボード", label: "入力欄の種類でレイアウトを切り替える",
            description: "メール・URL の欄では英字、数字の欄では数字の配列で開きます。改行キーの表示も入力欄に合わせます。",
            kind: .bool, isSimple: false, defaultValue: .bool(true)),
        NagiIOSSettingDef(
            key: Key.keyboardHaptic, group: "キーボード", label: "キー入力の触覚",
            description: "キーを押したときの振動です。システムサウンドの振動で知らせるため、フルアクセスの許可は要りません。",
            kind: NagiIOSSettings.choice([("off", "オフ"), ("light", "弱"), ("medium", "中"), ("heavy", "強")]),
            isSimple: true, defaultValue: .string("light")),
        NagiIOSSettingDef(
            key: Key.keyboardSound, group: "キーボード", label: "キー入力の音",
            description: "システムのキーボードのクリック音を鳴らします（消音スイッチに従います。端末の「キーボードのクリック」設定には従いません）。",
            kind: NagiIOSSettings.choice([("off", "オフ"), ("compat", "クリック音")]),
            isSimple: true, defaultValue: .string("compat")),
        NagiIOSSettingDef(
            key: Key.keyboardTheme, group: "キーボード", label: "テーマ",
            description: "キーボードの明るさです。「システム」は端末の外観（ライト/ダーク）に従います。",
            kind: NagiIOSSettings.choice([("system", "システムに合わせる"), ("light", "ライト"), ("dark", "ダーク")]),
            isSimple: true, defaultValue: .string("system")),
        NagiIOSSettingDef(
            key: Key.keyboardAccent, group: "キーボード", label: "アクセントカラー",
            description: "確定キーや選択中の候補などの色です。",
            kind: NagiIOSSettings.choice([
                ("blue", "ブルー"), ("green", "グリーン"), ("orange", "オレンジ"), ("pink", "ピンク"), ("gray", "グレー"),
                ("custom", "カスタム"),
            ]),
            isSimple: true, defaultValue: .string("blue")),
        NagiIOSSettingDef(
            key: Key.keyboardAccentCustomHex, group: "キーボード", label: "カスタムのアクセントカラー",
            description: "アクセントカラーを「カスタム」にしたときの色です。色の上の文字は、読みやすい白か黒に自動で切り替わります。",
            kind: .color, isSimple: false, defaultValue: .string(AccentColorMath.defaultHex)),
        NagiIOSSettingDef(
            key: Key.keyboardSwitchOrder, group: "キーボード", label: "キーボードの切り替え順",
            description: "切り替えキー（地球儀・あ/A）で順に回るキーボードと、その順番です。入っていないキーボードには切り替わりません。",
            kind: .list(LayoutSwitchOrder.choices.map { NagiIOSSettingDef.Choice(value: $0.value, label: $0.label) }),
            isSimple: false, defaultValue: .array(LayoutSwitchOrder.defaultOrder.map { .string($0) })),
        NagiIOSSettingDef(
            key: Key.candbarPasteButton, group: "キーボード", label: "ツールバーに「貼り付け」を出す",
            description: "ツールバーの項目に「貼り付け」を入れていても、これがオフなら出しません。クリップボードに文字があるときだけ出します。押したときだけクリップボードを読みます（iOS の貼り付け許可の確認が出ることがあります）。",
            kind: .bool, isSimple: false, defaultValue: .bool(true)),
        NagiIOSSettingDef(
            key: Key.toolbarItems, group: "キーボード", label: "ツールバーの項目",
            description: "入力中でなく、候補が無いときに候補バーの場所に出す操作です。表示する項目と並び順を選べます（入力中の候補が出ると候補バーに切り替わります）。",
            kind: .list(ToolbarAction.allCases.map { NagiIOSSettingDef.Choice(value: $0.rawValue, label: $0.title) }),
            isSimple: false, defaultValue: .array(ToolbarAction.defaultItems.map { .string($0.rawValue) })),
        NagiIOSSettingDef(
            key: Key.keyboardCommitMethod, group: "キーボード", label: "確定の方式（診断用）",
            description: "変換中の文字列を確定するときの、入力欄への反映の手順です。確定で手前の文字が消えるなどの不具合を切り分けるときだけ変えてください。",
            kind: NagiIOSSettings.choice([
                ("insert", "置き換え（既定）"), ("mark", "確定文字列を下線付きにしてから確定"), ("delete", "消してから入れる（旧方式）"),
            ]),
            isSimple: false, defaultValue: .string("insert"), isDeveloper: true),
        NagiIOSSettingDef(
            key: Key.clipboardHistoryEnabled, group: "クリップボード履歴", label: "クリップボード履歴を使う",
            description: "コピーした文字列をキーボードの履歴ページ（ツールバーの「履歴」）に残し、タップで入力できます。オフの間はクリップボードを一切読まず、何も保存しません。フルアクセスが必要です。",
            kind: .bool, isSimple: true, defaultValue: .bool(false)),
        NagiIOSSettingDef(
            key: Key.clipboardHistoryRetention, group: "クリップボード履歴", label: "保存期間",
            description: "この期間を過ぎた履歴は消えます。ピン留めした項目は消えません。",
            kind: NagiIOSSettings.choice([
                ("1h", "1 時間"), ("24h", "24 時間"), ("7d", "7 日"), ("30d", "30 日"), ("forever", "無期限"),
            ]),
            isSimple: true, defaultValue: .string("24h")),
        NagiIOSSettingDef(
            key: Key.clipboardHistoryMaxItems, group: "クリップボード履歴", label: "保存する最大数",
            description: "超えたぶんは古い順に消えます。ピン留めは数に含めず、消えません（ピン留めは 20 件まで）。",
            kind: NagiIOSSettings.choice([("10", "10 件"), ("30", "30 件"), ("50", "50 件"), ("100", "100 件"), ("200", "200 件")]),
            isSimple: false, defaultValue: .string("50")),
        NagiIOSSettingDef(
            key: Key.clipboardHistoryTypes, group: "クリップボード履歴", label: "保存する種類",
            description: "チェックを外した種類は保存しません。数字・記号は電話番号やコードなど、数字と記号だけの文字列です。",
            kind: .multi(ClipboardKind.allCases.map { NagiIOSSettingDef.Choice(value: $0.rawValue, label: $0.title) }),
            isSimple: false, defaultValue: .array(ClipboardKind.allCases.map { .string($0.rawValue) })),
        NagiIOSSettingDef(
            key: Key.clipboardHistoryPreviewChars, group: "クリップボード履歴", label: "カードに表示する文字数",
            description: "履歴ページのカードに出す文字数の上限です。超えたぶんは「…」で省略します（入力するときは全文です）。",
            kind: NagiIOSSettings.choice([("20", "20 文字"), ("40", "40 文字"), ("80", "80 文字"), ("120", "120 文字")]),
            isSimple: false, defaultValue: .string("40")),
        NagiIOSSettingDef(
            key: Key.privacySecureFieldOff, group: "プライバシー", label: "パスワード欄で学習・文脈取得・ログを止める",
            description: "パスワード欄・機密欄では、学習・直前の文章の取得・診断ログへの入力内容の記録を止めます。オフにすると、これらの欄でも学習・記録が行われ、入力した内容が漏れるおそれがあります。通常はオンのままにしてください。",
            kind: .bool, isSimple: false, defaultValue: .bool(true)),
        NagiIOSSettingDef(
            key: Key.expReconvert, group: "実験的", label: "確定済みテキストの再変換",
            description: "入力欄で日本語の文字列を選択すると、候補バーに「再変換」を出します。タップすると、選択した文字列を読みに戻して変換し直します（1〜64 文字、改行を含まないもの）。",
            kind: .bool, isSimple: false, defaultValue: .bool(false)),
        NagiIOSSettingDef(
            key: Key.diagMaxSizeKB, group: "プライバシー", label: "診断ログの上限サイズ",
            description: "診断ログのファイルがこの大きさを超えると、古い半分を捨てます。大きくすると長く遡れますが、ログの書き込みが重くなります。",
            kind: NagiIOSSettings.choice(DiagLogLimit.choicesKB.map { kb in
                (String(kb), kb >= 1024 ? "\(kb / 1024) MB" : "\(kb) KB")
            }),
            isSimple: false, defaultValue: .string(String(DiagLogLimit.defaultKB))),
        NagiIOSSettingDef(
            key: Key.developerMode, group: "開発者", label: "開発者モード",
            description: "診断ログ・実機計測・動作テスト用の画面など、開発者向けの機能を表示します。通常の使い方には要りません。オフでも診断ログの記録は、TestFlight・開発用ビルドでは従来どおり既定で有効です（記録するかどうかの切り替えは、オンにすると出る「開発者」の画面でできます）。",
            kind: .bool, isSimple: false, defaultValue: .bool(false)),
    ]

    private static let definitionsByKey: [String: NagiIOSSettingDef] =
        Dictionary(definitions.map { ($0.key, $0) }, uniquingKeysWith: { first, _ in first })

    static func definition(for key: String) -> NagiIOSSettingDef? {
        definitionsByKey[key]
    }

    // MARK: キー

    enum Key {
        static let toggleInput = "input.toggle_input"
        static let toggleTimeoutMs = "input.toggle_timeout_ms"
        static let composeNumbers = "input.compose_numbers"
        static let keepPreeditOnSymbols = "input.keep_preedit_on_symbols"
        static let keepPreeditOnEnglish = "input.keep_preedit_on_english"
        static let englishSuggest = "input.english_suggest"
        static let englishAutocorrect = "input.english_autocorrect"
        static let flickSensitivity = "flick.sensitivity"
        static let flickThresholdPt = "flick.threshold_pt"
        static let flickPopup = "flick.popup"
        static let flickHints = "flick.hints"
        static let flickLongPressMs = "flick.long_press_ms"
        static let keyRepeatDelayMs = "touch.key_repeat_delay_ms"
        static let keyRepeatMs = "touch.key_repeat_ms"
        static let spaceSwipe = "touch.space_swipe"
        static let spaceSwipeStepPt = "touch.space_swipe_step_pt"
        static let spaceSwipeAccel = "touch.space_swipe_accel"
        static let spaceSwipeAccelStrength = "touch.space_swipe_accel_strength"
        static let backspaceSwipe = "touch.backspace_swipe"
        static let keyboardTheme = "keyboard.theme"
        static let keyboardAccent = "keyboard.accent"
        static let keyboardAccentCustomHex = "keyboard.accent_custom_hex"
        static let keyboardSwitchOrder = "keyboard.switch_order"
        static let privacySecureFieldOff = "privacy.secure_field_off"
        static let diagMaxSizeKB = "diag.max_size_kb"
        static let autoCloseBrackets = "input.auto_close_brackets"
        static let expReconvert = "exp.reconvert"
        static let candbarPasteButton = "candbar.paste_button"
        static let toolbarItems = "toolbar.items"
        static let keyboardHeight = "keyboard.height"
        static let keyboardHeightScale = "keyboard.height_scale"
        static let keyboardOneHanded = "keyboard.one_handed"
        static let keyboardOneHandedWidth = "keyboard.one_handed_width"
        static let keyboardKeySpacingPt = "keyboard.key_spacing_pt"
        static let keyboardKeyCornerPt = "keyboard.key_corner_pt"
        static let keyboardLayoutByField = "keyboard.layout_by_field"
        static let keyboardHaptic = "keyboard.haptic"
        static let keyboardSound = "keyboard.sound"
        static let keyboardCommitMethod = "keyboard.commit_method"
        static let clipboardHistoryEnabled = "clipboard.history.enabled"
        static let clipboardHistoryRetention = "clipboard.history.retention"
        static let clipboardHistoryMaxItems = "clipboard.history.max_items"
        static let clipboardHistoryTypes = "clipboard.history.types"
        static let clipboardHistoryPreviewChars = "clipboard.history.preview_chars"
        static let developerMode = "developer.mode"
    }

    // MARK: 読み書き

    /// 検証済みの値（未指定・不正は既定）。未知のキーは `.null`
    func value(_ key: String) -> NagiJSONValue {
        guard let def = Self.definition(for: key) else { return stored[key] ?? .null }
        return def.normalize(stored[key])
    }

    func bool(_ key: String) -> Bool {
        if case .bool(let value) = self.value(key) { return value }
        return false
    }

    func double(_ key: String) -> Double {
        if case .number(let value) = self.value(key) { return value }
        return 0
    }

    func int(_ key: String) -> Int {
        Int(double(key).rounded())
    }

    /// 文字列の配列の項目（`.list` / `.multi`）。未指定・不正は既定
    func stringList(_ key: String) -> [String] {
        guard case .array(let items) = value(key) else { return [] }
        return items.compactMap { item in
            if case .string(let text) = item { return text }
            return nil
        }
    }

    func string(_ key: String) -> String {
        if case .string(let value) = self.value(key) { return value }
        return ""
    }

    /// 明示指定があるか（「既定に戻す」を出す条件）
    func isExplicit(_ key: String) -> Bool {
        stored[key] != nil
    }

    /// 値を設定する（検証して丸める）。nil は明示指定を消して既定に戻す
    mutating func set(_ key: String, _ newValue: NagiJSONValue?) {
        guard let newValue = newValue else {
            stored.removeValue(forKey: key)
            return
        }
        if let def = Self.definition(for: key) {
            stored[key] = def.normalize(newValue)
        } else {
            stored[key] = newValue
        }
    }

    // MARK: キーボードが使う値

    var toggleInput: Bool { bool(Key.toggleInput) }
    /// 数字・記号のキーを入力中の文字列（コアの composing）に入れるか
    var composeNumbers: Bool { bool(Key.composeNumbers) }
    /// かな ⇄ 数字・記号の切替で入力中の文字列を保つか
    var keepPreeditOnSymbols: Bool { bool(Key.keepPreeditOnSymbols) }
    /// かな ⇄ 英字の切替で入力中の文字列を保つか
    var keepPreeditOnEnglish: Bool { bool(Key.keepPreeditOnEnglish) }
    var englishSuggest: Bool { bool(Key.englishSuggest) }
    var englishAutocorrect: Bool { bool(Key.englishAutocorrect) }
    var flickPopup: Bool { bool(Key.flickPopup) }
    /// フリックキーの上下左右に、フリック先の文字を小さく表示するか
    var flickHints: Bool { bool(Key.flickHints) }
    var flickLongPressMs: Int { int(Key.flickLongPressMs) }
    /// トグルキー（レイアウトの `toggle`）が次の押下を「置き換え」とみなす時間。
    /// 設定項目 `input.toggle_timeout_ms` は設定画面には未登録（コア側の概念待ち）で、ファイルに値があれば使い、無ければ 1000ms
    var toggleTimeoutMs: Int {
        if case .number(let value)? = stored[Key.toggleTimeoutMs], value.isFinite {
            return Int(min(max(value, 200), 3000))
        }
        return 1000
    }
    var keyRepeatDelayMs: Int { int(Key.keyRepeatDelayMs) }
    var keyRepeatMs: Int { int(Key.keyRepeatMs) }
    var keySpacingPt: Double { double(Key.keyboardKeySpacingPt) }
    var keyCornerPt: Double { double(Key.keyboardKeyCornerPt) }
    var oneHanded: String { string(Key.keyboardOneHanded) }
    var oneHandedWidth: Double { double(Key.keyboardOneHandedWidth) }
    var haptic: String { string(Key.keyboardHaptic) }
    /// 触覚の方式（`standard` / `compat`）
    var soundEnabled: Bool { string(Key.keyboardSound) != "off" }
    /// キー入力の音の方式（`off` / `compat`）。以前の版が保存した `system`（`UIDevice.playInputClick`。実機で鳴らなかったので
    /// 廃止）は選択肢に無いので、読むときに既定の `compat` に丸められる
    var soundMode: String { string(Key.keyboardSound) }
    /// 入力欄の種類（`keyboardType` / `returnKeyType`）でレイアウトと改行キーの表示を切り替えるか
    var layoutByField: Bool { bool(Key.keyboardLayoutByField) }
    /// 確定の方式（`insert` / `mark` / `delete`。`HostCompositionApplier.CommitMethod`）。
    /// 開発者モードがオフのときは、設定画面に出ない項目なので常に既定（`insert`）
    var commitMethod: String { developerMode ? string(Key.keyboardCommitMethod) : "insert" }
    /// 開発者モード（診断ログの切り替え・実機計測・動作テスト用の画面などを出す。既定オフ。H-64）
    var developerMode: Bool { bool(Key.developerMode) }
    var spaceSwipe: Bool { bool(Key.spaceSwipe) }
    var spaceSwipeStepPt: Double { double(Key.spaceSwipeStepPt) }
    /// スペースのスワイプで、開始点から離れるほどカーソルを速く動かすか
    var spaceSwipeAccel: Bool { bool(Key.spaceSwipeAccel) }
    var spaceSwipeAccelStrength: Double { double(Key.spaceSwipeAccelStrength) }
    var backspaceSwipe: Bool { bool(Key.backspaceSwipe) }
    var theme: String { string(Key.keyboardTheme) }
    var accent: String { string(Key.keyboardAccent) }
    /// 「カスタム」のアクセントカラー（`#RRGGBB`）
    var accentCustomHex: String { string(Key.keyboardAccentCustomHex) }
    /// 切替キーで回るキーボードの並び（空なら既定）
    var switchOrder: [String] { stringList(Key.keyboardSwitchOrder) }
    /// パスワード欄・機密欄で学習・文脈取得・ログを止めるか（既定オン）
    var secureFieldOff: Bool { bool(Key.privacySecureFieldOff) }
    /// 入力欄がパスワード欄・機密欄のとき、保護を働かせるかの最終判定
    func isSecureInput(fieldIsSecure: Bool) -> Bool { secureFieldOff && fieldIsSecure }
    var autoCloseBrackets: Bool { bool(Key.autoCloseBrackets) }
    var reconvertEnabled: Bool { bool(Key.expReconvert) }
    /// 診断ログの上限サイズ（バイト）
    var diagMaxBytes: Int { DiagLogLimit.maxBytes(kbText: string(Key.diagMaxSizeKB)) }
    var pasteButton: Bool { bool(Key.candbarPasteButton) }
    /// ツールバーに出す項目（表示順）
    var toolbarItems: [ToolbarAction] { ToolbarLogic.actions(from: stringList(Key.toolbarItems)) }

    /// フリックと判定する移動量（pt）。感度が高いほど短い
    var flickThresholdPoints: Double {
        let sensitivity = max(double(Key.flickSensitivity), 0.1)
        return double(Key.flickThresholdPt) / sensitivity
    }

    /// キー全体の高さの倍率（プリセット × 倍率）
    var heightScale: Double {
        let preset: Double
        switch string(Key.keyboardHeight) {
        case "compact": preset = 0.9
        case "tall": preset = 1.1
        default: preset = 1.0
        }
        return preset * double(Key.keyboardHeightScale)
    }
}

// MARK: - ファイル

/// `ios-settings.json` の読み書き。書くのはホストアプリだけ（原子的に置き換える）
enum NagiIOSSettingsStore {
    static let fileName = "ios-settings.json"

    /// App Group コンテナ直下。無ければこのプロセス専用の Application Support（ホストと拡張で別になる）
    static var fileURL: URL? {
        if let container = SharedStore.shared.containerURL {
            return container.appendingPathComponent(fileName)
        }
        return FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first?
            .appendingPathComponent("com.shiki.nagi", isDirectory: true)
            .appendingPathComponent(fileName)
    }

    /// 読む。ファイルが無い・壊れている場合は既定（空）
    static func load() -> NagiIOSSettings {
        guard let url = fileURL, let data = try? Data(contentsOf: url) else { return NagiIOSSettings() }
        return (try? JSONDecoder().decode(NagiIOSSettings.self, from: data)) ?? NagiIOSSettings()
    }

    static func save(_ settings: NagiIOSSettings) throws {
        guard let url = fileURL else {
            throw NSError(domain: "NagiIOSSettingsStore", code: 1, userInfo: [NSLocalizedDescriptionKey: "保存先がありません"])
        }
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
        try encoder.encode(settings).write(to: url, options: .atomic)
    }
}

/// 学習データの全削除をホストアプリからキーボード拡張へ伝える合図。
/// 拡張は自分のメモリ上の学習データを、あとで書き戻して復活させてしまわないよう、
/// 合図が変わっていたら focusIn で `clear_learning` を呼ぶ
enum NagiLearningClearSignal {
    static let fileName = "ios-learning-cleared"

    private static var fileURL: URL? {
        SharedStore.shared.containerURL?.appendingPathComponent(fileName)
    }

    /// 現在の合図（無ければ nil）
    static func current() -> String? {
        guard let url = fileURL else { return nil }
        return try? String(contentsOf: url, encoding: .utf8)
    }

    /// 合図を更新する（ホストアプリが学習データを削除したあとに呼ぶ）
    static func raise() {
        guard let url = fileURL else { return }
        let stamp = String(Date().timeIntervalSince1970)
        try? stamp.write(to: url, atomically: true, encoding: .utf8)
    }
}
