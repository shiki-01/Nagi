import Foundation
import NagiClient
import XCTest

@testable import NagiIME

final class KeymapSettingsStateTests: XCTestCase {
    private func binding(
        _ context: KeymapContext, _ key: String, _ action: String, _ source: KeymapSource = .default
    ) -> KeymapBinding {
        KeymapBinding(context: context, key: key, action: action, source: source, when_mode: nil)
    }

    private func result() -> GetKeymapResult {
        GetKeymapResult(
            preset: "standard",
            presets: [KeymapPresetInfo(name: "standard", label: "標準", description: "標準の割当")],
            actions: [
                KeymapActionInfo(name: "Commit", label: "確定", contexts: [.composing, .converting]),
                KeymapActionInfo(name: "NoOp", label: "何もしない", contexts: [.composing, .converting]),
                KeymapActionInfo(name: "NextSegment", label: "次の文節", contexts: [.converting]),
            ],
            bindings: [
                binding(.composing, "Enter", "Commit"),
                binding(.composing, "Ctrl+M", "Commit", .user),
                binding(.converting, "Right", "NextSegment"),
                binding(.converting, "Tab", "NoOp", .user),
                binding(.common, "Eisu", "Commit"),
            ])
    }

    func testBindingsAreFilteredByContextAndSorted() {
        var state = KeymapSettingsState()
        state.apply(result())
        XCTAssertEqual(state.bindings.map(\.key), ["Ctrl+M", "Enter"])
        state.context = .converting
        // 表示名順（「何もしない」< 「次の文節」）
        XCTAssertEqual(state.bindings.map(\.key), ["Tab", "Right"])
    }

    func testQueryMatchesKeyActionAndLabelCaseInsensitively() {
        var state = KeymapSettingsState()
        state.apply(result())
        state.query = "ctrl"
        XCTAssertEqual(state.bindings.map(\.key), ["Ctrl+M"])
        state.query = "確定"
        XCTAssertEqual(state.bindings.count, 2)
        state.query = "  commit "
        XCTAssertEqual(state.bindings.count, 2)
        state.query = "zzz"
        XCTAssertTrue(state.bindings.isEmpty)
    }

    func testAssignableActionsFollowContext() {
        var state = KeymapSettingsState()
        state.apply(result())
        XCTAssertEqual(state.assignableActions.map(\.name), ["Commit", "NoOp"])
        state.context = .converting
        XCTAssertEqual(state.assignableActions.map(\.name), ["Commit", "NoOp", "NextSegment"])
    }

    func testEditableUserOverrideAndDisabledFlags() {
        var state = KeymapSettingsState()
        state.apply(result())
        XCTAssertTrue(state.isEditable(binding(.composing, "Enter", "Commit")))
        XCTAssertFalse(state.isEditable(binding(.common, "Eisu", "Commit")))
        XCTAssertFalse(state.isEditable(binding(.composing, "X", "Unknown")))
        XCTAssertTrue(state.isUserOverride(binding(.composing, "Ctrl+M", "Commit", .user)))
        XCTAssertFalse(state.isUserOverride(binding(.composing, "Enter", "Commit")))
        XCTAssertTrue(state.isDisabled(binding(.converting, "Tab", "NoOp", .user)))
    }

    func testEditResultReplacesKeymapAndWarnings() {
        var state = KeymapSettingsState()
        state.apply(result())
        let warning = KeymapIssue(
            kind: .duplicateBinding, line: 0, context: .composing, key: "Ctrl+M", message: "二重割当")
        state.apply(EditKeymapResult(keymap: result(), warnings: [warning]))
        XCTAssertEqual(state.warnings, ["Ctrl+M: 二重割当"])
        state.clearWarnings()
        XCTAssertTrue(state.warnings.isEmpty)
    }

    func testActionLabelFallsBackToName() {
        var state = KeymapSettingsState()
        XCTAssertEqual(state.actionLabel("Foo"), "Foo")
        state.apply(result())
        XCTAssertEqual(state.actionLabel("Commit"), "確定")
        XCTAssertEqual(state.actionLabel("Foo"), "Foo")
    }

    func testValidateKeySpecRejectsBlank() {
        XCTAssertNotNil(KeymapSettingsState.validateKeySpec("  "))
        XCTAssertNil(KeymapSettingsState.validateKeySpec("Ctrl+Shift+Right"))
    }
}
