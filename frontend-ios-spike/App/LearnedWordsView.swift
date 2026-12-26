import SwiftUI

// 学習済みの語の確認・個別削除（設定 › 学習と辞書）。
// 入力した内容が画面に出るため、この画面を開いたときだけコアから取得する。

struct NagiLearnedWordsView: View {
    @ObservedObject var model: NagiSettingsModel

    @State private var query = ""
    @State private var loadedQuery = ""
    @State private var items: [LearnedWordItem] = []
    @State private var total = 0
    @State private var loaded = false
    @State private var notice: String?
    /// 検索の連打で古い結果が新しい結果を上書きしないための世代
    @State private var generation = 0
    /// 入力中のデバウンス再読込タスク
    @State private var searchTask: Task<Void, Never>?

    private let pageSize = 50

    var body: some View {
        List {
            Section {
                TextField("読み・表記で検索", text: $query)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                    .onChange(of: query) { _ in scheduleReload() }
                    .onSubmit { reload() }
            } footer: {
                Text("入力した内容が表示されます。周りに人がいないときに開いてください。")
            }
            Section {
                ForEach(items, id: \.rowId) { item in
                    HStack {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(item.surface)
                            Text(item.reading).font(.caption).foregroundColor(.secondary)
                        }
                        Spacer()
                        Text("\(item.count) 回").font(.caption).foregroundColor(.secondary)
                    }
                    .swipeActions(edge: .trailing, allowsFullSwipe: true) {
                        Button("削除", role: .destructive) { forget(item) }
                    }
                }
                if items.count < total {
                    Button("さらに読み込む") { load(append: true) }
                }
                if loaded && items.isEmpty {
                    Text(query.isEmpty ? "学習した語はありません" : "該当する語はありません")
                        .foregroundColor(.secondary)
                }
            } header: {
                if loaded { Text("\(total) 件") }
            } footer: {
                if let notice = notice { Text(notice) }
            }
        }
        .navigationTitle("学習済みの語")
        .navigationBarTitleDisplayMode(.inline)
        .onAppear { reload() }
        .onDisappear {
            // 画面を離れたら進行中の検索を止め、内容を手元から捨てる
            searchTask?.cancel()
            searchTask = nil
            generation += 1
            items = []
            total = 0
            loaded = false
            loadedQuery = ""
        }
    }

    private func scheduleReload() {
        searchTask?.cancel()
        searchTask = Task { @MainActor in
            try? await Task.sleep(nanoseconds: 250_000_000)
            guard !Task.isCancelled else { return }
            reload()
        }
    }

    private func reload() {
        searchTask?.cancel()
        searchTask = nil
        load(append: false)
    }

    private func load(append: Bool) {
        let q = query.trimmingCharacters(in: .whitespacesAndNewlines)
        let effectiveAppend = append && q == loadedQuery
        if !effectiveAppend {
            searchTask?.cancel()
            searchTask = nil
        }
        generation += 1
        let mine = generation
        model.listLearnedWords(query: q, offset: effectiveAppend ? items.count : 0, limit: pageSize) { result in
            guard mine == generation else { return }
            guard let result = result else {
                notice = "学習済みの語を取得できませんでした"
                return
            }
            notice = nil
            loadedQuery = q
            items = effectiveAppend ? items + result.items : result.items
            total = Int(result.total)
            loaded = true
        }
    }

    private func forget(_ item: LearnedWordItem) {
        model.forgetLearnedWord(reading: item.reading, surface: item.surface) { ok in
            if ok {
                reload()
            } else {
                notice = "削除できませんでした"
            }
        }
    }
}

private extension LearnedWordItem {
    var rowId: String { reading + "\u{1F}" + surface }
}
