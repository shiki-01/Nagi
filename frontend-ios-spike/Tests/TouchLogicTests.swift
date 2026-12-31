import XCTest

final class TouchLogicTests: XCTestCase {
    // MARK: SpaceSwipeTracker

    func testTinyMovementDoesNothingAndStaysATap() {
        var t = SpaceSwipeTracker(step: 14)
        XCTAssertEqual(t.update(translationWidth: 5), 0)
        XCTAssertEqual(t.update(translationWidth: -13.9), 0)
        XCTAssertFalse(t.isActive)
    }

    func testEntersCursorModeAtThresholdAndMovesProportionally() {
        var t = SpaceSwipeTracker(step: 14)
        XCTAssertEqual(t.update(translationWidth: 14), 1)
        XCTAssertTrue(t.isActive)
        XCTAssertEqual(t.update(translationWidth: 20), 0)
        XCTAssertEqual(t.update(translationWidth: 43), 2)   // 合計 3 文字
        XCTAssertEqual(t.update(translationWidth: 100), 4)  // 合計 7 文字
    }

    func testLeftSwipeIsNegative() {
        var t = SpaceSwipeTracker(step: 10)
        XCTAssertEqual(t.update(translationWidth: -25), -2)
        XCTAssertEqual(t.update(translationWidth: -39), -1)
    }

    func testReturningTheFingerMovesBack() {
        var t = SpaceSwipeTracker(step: 10)
        XCTAssertEqual(t.update(translationWidth: 30), 3)
        XCTAssertEqual(t.update(translationWidth: 5), -3)  // 合計 0 文字（0.5 → 0）まで戻る
        XCTAssertTrue(t.isActive)  // いったん入ったら、元の位置に戻ってもスペースは入れない
    }

    func testStepIsClampedAndNonFiniteIgnored() {
        var t = SpaceSwipeTracker(step: 0)
        XCTAssertEqual(t.step, 1)
        XCTAssertEqual(t.update(translationWidth: .nan), 0)
        XCTAssertFalse(t.isActive)
    }

    // 加速（u = |d|/step。u <= 4 は等速、超えたら 4 + (u-4) + k·(u-4)²/2、k = 0.25 × 強さ）

    func testAccelOffMatchesLegacyCalculation() {
        var plain = SpaceSwipeTracker(step: 10)
        var off = SpaceSwipeTracker(step: 10, accel: false, strength: 3.0)
        for width in [10.0, 35, 100, 250, -60, 0, -400] {
            XCTAssertEqual(off.update(translationWidth: width), plain.update(translationWidth: width))
        }
    }

    func testAccelMatchesLinearWithinStartDistance() {
        var plain = SpaceSwipeTracker(step: 10)
        var fast = SpaceSwipeTracker(step: 10, accel: true, strength: 3.0)
        for width in [5.0, 10, 19.9, 30, 40, -25, -40] {
            XCTAssertEqual(fast.update(translationWidth: width), plain.update(translationWidth: width))
        }
        XCTAssertEqual(fast.isActive, plain.isActive)
    }

    func testAccelMovesMoreThanLinearBeyondStartDistance() {
        // d = 100 → u = 10: 4 + 6 + 0.25·36/2 = 14.5 → 14（等速なら 10）
        var fast = SpaceSwipeTracker(step: 10, accel: true, strength: 1.0)
        XCTAssertEqual(fast.update(translationWidth: 100), 14)
        // 強いほどさらに多く動く: 10 + 0.75·36/2 = 23.5 → 23
        var strong = SpaceSwipeTracker(step: 10, accel: true, strength: 3.0)
        XCTAssertEqual(strong.update(translationWidth: 100), 23)
        // 左は符号だけ反転
        var left = SpaceSwipeTracker(step: 10, accel: true, strength: 1.0)
        XCTAssertEqual(left.update(translationWidth: -100), -14)
    }

    func testAccelIsReversibleAndPathIndependent() {
        var t = SpaceSwipeTracker(step: 10, accel: true, strength: 1.0)
        var sum = 0
        for width in [30.0, 100, 250, 100, 60, 0] {
            sum += t.update(translationWidth: width)
        }
        XCTAssertEqual(sum, 0)  // 開始点に戻せば元の位置に戻る
        var direct = SpaceSwipeTracker(step: 10, accel: true, strength: 1.0)
        var viaFar = SpaceSwipeTracker(step: 10, accel: true, strength: 1.0)
        _ = viaFar.update(translationWidth: 300)
        let back = viaFar.update(translationWidth: 100)
        XCTAssertEqual(direct.update(translationWidth: 100), 14)
        XCTAssertEqual(viaFar.update(translationWidth: 100), 0)
        XCTAssertLessThan(back, 0)
    }

    func testAccelStrengthIsClampedToRange() {
        XCTAssertEqual(SpaceSwipeTracker(step: 10, accel: true, strength: 99).strength, 3.0, accuracy: 1e-9)
        XCTAssertEqual(SpaceSwipeTracker(step: 10, accel: true, strength: 0).strength, 0.5, accuracy: 1e-9)
        XCTAssertEqual(SpaceSwipeTracker(step: 10, accel: true, strength: .nan).strength, 1.0, accuracy: 1e-9)
        // 0.5: 10 + 0.125·36/2 = 12.25 → 12
        var weak = SpaceSwipeTracker(step: 10, accel: true, strength: 0.01)
        XCTAssertEqual(weak.update(translationWidth: 100), 12)
    }

    func testAccelStillRequiresOneStepToActivate() {
        var t = SpaceSwipeTracker(step: 14, accel: true, strength: 3.0)
        XCTAssertEqual(t.update(translationWidth: 13.9), 0)
        XCTAssertFalse(t.isActive)
        XCTAssertEqual(t.update(translationWidth: 14), 1)
        XCTAssertTrue(t.isActive)
    }

    // MARK: WordBoundary

    func testDeleteCountEmpty() {
        XCTAssertEqual(WordBoundary.deleteCount(before: ""), 0)
    }

    func testKanjiRunThenKana() {
        XCTAssertEqual(WordBoundary.deleteCount(before: "今日は天気"), 2)
        XCTAssertEqual(WordBoundary.deleteCount(before: "今日は"), 1)
        XCTAssertEqual(WordBoundary.deleteCount(before: "これはテスト"), 3)
        XCTAssertEqual(WordBoundary.deleteCount(before: "あした、そうだ"), 3)
    }

    func testLatinWordWithTrailingSpaces() {
        XCTAssertEqual(WordBoundary.deleteCount(before: "hello world"), 5)
        XCTAssertEqual(WordBoundary.deleteCount(before: "hello world  "), 7)
        XCTAssertEqual(WordBoundary.deleteCount(before: "abc123"), 6)
    }

    func testPunctuationDeletesOne() {
        XCTAssertEqual(WordBoundary.deleteCount(before: "こんにちは。"), 1)
        XCTAssertEqual(WordBoundary.deleteCount(before: "a!!"), 1)
    }

    func testNewlineDeletesOne() {
        XCTAssertEqual(WordBoundary.deleteCount(before: "abc\n"), 1)
    }

    func testOnlySpacesAndSpaceBeforePunctuation() {
        XCTAssertEqual(WordBoundary.deleteCount(before: "   "), 3)
        XCTAssertEqual(WordBoundary.deleteCount(before: "あ。 "), 2)
    }

    func testCapAtMaxCount() {
        let long = String(repeating: "a", count: 200)
        XCTAssertEqual(WordBoundary.deleteCount(before: long), WordBoundary.maxCount)
    }

    func testKatakanaLongVowelMark() {
        XCTAssertEqual(WordBoundary.deleteCount(before: "あのコーヒー"), 4)
    }

    // MARK: FlickCancel

    func testFlickWithinTwoKeysIsNotCancelled() {
        // キー 40×50: 横 80・縦 100 まではフリックのまま
        XCTAssertFalse(FlickCancel.isCancelled(dx: 0, dy: 0, keyWidth: 40, keyHeight: 50))
        XCTAssertFalse(FlickCancel.isCancelled(dx: 80, dy: 0, keyWidth: 40, keyHeight: 50))
        XCTAssertFalse(FlickCancel.isCancelled(dx: -80, dy: -100, keyWidth: 40, keyHeight: 50))
    }

    func testFlickBeyondTwoKeysIsCancelled() {
        XCTAssertTrue(FlickCancel.isCancelled(dx: 80.5, dy: 0, keyWidth: 40, keyHeight: 50))
        XCTAssertTrue(FlickCancel.isCancelled(dx: -81, dy: 0, keyWidth: 40, keyHeight: 50))
        XCTAssertTrue(FlickCancel.isCancelled(dx: 0, dy: 101, keyWidth: 40, keyHeight: 50))
        XCTAssertTrue(FlickCancel.isCancelled(dx: 0, dy: -101, keyWidth: 40, keyHeight: 50))
    }

    func testFlickCancelIgnoresInvalidValues() {
        XCTAssertFalse(FlickCancel.isCancelled(dx: .nan, dy: 0, keyWidth: 40, keyHeight: 50))
        XCTAssertFalse(FlickCancel.isCancelled(dx: 0, dy: .infinity, keyWidth: 40, keyHeight: 50))
        XCTAssertFalse(FlickCancel.isCancelled(dx: 500, dy: 500, keyWidth: 0, keyHeight: 50))
        XCTAssertFalse(FlickCancel.isCancelled(dx: 500, dy: 500, keyWidth: 40, keyHeight: -1))
    }

    func testWideKeyUpFlickHasHorizontalSizedMargin() {
        // 横長キー（12 キー配列の「ら」84×52、compact 84×42.8）の上フリックは、縦も横と同等（168pt）まで許す
        for height in [52.0, 42.8] {
            XCTAssertFalse(FlickCancel.isCancelled(dx: 0, dy: -105, keyWidth: 84, keyHeight: height))
            XCTAssertFalse(FlickCancel.isCancelled(dx: 0, dy: -130, keyWidth: 84, keyHeight: height))
            XCTAssertTrue(FlickCancel.isCancelled(dx: 0, dy: -170, keyWidth: 84, keyHeight: height))
        }
    }

    func testBottomRowFlickToShiftedPopupCellIsNotCancelled() {
        // 最下段「わ」: 下方向「〜」を枠内へ収めるためポップアップ全体が上へ寄せられ、上方向「ん」セルもさらに上へ移る
        let key = CGSize(width: 84, height: 52)
        let keyFrame = CGRect(x: 100, y: 200, width: key.width, height: key.height)
        let bounds = CGRect(x: -keyFrame.minX, y: -keyFrame.minY, width: 390, height: 258)
        let shift = PopupClamp.flickShift(
            keySize: key, spacing: 2, left: true, up: true, right: true, down: true, bounds: bounds
        )
        XCTAssertLessThan(shift.height, 0)
        // 上セル「ん」は -(key.height + 2) に shift.height が加わった位置（例: -54 + (-48) = -102pt）。
        // 中心・上端・キー下端から上端まで伸ばした移動でも取り消さない
        let upCellCenterY = -(key.height + 2) + shift.height
        let upCellTopY = upCellCenterY - key.height / 2
        let fromBottomToTopY = upCellTopY - key.height / 2
        XCTAssertLessThan(upCellTopY, -key.height * 2) // 旧基準（2H）なら確実に落ちていた位置
        for dy in [upCellCenterY, upCellTopY, fromBottomToTopY] {
            XCTAssertFalse(FlickCancel.isCancelled(
                dx: 0, dy: Double(dy), keyWidth: Double(key.width), keyHeight: Double(key.height),
                popupShiftX: Double(shift.width), popupShiftY: Double(shift.height)
            ))
        }
    }

    func testPopupShiftDoesNotRelaxOppositeDirectionOrLimit() {
        // シフトと逆方向（下）はシフトの分だけ緩めない
        XCTAssertTrue(FlickCancel.isCancelled(dx: 0, dy: 170, keyWidth: 84, keyHeight: 52, popupShiftX: 0, popupShiftY: -63))
        // シフト込みでも上限（シフト + 168）を超えたら取り消し
        XCTAssertFalse(FlickCancel.isCancelled(dx: 0, dy: -230, keyWidth: 84, keyHeight: 52, popupShiftX: 0, popupShiftY: -63))
        XCTAssertTrue(FlickCancel.isCancelled(dx: 0, dy: -232, keyWidth: 84, keyHeight: 52, popupShiftX: 0, popupShiftY: -63))
        // 横方向も同様
        XCTAssertFalse(FlickCancel.isCancelled(dx: 200, dy: 0, keyWidth: 84, keyHeight: 52, popupShiftX: 56, popupShiftY: 0))
        XCTAssertTrue(FlickCancel.isCancelled(dx: -170, dy: 0, keyWidth: 84, keyHeight: 52, popupShiftX: 56, popupShiftY: 0))
    }

    func testPopupShiftIgnoresNonFiniteValues() {
        XCTAssertFalse(FlickCancel.isCancelled(dx: 0, dy: -500, keyWidth: 84, keyHeight: 52, popupShiftX: .nan, popupShiftY: 0))
        XCTAssertFalse(FlickCancel.isCancelled(dx: 0, dy: -500, keyWidth: 84, keyHeight: 52, popupShiftX: 0, popupShiftY: .infinity))
    }

    // MARK: LongPressCancel

    func testLongPressCancelBelowKey() {
        XCTAssertEqual(LongPressCancel.heightFactor, 0.3, accuracy: 1e-9)
        // キーの高さ 50: 下端 50 から 15 を超えたら取り消し
        XCTAssertFalse(LongPressCancel.isCancelled(y: 25, keyHeight: 50))
        XCTAssertFalse(LongPressCancel.isCancelled(y: 65, keyHeight: 50))
        XCTAssertTrue(LongPressCancel.isCancelled(y: 65.5, keyHeight: 50))
        XCTAssertFalse(LongPressCancel.isCancelled(y: .nan, keyHeight: 50))
        XCTAssertFalse(LongPressCancel.isCancelled(y: 999, keyHeight: 0))
    }

    func testLongPressCancelSideways() {
        // ポップアップ: 左端 -20・幅 120（項目 40 × 3）。左は -60 未満、右は 140 を超えたら取り消し
        func cancelled(_ x: Double, _ y: Double = 25) -> Bool {
            LongPressCancel.isCancelled(x: x, y: y, keyHeight: 50, popupLeft: -20, popupWidth: 120, itemWidth: 40)
        }
        XCTAssertFalse(cancelled(0))
        XCTAssertFalse(cancelled(-60))
        XCTAssertFalse(cancelled(140))
        XCTAssertTrue(cancelled(-60.5))
        XCTAssertTrue(cancelled(141))
        // 下へ外れたときも取り消し（横が範囲内でも）
        XCTAssertTrue(cancelled(0, 66))
        // 最下段のキーで下へずらせなくても、横へずらせば取り消せる
        XCTAssertTrue(cancelled(-100, 40))
        XCTAssertFalse(cancelled(.nan))
    }
}

final class ThemeTests: XCTestCase {
    func testInterfaceStyle() {
        XCTAssertEqual(NagiTheme.interfaceStyle("light"), .light)
        XCTAssertEqual(NagiTheme.interfaceStyle("dark"), .dark)
        XCTAssertEqual(NagiTheme.interfaceStyle("system"), .unspecified)
        XCTAssertEqual(NagiTheme.interfaceStyle("???"), .unspecified)
    }

    func testEveryAccentChoiceHasAColor() {
        let def = NagiIOSSettings.definition(for: NagiIOSSettings.Key.keyboardAccent)
        guard case .choice(let choices)? = def?.kind else { return XCTFail("choice ではない") }
        XCTAssertEqual(Set(choices.map { $0.value }), ["blue", "green", "orange", "pink", "gray", "custom"])
        let presets = choices.map { $0.value }.filter { $0 != "custom" }
        let colors = presets.map { NagiTheme.accentUIColor($0) }
        for i in 0..<colors.count {
            for j in (i + 1)..<colors.count { XCTAssertNotEqual(colors[i], colors[j]) }
        }
        XCTAssertEqual(NagiTheme.accentUIColor("unknown"), NagiTheme.accentUIColor("blue"))
        XCTAssertNotEqual(
            NagiTheme.accentUIColor("custom", customHex: "#FF0000"),
            NagiTheme.accentUIColor("blue")
        )
        XCTAssertEqual(NagiTheme.accentForegroundUIColor("custom", customHex: "#FFFF00"), .black)
        XCTAssertEqual(NagiTheme.accentForegroundUIColor("custom", customHex: "#112233"), .white)
        XCTAssertEqual(NagiTheme.accentForegroundUIColor("blue"), .white)
    }

    func testNewSettingsDefaultsAndRounding() {
        var s = NagiIOSSettings()
        XCTAssertTrue(s.spaceSwipe)
        XCTAssertEqual(s.spaceSwipeStepPt, 14, accuracy: 1e-9)
        XCTAssertFalse(s.spaceSwipeAccel)
        XCTAssertEqual(s.spaceSwipeAccelStrength, 1.0, accuracy: 1e-9)
        s.set(NagiIOSSettings.Key.spaceSwipeAccelStrength, .number(0.1))
        XCTAssertEqual(s.spaceSwipeAccelStrength, 0.5, accuracy: 1e-9)
        s.set(NagiIOSSettings.Key.spaceSwipeAccelStrength, .number(9))
        XCTAssertEqual(s.spaceSwipeAccelStrength, 3.0, accuracy: 1e-9)
        s.set(NagiIOSSettings.Key.spaceSwipeAccelStrength, nil)
        XCTAssertFalse(s.backspaceSwipe)
        XCTAssertEqual(s.theme, "system")
        XCTAssertEqual(s.accent, "blue")
        XCTAssertTrue(s.pasteButton)
        XCTAssertEqual(s.soundMode, "compat")
        XCTAssertTrue(s.soundEnabled)
        XCTAssertTrue(s.layoutByField)
        XCTAssertEqual(s.commitMethod, "insert")
        s.set(NagiIOSSettings.Key.keyboardSound, .string("off"))
        XCTAssertFalse(s.soundEnabled)
        // `system` は廃止した選択肢なので既定の `compat` に丸める
        s.set(NagiIOSSettings.Key.keyboardSound, .string("system"))
        XCTAssertEqual(s.soundMode, "compat")
        XCTAssertTrue(s.soundEnabled)
        // 確定の方式は開発者向けの項目。開発者モードがオフの間は保存されていても既定
        s.set(NagiIOSSettings.Key.keyboardCommitMethod, .string("delete"))
        XCTAssertEqual(s.commitMethod, "insert")
        s.set(NagiIOSSettings.Key.developerMode, .bool(true))
        XCTAssertEqual(s.commitMethod, "delete")
        s.set(NagiIOSSettings.Key.keyboardCommitMethod, .string("replace"))
        XCTAssertEqual(s.commitMethod, "insert")
        s.set(NagiIOSSettings.Key.keyboardTheme, .string("dark"))
        XCTAssertEqual(s.theme, "dark")
        s.set(NagiIOSSettings.Key.keyboardTheme, .string("sepia"))
        XCTAssertEqual(s.theme, "system")
        s.set(NagiIOSSettings.Key.keyboardAccent, .string("red"))
        XCTAssertEqual(s.accent, "blue")
        s.set(NagiIOSSettings.Key.spaceSwipeStepPt, .number(1))
        XCTAssertEqual(s.spaceSwipeStepPt, 4, accuracy: 1e-9)
        s.set(NagiIOSSettings.Key.spaceSwipeStepPt, .number(99))
        XCTAssertEqual(s.spaceSwipeStepPt, 40, accuracy: 1e-9)
    }

    func testSimpleModeShowsOnlyThemeAndAccentAmongNewItems() {
        let newKeys: Set<String> = [
            NagiIOSSettings.Key.spaceSwipe, NagiIOSSettings.Key.spaceSwipeStepPt, NagiIOSSettings.Key.backspaceSwipe,
            NagiIOSSettings.Key.spaceSwipeAccel, NagiIOSSettings.Key.spaceSwipeAccelStrength,
            NagiIOSSettings.Key.keyboardTheme, NagiIOSSettings.Key.keyboardAccent, NagiIOSSettings.Key.candbarPasteButton,
        ]
        let simple = NagiIOSSettings.definitions.filter { newKeys.contains($0.key) && $0.isSimple }.map { $0.key }
        XCTAssertEqual(Set(simple), [NagiIOSSettings.Key.keyboardTheme, NagiIOSSettings.Key.keyboardAccent])
    }

    // MARK: NumberCompose

    func testNumberComposeOnlyForNumberAndSymbolInJapaneseContext() {
        func should(_ mode: LayoutMode, setting: Bool = true, secure: Bool = false, ja: Bool = true, preedit: Bool = false) -> Bool {
            NumberCompose.shouldCompose(mode: mode, setting: setting, isSecure: secure, japaneseContext: ja, hasPreedit: preedit)
        }
        XCTAssertTrue(should(.number))
        XCTAssertTrue(should(.symbol))
        XCTAssertFalse(should(.alpha))
        XCTAssertFalse(should(.kana))
        XCTAssertFalse(should(.number, setting: false))
        XCTAssertFalse(should(.number, secure: true))
        XCTAssertFalse(should(.number, ja: false))
        XCTAssertTrue(should(.number, ja: false, preedit: true))
        XCTAssertFalse(should(.number, secure: true, preedit: true))
    }

    func testNumberComposeContextFollowsLayoutSwitches() {
        XCTAssertTrue(NumberCompose.nextContext(previousMode: .alpha, previousContext: false, nextMode: .kana))
        XCTAssertTrue(NumberCompose.nextContext(previousMode: .kana, previousContext: true, nextMode: .number))
        XCTAssertTrue(NumberCompose.nextContext(previousMode: .number, previousContext: true, nextMode: .symbol))
        XCTAssertFalse(NumberCompose.nextContext(previousMode: .alpha, previousContext: true, nextMode: .number))
        XCTAssertFalse(NumberCompose.nextContext(previousMode: .number, previousContext: false, nextMode: .symbol))
        XCTAssertFalse(NumberCompose.nextContext(previousMode: .kana, previousContext: true, nextMode: .alpha))
        XCTAssertFalse(NumberCompose.nextContext(previousMode: .kana, previousContext: true, nextMode: .emoji))
    }

    func testEnglishComposeOnlyWithPreeditAndSetting() {
        XCTAssertTrue(EnglishCompose.shouldCompose(mode: .alpha, keepSetting: true, isSecure: false, hasPreedit: true))
        XCTAssertFalse(EnglishCompose.shouldCompose(mode: .alpha, keepSetting: true, isSecure: false, hasPreedit: false))
        XCTAssertFalse(EnglishCompose.shouldCompose(mode: .alpha, keepSetting: false, isSecure: false, hasPreedit: true))
        XCTAssertFalse(EnglishCompose.shouldCompose(mode: .alpha, keepSetting: true, isSecure: true, hasPreedit: true))
        XCTAssertFalse(EnglishCompose.shouldCompose(mode: .number, keepSetting: true, isSecure: false, hasPreedit: true))
    }

    func testLayoutSwitchKeep() {
        func keep(_ from: LayoutMode, _ to: LayoutMode, preedit: Bool = true, secure: Bool = false,
                  symbols: Bool = true, english: Bool = true, compose: Bool = true) -> Bool {
            LayoutSwitchKeep.shouldKeep(
                from: from, to: to, hasPreedit: preedit, isSecure: secure,
                keepOnSymbols: symbols, keepOnEnglish: english, composeNumbers: compose
            )
        }
        XCTAssertTrue(keep(.kana, .number))
        XCTAssertTrue(keep(.number, .kana))
        XCTAssertTrue(keep(.number, .symbol))
        XCTAssertFalse(keep(.kana, .number, symbols: false))
        XCTAssertFalse(keep(.kana, .number, compose: false))
        XCTAssertFalse(keep(.kana, .number, preedit: false))
        XCTAssertFalse(keep(.kana, .number, secure: true))
        XCTAssertFalse(keep(.kana, .kana))
        XCTAssertTrue(keep(.kana, .alpha))
        XCTAssertTrue(keep(.alpha, .kana))
        XCTAssertFalse(keep(.kana, .alpha, english: false))
        XCTAssertTrue(keep(.kana, .alpha, symbols: false, compose: false))
        XCTAssertFalse(keep(.alpha, .number, compose: false))
        XCTAssertFalse(keep(.kana, .emoji))
        XCTAssertFalse(keep(.alpha, .emoji))
    }

    // MARK: - 英字入力の予測候補・スペル訂正（H-146）

    func testEnglishWordExtraction() {
        XCTAssertEqual(EnglishWord.current(before: "I recieve"), "recieve")
        XCTAssertEqual(EnglishWord.current(before: "hello "), "")
        XCTAssertEqual(EnglishWord.current(before: "don't"), "don't")
        XCTAssertEqual(EnglishWord.current(before: "don’t"), "don't")
        XCTAssertEqual(EnglishWord.current(before: "'quote"), "quote")
        XCTAssertEqual(EnglishWord.current(before: "state-of-the-art"), "state-of-the-art")
        XCTAssertEqual(EnglishWord.current(before: "end-"), "")
        XCTAssertEqual(EnglishWord.current(before: "abc123def"), "")
        XCTAssertEqual(EnglishWord.current(before: "5he"), "5he")
        XCTAssertEqual(EnglishWord.current(before: "I h3llo"), "h3llo")
        XCTAssertEqual(EnglishWord.current(before: "w9rk"), "w9rk")
        XCTAssertEqual(EnglishWord.current(before: "3d"), "")
        XCTAssertEqual(EnglishWord.current(before: "v2"), "")
        XCTAssertEqual(EnglishWord.current(before: "今日はmeeting"), "meeting")
        XCTAssertEqual(EnglishWord.current(before: ""), "")
        XCTAssertEqual(EnglishWord.current(before: String(repeating: "a", count: 40)), "")
    }

    func testEnglishAssistPolicy() {
        XCTAssertTrue(EnglishAssistPolicy.shouldSuggest(mode: .alpha, setting: true, isSecure: false, hasPreedit: false))
        XCTAssertFalse(EnglishAssistPolicy.shouldSuggest(mode: .kana, setting: true, isSecure: false, hasPreedit: false))
        XCTAssertFalse(EnglishAssistPolicy.shouldSuggest(mode: .alpha, setting: false, isSecure: false, hasPreedit: false))
        XCTAssertFalse(EnglishAssistPolicy.shouldSuggest(mode: .alpha, setting: true, isSecure: true, hasPreedit: false))
        XCTAssertFalse(EnglishAssistPolicy.shouldSuggest(mode: .alpha, setting: true, isSecure: false, hasPreedit: true))

        XCTAssertTrue(EnglishAssistPolicy.shouldAutocorrect(suggest: true, setting: true, hostDisabled: false, keyboardType: .default))
        XCTAssertTrue(EnglishAssistPolicy.shouldAutocorrect(suggest: true, setting: true, hostDisabled: false, keyboardType: nil))
        XCTAssertFalse(EnglishAssistPolicy.shouldAutocorrect(suggest: true, setting: true, hostDisabled: true, keyboardType: .default))
        XCTAssertFalse(EnglishAssistPolicy.shouldAutocorrect(suggest: true, setting: true, hostDisabled: false, keyboardType: .URL))
        XCTAssertFalse(EnglishAssistPolicy.shouldAutocorrect(suggest: true, setting: true, hostDisabled: false, keyboardType: .emailAddress))
        XCTAssertFalse(EnglishAssistPolicy.shouldAutocorrect(suggest: false, setting: true, hostDisabled: false, keyboardType: .default))
        XCTAssertFalse(EnglishAssistPolicy.shouldAutocorrect(suggest: true, setting: false, hostDisabled: false, keyboardType: .default))

        XCTAssertTrue(EnglishAssistPolicy.isTrigger(" "))
        XCTAssertTrue(EnglishAssistPolicy.isTrigger("."))
        XCTAssertFalse(EnglishAssistPolicy.isTrigger("a"))
        XCTAssertFalse(EnglishAssistPolicy.isTrigger("'"))
    }

    func testEnglishAutocorrectUndo() {
        let undo = EnglishAutocorrectUndo(original: "recieve", replacement: "receive", trailing: " ")
        XCTAssertTrue(undo.matches(context: "I receive "))
        XCTAssertFalse(undo.matches(context: "I receive x"))
        XCTAssertFalse(undo.matches(context: nil))
        XCTAssertEqual(undo.revert.delete, 8)
        XCTAssertEqual(undo.revert.insert, "recieve")
    }

    func testEnglishSelectionEdit() {
        let e = EnglishSelection.edit(word: "recie", suggestion: "receive", nextIsSpace: false)
        XCTAssertEqual(e.delete, 5)
        XCTAssertEqual(e.insert, "receive ")
        XCTAssertEqual(EnglishSelection.edit(word: "", suggestion: "the", nextIsSpace: true).insert, "the")
    }

    // MARK: - 入力モード（6 種）と全角英数変換

    func testInputModeClassificationAndTargetLayout() {
        for mode in [InputMode.hiragana, .katakana, .hankakuKatakana] {
            XCTAssertTrue(InputModeLogic.isKana(mode))
            XCTAssertEqual(InputModeLogic.targetLayout(for: mode).mode, .kana)
            XCTAssertEqual(InputModeLogic.targetLayout(for: mode).target, "kana")
        }
        for mode in [InputMode.zenkakuAlnum, .hankakuAlnum, .alphanumeric] {
            XCTAssertFalse(InputModeLogic.isKana(mode))
            XCTAssertEqual(InputModeLogic.targetLayout(for: mode).mode, .alpha)
            XCTAssertEqual(InputModeLogic.targetLayout(for: mode).target, "alpha")
        }
    }

    func testToFullwidthAlnumAndDirectInputTransform() {
        XCTAssertEqual(InputModeLogic.toFullwidthAlnum("abcXYZ019!~ "), "ａｂｃＸＹＺ０１９！～\u{3000}")
        XCTAssertEqual(InputModeLogic.toFullwidthAlnum("あいう😀"), "あいう😀")
        XCTAssertEqual(InputModeLogic.transformDirectInput("a", layoutMode: .alpha, inputMode: .zenkakuAlnum), "ａ")
        XCTAssertEqual(InputModeLogic.transformDirectInput("a", layoutMode: .alpha, inputMode: .hankakuAlnum), "a")
        XCTAssertEqual(InputModeLogic.transformDirectInput("a", layoutMode: .alpha, inputMode: .alphanumeric), "a")
        XCTAssertEqual(InputModeLogic.transformDirectInput("a", layoutMode: .kana, inputMode: .zenkakuAlnum), "a")
        XCTAssertEqual(InputModeLogic.transformDirectInput("1", layoutMode: .number, inputMode: .zenkakuAlnum), "１")
    }
}
