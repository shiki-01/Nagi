#if os(macOS)
import NagiClient
import SwiftUI

/// 学習と抑制語の画面のモデル。学習した語・入力内容は取得せず、件数と時刻だけを扱う。
@MainActor
final class LearningModel: ObservableObject {
    @Published var state = LearningSettingsState()
    @Published private(set) var message: String?

    private let supervisor: EngineSupervisor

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

    func clearLearning() {
        Task { @MainActor [weak self] in
            guard let self else { return }
            do {
                try await self.supervisor.clearLearning()
                self.message = "学習データを削除しました"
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

private extension SuppressedItem {
    var id: String { reading + "\u{1F}" + surface }
}
#endif
