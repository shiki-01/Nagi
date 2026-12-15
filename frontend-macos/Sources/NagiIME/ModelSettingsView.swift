#if os(macOS)
import AppKit
import SwiftUI

/// 「モデル」タブのモデル。取得の実行は `NagiIMEContext.installData`（同梱 `imserver` の `--install-data` /
/// `--install-style-model`）に任せ、ここは配置の有無と実行中の項目だけを持つ。メインスレッドからのみ使う
@MainActor
final class ModelDownloadsModel: ObservableObject {
    @Published private(set) var installedIDs: Set<String> = []
    /// ダウンロード実行中の項目（同時に 1 つだけ）
    @Published private(set) var installingID: String?
    @Published private(set) var message: String?

    /// データディレクトリが分からない（取得できない）
    var isUnavailable: Bool {
        NagiIMEContext.shared?.dataDir == nil || NagiIMEContext.shared?.engineURL == nil
    }

    /// 配置の有無を読み直す
    func refresh() {
        guard let dataDir = NagiIMEContext.shared?.dataDir else {
            installedIDs = []
            return
        }
        installedIDs = Set(
            ModelCatalog.entries.filter { $0.isInstalled(dataDir: dataDir) }.map(\.id))
    }

    func download(_ entry: ModelCatalogEntry) {
        guard installingID == nil, let context = NagiIMEContext.shared else { return }
        installingID = entry.id
        message = "\(entry.title) をダウンロードしています。進み具合は画面の通知に出ます"
        Task { @MainActor [weak self] in
            let outcome = await context.installData(entry)
            guard let self else { return }
            self.installingID = nil
            self.refresh()
            switch outcome {
            case .succeeded:
                self.message = "\(entry.title) を入れました"
            case .busy:
                self.message = "別のダウンロードが進行中です。終わってからもう一度お試しください"
            case .failed:
                self.message = "\(entry.title) を入れられませんでした（通知の内容を確認してください）"
            }
        }
    }
}

struct ModelSettingsView: View {
    @ObservedObject var model: ModelDownloadsModel

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 12) {
                Text("辞書とモデルは配布元から直接この Mac に取得します（Nagi は再配布しません）。取得時に SHA-256 を検証します。")
                    .font(.caption).foregroundColor(.secondary)
                if model.isUnavailable {
                    Text("変換エンジンの場所が分からないため、ここからは取得できません。下の配布ページから手動で入手できます")
                        .font(.caption).foregroundColor(.orange)
                }
                if let message = model.message {
                    Text(message).font(.caption).foregroundColor(.orange).textSelection(.enabled)
                }
                ForEach(ModelCatalog.entries) { entry in
                    row(entry)
                }
            }
            .padding()
        }
        .onAppear { model.refresh() }
    }

    private func row(_ entry: ModelCatalogEntry) -> some View {
        let installed = model.installedIDs.contains(entry.id)
        let installing = model.installingID == entry.id
        return GroupBox {
            VStack(alignment: .leading, spacing: 6) {
                HStack {
                    Text(entry.title).font(.headline)
                    Spacer()
                    Text(installed ? "取得済み" : "未取得")
                        .font(.caption)
                        .foregroundColor(installed ? .green : .secondary)
                }
                Text(entry.summary).font(.caption).foregroundColor(.secondary)
                Text("サイズ: \(entry.sizeLabel) / ライセンス: \(entry.license)")
                    .font(.caption).foregroundColor(.secondary)
                if let sha256 = entry.sha256 {
                    Text("配置先: \(entry.relativePath)\nSHA-256: \(sha256)")
                        .font(.system(.caption2, design: .monospaced))
                        .foregroundColor(.secondary)
                        .textSelection(.enabled)
                }
                HStack {
                    Button(installing ? "ダウンロード中…" : (installed ? "再取得・更新" : "ダウンロード")) {
                        model.download(entry)
                    }
                    .disabled(model.installingID != nil || model.isUnavailable)
                    Spacer()
                    if let downloadURL = entry.downloadURL {
                        Link("直接ダウンロード", destination: downloadURL)
                    }
                    Link("配布ページを開く", destination: entry.pageURL)
                }
                .font(.caption)
            }
            .padding(4)
        }
    }
}
#endif
