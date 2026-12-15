#if os(macOS)
import AppKit
import NagiClient
import SwiftUI
import UniformTypeIdentifiers

/// バックアップと移行の画面のモデル。検証・差分・書き込みはコア（`preview_backup` など）が行う。
@MainActor
final class BackupModel: ObservableObject {
    @Published var state = BackupSettingsState()
    @Published private(set) var message: String?
    @Published var confirmApply = false
    @Published var confirmRestore = false

    private let supervisor: EngineSupervisor
    /// 適用・復元で設定が変わったあとに呼ぶ（設定画面を読み直す）
    private let onApplied: (@MainActor () -> Void)?

    init(supervisor: EngineSupervisor, onApplied: (@MainActor () -> Void)? = nil) {
        self.supervisor = supervisor
        self.onApplied = onApplied
    }

    func load() {
        Task { @MainActor [weak self] in await self?.reloadList() }
    }

    private func reloadList() async {
        do {
            state.apply(list: try await supervisor.listBackups())
        } catch {
            message = StatusMessages.operationFailure("バックアップの一覧を読み込む", error)
        }
    }

    func exportToFile() {
        let items = state.exportItems
        guard !items.isEmpty else { return }
        Task { @MainActor [weak self] in
            guard let self else { return }
            do {
                let result = try await self.supervisor.exportBackup(include: items)
                let panel = NSSavePanel()
                panel.message = "バックアップを書き出します"
                panel.nameFieldStringValue = result.file_name
                panel.allowedContentTypes = [.json]
                guard panel.runModal() == .OK, let url = panel.url else { return }
                try BackupSettingsState.encode(result.backup).write(to: url, options: .atomic)
                self.message = "書き出しました: \(url.lastPathComponent)"
                    + (result.warnings.isEmpty ? "" : "（\(result.warnings.joined(separator: " / "))）")
            } catch {
                self.message = StatusMessages.operationFailure("書き出す", error)
            }
        }
    }

    func chooseFile() {
        let panel = NSOpenPanel()
        panel.message = "読み込むバックアップファイルを選んでください"
        panel.canChooseFiles = true
        panel.canChooseDirectories = false
        panel.allowsMultipleSelection = false
        panel.allowedContentTypes = [.json]
        guard panel.runModal() == .OK, let url = panel.url else { return }
        Task { @MainActor [weak self] in
            guard let self else { return }
            do {
                let data = try Data(contentsOf: url)
                switch BackupSettingsState.decode(data) {
                case .failure(let e):
                    self.message = e.message
                case .success(let file):
                    let preview = try await self.supervisor.previewBackup(file)
                    self.state.beginImport(fileName: url.lastPathComponent, file: file, preview: preview)
                    self.message = nil
                }
            } catch {
                self.message = StatusMessages.operationFailure("読み込む", error)
            }
        }
    }

    func applyImport() {
        guard let pending = state.pending else { return }
        let items = state.applyItems
        Task { @MainActor [weak self] in
            guard let self else { return }
            do {
                let result = try await self.supervisor.applyBackup(pending.file, apply: items)
                self.state.finishApply()
                self.message = BackupSettingsState.appliedSummary(result)
                self.onApplied?()
                await self.reloadList()
            } catch {
                self.message = StatusMessages.operationFailure("適用する", error)
            }
        }
    }

    func restoreLatest() {
        guard let name = state.latestBackupName else { return }
        restore(name: name)
    }

    func restore(name: String) {
        Task { @MainActor [weak self] in
            guard let self else { return }
            do {
                let result = try await self.supervisor.restoreBackup(name: name)
                self.message = BackupSettingsState.appliedSummary(result)
                self.onApplied?()
                await self.reloadList()
            } catch {
                self.message = StatusMessages.operationFailure("復元する", error)
            }
        }
    }
}

struct BackupSettingsView: View {
    @ObservedObject var model: BackupModel
    @State private var restoreTarget: String?

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 12) {
                if let message = model.message {
                    Text(message).font(.caption).foregroundColor(.orange).textSelection(.enabled)
                }
                exportSection
                importSection
                autoBackupSection
            }
            .padding()
        }
        .confirmationDialog(
            "バックアップを適用しますか？", isPresented: $model.confirmApply, titleVisibility: .visible
        ) {
            Button("適用", role: .destructive) { model.applyImport() }
        } message: {
            Text(model.state.confirmMessage)
        }
        .confirmationDialog(
            "このバックアップから復元しますか？",
            isPresented: Binding(get: { restoreTarget != nil }, set: { if !$0 { restoreTarget = nil } }),
            titleVisibility: .visible
        ) {
            Button("復元", role: .destructive) {
                if let name = restoreTarget { model.restore(name: name) }
                restoreTarget = nil
            }
        } message: {
            Text("現在の内容を上書きします。復元の直前の内容も自動でバックアップします")
        }
    }

    private var exportSection: some View {
        GroupBox(label: Text("書き出し")) {
            VStack(alignment: .leading, spacing: 6) {
                ForEach(BackupSettingsState.allItems, id: \.rawValue) { item in
                    Toggle(
                        BackupSettingsState.label(item),
                        isOn: Binding(
                            get: { model.state.isExportSelected(item) },
                            set: { model.state.setExport(item, $0) }))
                }
                if let warning = model.state.exportWarning {
                    Text(warning).font(.caption).foregroundColor(.orange)
                }
                HStack {
                    Spacer()
                    Button("ファイルに書き出す…") { model.exportToFile() }
                        .disabled(!model.state.canExport)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(4)
        }
    }

    private var importSection: some View {
        GroupBox(label: Text("読み込みと移行")) {
            VStack(alignment: .leading, spacing: 6) {
                if let pending = model.state.pending {
                    Text("\(pending.fileName)（\(pending.preview.platform) / v\(pending.preview.app_version) / \(pending.preview.created_at)）")
                        .font(.caption).foregroundColor(.secondary)
                    ForEach(pending.preview.warnings, id: \.self) {
                        Text($0).font(.caption).foregroundColor(.orange)
                    }
                    ForEach(pending.preview.items, id: \.kind.rawValue) { p in
                        VStack(alignment: .leading, spacing: 2) {
                            Toggle(
                                BackupSettingsState.previewLine(p),
                                isOn: Binding(
                                    get: { model.state.isApplySelected(p.kind) },
                                    set: { model.state.setApply(p.kind, $0) })
                            )
                            .disabled(!model.state.isApplicable(p.kind))
                            ForEach(Array(p.changes.prefix(8).enumerated()), id: \.offset) { _, d in
                                Text(BackupSettingsState.diffLine(d)).font(.caption).foregroundColor(.secondary)
                                    .padding(.leading, 20)
                            }
                            if p.changes.count > 8 {
                                Text("ほか \(p.changes.count - 8) 件").font(.caption).foregroundColor(.secondary)
                                    .padding(.leading, 20)
                            }
                        }
                    }
                    HStack {
                        Button("キャンセル") { model.state.cancelImport() }
                        Spacer()
                        Button("適用…") { model.confirmApply = true }.disabled(!model.state.canApply)
                    }
                } else {
                    Text("書き出したバックアップや、他の端末のバックアップを読み込みます。適用の前に内容を確認できます")
                        .font(.caption).foregroundColor(.secondary)
                    HStack {
                        Spacer()
                        Button("ファイルを読み込む…") { model.chooseFile() }
                    }
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(4)
        }
    }

    private var autoBackupSection: some View {
        GroupBox(label: Text("自動バックアップ")) {
            VStack(alignment: .leading, spacing: 6) {
                if model.state.backups.isEmpty {
                    Text("自動バックアップはまだありません").foregroundColor(.secondary)
                } else {
                    Text("適用・復元の直前に作られます（直近 \(model.state.keep) 世代）\(model.state.backupDir.map { "\n保存先: \($0)" } ?? "")")
                        .font(.caption).foregroundColor(.secondary).textSelection(.enabled)
                    ForEach(model.state.backups, id: \.name) { b in
                        HStack {
                            Text(BackupSettingsState.listLine(b)).font(.caption)
                            Spacer()
                            Button("復元…") { restoreTarget = b.name }
                        }
                    }
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(4)
        }
    }
}
#endif
