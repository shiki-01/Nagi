#if os(macOS)
import NagiClient
import SwiftUI

/// 学習と抑制語の画面のモデル。学習した語は、利用者が一覧を開いたときだけ取得する。
@MainActor
final class LearningModel: ObservableObject {
    @Published var state = LearningSettingsState()
    @Published private(set) var message: String?

    private let supervisor: EngineSupervisor
    private let learnedPageSize: UInt32 = 50

    init(supervisor: EngineSupervisor) {
        self.supervisor = supervisor
    }

    func load() {
        Task { @MainActor [weak self] in await self?.reload() }
    }

    private func reload() async {
        do {
            let stats = try await supervisor.getLearningStats()
            let suppressed = try await supervisor.listSuppressed()
            state.apply(stats: stats)
            state.apply(suppressed: suppressed)
        } catch {
            message = StatusMessages.operationFailure("学習の状態を読み込む", error)
        }
    }

    /// 一覧を開いている間だけ true（閉じた後に届いた応答で語を再格納しないための印）
    private var learnedOpen = false
    /// 一覧の読み込みの世代。読み込み・検索語の変更・一覧を閉じるたびに進め、古い応答を捨てる
    private var learnedGeneration = 0
    private var queryTask: Task<Void, Never>?

    func openLearnedWords() {
        learnedOpen = true
        loadLearnedWords()
    }

    /// 学習済みの語の一覧を読み込む（`append` なら続きを足す）
    func loadLearnedWords(append: Bool = false) {
        guard learnedOpen else { return }
        queryTask?.cancel()
        learnedGeneration += 1
        let generation = learnedGeneration
        let query = state.learnedQuery.trimmingCharacters(in: .whitespacesAndNewlines)
        let offset = append ? UInt32(state.learnedWords.count) : 0
        Task { @MainActor [weak self] in
            guard let self else { return }
            do {
                let r = try await self.supervisor.listLearnedWords(
                    query: query.isEmpty ? nil : query, offset: offset, limit: self.learnedPageSize)
                // 閉じた・検索語が変わった・別の読み込みが始まった後の古い結果は捨てる
                guard self.learnedOpen, generation == self.learnedGeneration else { return }
                self.state.apply(learned: r, append: append)
            } catch {
                guard generation == self.learnedGeneration else { return }
                self.message = StatusMessages.operationFailure("学習済みの語を読み込む", error)
            }
        }
    }

    /// 検索欄のテキストが変わった: 旧結果を即座に消し（旧結果に別の検索語の続きを連結しない）、
    /// 入力が落ち着いたら先頭ページを読み直す
    func learnedQueryChanged() {
        guard learnedOpen else { return }
        queryTask?.cancel()
        learnedGeneration += 1
        state.clearLearnedWords()
        queryTask = Task { @MainActor [weak self] in
            try? await Task.sleep(nanoseconds: 250_000_000)
            guard !Task.isCancelled else { return }
            self?.loadLearnedWords()
        }
    }

    func closeLearnedWords() {
        learnedOpen = false
        queryTask?.cancel()
        learnedGeneration += 1
        state.clearLearnedWords()
    }

    func forgetLearnedWord(_ item: LearnedWordItem) {
        Task { @MainActor [weak self] in
            guard let self else { return }
            do {
                _ = try await self.supervisor.forgetLearnedWord(reading: item.reading, surface: item.surface)
                self.message = nil
                self.loadLearnedWords()
                await self.reload()
            } catch {
                self.message = StatusMessages.operationFailure("忘れさせる", error)
            }
        }
    }

    func clearLearning() {
        Task { @MainActor [weak self] in
            guard let self else { return }
            do {
                try await self.supervisor.clearLearning()
                self.message = "学習データを削除しました"
                // 学習語の一覧が開いていれば、古い語が残らないよう読み直す
                if self.learnedOpen {
                    self.state.clearLearnedWords()
                    self.loadLearnedWords()
                }
                await self.reload()
            } catch {
                self.message = StatusMessages.operationFailure("削除", error)
            }
        }
    }

    func addSuppressed() {
        if let problem = state.validateNew() {
            message = problem
            return
        }
        let item = state.newItem()
        Task { @MainActor [weak self] in
            guard let self else { return }
            do {
                try await self.supervisor.suppressCandidate(reading: item.reading, surface: item.surface)
                self.state.clearNewForm()
                self.message = nil
                await self.reload()
            } catch {
                self.message = StatusMessages.operationFailure("追加", error)
            }
        }
    }

    func removeSuppressed(_ item: SuppressedItem) {
        Task { @MainActor [weak self] in
            guard let self else { return }
            do {
                try await self.supervisor.unsuppressCandidate(reading: item.reading, surface: item.surface)
                self.message = nil
                await self.reload()
            } catch {
                self.message = StatusMessages.operationFailure("解除", error)
            }
        }
    }
}

struct LearningSettingsView: View {
    @ObservedObject var model: LearningModel
    @State private var confirmClear = false
    @State private var showLearned = false

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            GroupBox(label: Text("学習")) {
                VStack(alignment: .leading, spacing: 4) {
                    ForEach(model.state.summaryLines(), id: \.self) { Text($0) }
                    if model.state.stats == nil {
                        Text("状態を取得できません").foregroundColor(.secondary)
                    }
                    HStack {
                        Spacer()
                        Button("学習データを削除…", role: .destructive) { confirmClear = true }
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(4)
            }
            DisclosureGroup("学習済みの語を確認・削除", isExpanded: $showLearned) {
                VStack(alignment: .leading, spacing: 6) {
                    Text("入力した内容が表示されます。周りに人がいないときに開いてください")
                        .font(.caption).foregroundColor(.secondary)
                    TextField("読み・表記で検索", text: $model.state.learnedQuery)
                        .textFieldStyle(.roundedBorder)
                        .onSubmit { model.loadLearnedWords() }
                    Text("\(model.state.learnedTotal) 件").font(.caption).foregroundColor(.secondary)
                    List(model.state.learnedWords, id: \.id) { item in
                        HStack {
                            Text(item.reading).frame(width: 140, alignment: .leading)
                            Text("→ \(item.surface)")
                            Spacer()
                            Text("\(item.count) 回").foregroundColor(.secondary)
                            Button("削除") { model.forgetLearnedWord(item) }
                        }
                    }
                    .frame(minHeight: 140)
                    if model.state.learnedWords.count < model.state.learnedTotal {
                        Button("さらに読み込む") { model.loadLearnedWords(append: true) }
                    }
                }
                .padding(.top, 4)
            }
            .onChange(of: showLearned) { open in
                if open { model.openLearnedWords() } else { model.closeLearnedWords() }
            }
            .onChange(of: model.state.learnedQuery) { _ in model.learnedQueryChanged() }
            if let message = model.message {
                Text(message).font(.caption).foregroundColor(.orange).textSelection(.enabled)
            }
            Text("抑制語").font(.headline)
            Text("候補に出さない語です。読みと表記の組で登録します").font(.caption).foregroundColor(.secondary)
            HStack {
                TextField("読み", text: $model.state.newReading).textFieldStyle(.roundedBorder)
                TextField("表記", text: $model.state.newSurface).textFieldStyle(.roundedBorder)
                Button("追加") { model.addSuppressed() }
            }
            List(model.state.suppressed, id: \.id) { item in
                HStack {
                    Text(item.reading).frame(width: 140, alignment: .leading)
                    Text(item.surface)
                    Spacer()
                    Button("解除") { model.removeSuppressed(item) }
                }
            }
        }
        .padding()
        .confirmationDialog(
            "学習データをすべて削除しますか？", isPresented: $confirmClear, titleVisibility: .visible
        ) {
            Button("削除", role: .destructive) { model.clearLearning() }
        } message: {
            Text("変換の学習履歴とアプリごとの入力モードの記憶が消えます。元に戻せません")
        }
    }
}

private extension LearnedWordItem {
    var id: String { reading + "\u{1F}" + surface }
}

private extension SuppressedItem {
    var id: String { reading + "\u{1F}" + surface }
}
#endif
