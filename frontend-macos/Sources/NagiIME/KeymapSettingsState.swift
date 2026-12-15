import Foundation
import NagiClient

/// キー割当画面の状態（AppKit / SwiftUI 非依存）。一覧・編集の知識（有効な Action・検証）はコアにあり、
/// ここでは文脈別の表示用の整理と、編集できる行の判定だけを行う。
public struct KeymapSettingsState {
    /// 上書きできる文脈（コアの `set_keymap` は `composing` / `converting` だけを受け付ける）
    public static let editableContexts: [KeymapContext] = [.composing, .converting]

    public private(set) var keymap: GetKeymapResult?
    public var context: KeymapContext = .composing
    /// キー・Action 名・表示名への部分一致（大文字小文字を区別しない）
    public var query: String = ""
    /// 直近の編集・取り込みで返った警告（二重割当・OS 予約キーなど）
    public private(set) var warnings: [String] = []

    public init() {}

    public mutating func apply(_ result: GetKeymapResult) {
        keymap = result
    }

    /// 編集系の応答を反映する（一覧の更新と警告の差し替え）
    public mutating func apply(_ result: EditKeymapResult) {
        keymap = result.keymap
        warnings = result.warnings.map(Self.warningMessage)
    }

    public mutating func clearWarnings() {
        warnings = []
    }

    public static func contextLabel(_ context: KeymapContext) -> String {
        switch context {
        case .common: return "共通"
        case .direct: return "未入力"
        case .composing: return "入力中"
        case .converting: return "変換中"
        }
    }

    public static func sourceLabel(_ source: KeymapSource) -> String {
        switch source {
        case .default: return "既定"
        case .preset: return "プリセット"
        case .user: return "ユーザー設定"
        }
    }

    static func warningMessage(_ issue: KeymapIssue) -> String {
        if let key = issue.key, !key.isEmpty { return "\(key): \(issue.message)" }
        return issue.message
    }

    public var presets: [KeymapPresetInfo] { keymap?.presets ?? [] }
    public var currentPreset: String { keymap?.preset ?? "" }

    /// Action 名の表示名（未知の名前はそのまま）
    public func actionLabel(_ name: String) -> String {
        keymap?.actions.first { $0.name == name }?.label ?? name
    }

    /// 選んだ文脈で割り当てられる Action
    public var assignableActions: [KeymapActionInfo] {
        (keymap?.actions ?? []).filter { $0.contexts.contains(context) }
    }

    /// 選んだ文脈の割当（検索語で絞り込み、Action の表示名・キーの順）
    public var bindings: [KeymapBinding] {
        let q = query.trimmingCharacters(in: .whitespaces).lowercased()
        return (keymap?.bindings ?? [])
            .filter { $0.context == context }
            .filter { b in
                q.isEmpty
                    || b.key.lowercased().contains(q) || b.action.lowercased().contains(q)
                    || actionLabel(b.action).lowercased().contains(q)
            }
            .sorted { a, b in
                let la = actionLabel(a.action), lb = actionLabel(b.action)
                return la == lb ? a.key < b.key : la < lb
            }
    }

    /// 編集できる行か（上書きできる文脈にあり、コアが割り当てられると返した Action）
    public func isEditable(_ binding: KeymapBinding) -> Bool {
        Self.editableContexts.contains(binding.context)
            && (keymap?.actions.contains { $0.name == binding.action } ?? false)
    }

    /// 利用者の上書きがある行（「元に戻す」を出せる行）
    public func isUserOverride(_ binding: KeymapBinding) -> Bool {
        binding.source == .user
    }

    /// 無効化（`NoOp` で上書き）された行か
    public func isDisabled(_ binding: KeymapBinding) -> Bool {
        binding.action == "NoOp"
    }

    /// キー仕様文字列の事前検査（形式の検証自体はコアが行う）。問題があれば理由を返す
    public static func validateKeySpec(_ key: String) -> String? {
        key.trimmingCharacters(in: .whitespaces).isEmpty ? "キーを入力してください（例: Ctrl+Shift+Right）" : nil
    }
}
