#if os(macOS)
import AppKit
import NagiClient
import SwiftUI
import UniformTypeIdentifiers

/// ユーザー辞書画面のモデル。形式の判定・重複の除外・上限はコア（`list_user_dict` など）が行う。
@MainActor
final class UserDictModel: ObservableObject {
    @Published var state = UserDictSettingsState()
    @Published private(set) var message: String?
    @Published private(set) var loaded = false

    private let supervisor: EngineSupervisor
    private var searchTask: Task<Void, Never>?

    init(supervisor: EngineSupervisor) {
        self.supervisor = supervisor
    }

    func load() {
        Task { @MainActor [weak self] in await self?.reload() }
    }

    private func reload() async {
        do {
            let result = try await supervisor.listUserDict(state.listParams())
            state.apply(result)
            loaded = true
        } catch {
            message = StatusMessages.operationFailure("ユーザー辞書を読み込む", error)
        }
    }

    /// 検索語を変える。入力が落ち着いてから先頭ページを読み直す
    func setQuery(_ query: String) {
        state.query = query
        state.resetPaging()
        searchTask?.cancel()
        searchTask = Task { @MainActor [weak self] in
            try? await Task.sleep(nanoseconds: 300_000_000)
            if Task.isCancelled { return }
            await self?.reload()
        }
    }

    func setSort(_ sort: UserDictSort, descending: Bool) {
        state.sort = sort
        state.descending = descending
        state.resetPaging()
        load()
    }

    func nextPage() {
        state.nextPage()
        load()
    }

    func previousPage() {
        state.previousPage()
        load()
    }

    /// 追加（`target` が nil）または編集。失敗の理由を返す（成功は nil）
    func save(_ draft: UserDictSettingsState.Draft, replacing target: UserDictKey?) async -> String? {
        if let problem = draft.validate() { return problem }
        let entry = draft.makeEntry()
        do {
            if let target {
                try await supervisor.updateUserDictEntry(target: target, entry: entry)
            } else {
                _ = try await supervisor.addUserDictEntry(entry)
            }
            await reload()
            return nil
        } catch {
            return StatusMessages.operationFailure(target == nil ? "追加" : "更新", error)
        }
    }

    func removeSelected() {
        let keys = state.selectedKeys
        guard !keys.isEmpty else { return }
        Task { @MainActor [weak self] in
            guard let self else { return }
            do {
                let result = try await self.supervisor.removeUserDictEntries(keys)
                self.message = "\(result.removed) 語を削除しました"
                self.state.selection = []
                await self.reload()
            } catch {
                self.message = StatusMessages.operationFailure("削除", error)
            }
        }
    }

    /// 他の IME のユーザー辞書のファイルを選んで取り込む。形式と文字コードの判定・重複の除外はコアが行う
    func importFromFile() {
        let panel = NSOpenPanel()
        panel.message = "取り込むユーザー辞書のファイルを選んでください（Mozc・Microsoft IME・ATOK のテキスト、macOS のユーザ辞書）"
        panel.canChooseFiles = true
        panel.canChooseDirectories = false
        panel.allowsMultipleSelection = false
        guard panel.runModal() == .OK, let url = panel.url else { return }
        message = "取り込んでいます…"
        Task { @MainActor [weak self] in
            guard let self else { return }
            do {
                let data = try Data(contentsOf: url)
                let result = try await self.supervisor.importUserDict(data: data)
                self.message = StatusMessages.importSummary(for: result)
                await self.reload()
            } catch {
                self.message = StatusMessages.importFailure(error)
            }
        }
    }

    /// 登録語を Mozc TSV で書き出す
    func exportToFile() {
        let panel = NSSavePanel()
        panel.message = "ユーザー辞書を Mozc 形式のテキストで書き出します"
        panel.nameFieldStringValue = "nagi-user-dict.txt"
        panel.allowedContentTypes = [.plainText]
        guard panel.runModal() == .OK, let url = panel.url else { return }
        Task { @MainActor [weak self] in
            guard let self else { return }
            do {
                let result = try await self.supervisor.exportUserDict()
                try result.text.write(to: url, atomically: true, encoding: .utf8)
                self.message = "\(result.count) 語を書き出しました"
            } catch {
                self.message = StatusMessages.operationFailure("書き出す", error)
            }
        }
    }
}

/// 追加・編集の入力対象（`original` が nil なら新規追加）
private struct UserDictEditTarget: Identifiable {
    let id = UUID()
    let original: UserDictListItem?
}

struct UserDictSettingsView: View {
    @ObservedObject var model: UserDictModel
    @State private var editing: UserDictEditTarget?
    @State private var confirmRemove = false

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                TextField(
                    "読み・単語・コメントで検索",
                    text: Binding(get: { model.state.query }, set: { model.setQuery($0) })
                )
                .textFieldStyle(.roundedBorder)
                Picker("並び", selection: Binding(
                    get: { model.state.sort }, set: { model.setSort($0, descending: model.state.descending) })
                ) {
                    Text("登録順").tag(UserDictSort.registered)
                    Text("読み").tag(UserDictSort.reading)
                    Text("単語").tag(UserDictSort.surface)
                    Text("品詞").tag(UserDictSort.pos)
                }
                .frame(width: 150)
                Toggle("降順", isOn: Binding(
                    get: { model.state.descending }, set: { model.setSort(model.state.sort, descending: $0) }))
            }
            if let message = model.message {
                Text(message).font(.caption).foregroundColor(.secondary).textSelection(.enabled)
            }
            if model.loaded && model.state.items.isEmpty {
                Text(model.state.total == 0 ? "登録された語がありません" : "一致する語がありません")
                    .foregroundColor(.secondary).padding(.vertical, 4)
            }
            List(selection: $model.state.selection) {
                ForEach(model.state.items, id: \.rowID) { item in
                    row(item).tag(item.rowID)
                }
            }
            HStack {
                Text(model.state.countSummary).font(.caption).foregroundColor(.secondary)
                Spacer()
                Button("前へ") { model.previousPage() }.disabled(!model.state.hasPrevious)
                Button("次へ") { model.nextPage() }.disabled(!model.state.hasNext)
            }
            HStack {
                Button("追加…") { editing = UserDictEditTarget(original: nil) }
                Button("編集…") { editSelected() }.disabled(model.state.selection.count != 1)
                Button("削除…") { confirmRemove = true }.disabled(model.state.selection.isEmpty)
                Spacer()
                Button("取り込み…") { model.importFromFile() }
                Button("書き出し…") { model.exportToFile() }
            }
            Text("他の IME（Mozc・Microsoft IME・ATOK・macOS のユーザ辞書）の単語登録を取り込めます。すでに登録済みの語は取り込まれません")
                .font(.caption).foregroundColor(.secondary)
        }
        .padding()
        .sheet(item: $editing) { target in
            UserDictEditSheet(model: model, original: target.original) { editing = nil }
        }
        .confirmationDialog(
            "選んだ \(model.state.selection.count) 語を削除しますか？", isPresented: $confirmRemove,
            titleVisibility: .visible
        ) {
            Button("削除", role: .destructive) { model.removeSelected() }
        }
    }

    private func editSelected() {
        guard model.state.selection.count == 1,
            let item = model.state.items.first(where: { model.state.selection.contains($0.rowID) })
        else { return }
        editing = UserDictEditTarget(original: item)
    }

    private func row(_ item: UserDictListItem) -> some View {
        HStack {
            Text(item.reading).frame(width: 120, alignment: .leading)
            Text(UserDictSettingsState.isSnippet(item) ? firstLine(item.surface) : item.surface)
                .lineLimit(1)
            Spacer()
            Text(item.pos).font(.caption).foregroundColor(.secondary)
            if !item.comment.isEmpty {
                Text(item.comment).font(.caption).foregroundColor(.secondary).lineLimit(1)
            }
        }
    }

    private func firstLine(_ text: String) -> String {
        let line = text.split(separator: "\n", omittingEmptySubsequences: false).first.map(String.init) ?? text
        return line == text ? text : line + " …"
    }
}

private extension UserDictListItem {
    var rowID: String { UserDictSettingsState.rowID(self) }
}

/// 追加・編集シート。スニペット（品詞 `スニペット`）の単語は複数行で入力できる
private struct UserDictEditSheet: View {
    @ObservedObject var model: UserDictModel
    let original: UserDictListItem?
    let close: () -> Void

    @State private var draft: UserDictSettingsState.Draft
    @State private var error: String?
    @State private var saving = false

    init(model: UserDictModel, original: UserDictListItem?, close: @escaping () -> Void) {
        self.model = model
        self.original = original
        self.close = close
        _draft = State(initialValue: original.map(UserDictSettingsState.Draft.init(item:)) ?? .init())
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(original == nil ? "語を追加" : "語を編集").font(.headline)
            TextField("読み（ひらがな）", text: $draft.reading).textFieldStyle(.roundedBorder)
            if draft.pos == UserDictSettingsState.snippetPos {
                TextEditor(text: $draft.surface).frame(height: 90)
                    .overlay(RoundedRectangle(cornerRadius: 4).stroke(Color.secondary.opacity(0.4)))
            } else {
                TextField("単語", text: $draft.surface).textFieldStyle(.roundedBorder)
            }
            Picker("品詞", selection: $draft.pos) {
                ForEach(model.state.posChoices(including: original?.pos), id: \.self) { Text($0).tag($0) }
            }
            TextField("コメント（任意）", text: $draft.comment).textFieldStyle(.roundedBorder)
            if let error { Text(error).font(.caption).foregroundColor(.red) }
            HStack {
                Spacer()
                Button("キャンセル", action: close).keyboardShortcut(.cancelAction)
                Button("保存") { save() }.keyboardShortcut(.defaultAction).disabled(saving)
            }
        }
        .padding()
        .frame(width: 440)
    }

    private func save() {
        saving = true
        Task { @MainActor in
            let target = original.map(UserDictSettingsState.key(for:))
            let problem = await model.save(draft, replacing: target)
            saving = false
            if let problem { error = problem } else { close() }
        }
    }
}
#endif
