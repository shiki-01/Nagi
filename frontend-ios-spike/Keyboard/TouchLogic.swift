import Foundation
import UIKit

// スペースキーのスワイプ・⌫のスワイプの判定ロジック（UI に依存しない純粋な処理。Tests/TouchLogicTests.swift でテストする）

/// スペースキーのスワイプによるカーソル移動の量を決める。
/// 押下位置からの横方向の移動量を渡すと、前回から何文字ぶん動かすか（右が正、左が負）を返す。
/// 移動量が 1 ステップ（設定 `touch.space_swipe_step_pt`）に届くまでは何もせず（= 単純タップのまま）、
/// 届いたらカーソル移動モードに入る。モードに入ったあとは、ドラッグ距離に比例して動かし、指を戻せば戻る。
/// 加速（設定 `touch.space_swipe_accel`）がオンのときは、開始点からの距離が `accelStart` ステップを超えた分だけ
/// 速く動かす（総ステップ数は開始点からの移動量だけで決まるので、指を戻せば同じ位置に戻る）
struct SpaceSwipeTracker {
    /// 加速が効き始めるまでのステップ数（これ以下は等速で、精密に 1 文字ずつ動かせる）
    static let accelStart = 4.0
    /// 加速の強さ（設定 `touch.space_swipe_accel_strength`）の範囲。Android の `SpaceSwipeTracker` と同じ
    static let strengthRange: ClosedRange<Double> = 0.5...3.0

    let step: Double
    let accel: Bool
    let strength: Double
    /// カーソル移動モードに入ったか（入ったら、離したときにスペースを入力しない）
    private(set) var isActive = false
    private var movedSteps = 0

    init(step: Double, accel: Bool = false, strength: Double = 1.0) {
        // 0 や負の値で割らない（設定は 4pt 以上に丸められているが、念のため）
        self.step = max(step, 1)
        self.accel = accel
        // 範囲外・非数は範囲内に丸める（非数は既定の 1.0）
        let value = strength.isFinite ? strength : 1.0
        self.strength = min(max(value, Self.strengthRange.lowerBound), Self.strengthRange.upperBound)
    }

    /// 開始点からの移動量（ステップ単位の絶対値 `u`）に対する総ステップ数（小数）。
    /// `u <= T` は `u`、超えたら `T + (u-T) + k·(u-T)²/2`（`T = accelStart`、`k = 0.25 × strength`）
    static func acceleratedSteps(u: Double, strength: Double) -> Double {
        let t = accelStart
        guard u > t else { return u }
        let over = u - t
        let k = 0.25 * strength
        return t + over + k * over * over / 2
    }

    /// - Returns: 今回動かす文字数（右が正）。モードに入る前・変化なしは 0
    mutating func update(translationWidth: Double) -> Int {
        if !isActive {
            guard translationWidth.isFinite, abs(translationWidth) >= step else { return 0 }
            isActive = true
        }
        guard translationWidth.isFinite else { return 0 }
        let total: Int
        if accel {
            let steps = min(Self.acceleratedSteps(u: abs(translationWidth) / step, strength: strength), 1_000_000)
            let magnitude = Int(steps.rounded(.towardZero))
            total = translationWidth < 0 ? -magnitude : magnitude
        } else {
            total = Int((translationWidth / step).rounded(.towardZero))
        }
        let delta = total - movedSteps
        movedSteps = total
        return delta
    }
}

/// ⌫の左スワイプで消す「単語」の長さ（文字数）を決める
enum WordBoundary {
    /// 1 回で消す最大の文字数（暴走防止）
    static let maxCount = 50

    private enum Kind: Equatable {
        case space, newline, kanji, hiragana, katakana, word, other
    }

    private static func kind(of char: Character) -> Kind {
        if char == "\n" || char == "\r\n" || char == "\r" { return .newline }
        if char.isWhitespace { return .space }
        guard let value = char.unicodeScalars.first?.value else { return .other }
        switch value {
        case 0x3041...0x309F: return .hiragana
        case 0x30A0...0x30FF, 0x31F0...0x31FF, 0xFF66...0xFF9F: return .katakana
        case 0x3400...0x4DBF, 0x4E00...0x9FFF, 0xF900...0xFAFF, 0x3005: return .kanji
        default: break
        }
        if char.isLetter || char.isNumber { return .word }
        return .other
    }

    /// カーソル手前のテキストから、削除する文字数を返す（0 は何もしない）。
    /// 末尾の空白をまとめて消し、その手前の同じ種類の文字（漢字・ひらがな・カタカナ・英数字）の連なりを 1 単語として消す。
    /// 末尾が改行なら改行 1 つだけ。記号は 1 文字だけ
    static func deleteCount(before text: String) -> Int {
        let chars = Array(text)
        guard !chars.isEmpty else { return 0 }
        var index = chars.count - 1
        if kind(of: chars[index]) == .newline { return 1 }
        var count = 0
        while index >= 0, count < maxCount, kind(of: chars[index]) == .space {
            count += 1
            index -= 1
        }
        guard index >= 0, count < maxCount else { return count }
        let wordKind = kind(of: chars[index])
        guard wordKind != .newline else { return count }
        if wordKind == .other { return count + 1 }
        while index >= 0, count < maxCount, kind(of: chars[index]) == wordKind {
            count += 1
            index -= 1
        }
        return count
    }
}

/// トグルキー（ガラケー式）の押下が「直前の文字の置き換え」になるかと、次の文字の位置を決める
enum ToggleCycle {
    /// 同じキーの続けての押下で、直前の文字を次の候補に置き換えるか。
    /// cycle が 2 要素以上で、経過時間（ミリ秒）が 0 以上かつタイムアウト未満のとき true
    static func isContinuation(cycleCount: Int, elapsedMs: Double, timeoutMs: Int) -> Bool {
        cycleCount > 1 && elapsedMs.isFinite && elapsedMs >= 0 && elapsedMs < Double(timeoutMs)
    }

    /// 次の文字の位置。直前の位置が無ければ（新しい押下）先頭、あれば 1 つ進めて末尾の次は先頭に戻る
    static func nextIndex(previous: Int?, cycleCount: Int) -> Int {
        guard cycleCount > 0, let previous = previous else { return 0 }
        return (previous + 1) % cycleCount
    }

    /// `kana` 指定の無い flick キーをトグル入力で回すときの cycle。
    /// center → left → up → right → down の順に並べる（未指定の方向は除く。空文字も入れない）
    static func flickCycle(center: FlickChar?, left: FlickChar?, up: FlickChar?, right: FlickChar?, down: FlickChar?) -> [String] {
        [center, left, up, right, down].compactMap { $0?.text }.filter { !$0.isEmpty }
    }
}

/// フリックの取り消し判定
enum FlickCancel {
    /// 押した位置から、キーの幅（横）・高さ（縦）のこの倍率を超えて動かしたら取り消し
    /// （ポップアップの方向のセルの外側を越えて大きく動かした）
    static let factor = 2.0

    /// 押した位置からの移動量（dx, dy）が取り消しの範囲か。値が有限でない・キーの大きさが 0 以下なら false。
    /// - popupShiftX/Y: ポップアップが view の枠内へ寄せられた量（`PopupClamp.flickShift`）。
    ///   寄せられた向きへの移動は、その分を差し引いて判定する（表示されたセルを狙っても取り消さない）
    /// - 縦の限界は横長キー（12 キー配列）でも横と同等になるよう、キーの幅・高さの大きい方を基準にする
    static func isCancelled(
        dx: Double, dy: Double, keyWidth: Double, keyHeight: Double,
        popupShiftX: Double = 0, popupShiftY: Double = 0
    ) -> Bool {
        guard dx.isFinite, dy.isFinite, popupShiftX.isFinite, popupShiftY.isFinite,
              keyWidth.isFinite, keyHeight.isFinite, keyWidth > 0, keyHeight > 0 else { return false }
        let effectiveDx = effectiveDistance(dx, shift: popupShiftX)
        let effectiveDy = effectiveDistance(dy, shift: popupShiftY)
        return effectiveDx > keyWidth * factor || effectiveDy > max(keyWidth, keyHeight) * factor
    }

    /// シフトと同じ向きの移動はシフト分を差し引いた距離、それ以外は移動距離そのまま
    private static func effectiveDistance(_ delta: Double, shift: Double) -> Double {
        if delta * shift > 0 { return max(0, abs(delta) - abs(shift)) }
        return abs(delta)
    }
}

/// フリック中（`flicking` の状態）の判定。移動量が閾値を超え、かつ取り消しの範囲（`FlickCancel`）の外にいる間
enum FlickState {
    /// - threshold: フリックとみなす移動量（pt。設定 `flick.threshold_pt`）。縦横どちらかがこれ以上ならタップではない
    static func isFlicking(
        dx: Double, dy: Double, threshold: Double, keyWidth: Double, keyHeight: Double,
        popupShiftX: Double = 0, popupShiftY: Double = 0
    ) -> Bool {
        guard dx.isFinite, dy.isFinite else { return false }
        if abs(dx) < threshold && abs(dy) < threshold { return false }
        return !FlickCancel.isCancelled(
            dx: dx, dy: dy, keyWidth: keyWidth, keyHeight: keyHeight,
            popupShiftX: popupShiftX, popupShiftY: popupShiftY
        )
    }
}

/// 長押しポップアップの取り消し判定
enum LongPressCancel {
    /// キーの下端より下へ、キーの高さのこの倍率以上離れたら取り消し
    static let heightFactor = 0.3

    /// 指の y（キー内の座標。上端が 0、下端が keyHeight）が取り消しの位置か
    static func isCancelled(y: Double, keyHeight: Double) -> Bool {
        guard y.isFinite, keyHeight > 0 else { return false }
        return y > keyHeight + keyHeight * heightFactor
    }

    /// 指の位置（キー内の座標）が取り消しの位置か。下は `isCancelled(y:keyHeight:)` と同じ。
    /// 横は、ポップアップ（左端 `popupLeft`・幅 `popupWidth`）の外側へ項目 1 つ分（`itemWidth`）を超えて離れたら取り消し
    /// （最下段のキーでも横へずらせば取り消せる）
    static func isCancelled(x: Double, y: Double, keyHeight: Double, popupLeft: Double, popupWidth: Double, itemWidth: Double) -> Bool {
        if isCancelled(y: y, keyHeight: keyHeight) { return true }
        guard x.isFinite, popupLeft.isFinite, popupWidth.isFinite, itemWidth.isFinite else { return false }
        return x < popupLeft - itemWidth || x > popupLeft + popupWidth + itemWidth
    }
}

/// ポップアップ（フリックの案内）を、キーボードの view の範囲内に収める。
/// キーボード拡張は view の外（システムのフッター: 地球儀・マイクの帯）には描けないので、最下段のキーの下方向のセルなど、
/// 枠からはみ出すものは、案内の全体をはみ出した分だけ動かして枠内に収める（セル同士は重ならない）
enum PopupClamp {
    /// `rect` を `bounds` の中に収めるのに必要な移動量。`rect` が `bounds` より大きい方向は、上・左の端を揃える。
    /// `bounds` が空（まだ大きさを測れていない）なら動かさない
    static func shift(of rect: CGRect, in bounds: CGRect) -> CGSize {
        guard bounds.width > 0, bounds.height > 0, rect.width.isFinite, rect.height.isFinite,
              rect.minX.isFinite, rect.minY.isFinite else { return .zero }
        func axis(_ low: CGFloat, _ high: CGFloat, _ boundsLow: CGFloat, _ boundsHigh: CGFloat) -> CGFloat {
            if high - low > boundsHigh - boundsLow || low < boundsLow { return boundsLow - low }
            if high > boundsHigh { return boundsHigh - high }
            return 0
        }
        return CGSize(
            width: axis(rect.minX, rect.maxX, bounds.minX, bounds.maxX),
            height: axis(rect.minY, rect.maxY, bounds.minY, bounds.maxY)
        )
    }

    /// `rect` を `bounds` の中に収めた矩形
    static func clamped(_ rect: CGRect, in bounds: CGRect) -> CGRect {
        let moved = shift(of: rect, in: bounds)
        return rect.offsetBy(dx: moved.width, dy: moved.height)
    }

    /// フリックの案内全体の矩形（キー内の座標。キーは原点・`keySize`）。中央のセルはキーと同じ位置で、
    /// 左右上下のセルは `spacing` を挟んで隣に並ぶ。ある方向だけを数える
    static func flickClusterRect(keySize: CGSize, spacing: CGFloat, left: Bool, up: Bool, right: Bool, down: Bool) -> CGRect {
        let minX = left ? -(keySize.width + spacing) : 0
        let maxX = keySize.width + (right ? keySize.width + spacing : 0)
        let minY = up ? -(keySize.height + spacing) : 0
        let maxY = keySize.height + (down ? keySize.height + spacing : 0)
        return CGRect(x: minX, y: minY, width: maxX - minX, height: maxY - minY)
    }

    /// フリックの案内を `bounds`（キー内の座標で表したキーボードの view の範囲）に収める移動量
    static func flickShift(
        keySize: CGSize, spacing: CGFloat, left: Bool, up: Bool, right: Bool, down: Bool, bounds: CGRect
    ) -> CGSize {
        shift(
            of: flickClusterRect(keySize: keySize, spacing: spacing, left: left, up: up, right: right, down: down),
            in: bounds
        )
    }
}

/// 触覚の互換モード（システムサウンドで振動を鳴らす）の対応表
enum HapticMapping {
    /// 触覚の強さ（`keyboard.haptic`）に対応するシステムサウンド ID。`off` や未知の値は nil。
    /// 1519 = Peek（弱）、1520 = Pop（中）、1521 = 3 連（強）
    static func systemSoundID(for haptic: String) -> UInt32? {
        switch haptic {
        case "light": return 1519
        case "medium": return 1520
        case "heavy": return 1521
        default: return nil
        }
    }
}

/// 数字・記号のレイアウトの文字を、コアの入力中の文字列（Literal）に通すかの判定（設定 `input.compose_numbers`）。
/// 英字のレイアウトは対象外（従来どおり直接入力）
enum NumberCompose {
    static func isNumberOrSymbol(_ mode: LayoutMode) -> Bool {
        mode == .number || mode == .symbol
    }

    /// - setting: 設定 `input.compose_numbers`
    /// - isSecure: パスワード欄など（常に直接入力。学習・候補を避ける）
    /// - japaneseContext: かなから切り替えて来た流れか
    /// - hasPreedit: 入力中の文字列が既にあるか
    static func shouldCompose(mode: LayoutMode, setting: Bool, isSecure: Bool, japaneseContext: Bool, hasPreedit: Bool) -> Bool {
        guard setting, !isSecure, isNumberOrSymbol(mode) else { return false }
        return japaneseContext || hasPreedit
    }

    /// レイアウトを切り替えたあとの「日本語入力の流れ」。かなは true、英字・絵文字・カスタムは false、
    /// 数字・記号は、かなから来たか、数字・記号の間で切り替えた場合に前の流れを引き継ぐ
    static func nextContext(previousMode: LayoutMode, previousContext: Bool, nextMode: LayoutMode) -> Bool {
        switch nextMode {
        case .kana: return true
        case .number, .symbol:
            return previousMode == .kana || (previousContext && isNumberOrSymbol(previousMode))
        case .alpha, .emoji, .custom: return false
        }
    }
}

/// 英字のレイアウトの文字を、コアの入力中の文字列（Literal）に通すかの判定（設定 `input.keep_preedit_on_english`）。
/// 入力中の文字列があるときだけ（無いときは従来どおり直接入力）
enum EnglishCompose {
    static func shouldCompose(mode: LayoutMode, keepSetting: Bool, isSecure: Bool, hasPreedit: Bool) -> Bool {
        keepSetting && !isSecure && hasPreedit && mode == .alpha
    }
}

/// レイアウトを切り替えるとき、入力中の文字列を確定せずに保つかの判定
/// （設定 `input.keep_preedit_on_symbols` / `input.keep_preedit_on_english`）。
/// 保たないときは従来どおり確定してから切り替える
enum LayoutSwitchKeep {
    /// かな・数字・記号の間（かな同士は対象外）は `keepOnSymbols`、英字とそれらの間は `keepOnEnglish`。
    /// 数字・記号が関わる切替は、切替先で入力が続くよう `composeNumbers`（`input.compose_numbers`）がオンのときだけ
    static func shouldKeep(
        from: LayoutMode, to: LayoutMode, hasPreedit: Bool, isSecure: Bool,
        keepOnSymbols: Bool, keepOnEnglish: Bool, composeNumbers: Bool
    ) -> Bool {
        guard hasPreedit, !isSecure else { return false }
        func japanese(_ mode: LayoutMode) -> Bool { mode == .kana || NumberCompose.isNumberOrSymbol(mode) }
        let numeric = NumberCompose.isNumberOrSymbol(from) || NumberCompose.isNumberOrSymbol(to)
        if numeric && !composeNumbers { return false }
        if japanese(from) && japanese(to) { return keepOnSymbols && !(from == .kana && to == .kana) }
        if (from == .alpha && japanese(to)) || (to == .alpha && japanese(from)) { return keepOnEnglish }
        return false
    }
}

// MARK: - グライド入力（なぞり入力。docs/glide-input.md）

/// グライド入力のしきい値。ジェスチャの判定（`GlideStrokeTracker`）が使う
enum GlideGesture {
    /// なぞりと判定する軌跡の長さ（pt、指が動いた道のり）の下限。
    /// タップとみなす移動量（キー側の 40pt）以上にして、雑なタップがなぞりに化けないようにする
    static let minPathLength = 40.0
    /// なぞりと判定するために通過するキーの数の下限
    static let minDistinctKeys = 2
    /// コアへ送る点の最大数（`docs/glide-input.md`: 最大 2048 点。超えるとコアが間引くが、こちらで先に抑える）
    static let maxPoints = 2048
    /// 点を残す最小の間隔（pt）。これより近い点は捨てる（点数が増えるごとに倍々で広げる）
    static let minPointSpacing = 1.0
    /// 軌跡の描画用の点の間隔（pt）と最大数（超えたら古い点から捨てる）
    static let trailSpacing = 2.0
    static let maxTrailPoints = 400
    /// キーの当たり判定を、キー矩形の外側へ広げる量（pt。キー間の隙間に指があっても最寄りのキーとみなす）
    static let keySlack = 3.0
    /// 連続する 2 点の距離がキーの最小幅のこの倍率を超え、かつ `jumpWindowMs` より短い間に起きたら、
    /// 指が入れ替わった（2 本目の指に追従先が移った）などの飛びとみなす
    static let jumpKeyWidths = 3.0
    static let jumpWindowMs = 40.0

    /// コアへ送る点（プロトコルの型）に直す。座標は `set_layout_geometry` のキー矩形と同じ座標系、`t` は ms（ストロークの最初が 0）
    static func points(_ samples: [GlideSample]) -> [GlidePoint] {
        samples.map { GlidePoint(x: $0.x, y: $0.y, t: $0.t) }
    }

    /// 座標 `(x, y)` を当たり判定するキーの添字。矩形（`keySlack` だけ広げる）に入るキーのうち、中心が最も近いもの。無ければ nil
    static func hitKey(x: Double, y: Double, keys: [LayoutGeometry.KeyRect]) -> Int? {
        var best: (index: Int, distance: Double)?
        for (index, key) in keys.enumerated() {
            guard x >= key.x - keySlack, x <= key.x + key.w + keySlack,
                  y >= key.y - keySlack, y <= key.y + key.h + keySlack else { continue }
            let dx = x - (key.x + key.w / 2)
            let dy = y - (key.y + key.h / 2)
            let distance = dx * dx + dy * dy
            if best == nil || distance < best!.distance { best = (index, distance) }
        }
        return best?.index
    }
}

/// 軌跡の点 1 つ。`t` はストロークの最初の点からの経過時間（ms）
struct GlideSample: Equatable {
    let x: Double
    let y: Double
    let t: Double
}

/// 1 回のストローク（指を置いてから離すまで）の軌跡を集め、「なぞり」かどうかを判定する（UI に依存しない純粋な処理）。
///
/// - 始点がキーの上であること。キー以外（⇧・⌫・スペースなど）から始まったストロークは、なぞりにならない
/// - 道のりが `GlideGesture.minPathLength` 以上で、2 キー以上を通過したら「なぞり」（以後は戻らない）
/// - 座標はキー領域（`set_layout_geometry` と同じ座標系）の範囲 `0...width` × `0...height` に収める
/// - 送る点は `GlideGesture.maxPoints` 以内（超えたら半分に間引く）。最後の点は必ず含める
struct GlideStrokeTracker {
    private let keys: [LayoutGeometry.KeyRect]
    private let width: Double
    private let height: Double
    private let minPath: Double
    private let jumpLimit: Double
    private var visited = Set<Int>()
    private var startedOnKey = false
    private var originMs = 0.0
    private var lastRaw: GlideSample?
    private var lastKept: GlideSample?
    private var lastTrail: GlideSample?
    private var spacing = GlideGesture.minPointSpacing

    /// コアへ送る点（間引き後）
    private(set) var samples: [GlideSample] = []
    /// 描画用の軌跡（なぞりと判定される前から溜める）
    private(set) var trail: [GlideSample] = []
    /// 指が動いた道のり（pt）
    private(set) var pathLength = 0.0
    /// なぞりと判定されたか
    private(set) var isGlide = false
    /// 指の飛びなどで無効になったか（なぞりになる前に起きた場合。以後なぞりにならない）
    private(set) var isInvalid = false

    /// 通過したキーの数
    var visitedKeyCount: Int { visited.count }

    /// - keys: 描画中のレイアウトのキー矩形（`set_layout_geometry` に渡したものと同じ）
    /// - width, height: キー領域の大きさ（座標をこの範囲に収める）
    init(keys: [LayoutGeometry.KeyRect], width: Double, height: Double, minPathLength: Double = GlideGesture.minPathLength) {
        self.keys = keys
        self.width = width.isFinite ? max(width, 0) : 0
        self.height = height.isFinite ? max(height, 0) : 0
        self.minPath = minPathLength
        let narrowest = keys.map(\.w).filter { $0.isFinite && $0 > 0 }.min() ?? 0
        self.jumpLimit = narrowest * GlideGesture.jumpKeyWidths
    }

    /// 点を 1 つ加える。この呼び出しで「なぞり」と判定されたとき true。
    /// 非数の座標・時刻は無視する。時刻は単調増加に直す（逆戻りは直前の時刻に揃える）
    @discardableResult
    mutating func add(x: Double, y: Double, timeMs: Double) -> Bool {
        guard x.isFinite, y.isFinite, timeMs.isFinite, !isInvalid else { return false }
        let cx = min(max(x, 0), width)
        let cy = min(max(y, 0), height)
        guard let previous = lastRaw else {
            originMs = timeMs
            let first = GlideSample(x: cx, y: cy, t: 0)
            lastRaw = first
            if let key = GlideGesture.hitKey(x: cx, y: cy, keys: keys) {
                startedOnKey = true
                visited.insert(key)
                keep(first)
                addTrail(first)
            }
            return false
        }
        guard startedOnKey else { return false }
        let sample = GlideSample(x: cx, y: cy, t: max(timeMs - originMs, previous.t))
        let step = ((sample.x - previous.x) * (sample.x - previous.x) + (sample.y - previous.y) * (sample.y - previous.y)).squareRoot()
        if jumpLimit > 0, step > jumpLimit, sample.t - previous.t < GlideGesture.jumpWindowMs {
            // 飛びの点は取り込まない。なぞりの判定前なら、このストロークはなぞりにしない
            if !isGlide { isInvalid = true }
            return false
        }
        lastRaw = sample
        pathLength += step
        if let key = GlideGesture.hitKey(x: cx, y: cy, keys: keys) { visited.insert(key) }
        if let kept = lastKept {
            let dx = sample.x - kept.x
            let dy = sample.y - kept.y
            if (dx * dx + dy * dy).squareRoot() >= spacing { keep(sample) }
        } else {
            keep(sample)
        }
        addTrail(sample)
        if !isGlide, pathLength >= minPath, visited.count >= GlideGesture.minDistinctKeys {
            isGlide = true
            return true
        }
        return false
    }

    /// ストロークの終わり。なぞりなら送る点（最後の点を含む）を返す。なぞりでなければ nil
    mutating func finish() -> [GlideSample]? {
        guard isGlide, !isInvalid else { return nil }
        if let last = lastRaw, last != samples.last { keep(last) }
        return samples
    }

    private mutating func keep(_ sample: GlideSample) {
        if samples.count >= GlideGesture.maxPoints {
            // 1 つおきに残して半分にし、以後の間隔も倍にする（長いストロークでも上限内に収める）
            samples = samples.enumerated().filter { $0.offset % 2 == 0 }.map { $0.element }
            spacing *= 2
        }
        samples.append(sample)
        lastKept = sample
    }

    private mutating func addTrail(_ sample: GlideSample) {
        if let last = lastTrail {
            let dx = sample.x - last.x
            let dy = sample.y - last.y
            guard (dx * dx + dy * dy).squareRoot() >= GlideGesture.trailSpacing else { return }
        }
        trail.append(sample)
        lastTrail = sample
        if trail.count > GlideGesture.maxTrailPoints { trail.removeFirst(trail.count - GlideGesture.maxTrailPoints) }
    }
}

// MARK: - 英字入力の予測候補・スペル訂正（H-146）

/// 英字入力の予測候補・自動修正を働かせるかの判定（純粋関数。単体テストの対象）。
/// 判断はキーボード側（入力欄の種類・設定）で、候補の中身はコア（`english_suggest`）が決める
enum EnglishAssistPolicy {
    /// 候補バーに英語の候補を出すか。英字のレイアウトで、入力中の文字列（かなの composing）が無く、
    /// パスワード欄でないとき
    static func shouldSuggest(mode: LayoutMode, setting: Bool, isSecure: Bool, hasPreedit: Bool) -> Bool {
        setting && mode == .alpha && !isSecure && !hasPreedit
    }

    /// 自動修正してよいか。候補を出す条件に加え、設定がオンで、入力欄が自動修正を断っておらず
    /// （`autocorrectionType == .no`）、URL・メールアドレス・ユーザー名などの欄でないとき
    static func shouldAutocorrect(
        suggest: Bool, setting: Bool, hostDisabled: Bool, keyboardType: UIKeyboardType?
    ) -> Bool {
        guard suggest, setting, !hostDisabled else { return false }
        switch keyboardType {
        case .URL, .emailAddress, .webSearch, .twitter, .asciiCapableNumberPad, .numberPad, .phonePad,
             .namePhonePad, .decimalPad, .numbersAndPunctuation:
            return false
        default:
            return true
        }
    }

    /// 自動修正の契機になる文字（語の区切り）。スペースと句読点
    static func isTrigger(_ text: String) -> Bool {
        [" ", ".", ",", "!", "?", ";", ":"].contains(text)
    }
}

/// カーソル直前の英単語（英字・アポストロフィ・ハイフンの並び）の切り出し（純粋関数）
enum EnglishWord {
    /// 語の最大の長さ（これより長い並びは語として扱わない）
    static let maxLength = 32

    static func isAsciiLetter(_ c: Character) -> Bool {
        c.isASCII && c.isLetter
    }

    static func isAsciiDigit(_ c: Character) -> Bool {
        c.isASCII && c.isNumber
    }

    static func isWordChar(_ c: Character) -> Bool {
        isAsciiLetter(c) || c == "'" || c == "’" || c == "-"
    }

    /// `context`（カーソル直前のテキスト）の末尾の語。末尾が英字でなければ空（`end-`・`don'`・`v2` は空）。
    /// 先頭のアポストロフィとハイフンは語に含めない（`'hello` → `hello`）。
    /// QWERTY 上段の上フリック数字誤爆（`5he`・`h3llo`・`w9rk`）をコアの訂正へ渡すため、
    /// 英字 2 文字以上に数字が 1〜2 文字混じった並びは語として返す（`abc123def`・`3d` は空）。
    /// 日本語の直後の英字（`今日はmeeting`）は語として扱う
    static func current(before context: String) -> String {
        var chars: [Character] = []
        var index = context.endIndex
        while index > context.startIndex {
            let prev = context.index(before: index)
            let c = context[prev]
            guard isWordChar(c) || isAsciiDigit(c) else { break }
            chars.append(c)
            if chars.count > maxLength { return "" }
            index = prev
        }
        guard let last = chars.first, isAsciiLetter(last) else { return "" }
        var word = String(chars.reversed())
        while let f = word.first, !isAsciiLetter(f), !isAsciiDigit(f) { word.removeFirst() }
        let digits = word.filter(isAsciiDigit).count
        if digits > 0 {
            let letters = word.filter(isAsciiLetter).count
            guard digits <= 2, letters >= 2, digits + letters == word.count else { return "" }
        }
        return word.replacingOccurrences(of: "’", with: "'")
    }
}

/// 直前に適用した自動修正（⌫ ですぐ取り消せるように覚えておく）
struct EnglishAutocorrectUndo: Equatable {
    /// 打った語
    let original: String
    /// 直した語
    let replacement: String
    /// 直した語の後ろに入れた区切り（スペース・句読点）
    let trailing: String

    /// カーソル直前が「直した語 + 区切り」のままか（ほかの操作が挟まっていないか）
    func matches(context: String?) -> Bool {
        guard let context else { return false }
        return context.hasSuffix(replacement + trailing)
    }

    /// 取り消しで消す文字数（直した語と区切り）と、代わりに入れる文字列（打った語。区切りは入れない）
    var revert: (delete: Int, insert: String) {
        ((replacement + trailing).count, original)
    }
}

/// 候補を選んだときのホストへの操作（純粋関数）: 打っている途中の語を消して、候補とスペースを入れる
enum EnglishSelection {
    /// - word: カーソル直前の語（`EnglishWord.current`）
    /// - suggestion: 選んだ候補
    /// - nextIsSpace: カーソル直後がすでにスペースか（重ねて入れない）
    static func edit(word: String, suggestion: String, nextIsSpace: Bool) -> (delete: Int, insert: String) {
        (word.count, suggestion + (nextIsSpace ? "" : " "))
    }
}

// MARK: - 入力モード（6 種）とレイアウトの連動・全角英数変換

/// 6 種の入力モード（`InputMode`）とレイアウト種別の連動、および全角英数の直接変換（純粋関数。単体テストの対象）
enum InputModeLogic {
    /// ローマ字・かな入力のモードか（ひらがな・カタカナ・半角カナ）
    static func isKana(_ mode: InputMode) -> Bool {
        switch mode {
        case .hiragana, .katakana, .hankakuKatakana: return true
        case .zenkakuAlnum, .hankakuAlnum, .alphanumeric: return false
        }
    }

    /// 入力モードを明示切替したときに合わせるレイアウト目標
    static func targetLayout(for mode: InputMode) -> (mode: LayoutMode, target: String) {
        isKana(mode) ? (.kana, "kana") : (.alpha, "alpha")
    }

    /// 半角 ASCII（0x21-0x7E）を全角に、半角スペースを全角スペース（U+3000）にする（core の `to_fullwidth_alnum` と同じ）
    static func toFullwidthAlnum(_ text: String) -> String {
        var out = String.UnicodeScalarView()
        out.reserveCapacity(text.unicodeScalars.count)
        for scalar in text.unicodeScalars {
            if scalar.value == 0x20 {
                out.append(Unicode.Scalar(0x3000)!)
            } else if scalar.value >= 0x21 && scalar.value <= 0x7E,
                      let wide = Unicode.Scalar(scalar.value + 0xFEE0) {
                out.append(wide)
            } else {
                out.append(scalar)
            }
        }
        return String(out)
    }

    /// かな以外のレイアウトでの直接入力に、全角英数モードの変換を適用する
    static func transformDirectInput(_ text: String, layoutMode: LayoutMode, inputMode: InputMode) -> String {
        guard layoutMode != .kana, inputMode == .zenkakuAlnum else { return text }
        return toFullwidthAlnum(text)
    }
}
