#if os(macOS)
import AppKit
import NagiClient
import SwiftUI
import UniformTypeIdentifiers

/// キー割当画面のモデル。一覧・検証・書き込みはコア（`get_keymap` / `set_keymap` など）が行う。
@MainActor
final class KeymapModel: ObservableObject {
    @Published var state = KeymapSettingsState()
    /// 直近の操作の結果・失敗の理由
    @Published private(set) var message: String?
    @Published private(set) var loaded = false

    private let supervisor: EngineSupervisor

    init(supervisor: EngineSupervisor) {
        self.supervisor = supervisor
    }

    func load() {
        run("キー割当を読み込む") { [self] in
            let result = try await supervisor.getKeymap()
            state.apply(result)
            loaded = true
        }
    }

    /// プリセットを切り替える（`keymap.preset` の設定変更。個別の上書きは残る）
    func selectPreset(_ name: String) {
        guard name != state.currentPreset else { return }
        run("プリセットを切り替える") { [self] in
            _ = try await supervisor.updateSettings(
                changes: [SettingChange(key: "keymap.preset", value: .text(name))])
            let result = try await supervisor.getKeymap()
            state.apply(result)
            state.clearWarnings()
        }
    }

    func assign(context: KeymapContext, key: String, action: String?) {
        edit("キーを割り当てる") { [self] in
            try await supervisor.setKeymap(context: context, key: key, action: action)
        }
    }

    /// キーを付け替える。元のキーは無効（`NoOp`）にするか、利用者の上書きを解除する
    func move(_ binding: KeymapBinding, to newKey: String) {
        edit("キーを変更する") { [self] in
            try await supervisor.replaceKeymap(
                ReplaceKeymapParams(
                    context: binding.context, old_key: binding.key, new_key: newKey,
                    action: binding.action, disable_old: binding.source != .user))
        }
    }

    func disable(_ binding: KeymapBinding) {
        assign(context: binding.context, key: binding.key, action: "NoOp")
    }

    /// 利用者の上書きを解除して既定・プリセットの割当に戻す
    func revert(_ binding: KeymapBinding) {
        assign(context: binding.context, key: binding.key, action: nil)
    }

    func reset(scope: KeymapResetScope, context: KeymapContext?) {
        edit("元に戻す") { [self] in
            try await supervisor.resetKeymap(scope: scope, context: context)
        }
    }

    func exportToFile() {
        let panel = NSSavePanel()
        panel.message = "キー割当の上書きを TOML で書き出します"
        panel.nameFieldStringValue = "nagi-keymap.toml"
        panel.allowedContentTypes = [UTType(filenameExtension: "toml") ?? .plainText]
        guard panel.runModal() == .OK, let url = panel.url else { return }
        run("書き出す") { [self] in
            let toml = try await supervisor.exportKeymap().toml
            try toml.write(to: url, atomically: true, encoding: .utf8)
            message = "書き出しました"
        }
    }

    /// TOML を取り込む。既存の上書きは残し、同じキーだけ置き換える
    func importFromFile() {
        let panel = NSOpenPanel()
        panel.message = "取り込むキー割当の TOML ファイルを選んでください"
        panel.canChooseFiles = true
        panel.canChooseDirectories = false
        panel.allowsMultipleSelection = false
        guard panel.runModal() == .OK, let url = panel.url else { return }
        run("取り込む") { [self] in
            let toml = try String(contentsOf: url, encoding: .utf8)
            let result = try await supervisor.importKeymap(toml: toml, merge: true)
            state.apply(result)
            message = "取り込みました"
        }
    }

    private func edit(_ action: String, _ body: @escaping @MainActor () async throws -> EditKeymapResult) {
        run(action) { [self] in
            let result = try await body()
            state.apply(result)
            message = state.warnings.isEmpty ? nil : state.warnings.joined(separator: "\n")
        }
    }

    private func run(_ action: String, _ body: @escaping @MainActor () async throws -> Void) {
        Task { @MainActor [weak self] in
            do {
                try await body()
            } catch {
                self?.message = StatusMessages.operationFailure(action, error)
            }
        }
    }
}

/// キーの追加・変更の入力対象（`original` が nil なら新規追加）
private struct KeymapEditTarget: Identifiable {
    let id = UUID()
    let original: KeymapBinding?
}

struct KeymapSettingsView: View {
    @ObservedObject var model: KeymapModel
    @State private var editing: KeymapEditTarget?
    @State private var confirmResetAll = false

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            header
            if let message = model.message {
                Text(message).font(.caption).foregroundColor(.orange).textSelection(.enabled)
            }
            if model.loaded && model.state.bindings.isEmpty {
                Text("該当する割当がありません").foregroundColor(.secondary).padding(.vertical, 4)
            }
            List(model.state.bindings, id: \.rowKey) { binding in
                row(binding)
            }
            footer
        }
        .padding()
        .sheet(item: $editing) { target in
            KeymapEditSheet(model: model, target: target.original) { editing = nil }
        }
        .confirmationDialog(
            "すべての文脈の上書きを消して元に戻しますか？", isPresented: $confirmResetAll, titleVisibility: .visible
        ) {
            Button("すべて元に戻す", role: .destructive) { model.reset(scope: .all, context: nil) }
        }
    }

    private var header: some View {
        VStack(alignment: .leading, spacing: 6) {
            Picker(
                "プリセット",
                selection: Binding(
                    get: { model.state.currentPreset }, set: { model.selectPreset($0) })
            ) {
                ForEach(model.state.presets, id: \.name) { Text($0.label).tag($0.name) }
            }
            if let preset = model.state.presets.first(where: { $0.name == model.state.currentPreset }) {
                Text(preset.description).font(.caption).foregroundColor(.secondary)
            }
            Picker("文脈", selection: $model.state.context) {
                ForEach(KeymapSettingsState.editableContexts, id: \.self) {
                    Text(KeymapSettingsState.contextLabel($0)).tag($0)
                }
            }
            .pickerStyle(.segmented)
            TextField("キー・操作で検索", text: $model.state.query)
                .textFieldStyle(.roundedBorder)
        }
    }

    private func row(_ binding: KeymapBinding) -> some View {
        HStack {
            VStack(alignment: .leading) {
                Text(model.state.actionLabel(binding.action))
                    .foregroundColor(model.state.isDisabled(binding) ? .secondary : .primary)
                Text(KeymapSettingsState.sourceLabel(binding.source)).font(.caption)
                    .foregroundColor(.secondary)
            }
            Spacer()
            Text(binding.key).font(.system(.body, design: .monospaced))
            if model.state.isEditable(binding) {
                Button("変更…") { editing = KeymapEditTarget(original: binding) }
                if !model.state.isDisabled(binding) {
                    Button("無効にする") { model.disable(binding) }
                }
                if model.state.isUserOverride(binding) {
                    Button("元に戻す") { model.revert(binding) }
                }
            }
        }
    }

    private var footer: some View {
        HStack {
            Button("キーを追加…") { editing = KeymapEditTarget(original: nil) }
            Spacer()
            Menu("元に戻す") {
                Button("この文脈の上書きを消す") {
                    model.reset(scope: .context, context: model.state.context)
                }
                Button("すべての上書きを消す…") { confirmResetAll = true }
            }
            Button("書き出し…") { model.exportToFile() }
            Button("取り込み…") { model.importFromFile() }
        }
    }
}

private extension KeymapBinding {
    /// 一覧の行の識別子（同じキーは文脈ごとに 1 つ）
    var rowKey: String { "\(context.rawValue)\u{1F}\(key)" }
}

/// キーの追加・変更シート。キー仕様の形式検査はコアが行う（不正ならエラーを表示）
private struct KeymapEditSheet: View {
    @ObservedObject var model: KeymapModel
    let target: KeymapBinding?
    let close: () -> Void

    @State private var key: String
    @State private var action: String
    @State private var error: String?

    init(model: KeymapModel, target: KeymapBinding?, close: @escaping () -> Void) {
        self.model = model
        self.target = target
        self.close = close
        _key = State(initialValue: target?.key ?? "")
        _action = State(
            initialValue: target?.action ?? model.state.assignableActions.first?.name ?? "")
    }

    var body: some View {
        let context = target?.context ?? model.state.context
        VStack(alignment: .leading, spacing: 10) {
            Text(target == nil ? "キーを追加（\(KeymapSettingsState.contextLabel(context))）" : "キーを変更")
                .font(.headline)
            TextField("キー（例: Ctrl+Shift+Right）", text: $key).textFieldStyle(.roundedBorder)
            Picker("操作", selection: $action) {
                ForEach(model.state.assignableActions.filter { $0.contexts.contains(context) }, id: \.name) {
                    Text($0.label).tag($0.name)
                }
            }
            .disabled(target != nil)
            if let error { Text(error).font(.caption).foregroundColor(.red) }
            HStack {
                Spacer()
                Button("キャンセル", action: close).keyboardShortcut(.cancelAction)
                Button("保存") { save(context: context) }
                    .keyboardShortcut(.defaultAction)
            }
        }
        .padding()
        .frame(width: 420)
    }

    private func save(context: KeymapContext) {
        if let problem = KeymapSettingsState.validateKeySpec(key) {
            error = problem
            return
        }
        let trimmed = key.trimmingCharacters(in: .whitespaces)
        if let target {
            if trimmed != target.key { model.move(target, to: trimmed) }
        } else {
            model.assign(context: context, key: trimmed, action: action)
        }
        close()
    }
}
#endif
