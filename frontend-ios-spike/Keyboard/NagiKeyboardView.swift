import SwiftUI

/// 製品版キーボードの画面: 候補バーと、レイアウト（JSON。`Shared/KeyboardLayout.swift`）から描くキー
struct NagiKeyboardView: View {
    @ObservedObject var model: KeyboardModel
    /// 検証用の画面（Probe）を開く
    var onShowProbes: () -> Void
    /// キーボード全体の大きさ（フリックの案内を view の枠内に収めるのに使う）
    @State private var rootSize = CGSize.zero

    var body: some View {
        VStack(spacing: 0) {
            CandidateBar(model: model, onShowProbes: onShowProbes)
            if model.isConverting && !model.isRegisteringWord {
                ConvertOperationBar(model: model)
            }
            if model.isRegisteringWord {
                WordRegisterView(model: model)
                    .padding(CGFloat(model.metrics.padding))
            } else if model.ios.oneHanded == "off" {
                padArea
                    .padding(CGFloat(model.metrics.padding))
            } else {
                // 片手モード: キー部分を左または右に寄せる（候補バーは全幅のまま）
                GeometryReader { geo in
                    HStack(spacing: 0) {
                        if model.ios.oneHanded == "right" { OneHandedButtons(model: model) }
                        padArea
                            .padding(CGFloat(model.metrics.padding))
                            .frame(width: geo.size.width * CGFloat(model.ios.oneHandedWidth))
                        if model.ios.oneHanded == "left" { OneHandedButtons(model: model) }
                    }
                }
            }
        }
        // 背景は、レイアウトの `background` が無ければ塗らない。システムのキーボードの背景（フッターの地球儀・マイクの帯と
        // 同じ）がそのまま見えて、キーボード本体とフッターが一体に見える
        // 背景は画面の端（角丸・下のフッター側の余白）まで広げ、色を変えたときも角丸の部分まで同じ色にする
        .background(KeyboardBackgroundView(background: model.layoutDef.background).ignoresSafeArea())
        .background(
            GeometryReader { geo in
                Color.clear
                    .onAppear { rootSize = geo.size }
                    .onChange(of: geo.size) { size in rootSize = size }
            }
        )
        .coordinateSpace(name: NagiKeyboardSpace.name)
        .environment(\.nagiKeyboardSize, rootSize)
        // 設定 `keyboard.accent` / `keyboard.theme`。テーマが変わったときは子のビューも作り直して新しい色を見せる
        // （子のビューは入力が変わらないと再評価されないため）。外観の上書きは KeyboardViewController が行う
        .tint(themeAccent)
        .id("\(model.ios.theme)-\(model.ios.accent)-\(model.ios.accentCustomHex)")
    }

    /// キー（または展開した候補一覧）の領域
    private var padArea: some View {
        Group {
            if model.isClipboardHistoryOpen {
                ClipboardHistoryPage(
                    model: model, height: padHeight(model),
                    spacing: CGFloat(model.metrics.keySpacing), accent: themeAccent)
            } else if model.isExpanded {
                ExpandedCandidates(model: model)
            } else {
                LayoutPad(model: model, visual: model.visual)
            }
        }
    }
}

/// キーの当たり判定を、見た目の外側（キー間・行間・外周の余白）へ広げた量。
/// どのキーにも属さない隙間（死に領域）を無くし、隣のキーとの境目で取りこぼさないようにする
private struct NagiHitOutsetKey: EnvironmentKey {
    static let defaultValue = EdgeInsets()
}

extension EnvironmentValues {
    var nagiHitOutset: EdgeInsets {
        get { self[NagiHitOutsetKey.self] }
        set { self[NagiHitOutsetKey.self] = newValue }
    }
}

/// キーボード全体の座標空間の名前と大きさ（環境値）。フリックの案内の位置を view の枠内に収めるために使う
enum NagiKeyboardSpace {
    static let name = "nagiKeyboard"
}

private struct NagiKeyboardSizeKey: EnvironmentKey {
    static let defaultValue = CGSize.zero
}

extension EnvironmentValues {
    var nagiKeyboardSize: CGSize {
        get { self[NagiKeyboardSizeKey.self] }
        set { self[NagiKeyboardSizeKey.self] = newValue }
    }
}

/// 片手モードで空いた側に出すボタン: 左右の切替と、片手モードの解除。
/// 設定 `keyboard.one_handed` を更新する（ホストアプリの設定画面と同じ値）
private struct OneHandedButtons: View {
    @ObservedObject var model: KeyboardModel

    var body: some View {
        VStack(spacing: 10) {
            Spacer(minLength: 0)
            sideButton(text: "⇄") {
                model.setOneHanded(model.ios.oneHanded == "left" ? "right" : "left")
            }
            sideButton(text: "↔") { model.setOneHanded("off") }
            Spacer(minLength: 0)
        }
        .frame(maxWidth: .infinity)
    }

    private func sideButton(text: String, action: @escaping () -> Void) -> some View {
        Button(action: {
            NagiKeyFeedback.keyDown()
            action()
        }) {
            Text(text)
                .font(.system(size: 18))
                .foregroundColor(Color(UIColor.label))
                .frame(width: 30, height: 36)
                .background(RoundedRectangle(cornerRadius: keyCorner).fill(Color(UIColor.systemGray4)))
        }
        .buttonStyle(.plain)
    }
}

/// キー 1 行の高さ（設定の高さの倍率。`NagiKeyMetrics`）。キー間・行間・外周の余白は `KeyboardModel.metrics`
/// （設定 `keyboard.key_spacing_pt` を、レイアウトの `metrics` が上書きする）
private var keyHeight: CGFloat { CGFloat(NagiKeyMetrics.keyHeight) }
/// アクセントカラー（設定 `keyboard.accent`）
private var themeAccent: Color {
    let s = NagiKeyMetrics.current
    return Color(NagiTheme.accentUIColor(s.accent, customHex: s.accentCustomHex))
}
/// アクセントカラーの上に載せる文字・アイコンの色（明るいカスタム色のときは黒）
private var themeAccentForeground: Color {
    let s = NagiKeyMetrics.current
    return Color(NagiTheme.accentForegroundUIColor(s.accent, customHex: s.accentCustomHex))
}
/// キーの角丸（設定 `keyboard.key_corner_pt`）
private var keyCorner: CGFloat { CGFloat(NagiKeyMetrics.current.keyCornerPt) }

/// キー領域の高さ。絵文字は一覧を含め、キー 4 行分に揃える
private func padHeight(_ model: KeyboardModel) -> CGFloat {
    CGFloat(LayoutGeometry.padHeight(
        layout: model.layoutDef, keyHeight: NagiKeyMetrics.keyHeight, rowSpacing: model.metrics.rowSpacing
    ))
}

/// キー領域の高さ（行だけ）
private func rowsHeight(_ model: KeyboardModel) -> CGFloat {
    CGFloat(LayoutGeometry.rowsHeight(
        layout: model.layoutDef, keyHeight: NagiKeyMetrics.keyHeight, rowSpacing: model.metrics.rowSpacing
    ))
}

// MARK: - レイアウトの描画

/// レイアウトの行とキーを描く
private struct LayoutPad: View {
    @ObservedObject var model: KeyboardModel
    /// スペースのドラッグ移動中の起点（`spaceDrag` の状態。値が変わるのは移動の開始と終了だけ）
    @ObservedObject var visual: KeyboardVisualState
    /// 押下中のキー（"行:列"）。ポップアップが下の行に隠れないよう、その行を手前に出す
    @State private var pressedKey: String?
    /// 指が触れている間 true（グライド入力のジェスチャ用）。`onEnded` なしで取り消されたとき自動で false に戻るので、
    /// それを検出して軌跡を捨てる
    @GestureState private var glideTouching = false

    var body: some View {
        VStack(spacing: CGFloat(model.metrics.rowSpacing)) {
            if model.layoutDef.mode == .emoji {
                EmojiGrid(
                    model: model,
                    height: padHeight(model) - rowsHeight(model) - CGFloat(model.metrics.rowSpacing)
                )
            }
            ForEach(Array(model.layoutDef.rows.enumerated()), id: \.offset) { rowIndex, row in
                RowView(
                    row: row, rowIndex: rowIndex, model: model, spaceDragOrigin: visual.spaceDragOrigin,
                    pressedKey: $pressedKey,
                    isTopRow: rowIndex == 0 && model.layoutDef.mode != .emoji,
                    isBottomRow: rowIndex == model.layoutDef.rows.count - 1
                )
                    .zIndex((pressedKey ?? "").hasPrefix("\(rowIndex):") ? 1 : 0)
            }
        }
        // グライド入力（なぞり入力）: キー側のジェスチャと同時に指の位置を集める（キーの処理は奪わない）。
        // 使えないとき（設定オフ・QWERTY 以外・パスワード欄）は子のジェスチャだけを有効にして、従来と同じ挙動にする。
        // 座標はこのビューのローカル座標で、下の `GeometryReader`（`set_layout_geometry` の領域）と同じ原点
        .simultaneousGesture(glideGesture, including: model.isGlideAvailable ? .all : .subviews)
        .onChange(of: glideTouching) { touching in
            guard !touching else { return }
            // 正常に離した場合は `onEnded` が先に軌跡を片付ける。まだ残っていれば取り消されたとみなす
            DispatchQueue.main.async { model.glideTouchCancelled() }
        }
        .overlay(GlideTrailView(trail: model.glideTrail))
        // キー領域の大きさをコアへ伝える（曖昧入力のキー近接。表示後・レイアウト切替・向き/高さの変更で送り直す。
        // 内容が同じなら `KeyboardModel` が送らない）
        .background(
            GeometryReader { geo in
                Color.clear
                    .onAppear { model.updateLayoutGeometry(size: geo.size) }
                    .onChange(of: geo.size) { size in model.updateLayoutGeometry(size: size) }
                    .onChange(of: model.layoutDef.id) { _ in model.updateLayoutGeometry(size: geo.size) }
            }
        )
    }
}

extension LayoutPad {
    /// グライド入力用のジェスチャ。点を集めて、なぞりかどうかの判定と送信は `KeyboardModel` が行う
    fileprivate var glideGesture: some Gesture {
        DragGesture(minimumDistance: 0, coordinateSpace: .local)
            .updating($glideTouching) { _, state, _ in state = true }
            .onChanged { value in
                model.glideTouchChanged(
                    x: Double(value.location.x), y: Double(value.location.y),
                    timeMs: value.time.timeIntervalSinceReferenceDate * 1000
                )
            }
            .onEnded { value in
                model.glideTouchEnded(
                    x: Double(value.location.x), y: Double(value.location.y),
                    timeMs: value.time.timeIntervalSinceReferenceDate * 1000
                )
            }
    }
}

/// グライド入力の軌跡（細い線）。なぞりと判定されてから、指を離すまで描く。タッチは通さない（キーの操作を妨げない）
private struct GlideTrailView: View {
    @ObservedObject var trail: GlideTrailState

    var body: some View {
        let points = trail.points
        Canvas { context, _ in
            guard points.count > 1 else { return }
            var path = Path()
            path.move(to: points[0])
            for point in points.dropFirst() { path.addLine(to: point) }
            context.stroke(
                path, with: .color(themeAccent.opacity(0.75)),
                style: StrokeStyle(lineWidth: 2.5, lineCap: .round, lineJoin: .round)
            )
        }
        .allowsHitTesting(false)
    }
}

/// 1 行。幅の比（`width`）で按分する
private struct RowView: View {
    let row: LayoutRow
    let rowIndex: Int
    @ObservedObject var model: KeyboardModel
    let spaceDragOrigin: String?
    @Binding var pressedKey: String?
    /// 最上段 / 最下段（外周の余白まで当たり判定を広げる）
    let isTopRow: Bool
    let isBottomRow: Bool

    var body: some View {
        GeometryReader { geo in
            HStack(spacing: keySpacing) {
                ForEach(Array(row.keys.enumerated()), id: \.offset) { index, key in
                    KeyCell(
                        key: key, rowIndex: rowIndex, model: model, spaceDragOrigin: spaceDragOrigin, height: rowHeight,
                        originX: originX(index, total: geo.size.width), rowWidth: geo.size.width,
                        outset: outset(index)
                    ) { pressed in
                        pressedKey = pressed ? "\(rowIndex):\(index)" : nil
                    }
                    .frame(width: cellWidth(key, total: geo.size.width), height: rowHeight)
                    // 押下中のキーを兄弟キーより手前に描く（右隣のキーの下にポップアップが隠れないように）
                    .zIndex(pressedKey == "\(rowIndex):\(index)" ? 10 : 0)
                }
            }
        }
        .frame(height: rowHeight)
    }

    private var rowHeight: CGFloat {
        keyHeight * CGFloat(row.height)
    }

    private var keySpacing: CGFloat { CGFloat(model.metrics.keySpacing) }

    /// キーの当たり判定を広げる量: 隣のキー・行との隙間の半分。行・列の端は外周の余白の分まで
    private func outset(_ index: Int) -> EdgeInsets {
        let padding = CGFloat(model.metrics.padding)
        let halfKey = keySpacing / 2
        let halfRow = CGFloat(model.metrics.rowSpacing) / 2
        return EdgeInsets(
            top: isTopRow ? padding : halfRow,
            leading: index == 0 ? padding : halfKey,
            bottom: isBottomRow ? padding : halfRow,
            trailing: index == row.keys.count - 1 ? padding : halfKey
        )
    }

    /// 行内で index 番目のキーの左端の位置（長押しのポップアップを行からはみ出さないようにするため）
    private func originX(_ index: Int, total: CGFloat) -> CGFloat {
        var x: CGFloat = 0
        for previous in 0..<index {
            x += cellWidth(row.keys[previous], total: total) + keySpacing
        }
        return x
    }

    private func cellWidth(_ key: LayoutKeyDef, total: CGFloat) -> CGFloat {
        let weights = row.keys.reduce(0.0) { $0 + $1.width }
        guard weights > 0 else { return 0 }
        let available = total - keySpacing * CGFloat(max(row.keys.count - 1, 0))
        return max(0, available * CGFloat(key.width / weights))
    }
}

/// キー 1 つ。種類ごとに描き分ける。`longPress` を持つキー（flick 以外）は長押しでポップアップを出す
private struct KeyCell: View {
    let key: LayoutKeyDef
    let rowIndex: Int
    @ObservedObject var model: KeyboardModel
    let spaceDragOrigin: String?
    let height: CGFloat
    let originX: CGFloat
    let rowWidth: CGFloat
    /// 当たり判定を見た目の外側へ広げる量（`nagiHitOutset`）
    let outset: EdgeInsets
    let onPress: (Bool) -> Void

    var body: some View {
        content
            // UI テスト（XCUITest）がキーを特定するための識別子。表示・挙動は変えない（spacer は付けない）
            .nagiKeyAccessibility(
                enabled: key.kind != .spacer, identifier: "key.\(nagiKeyName(key))",
                label: faceContent(key, model).text ?? nagiKeyName(key)
            )
            .environment(\.nagiHitOutset, outset)
            .padding(EdgeInsets(top: -outset.top, leading: -outset.leading, bottom: -outset.bottom, trailing: -outset.trailing))
    }

    @ViewBuilder
    private var content: some View {
        switch key.kind {
        case .spacer:
            Color.clear
        case .flick:
            FlickKeyView(
                key: key,
                face: face(KeyFaceContent(text: key.label ?? key.kana ?? key.center?.text, icon: key.icon)),
                chars: FlickChars(key: key),
                onPress: onPress,
                onGesture: { gesture, detail in model.flick(key, gesture, detail: detail) },
                isGlideStroke: { model.isGlideStroke },
                takeGlideRelease: { model.takeGlideSwallowsRelease() }
            )
        case .action where key.action == "backspace":
            RepeatKeyView(
                face: face(faceContent(key, model)),
                action: { model.backspace() },
                swipeWord: model.ios.backspaceSwipe ? { model.deleteWordBackward() } : nil
            )
        case .action where key.action == "space" && model.ios.spaceSwipe && (key.longPress ?? []).isEmpty:
            SpaceKeyView(
                face: face(faceContent(key, model)),
                step: model.ios.spaceSwipeStepPt,
                accel: model.ios.spaceSwipeAccel,
                accelStrength: model.ios.spaceSwipeAccelStrength,
                tap: { activate(key, model) },
                move: { model.spaceSwipeMove($0, accel: model.ios.spaceSwipeAccel) },
                onSpaceDrag: { entered in
                    // スペースのドラッグ移動の開始 / 終了。この状態を使うスタイルがレイアウトに無ければ何も通知しない
                    let uses = model.lookCache.layoutUses(.spaceDrag, layout: model.layoutDef)
                    model.visual.setSpaceDragOrigin(entered && uses ? key.id : nil)
                }
            )
        default:
            if let popup = key.longPress, !popup.isEmpty {
                LongPressKeyView(
                    popup: popup,
                    face: face(faceContent(key, model)),
                    height: height,
                    originX: originX,
                    rowWidth: rowWidth,
                    onPress: onPress,
                    activateKey: { touch in activate(key, model, touch: touch) },
                    activateItem: { item in activate(item, model) },
                    isGlideStroke: { model.isGlideStroke },
                    takeGlideRelease: { model.takeGlideSwallowsRelease() }
                )
            } else {
                TapKeyView(
                    face: face(faceContent(key, model)),
                    action: { touch in activate(key, model, touch: touch) },
                    takeGlideRelease: { model.takeGlideSwallowsRelease() }
                )
            }
        }
    }
}

extension KeyCell {
    /// 描画の入力。Caps Lock 中の Shift キーは accent の色（現行の見た目）
    fileprivate func face(_ content: KeyFaceContent) -> KeyFaceInput {
        KeyFaceInput(
            layout: model.layoutDef, cache: model.lookCache, rowIndex: rowIndex, key: key, content: content,
            active: key.action == "shift" && model.shiftState == .caps,
            global: LookStateLogic.globalStates(
                shiftOnce: model.shiftState == .once, capsLock: model.shiftState == .caps,
                composing: model.hasPreedit, spaceDrag: spaceDragOrigin != nil
            ),
            origin: spaceDragOrigin
        )
    }
}

/// UI テスト用のキー名（識別子 `key.<名前>` の名前）。表示ラベルを優先し、アイコンだけのキーは id
private func nagiKeyName(_ key: LayoutKeyDef) -> String {
    key.label ?? key.kana ?? key.text ?? key.center?.text ?? key.id
}

extension View {
    /// キーを 1 つのアクセシビリティ要素（ボタン）にして、識別子と名前を付ける。`enabled` が false なら何もしない
    @ViewBuilder
    fileprivate func nagiKeyAccessibility(enabled: Bool, identifier: String, label: String) -> some View {
        if enabled {
            self
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(label)
                .accessibilityIdentifier(identifier)
                .accessibilityAddTraits(.isButton)
        } else {
            self
        }
    }
}

/// 状態（変換中か・シフトか）に応じて表示を決める
private func faceContent(_ key: LayoutKeyDef, _ model: KeyboardModel) -> KeyFaceContent {
    if key.kind == .action {
        switch key.action ?? "" {
        case "space":
            return KeyFaceContent(text: model.hasPreedit ? "変換" : (key.label ?? "空白"), icon: nil)
        case "enter":
            // 入力欄の改行キーの種類（検索・送信など）があればその表示にする
            return KeyFaceContent(text: model.hasPreedit ? "確定" : (model.returnKeyLabel ?? key.label ?? "改行"), icon: nil)
        case "shift":
            // ラベルが無ければ状態で記号を変える（小文字 / 次の 1 文字だけ大文字 / Caps Lock）
            if let label = key.label { return KeyFaceContent(text: label, icon: nil) }
            let icon: String
            switch model.shiftState {
            case .off: icon = "shift"
            case .once: icon = "shift.fill"
            case .caps: icon = "capslock.fill"
            }
            return KeyFaceContent(text: nil, icon: icon)
        default:
            break
        }
    }
    if key.kind == .text, model.layoutDef.mode != .kana, model.shiftState != .off {
        return KeyFaceContent(text: key.shift ?? (key.label ?? key.text ?? "").uppercased(), icon: nil)
    }
    return KeyFaceContent(text: key.label ?? key.text ?? key.cycle?.first, icon: key.icon)
}

/// タップしたときの動作
private func activate(_ key: LayoutKeyDef, _ model: KeyboardModel, touch: TouchPoint? = nil) {
    switch key.kind {
    case .text:
        model.inputText(key.text ?? key.label ?? "", shift: key.shift, touch: touch)
    case .action:
        if let action = key.action { model.perform(action: action) }
    case .layout:
        if let target = key.target { model.switchLayout(target: target) }
    case .shortcut:
        model.shortcut(key.steps ?? [])
    case .toggle:
        model.toggle(key)
    case .flick, .spacer:
        break
    }
}

/// タップだけのキー
/// タップとみなす指の移動量の上限（pt）。速く打つと離すときに指が転がって 20pt 前後動くことがあり、
/// 小さい値だと入力が落ちるため広めに取る（長押しのポップアップを出さない判定は従来どおり 20pt）
private let tapSlopPoints: CGFloat = 40

private struct TapKeyView: View {
    let face: KeyFaceInput
    /// 引数は、指が触れた位置のキー内の相対位置（曖昧入力の手がかり）
    let action: (TouchPoint?) -> Void
    /// 直近のストロークがグライド入力（なぞり）だったか。true なら離したときのタップを取り消す（呼ぶと印が降りる）
    var takeGlideRelease: () -> Bool = { false }

    @GestureState private var isPressed = false
    @StateObject private var hold = ReleaseHold()

    var body: some View {
        GeometryReader { geo in
            KeyFaceHost(
                input: face,
                local: LookStateLogic.localStates(pressed: isPressed, released: hold.active, longPress: false, flicking: false)
            )
                .gesture(
                    DragGesture(minimumDistance: 0)
                        .updating($isPressed) { _, state, _ in state = true }
                        .onEnded { value in
                            if face.uses(.released) { hold.begin(ms: face.releasedHoldMs) }
                            // なぞり入力だったときは、離したキーをタップとして入れない（印は必ず降ろす）
                            let glided = takeGlideRelease()
                            // 指を大きく動かして離した場合は、押した扱いにしない
                            if !glided && abs(value.translation.width) < tapSlopPoints && abs(value.translation.height) < tapSlopPoints {
                                NagiKeyFeedback.keyDown()
                                action(touchPoint(value.startLocation, in: geo.size))
                            }
                        }
                )
        }
        // 再び押されたら `released` は即座に抜ける
        .onChange(of: isPressed) { pressed in
            if pressed { hold.cancel() }
        }
        .onDisappear { hold.cancel() }
    }
}

/// キー内のローカル座標を、キーの矩形に対する相対位置（0..1）にする
private func touchPoint(_ location: CGPoint, in size: CGSize) -> TouchPoint? {
    guard let rel = TouchGeometry.relative(
        x: Double(location.x), y: Double(location.y), width: Double(size.width), height: Double(size.height)
    ) else { return nil }
    return TouchPoint(x: rel.x, y: rel.y)
}

/// 長押しでポップアップを出すキー。`flick.long_press_ms` 押し続けると、キーの上に候補キーを並べる。
/// 指を滑らせて選び、離すと実行する（text / action / shortcut / toggle / layout）。
/// 長押しになる前に離したときは通常のタップ。ポップアップが出たあと、指がキーの下端より下へキーの高さの 0.3 倍以上、
/// またはポップアップの左右の外側へ項目 1 つ分を超えて離れた状態で離すと取り消し
/// （そのときポップアップは半透明になり「取り消し」と表示する）
private struct LongPressKeyView: View {
    let popup: [LayoutKeyDef]
    let face: KeyFaceInput
    let height: CGFloat
    let originX: CGFloat
    let rowWidth: CGFloat
    let onPress: (Bool) -> Void
    let activateKey: (TouchPoint?) -> Void
    let activateItem: (LayoutKeyDef) -> Void
    /// グライド入力（なぞり）と判定されているか（ポップアップを出さない・畳むのに見る）と、
    /// 離したときに直近のストロークがなぞりだったか（true なら入力しない。呼ぶと印が降りる）
    var isGlideStroke: () -> Bool = { false }
    var takeGlideRelease: () -> Bool = { false }

    /// 指が触れている間 true。ジェスチャが `onEnded` なしで取り消された（システムのジェスチャに奪われた等）とき、
    /// 自動で false に戻るので、それを検出して状態をリセットする
    @GestureState private var touching = false
    @State private var isDown = false
    @State private var popupShown = false
    @State private var selected: Int?
    @State private var lastLocation = CGPoint.zero
    @State private var timer: Task<Void, Never>?
    @StateObject private var hold = ReleaseHold()

    var body: some View {
        GeometryReader { geo in
            KeyFaceHost(
                input: face,
                local: LookStateLogic.localStates(pressed: isDown, released: hold.active, longPress: popupShown, flicking: false)
            )
                .overlay(alignment: .topLeading) {
                    if popupShown {
                        popupView(keyWidth: geo.size.width)
                    }
                }
                .gesture(
                    DragGesture(minimumDistance: 0)
                        .updating($touching) { _, state, _ in state = true }
                        .onChanged { value in changed(value, keyWidth: geo.size.width) }
                        .onEnded { value in ended(value, keySize: geo.size) }
                )
        }
        .onChange(of: touching) { nowTouching in
            guard !nowTouching else { return }
            // 正常に終わった場合は `onEnded` が状態を戻す。そちらが先に処理されるよう 1 周遅らせ、
            // それでもまだ押下中の状態が残っていれば、取り消されたとみなしてリセットする
            DispatchQueue.main.async { if isDown { reset() } }
        }
        .onDisappear {
            reset()
            hold.cancel()
        }
    }

    // MARK: ジェスチャ

    private func changed(_ value: DragGesture.Value, keyWidth: CGFloat) {
        lastLocation = value.location
        if !isDown {
            isDown = true
            hold.cancel()
            onPress(true)
            startTimer(keyWidth: keyWidth)
        }
        if isGlideStroke() {
            // なぞり入力と判定された: 長押しのポップアップは出さない（出ていれば畳む）
            timer?.cancel()
            timer = nil
            popupShown = false
            selected = nil
        } else if popupShown {
            selected = index(at: value.location, keyWidth: keyWidth)
        } else if abs(value.translation.width) >= 20 || abs(value.translation.height) >= 20 {
            // 長押しになる前に大きく動いた: ポップアップは出さない
            timer?.cancel()
            timer = nil
        }
    }

    private func startTimer(keyWidth: CGFloat) {
        timer?.cancel()
        let delay = UInt64(NagiKeyMetrics.current.flickLongPressMs) * 1_000_000
        timer = Task { @MainActor in
            try? await Task.sleep(nanoseconds: delay)
            guard !Task.isCancelled, isDown, !isGlideStroke() else { return }
            popupShown = true
            selected = index(at: lastLocation, keyWidth: keyWidth)
            NagiKeyFeedback.keyDown()
        }
    }

    private func ended(_ value: DragGesture.Value, keySize: CGSize) {
        let glided = takeGlideRelease()
        let wasPopup = popupShown && !glided
        let chosen = selected
        reset()
        // 正常な終了（取り消しでない）。入力が実行されたかは問わない
        if face.uses(.released) { hold.begin(ms: face.releasedHoldMs) }
        if wasPopup {
            if let chosen = chosen, popup.indices.contains(chosen) {
                NagiKeyFeedback.keyDown()
                activateItem(popup[chosen])
            }
        } else if !glided && abs(value.translation.width) < tapSlopPoints && abs(value.translation.height) < tapSlopPoints {
            NagiKeyFeedback.keyDown()
            activateKey(touchPoint(value.startLocation, in: keySize))
        }
    }

    private func reset() {
        timer?.cancel()
        timer = nil
        if isDown { onPress(false) }
        isDown = false
        popupShown = false
        selected = nil
    }

    // MARK: ポップアップ

    private func itemWidth(keyWidth: CGFloat) -> CGFloat {
        min(max(keyWidth, 34), rowWidth / CGFloat(max(popup.count, 1)))
    }

    /// ポップアップの左端（キー内の座標）。行からはみ出さないよう寄せる
    private func popupLeft(keyWidth: CGFloat) -> CGFloat {
        let total = itemWidth(keyWidth: keyWidth) * CGFloat(popup.count)
        var left = keyWidth / 2 - total / 2
        if originX + left < 0 { left = -originX }
        if originX + left + total > rowWidth { left = rowWidth - total - originX }
        return left
    }

    /// 指の位置から選択中の項目を決める。キーの下端より下へキーの高さの 0.3 倍以上、またはポップアップの左右の外側へ
    /// 項目 1 つ分を超えて離れていれば nil（取り消し。`LongPressCancel`）。左右に少し外れたときは端の項目
    private func index(at location: CGPoint, keyWidth: CGFloat) -> Int? {
        let width = itemWidth(keyWidth: keyWidth)
        guard width > 0 else { return nil }
        let left = popupLeft(keyWidth: keyWidth)
        if LongPressCancel.isCancelled(
            x: Double(location.x), y: Double(location.y), keyHeight: Double(height),
            popupLeft: Double(left), popupWidth: Double(width * CGFloat(popup.count)), itemWidth: Double(width)
        ) { return nil }
        let raw = Int(((location.x - left) / width).rounded(.down))
        return min(max(raw, 0), popup.count - 1)
    }

    /// ポップアップが出ていて、指が取り消しの位置にある
    private var cancelled: Bool { popupShown && selected == nil }

    private func popupView(keyWidth: CGFloat) -> some View {
        let width = itemWidth(keyWidth: keyWidth)
        return HStack(spacing: 0) {
            ForEach(Array(popup.enumerated()), id: \.offset) { offset, item in
                let isSelected = (selected == offset) && !cancelled
                Group {
                    if let icon = item.icon, KeyIconView.isAvailable(icon) {
                        KeyIconView(raw: icon, size: 18)
                    } else {
                        Text(item.label ?? item.text ?? "").font(.system(size: 20)).lineLimit(1).minimumScaleFactor(0.6)
                    }
                }
                .foregroundColor(isSelected ? themeAccentForeground : Color(UIColor.label))
                .frame(width: width, height: height)
                .background(
                    RoundedRectangle(cornerRadius: keyCorner)
                        .fill(isSelected ? themeAccent : Color(UIColor.secondarySystemBackground))
                )
            }
        }
        .background(RoundedRectangle(cornerRadius: keyCorner).fill(Color(UIColor.secondarySystemBackground)))
        .overlay(RoundedRectangle(cornerRadius: keyCorner).stroke(Color(UIColor.separator), lineWidth: 0.5))
        .fixedSize()
        .opacity(cancelled ? 0.4 : 1)
        .overlay(alignment: .top) {
            if cancelled {
                Text("取り消し")
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundColor(.white)
                    .padding(.horizontal, 6)
                    .padding(.vertical, 2)
                    .background(Capsule().fill(Color.red))
                    .offset(y: -8)
                    .fixedSize()
            }
        }
        .offset(x: popupLeft(keyWidth: keyWidth), y: -(height + 6))
        .allowsHitTesting(false)
    }
}

/// ⌫ のキー: 押した瞬間に 1 文字消し、押し続けると連打（時間とともに加速）、離すと止まる。
/// 1 回ごとに `action`（入力中ならコアの backspace、そうでなければホストの 1 文字削除）を呼ぶ
private struct RepeatKeyView: View {
    let face: KeyFaceInput
    let action: () -> Void
    /// 左スワイプで単語を削除する（設定 `touch.backspace_swipe`。nil なら無効）
    var swipeWord: (() -> Void)?

    @GestureState private var isPressed = false
    @State private var isDown = false
    /// 左スワイプの単語削除を済ませたか（離すまで連打・再実行をしない）
    @State private var swiped = false
    @State private var repeatTask: Task<Void, Never>?
    /// 連打が始まった（`longPress` の状態。この状態を使うスタイルがあるときだけ立てる）
    @State private var isLongPress = false
    @StateObject private var hold = ReleaseHold()

    /// 連打を始めるまでの待ち（ナノ秒。設定 `touch.key_repeat_delay_ms`）
    private var initialDelay: UInt64 { UInt64(NagiKeyMetrics.current.keyRepeatDelayMs) * 1_000_000 }
    /// 最初の間隔（設定 `touch.key_repeat_ms`）と、加速の下限（最初の間隔の約 3 割、25ms 以上）
    private var startInterval: UInt64 { UInt64(NagiKeyMetrics.current.keyRepeatMs) * 1_000_000 }
    private var minInterval: UInt64 { max(25_000_000, startInterval * 32 / 100) }
    /// 暴走防止（離したイベントが届かなかった場合に、無限に消し続けない）
    private let maxRepeats = 150
    /// 単語削除とみなす左への移動量（pt）
    private static let swipeDistance: CGFloat = 40

    var body: some View {
        KeyFaceHost(
            input: face,
            local: LookStateLogic.localStates(pressed: isPressed, released: hold.active, longPress: isLongPress, flicking: false)
        )
            .gesture(
                DragGesture(minimumDistance: 0)
                    .onChanged { value in
                        if !isDown {
                            isDown = true
                            hold.cancel()
                            NagiKeyFeedback.keyDown()
                            action()
                            startRepeat()
                            return
                        }
                        // 押した瞬間の 1 文字削除と連打はそのまま。左へ大きく動かしたら連打を止めて単語を消す
                        // （`stopRepeat` は押下状態を戻すので使わず、連打のタスクだけ止める）
                        if let swipeWord = swipeWord, !swiped,
                           value.translation.width < -Self.swipeDistance,
                           abs(value.translation.height) < abs(value.translation.width) {
                            swiped = true
                            repeatTask?.cancel()
                            repeatTask = nil
                            NagiKeyFeedback.keyDown()
                            swipeWord()
                        }
                    }
                    .updating($isPressed) { _, state, _ in state = true }
                    .onEnded { _ in
                        stopRepeat()
                        if face.uses(.released) { hold.begin(ms: face.releasedHoldMs) }
                    }
            )
            // ジェスチャが `onEnded` なしで取り消されても `isPressed` は false に戻るので、そこで連打を止める
            .onChange(of: isPressed) { pressed in
                if !pressed { stopRepeat() }
            }
            .onDisappear {
                stopRepeat()
                hold.cancel()
            }
    }

    private func startRepeat() {
        repeatTask?.cancel()
        let step = action
        let delay = initialDelay
        let first = startInterval
        let floor = minInterval
        let limit = maxRepeats
        let tracksLongPress = face.uses(.longPress)
        repeatTask = Task { @MainActor in
            try? await Task.sleep(nanoseconds: delay)
            // 連打が始まる瞬間に `longPress` に入る
            if tracksLongPress && !Task.isCancelled { isLongPress = true }
            var interval = first
            var count = 0
            while !Task.isCancelled && count < limit {
                step()
                count += 1
                if count % 4 == 0 && interval > floor {
                    interval = max(floor, interval * 85 / 100)
                }
                try? await Task.sleep(nanoseconds: interval)
            }
        }
    }

    private func stopRepeat() {
        repeatTask?.cancel()
        repeatTask = nil
        isDown = false
        swiped = false
        if isLongPress { isLongPress = false }
    }
}

/// スペースキー: タップはスペース（または変換）。押したまま左右に `step` 以上動かすとカーソル移動モードに入り、
/// ドラッグ距離に比例してカーソルを動かす。このモードで離したときはスペースを入力しない
private struct SpaceKeyView: View {
    let face: KeyFaceInput
    let step: Double
    /// 開始点から離れるほど速く動かす（`touch.space_swipe_accel`）と、その強さ
    let accel: Bool
    let accelStrength: Double
    let tap: () -> Void
    /// カーソルを動かす文字数（右が正）
    let move: (Int) -> Void
    /// カーソル移動モードの開始（true）/ 終了（false）。`spaceDrag` の状態
    let onSpaceDrag: (Bool) -> Void

    @GestureState private var isPressed = false
    @State private var tracker: SpaceSwipeTracker?
    @StateObject private var hold = ReleaseHold()

    var body: some View {
        KeyFaceHost(
            input: face,
            local: LookStateLogic.localStates(pressed: isPressed, released: hold.active, longPress: false, flicking: false)
        )
            .gesture(
                DragGesture(minimumDistance: 0)
                    .updating($isPressed) { _, state, _ in state = true }
                    .onChanged { value in
                        var current = tracker ?? SpaceSwipeTracker(step: step, accel: accel, strength: accelStrength)
                        let wasActive = current.isActive
                        let delta = current.update(translationWidth: Double(value.translation.width))
                        tracker = current
                        if current.isActive && !wasActive {
                            NagiKeyFeedback.keyDown()
                            onSpaceDrag(true)
                        }
                        if delta != 0 { move(delta) }
                    }
                    .onEnded { value in
                        let active = tracker?.isActive ?? false
                        tracker = nil
                        onSpaceDrag(false)
                        if face.uses(.released) { hold.begin(ms: face.releasedHoldMs) }
                        // カーソル移動モードに入っていたらスペースは入れない。動いていない（単純タップ）ときだけスペース
                        if !active && abs(value.translation.width) < 20 && abs(value.translation.height) < 20 {
                            NagiKeyFeedback.keyDown()
                            tap()
                        }
                    }
            )
            // `onEnded` なしで取り消された場合は、カーソル移動の状態を捨てる
            .onChange(of: isPressed) { pressed in
                if pressed {
                    hold.cancel()
                } else {
                    DispatchQueue.main.async {
                        tracker = nil
                        onSpaceDrag(false)
                    }
                }
            }
            .onDisappear {
                tracker = nil
                onSpaceDrag(false)
                hold.cancel()
            }
    }
}

/// フリックキーの 5 つの文字（中央・左・上・右・下）。ポップアップの表示用
private struct FlickChars {
    var center: String?
    var left: String?
    var up: String?
    var right: String?
    var down: String?

    var hasAny: Bool {
        center != nil || left != nil || up != nil || right != nil || down != nil
    }

    /// レイアウトが文字を直接指定していればそれを、`kana` だけなら表示用の表（`KanaKeyTable`）を使う
    init(key: LayoutKeyDef) {
        if key.center != nil || key.left != nil || key.up != nil || key.right != nil || key.down != nil {
            center = key.center?.text
            left = key.left?.text
            up = key.up?.text
            right = key.right?.text
            down = key.down?.text
        } else if let kana = key.kana, let entry = KanaKeyTable.entry(forName: kana), entry.chars.count == 5 {
            center = entry.chars[0]
            left = entry.chars[1]
            up = entry.chars[2]
            right = entry.chars[3]
            down = entry.chars[4]
        }
    }
}

/// フリックできるキー。タップは `.tap`、一定以上動かして離すと動かした向きのフリック。
/// 押している間は、上下左右の文字をポップアップで案内する。
/// キーの幅・高さの 2 倍を超えて動かすと取り消し（離しても入力しない。`FlickCancel`）。
/// 取り消しは表示を出さずに静かに行い、その範囲にいる間はポップアップのどのセルも選択色にしない
/// フリックキーの上下左右に置く、フリック先の文字（小さく薄い色）。中央の文字はキーの表示（`StyledKeyFace`）が描く
private struct FlickHints: View {
    let chars: FlickChars

    var body: some View {
        ZStack {
            hint(chars.left).frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
            hint(chars.up).frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
            hint(chars.right).frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .trailing)
            hint(chars.down).frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottom)
        }
        .padding(.horizontal, 5)
        .padding(.vertical, 2)
    }

    @ViewBuilder
    private func hint(_ text: String?) -> some View {
        if let text = text, !text.isEmpty {
            Text(verbatim: text)
                .font(.system(size: 9))
                .foregroundColor(Color(UIColor.secondaryLabel))
                .lineLimit(1)
                .fixedSize()
        }
    }
}

private struct FlickKeyView: View {
    let key: LayoutKeyDef
    let face: KeyFaceInput
    let chars: FlickChars
    let onPress: (Bool) -> Void
    /// 操作と、方向のあるフリックならその角度・距離（曖昧入力の手がかり）
    let onGesture: (KeyGesture, FlickDetail?) -> Void
    /// グライド入力（なぞり）と判定されているか（方向のポップアップを出さない）と、
    /// 離したときに直近のストロークがなぞりだったか（true ならフリック入力を取り消す。呼ぶと印が降りる）
    var isGlideStroke: () -> Bool = { false }
    var takeGlideRelease: () -> Bool = { false }

    /// 押している間の移動量（押していなければ nil）
    @GestureState private var drag: CGSize? = nil
    @State private var reported = false
    @StateObject private var hold = ReleaseHold()
    @Environment(\.nagiKeyboardSize) private var rootSize
    @Environment(\.nagiHitOutset) private var hitOutset

    var body: some View {
        GeometryReader { keyGeo in
            keyBody(keySize: keyGeo.size, keyFrame: keyGeo.frame(in: .named(NagiKeyboardSpace.name)))
        }
    }

    /// 案内を view の枠内に収める移動量（最下段の下方向のセルなど、枠の外へ出るものを内側へ寄せる）
    private func popupShift(keySize: CGSize, keyFrame: CGRect) -> CGSize {
        let bounds = CGRect(x: -keyFrame.minX, y: -keyFrame.minY, width: rootSize.width, height: rootSize.height)
        return PopupClamp.flickShift(
            keySize: keySize, spacing: FlickPopup.cellSpacing,
            left: chars.left != nil, up: chars.up != nil, right: chars.right != nil, down: chars.down != nil,
            bounds: bounds
        )
    }

    private func keyBody(keySize: CGSize, keyFrame: CGRect) -> some View {
        let shift = popupShift(keySize: keySize, keyFrame: keyFrame)
        return KeyFaceHost(
            input: face,
            local: LookStateLogic.localStates(
                pressed: drag != nil, released: hold.active, longPress: false,
                flicking: drag.map { FlickState.isFlicking(
                    dx: Double($0.width), dy: Double($0.height), threshold: NagiKeyMetrics.current.flickThresholdPoints,
                    keyWidth: Double(keySize.width), keyHeight: Double(keySize.height),
                    popupShiftX: Double(shift.width), popupShiftY: Double(shift.height)
                ) } ?? false
            )
        )
        // フリック先の文字（設定 `flick.hints`）。当たり判定を広げた分は見た目から差し引く（`StyledKeyFace` と同じ）
        .overlay(
            Group {
                if NagiKeyMetrics.current.flickHints {
                    FlickHints(chars: chars).padding(hitOutset)
                }
            }
            .allowsHitTesting(false)
        )
        .overlay(
            GeometryReader { geo in
                if let drag = drag {
                    // 取り消しの範囲では選択なし（nil）にする
                    let selected: KeyGesture? = Self.isCancelled(drag, keySize: keySize, popupShift: shift) ? nil : Self.gesture(for: drag)
                    ZStack {
                        if chars.hasAny, NagiKeyMetrics.current.flickPopup, !isGlideStroke() {
                            FlickPopup(
                                chars: chars, selected: selected, size: geo.size,
                                shift: shift
                            )
                        }
                    }
                    .frame(width: geo.size.width, height: geo.size.height)
                }
            }
            .allowsHitTesting(false)
        )
        .gesture(
            DragGesture(minimumDistance: 0)
                .onChanged { _ in
                    if !reported {
                        reported = true
                        hold.cancel()
                        onPress(true)
                    }
                }
                .updating($drag) { value, state, _ in state = value.translation }
                .onEnded { value in
                    reported = false
                    onPress(false)
                    if face.uses(.released) { hold.begin(ms: face.releasedHoldMs) }
                    // なぞり入力だったときは、離したキーのフリック入力（上フリックの数字など）を入れない（印は必ず降ろす）
                    if takeGlideRelease() { return }
                    // 取り消しの範囲で離したときは、入力もフィードバックもしない
                    if Self.isCancelled(value.translation, keySize: keySize, popupShift: shift) {
                        // 入力内容は残さない。移動量（pt）だけ記録する
                        DiagLog.log("flick-cancel dx=\(Int(value.translation.width)) dy=\(Int(value.translation.height)) key=\(Int(keySize.width))x\(Int(keySize.height)) shift=\(Int(shift.width)),\(Int(shift.height))")
                        return
                    }
                    NagiKeyFeedback.keyDown()
                    let gesture = Self.gesture(for: value.translation)
                    var detail: FlickDetail?
                    if gesture != .tap,
                       let flick = TouchGeometry.flick(
                           dx: Double(value.translation.width), dy: Double(value.translation.height),
                           keyWidth: Double(keySize.width)
                       ) {
                        detail = FlickDetail(angle_deg: flick.angleDeg, distance: flick.distance)
                    }
                    onGesture(gesture, detail)
                }
        )
        // `onEnded` なしで取り消された場合（`drag` が nil に戻る）は、押下中の報告を取り消す。
        // 正常に終わった場合は `onEnded` が先に `reported` を戻すので、1 周遅らせて判定する
        .onChange(of: drag != nil) { nowDown in
            guard !nowDown else { return }
            DispatchQueue.main.async {
                if reported {
                    reported = false
                    onPress(false)
                    DiagLog.log("flick-aborted")
                }
            }
        }
        .onDisappear {
            hold.cancel()
            if reported {
                reported = false
                onPress(false)
            }
        }
    }

    /// 移動量が取り消しの範囲か（キーの幅・高さの `FlickCancel.factor` 倍を超えた）
    static func isCancelled(_ translation: CGSize, keySize: CGSize, popupShift: CGSize = .zero) -> Bool {
        FlickCancel.isCancelled(
            dx: Double(translation.width), dy: Double(translation.height),
            keyWidth: Double(keySize.width), keyHeight: Double(keySize.height),
            popupShiftX: Double(popupShift.width), popupShiftY: Double(popupShift.height)
        )
    }

    /// 移動量から操作を決める（小さな移動はタップ）
    static func gesture(for translation: CGSize) -> KeyGesture {
        let threshold = CGFloat(NagiKeyMetrics.current.flickThresholdPoints)
        if abs(translation.width) < threshold && abs(translation.height) < threshold {
            return .tap
        }
        if abs(translation.width) > abs(translation.height) {
            return translation.width < 0 ? .flickLeft : .flickRight
        }
        return translation.height < 0 ? .flickUp : .flickDown
    }
}

/// フリックの押下ポップアップ: 押したキーの位置に中央の文字、上下左右に各方向の文字を出す
private struct FlickPopup: View {
    let chars: FlickChars
    /// 選択色にするセル。nil はどれも選ばない（フリックの取り消しの範囲）
    let selected: KeyGesture?
    let size: CGSize
    /// view の枠内に収めるための移動量（`PopupClamp.flickShift`）
    var shift = CGSize.zero
    /// セルとセルのあいだ（pt）
    static let cellSpacing: CGFloat = 2

    var body: some View {
        ZStack {
            cell(chars.center, .tap, 0, 0)
            cell(chars.left, .flickLeft, -1, 0)
            cell(chars.up, .flickUp, 0, -1)
            cell(chars.right, .flickRight, 1, 0)
            cell(chars.down, .flickDown, 0, 1)
        }
        .frame(width: size.width, height: size.height)
    }

    @ViewBuilder
    private func cell(_ text: String?, _ gesture: KeyGesture, _ dx: CGFloat, _ dy: CGFloat) -> some View {
        if let text = text {
            let isSelected = (selected == gesture)
            Text(text)
                .font(.system(size: 22))
                .foregroundColor(isSelected ? themeAccentForeground : Color(UIColor.label))
                .frame(width: size.width, height: size.height)
                .background(
                    RoundedRectangle(cornerRadius: keyCorner)
                        .fill(isSelected ? themeAccent : Color(UIColor.secondarySystemBackground))
                )
                .overlay(RoundedRectangle(cornerRadius: keyCorner).stroke(Color(UIColor.separator), lineWidth: 0.5))
                .position(
                    x: size.width / 2 + dx * (size.width + Self.cellSpacing) + shift.width,
                    y: size.height / 2 + dy * (size.height + Self.cellSpacing) + shift.height
                )
        }
    }
}

/// 絵文字の一覧（静的。スクロールできる）
private struct EmojiGrid: View {
    @ObservedObject var model: KeyboardModel
    let height: CGFloat

    var body: some View {
        ScrollView(.vertical, showsIndicators: true) {
            LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 2), count: 8), spacing: 2) {
                ForEach(Array(EmojiData.all.enumerated()), id: \.offset) { _, emoji in
                    Button(action: { model.inputText(emoji, shift: nil) }) {
                        Text(emoji)
                            .font(.system(size: 26))
                            .frame(maxWidth: .infinity, minHeight: 40)
                    }
                    .buttonStyle(.plain)
                }
            }
        }
        .frame(height: height)
    }
}

/// 候補バー: 変換中の文字列と候補。メッセージがあれば代わりに出す
private struct CandidateBar: View {
    @ObservedObject var model: KeyboardModel
    var onShowProbes: () -> Void

    var body: some View {
        HStack(spacing: 8) {
            if let message = model.message {
                Text(message)
                    .font(.system(size: 12))
                    .foregroundColor(.red)
                    .lineLimit(2)
                Spacer(minLength: 0)
            } else if let stylePending = model.stylePendingMessage {
                StyleBanner(
                    message: stylePending,
                    isError: false,
                    dismissLabel: "スタイル変換をキャンセル",
                    dismissIdentifier: "candidate.cancelStyle"
                ) { model.cancelStyle() }
            } else if let styleError = model.styleErrorMessage {
                StyleBanner(
                    message: styleError,
                    isError: true,
                    dismissLabel: "エラー表示を閉じる",
                    dismissIdentifier: "candidate.dismissStyleError"
                ) { model.dismissStyleError() }
            } else if ToolbarLogic.shouldShow(
                hasPreedit: model.hasPreedit, candidatesEmpty: model.candidates.isEmpty, hasMessage: false
            ) {
                // 入力中でなく候補も無いときは、候補バーの場所にツールバー（レイアウトの `toolbar`、無ければ設定
                // `toolbar.items`）を出す。候補が来たら候補バーに切り替わる（バーの高さは変わらない）。
                // 確定後の見直し（`retro_review`）や再変換対象があれば、そのチップもここに出す
                if let retro = model.retroReviewSurface {
                    RetroReviewChip(
                        surface: retro,
                        onAccept: { model.acceptRetroReview() },
                        onDismiss: { model.dismissRetroReview() }
                    )
                    if model.reconvertTarget != nil {
                        ReconvertChip { model.performReconvert() }
                    }
                    Spacer(minLength: 0)
                } else {
                    if model.reconvertTarget != nil {
                        ReconvertChip { model.performReconvert() }
                    }
                    if model.registerWordCandidate != nil {
                        WordRegisterChip { model.openWordRegister() }
                    }
                    ToolbarRow(model: model)
                }
                InputModeMenu(model: model)
                if let warning = model.warning {
                    Text(warning)
                        .font(.system(size: 11))
                        .foregroundColor(.orange)
                        .lineLimit(2)
                }
            } else {
                if model.isConverting && model.preeditParts.count > 1 {
                    // 変換中で文節が複数あれば、注目文節を太字・アクセント色で区別する
                    // （iOS の marked text には属性を付けられないため、ここが注目文節の主な表示）
                    SegmentChips(model: model)
                }
                if model.showingStylePicker {
                    StylePickerRow(model: model)
                } else {
                // 入力中の読みの文字列は出さない（ホストの下線つきの文字で見える）。候補だけを一列に並べる
                // 入力中の候補は読みの接頭辞の分まで 100 件を超えることがある（H-58）ので、遅延して並べる。
                // 候補が入れ替わったら先頭へ戻す（id を変えて作り直す）。
                // 曖昧入力の補正候補のうち最有力（コアの並びで最初のもの）は、一覧から外して右端に固定する
                let pinned = pinnedFuzzyIndex(hints: model.candidates.map { $0.hint },
                                              nextWord: model.isNextWordCandidates).map { model.candidates[$0] }
                ScrollView(.horizontal, showsIndicators: false) {
                    LazyHStack(spacing: 6) {
                        ForEach(model.candidates.filter { $0.id != pinned?.id }) { item in
                            CandidateButton(item: item,
                                            selected: item.id == model.selectedCandidate && !model.isNextWordCandidates,
                                            nextWord: model.isNextWordCandidates) {
                                model.selectCandidate(item.id)
                            }
                            // UI テスト用の識別子（`candidate.<候補の並びの index>`。固定した候補を含む全体の中の位置）
                            .accessibilityIdentifier("candidate.\(model.candidates.firstIndex(where: { $0.id == item.id }) ?? item.id)")
                        }
                    }
                }
                .id(candidateBarIdentity(model.candidates.map { $0.surface }))
                // 固定した候補の手前で一覧を背景へ溶かす（背景はシステムの色・レイアウトの画像のどちらもありうるので、
                // 色を塗らずに一覧の右端を透明にする）
                .mask {
                    HStack(spacing: 0) {
                        Rectangle()
                        if pinned != nil {
                            LinearGradient(colors: [.black, .clear], startPoint: .leading, endPoint: .trailing)
                                .frame(width: 24)
                        }
                    }
                }
                if let pinned = pinned {
                    PinnedFuzzyButton(item: pinned,
                                      selected: pinned.id == model.selectedCandidate) {
                        model.selectCandidate(pinned.id)
                    }
                    .accessibilityIdentifier("candidate.\(model.candidates.firstIndex(where: { $0.id == pinned.id }) ?? pinned.id)")
                }
                if let retro = model.retroReviewSurface {
                    RetroReviewChip(
                        surface: retro,
                        onAccept: { model.acceptRetroReview() },
                        onDismiss: { model.dismissRetroReview() }
                    )
                }
                }
                // スタイル変換（✨）: 入力中でスタイルモデルがあるときだけ。押すとプリセットの列に切り替わる
                if model.hasPreedit && model.styleModelAvailable {
                    BarIconButton(
                        systemName: model.showingStylePicker ? "xmark" : "sparkles",
                        label: model.showingStylePicker ? "スタイル変換を閉じる" : "スタイル変換",
                        identifier: "candidate.styleToggle"
                    ) { model.showingStylePicker.toggle() }
                }
                // 次語予測は展開パネルを使わない（候補数が少なく、選ぶとそのまま挿入される）。
                // 押せる範囲は矢印だけでなく、候補バーの高さいっぱい
                // 英字入力の予測候補（H-146）も、件数が少ないので展開パネルを使わない
                if !model.showingStylePicker && !model.candidates.isEmpty && !model.isNextWordCandidates && !model.isEnglishSuggestions {
                    ExpandToggle(expanded: model.isExpanded) { model.isExpanded.toggle() }
                }
                // 確定直後の次語候補は、右端の × で破棄できる
                if model.isNextWordCandidates && !model.candidates.isEmpty {
                    BarIconButton(
                        systemName: "xmark", label: "次語候補を閉じる", identifier: "candidate.dismissNextWord"
                    ) { model.dismissNextWordCandidates() }
                }
            }
            // 検証用の画面は DEBUG / TestFlight のビルドで、開発者モード（設定 `developer.mode`）がオンのときだけ
            // （App Store 版では出さない）
            if DiagLog.isTestBuild && model.ios.developerMode {
                Button("検証", action: onShowProbes)
                    .font(.system(size: 11))
                    .foregroundColor(.secondary)
            }
        }
        .padding(.horizontal, 8)
        .frame(height: 44)
        // 塗らない: システムのキーボードの背景（またはレイアウトの `background`）がそのまま見えて、
        // 候補バー・キー・フッターが一体に見える
    }
}

/// ツールバー（高さ 44pt 固定の 1 行）。キーはレイアウトの `toolbar.keys`、無ければ設定 `toolbar.items` から作ったキー列。
/// 描画は rows のキーと同じ `KeyFaceHost`（見た目の解決は行番号 -1）。幅は `width` の比で按分し、タップだけ使う。
/// 貼り付けは、クリップボードに文字があるときだけ出す
/// （表示の判定は `hasStrings` のみで、中身はタップしたときに初めて読む。フルアクセスが無い・許可されなければ隠れる）
private struct ToolbarRow: View {
    @ObservedObject var model: KeyboardModel

    var body: some View {
        let keys = ToolbarKeys.visibleKeys(
            layoutToolbar: model.layoutDef.toolbar, items: model.ios.toolbarItems, clipboardHasText: model.clipboardHasText
        )
        let spacing = CGFloat(model.metrics.keySpacing)
        GeometryReader { geo in
            HStack(spacing: spacing) {
                ForEach(Array(keys.enumerated()), id: \.offset) { _, key in
                    cell(key)
                        .frame(width: cellWidth(key, in: keys, total: geo.size.width, spacing: spacing), height: geo.size.height)
                }
            }
        }
        .frame(height: 44)
    }

    @ViewBuilder
    private func cell(_ key: LayoutKeyDef) -> some View {
        if key.kind == .spacer {
            Color.clear
        } else {
            TapKeyView(
                face: KeyFaceInput(
                    layout: model.layoutDef, cache: model.lookCache, rowIndex: LookResolver.toolbarRow, key: key,
                    content: ToolbarKeys.faceContent(for: key), active: false,
                    global: LookStateLogic.globalStates(
                        shiftOnce: model.shiftState == .once, capsLock: model.shiftState == .caps,
                        composing: model.hasPreedit, spaceDrag: false
                    ),
                    origin: nil
                ),
                action: { _ in model.activateToolbarKey(key) }
            )
            .accessibilityLabel(ToolbarKeys.accessibilityLabel(for: key) ?? "")
            // UI テスト用の識別子（`toolbar.<名前>`。設定由来のキーは id `tb-<名前>` の接頭辞を外す）
            .accessibilityIdentifier("toolbar.\(key.id.hasPrefix("tb-") ? String(key.id.dropFirst(3)) : key.id)")
        }
    }

    private func cellWidth(_ key: LayoutKeyDef, in keys: [LayoutKeyDef], total: CGFloat, spacing: CGFloat) -> CGFloat {
        let weights = keys.reduce(0.0) { $0 + $1.width }
        guard weights > 0 else { return 0 }
        let available = total - spacing * CGFloat(max(keys.count - 1, 0))
        return max(0, available * CGFloat(key.width / weights))
    }
}

/// 候補の展開ボタン（幅 36pt × 候補バーの高さいっぱい）。SwiftUI の `Button` は離したときの判定が厳しく
/// （少し指がずれると取り消される）、キーと同じく押した瞬間に受ける `DragGesture(minimumDistance: 0)` で受ける。
/// 押している間は薄い背景を出し、離した位置がボタンの外に大きく外れていなければ切り替える
private struct ExpandToggle: View {
    let expanded: Bool
    let action: () -> Void
    @GestureState private var pressed = false

    var body: some View {
        Image(systemName: expanded ? "chevron.up" : "chevron.down")
            .font(.system(size: 15))
            .foregroundColor(Color(UIColor.label))
            .frame(width: 36)
            .frame(maxHeight: .infinity)
            .background(
                RoundedRectangle(cornerRadius: 6)
                    .fill(Color(UIColor.label).opacity(pressed ? 0.12 : 0))
            )
            // 当たり判定の層（`StyledKeyFace` と同じ）。キーボード拡張ではホスティングビューの背景が透明なため、
            // 完全な透明の部分はタッチが通り抜け、`contentShape` だけでは矢印の線の上しか反応しない（H-73 追記）。
            // 見えない程度の不透明度を、ボタン全体に持たせる
            .background(Color.black.opacity(0.01))
            .contentShape(Rectangle())
            .gesture(
                DragGesture(minimumDistance: 0)
                    .updating($pressed) { _, state, _ in state = true }
                    .onEnded { value in
                        // 大きく指を動かした（スクロールなどのつもりの）ときは切り替えない
                        guard abs(value.translation.width) < 44, abs(value.translation.height) < 44 else { return }
                        NagiKeyFeedback.keyDown()
                        action()
                    }
            )
            .accessibilityElement()
            .accessibilityLabel(expanded ? "候補を閉じる" : "候補を広げる")
            .accessibilityIdentifier("candidate.expand")
            .accessibilityAddTraits(.isButton)
            .accessibilityAction { action() }
    }
}

/// 候補バー右端の小さなアイコンボタン（`ExpandToggle` と同じ幅 36pt × バーの高さいっぱい、同じ押下の受け方）
private struct BarIconButton: View {
    let systemName: String
    let label: String
    let identifier: String
    let action: () -> Void
    @GestureState private var pressed = false

    var body: some View {
        Image(systemName: systemName)
            .font(.system(size: 15))
            .foregroundColor(Color(UIColor.label))
            .frame(width: 36)
            .frame(maxHeight: .infinity)
            .background(
                RoundedRectangle(cornerRadius: 6)
                    .fill(Color(UIColor.label).opacity(pressed ? 0.12 : 0))
            )
            .background(Color.black.opacity(0.01))
            .contentShape(Rectangle())
            .gesture(
                DragGesture(minimumDistance: 0)
                    .updating($pressed) { _, state, _ in state = true }
                    .onEnded { value in
                        guard abs(value.translation.width) < 44, abs(value.translation.height) < 44 else { return }
                        NagiKeyFeedback.keyDown()
                        action()
                    }
            )
            .accessibilityElement()
            .accessibilityLabel(label)
            .accessibilityIdentifier(identifier)
            .accessibilityAddTraits(.isButton)
            .accessibilityAction { action() }
    }
}

/// 候補バーの右端に固定する曖昧入力の補正候補（最有力の 1 件）。「💡: 青豚」の形で出す
private struct PinnedFuzzyButton: View {
    let item: CandidateItem
    let selected: Bool
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 3) {
                Image(systemName: "lightbulb")
                    .font(.system(size: 14))
                    .foregroundColor(Color(UIColor.label))
                Text(verbatim: ": \(item.surface)")
                    .font(.system(size: 17))
                    .foregroundColor(Color(UIColor.label))
                    .lineLimit(1)
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 6)
            .background(
                RoundedRectangle(cornerRadius: 6)
                    .fill(selected ? themeAccent.opacity(0.25) : Color(UIColor.systemBackground))
            )
        }
        .buttonStyle(.plain)
        .accessibilityLabel(item.hint.map { "\($0)、\(item.surface)" } ?? item.surface)
    }
}

/// 確定後の見直し（`retro_review`）の「もしかして: <修正案>」チップ＋`×`（却下）ボタン
private struct RetroReviewChip: View {
    let surface: String
    let onAccept: () -> Void
    let onDismiss: () -> Void

    var body: some View {
        HStack(spacing: 4) {
            Button(action: {
                NagiKeyFeedback.keyDown()
                onAccept()
            }) {
                HStack(spacing: 3) {
                    Image(systemName: "lightbulb")
                        .font(.system(size: 13))
                        .foregroundColor(.orange)
                    Text(verbatim: "もしかして: \(surface)")
                        .font(.system(size: 14, weight: .medium))
                        .foregroundColor(Color(UIColor.label))
                        .lineLimit(1)
                }
                .padding(.leading, 10)
                .padding(.vertical, 6)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("もしかして: \(surface)")
            .accessibilityIdentifier("candidate.retroReviewAccept")

            Button(action: {
                NagiKeyFeedback.keyDown()
                onDismiss()
            }) {
                Image(systemName: "xmark")
                    .font(.system(size: 12, weight: .semibold))
                    .foregroundColor(Color(UIColor.secondaryLabel))
                    .padding(.horizontal, 8)
                    .padding(.vertical, 6)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("見直し候補を閉じる")
            .accessibilityIdentifier("candidate.retroReviewDismiss")
        }
        .background(
            RoundedRectangle(cornerRadius: 6)
                .fill(Color(UIColor.systemBackground))
        )
        .overlay(
            RoundedRectangle(cornerRadius: 6)
                .stroke(Color.orange.opacity(0.6), lineWidth: 1)
        )
        .fixedSize(horizontal: false, vertical: true)
        .layoutPriority(1)
    }
}

/// スタイル変換の進行中・エラーバナー（候補バー内で表示）
private struct StyleBanner: View {
    let message: String
    let isError: Bool
    let dismissLabel: String
    let dismissIdentifier: String
    let onDismiss: () -> Void

    var body: some View {
        HStack(spacing: 6) {
            Image(systemName: isError ? "exclamationmark.triangle.fill" : "sparkles")
                .font(.system(size: 13))
                .foregroundColor(isError ? .orange : themeAccent)
                .accessibilityHidden(true)
            Text(message)
                .font(.system(size: 12))
                .foregroundColor(Color(UIColor.label))
                .lineLimit(2)
                .accessibilityLabel(message)
            Spacer(minLength: 0)
            BarIconButton(
                systemName: "xmark", label: dismissLabel, identifier: dismissIdentifier
            ) { onDismiss() }
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(isError ? "スタイル変換エラー" : "スタイル変換")
    }
}

/// 選択テキストの再変換（`exp.reconvert`）アクションチップ
private struct ReconvertChip: View {
    let onTap: () -> Void

    var body: some View {
        Button(action: {
            NagiKeyFeedback.keyDown()
            onTap()
        }) {
            HStack(spacing: 4) {
                Image(systemName: "arrow.triangle.2.circlepath")
                    .font(.system(size: 13))
                Text("再変換")
                    .font(.system(size: 14, weight: .semibold))
            }
            .foregroundColor(themeAccentForeground)
            .padding(.horizontal, 10)
            .padding(.vertical, 6)
            .background(
                RoundedRectangle(cornerRadius: 6)
                    .fill(themeAccent)
            )
        }
        .buttonStyle(.plain)
        .fixedSize()
        .accessibilityLabel("再変換")
        .accessibilityIdentifier("candidate.reconvert")
    }
}

private struct CandidateButton: View {
    let item: CandidateItem
    let selected: Bool
    /// 確定直後の次語予測（背景を薄くして、入力中の候補と区別する）
    var nextWord = false
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            VStack(spacing: 0) {
                // 曖昧入力の補正候補: 「もしかして: かんじ」（選ぶと補正後の読みで確定する）
                if let hint = item.hint {
                    Text(hint)
                        .font(.system(size: 9))
                        .foregroundColor(.orange)
                        .lineLimit(1)
                } else if let glide = item.glideHint {
                    // グライド入力（なぞり入力）の候補: 「なぞり: かんじ」（認識した元の読み）
                    Text(glide)
                        .font(.system(size: 9))
                        .foregroundColor(themeAccent)
                        .lineLimit(1)
                }
                Text(item.surface)
                    .font(.system(size: 17))
                    .foregroundColor(Color(UIColor.label))
            }
            .padding(.horizontal, 10)
            .padding(.vertical, (item.hint == nil && item.glideHint == nil) ? 6 : 2)
            .background(
                RoundedRectangle(cornerRadius: 6)
                    .fill(selected ? themeAccent.opacity(0.25)
                          : Color(UIColor.systemBackground).opacity(nextWord ? 0.55 : 1))
            )
            .overlay(
                RoundedRectangle(cornerRadius: 6)
                    .stroke(Color.orange.opacity(item.hint == nil ? 0 : 0.5), lineWidth: 1)
            )
        }
        .buttonStyle(.plain)
    }
}

/// 広げた候補の一覧（キーの代わりに出す）。縦にスクロールできる
private struct ExpandedCandidates: View {
    @ObservedObject var model: KeyboardModel

    var body: some View {
        ScrollView(.vertical, showsIndicators: true) {
            LazyVGrid(
                columns: [GridItem(.adaptive(minimum: 84), spacing: CGFloat(model.metrics.keySpacing))],
                spacing: CGFloat(model.metrics.rowSpacing)
            ) {
                ForEach(model.candidates) { item in
                    Button(action: { model.selectCandidate(item.id) }) {
                        VStack(spacing: 0) {
                            if let hint = item.hint {
                                Text(hint)
                                    .font(.system(size: 9))
                                    .foregroundColor(.orange)
                                    .lineLimit(1)
                                    .minimumScaleFactor(0.7)
                            } else if let glide = item.glideHint {
                                Text(glide)
                                    .font(.system(size: 9))
                                    .foregroundColor(themeAccent)
                                    .lineLimit(1)
                                    .minimumScaleFactor(0.7)
                            }
                            Text(item.surface)
                                .font(.system(size: 17))
                                .lineLimit(1)
                                .foregroundColor(Color(UIColor.label))
                        }
                        .frame(maxWidth: .infinity, minHeight: keyHeight)
                            .background(
                                RoundedRectangle(cornerRadius: 6)
                                    .fill(item.id == model.selectedCandidate
                                          ? themeAccent.opacity(0.25)
                                          : Color(UIColor.systemBackground))
                            )
                    }
                    .buttonStyle(.plain)
                }
            }
        }
        // 現在のレイアウトのキー領域の高さに合わせる
        .frame(height: padHeight(model))
    }
}

// MARK: - 変換中の文節の操作

/// 変換中の文節の並び。タップした文節へ注目を移す。注目文節は太字・アクセント色、複数文節の選択範囲は背景を塗る
/// （iOS の marked text には属性を付けられないため、ここが注目・選択の主な表示）
private struct SegmentChips: View {
    @ObservedObject var model: KeyboardModel

    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 2) {
                ForEach(model.preeditParts) { part in
                    Text(verbatim: part.text)
                        .font(.system(size: 14, weight: part.focused ? .bold : .regular))
                        .foregroundColor(part.focused ? themeAccent : .secondary)
                        .underline()
                        .lineLimit(1)
                        .padding(.horizontal, 4)
                        .padding(.vertical, 2)
                        .background(
                            RoundedRectangle(cornerRadius: 4)
                                .fill(part.selected ? themeAccent.opacity(0.25) : Color.clear)
                        )
                        .contentShape(Rectangle())
                        .onTapGesture {
                            NagiKeyFeedback.keyDown()
                            model.moveFocus(to: part.id)
                        }
                        .accessibilityLabel(part.text)
                        .accessibilityIdentifier("segment.\(part.id)")
                        .accessibilityAddTraits(.isButton)
                        .accessibilityAddTraits(part.focused ? .isSelected : [])
                }
            }
        }
        .fixedSize(horizontal: false, vertical: true)
        .frame(maxWidth: 220)
    }
}

/// 変換中に候補バーの下へ出す、文節の操作バー（横スクロール）。高さは `NagiKeyMetrics.convertBarHeight`
private struct ConvertOperationBar: View {
    @ObservedObject var model: KeyboardModel

    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 6) {
                OperationButton("◀文節", id: "moveLeft") { model.moveFocus(.left) }
                OperationButton("文節▶", id: "moveRight") { model.moveFocus(.right) }
                OperationButton("縮", id: "shrink") { model.resizeSegment(.left) }
                OperationButton("伸", id: "grow") { model.resizeSegment(.right) }
                OperationButton("選択◀", id: "selectLeft") { model.extendSelection(.left) }
                OperationButton("選択▶", id: "selectRight") { model.extendSelection(.right) }
                OperationButton("選択変換", id: "convertSelection") { model.convertSelection() }
                OperationButton("カナ", id: "katakana") { model.toKatakana() }
                OperationButton("ひら", id: "hiragana") { model.toHiragana() }
                OperationButton("半角", id: "halfwidth") { model.toHalfwidth() }
            }
            .padding(.horizontal, 8)
        }
        .frame(height: NagiKeyMetrics.convertBarHeight)
    }
}

private struct OperationButton: View {
    let title: String
    let id: String
    let action: () -> Void

    init(_ title: String, id: String, action: @escaping () -> Void) {
        self.title = title
        self.id = id
        self.action = action
    }

    var body: some View {
        Button(action: {
            NagiKeyFeedback.keyDown()
            action()
        }) {
            Text(title)
                .font(.system(size: 13, weight: .medium))
                .foregroundColor(Color(UIColor.label))
                .padding(.horizontal, 10)
                .frame(height: 26)
                .background(RoundedRectangle(cornerRadius: 6).fill(Color(UIColor.systemBackground)))
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier("convert.\(id)")
    }
}

// MARK: - スタイル変換

/// ✨ で出すスタイルのプリセットの列（敬語 / くだけた / 簡潔 / 校正）。選ぶとスタイル変換を実行して候補の列へ戻る。
/// 実行中の表示・キャンセル・エラーは既存の `StyleBanner`（候補バーのメッセージ）がそのまま受ける
private struct StylePickerRow: View {
    @ObservedObject var model: KeyboardModel

    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 6) {
                ForEach(StylePresets.all, id: \.id) { preset in
                    Button(action: {
                        NagiKeyFeedback.keyDown()
                        model.runStyle(preset.id)
                    }) {
                        Text(preset.chipLabel)
                            .font(.system(size: 15, weight: .semibold))
                            .foregroundColor(themeAccentForeground)
                            .padding(.horizontal, 12)
                            .padding(.vertical, 6)
                            .background(RoundedRectangle(cornerRadius: 6).fill(themeAccent))
                    }
                    .buttonStyle(.plain)
                    .accessibilityIdentifier("style.\(preset.id)")
                }
            }
        }
    }
}

// MARK: - 入力モード

/// 入力モードの短縮ラベル
private func inputModeLabel(_ mode: InputMode) -> String {
    switch mode {
    case .hiragana: return "あ"
    case .katakana: return "カ"
    case .hankakuKatakana: return "ｶ"
    case .zenkakuAlnum: return "Ａ"
    case .hankakuAlnum: return "A"
    case .alphanumeric: return "英"
    }
}

private func inputModeName(_ mode: InputMode) -> String {
    switch mode {
    case .hiragana: return "ひらがな"
    case .katakana: return "全角カタカナ"
    case .hankakuKatakana: return "半角カタカナ"
    case .zenkakuAlnum: return "全角英数"
    case .hankakuAlnum: return "半角英数"
    case .alphanumeric: return "英数（直接入力）"
    }
}

/// 候補バーの右端の入力モード切替（現在のモードの短縮ラベル。タップで 6 種のメニュー）。
/// 画面のレイアウト（かな・英字・数字…）の切替とは別
private struct InputModeMenu: View {
    @ObservedObject var model: KeyboardModel
    private static let modes: [InputMode] = [.hiragana, .katakana, .hankakuKatakana, .zenkakuAlnum, .hankakuAlnum, .alphanumeric]

    var body: some View {
        Menu {
            ForEach(Self.modes, id: \.self) { mode in
                Button(action: { model.setInputMode(mode) }) {
                    if mode == model.currentInputMode {
                        Label("\(inputModeLabel(mode)) \(inputModeName(mode))", systemImage: "checkmark")
                    } else {
                        Text("\(inputModeLabel(mode)) \(inputModeName(mode))")
                    }
                }
            }
        } label: {
            Text(inputModeLabel(model.currentInputMode))
                .font(.system(size: 14, weight: .semibold))
                .foregroundColor(Color(UIColor.label))
                .frame(width: 32, height: 30)
                .background(RoundedRectangle(cornerRadius: 6).fill(Color(UIColor.systemBackground)))
        }
        .accessibilityLabel("入力モード: \(inputModeName(model.currentInputMode))")
        .accessibilityIdentifier("candidate.inputMode")
    }
}

// MARK: - 単語登録

private struct WordRegisterChip: View {
    let onTap: () -> Void

    var body: some View {
        Button(action: {
            NagiKeyFeedback.keyDown()
            onTap()
        }) {
            HStack(spacing: 4) {
                Image(systemName: "text.badge.plus")
                    .font(.system(size: 13))
                Text("単語登録")
                    .font(.system(size: 14, weight: .semibold))
            }
            .foregroundColor(Color(UIColor.label))
            .padding(.horizontal, 10)
            .padding(.vertical, 6)
            .background(RoundedRectangle(cornerRadius: 6).fill(Color(UIColor.systemBackground)))
        }
        .buttonStyle(.plain)
        .fixedSize()
        .accessibilityIdentifier("candidate.registerWord")
    }
}

/// キーボード内の単語登録ビュー（表記・読み・品詞）。拡張の中には文字入力の手段が無いので、表記は選択した文字列、
/// 読みはコアが付けた読み（かなだけの表記ならそのもの）を使う。読みが得られないときは登録できない
private struct WordRegisterView: View {
    @ObservedObject var model: KeyboardModel

    var body: some View {
        let draft = model.wordRegisterDraft
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 8) {
                Text("単語登録").font(.system(size: 15, weight: .bold))
                Spacer(minLength: 0)
                switch model.wordRegisterResult {
                case .saved:
                    Text("登録しました").font(.system(size: 13)).foregroundColor(.green)
                case .failed(let message):
                    Text(message).font(.system(size: 12)).foregroundColor(.red).lineLimit(2)
                case nil:
                    EmptyView()
                }
            }
            field("表記", draft.surface)
            field("読み", draft.reading.isEmpty ? "（読みを取得できません）" : draft.reading)
            HStack {
                Text("品詞").font(.system(size: 13)).foregroundColor(.secondary).frame(width: 36, alignment: .leading)
                Menu {
                    ForEach(NagiUserDictStore.posChoices, id: \.self) { pos in
                        Button(pos) { model.wordRegisterDraft.pos = pos }
                    }
                } label: {
                    Text(draft.pos + " ▾")
                        .font(.system(size: 15))
                        .foregroundColor(Color(UIColor.label))
                        .padding(.horizontal, 10).padding(.vertical, 5)
                        .background(RoundedRectangle(cornerRadius: 6).fill(Color(UIColor.systemBackground)))
                }
                Spacer(minLength: 0)
            }
            HStack(spacing: 10) {
                Spacer(minLength: 0)
                Button("キャンセル") { model.closeWordRegister() }
                    .buttonStyle(.bordered)
                    .accessibilityIdentifier("wordRegister.cancel")
                Button("登録") { model.submitWordRegister() }
                    .buttonStyle(.borderedProminent)
                    .disabled(draft.reading.isEmpty || model.wordRegisterResult == .saved)
                    .accessibilityIdentifier("wordRegister.submit")
            }
        }
        .padding(.horizontal, 8)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }

    private func field(_ title: String, _ value: String) -> some View {
        HStack {
            Text(title).font(.system(size: 13)).foregroundColor(.secondary).frame(width: 36, alignment: .leading)
            Text(verbatim: value)
                .font(.system(size: 16))
                .lineLimit(1)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, 10).padding(.vertical, 5)
                .background(RoundedRectangle(cornerRadius: 6).fill(Color(UIColor.systemBackground)))
        }
    }
}
