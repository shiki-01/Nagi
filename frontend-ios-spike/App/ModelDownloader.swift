import Foundation

/// ホームの「ダウンロード」ボタンから、カタログのモデルを取得する（本体アプリだけが通信する。
/// 標準の URLSession（OS の TLS）だけを使うので、独自の暗号化はなく `ITSAppUsesNonExemptEncryption=false` のまま）。
/// 流れ: `data/models/<ファイル名>.partial` へ取得 → SHA-256 検証 → 原子的に配置。
/// 失敗・キャンセル時は `.partial` を消し、すでにあるモデルは変えない。アプリが前面にある間の取得（バックグラウンド転送はしない）
@MainActor
final class ModelDownloader: ObservableObject {
    static let shared = ModelDownloader()

    enum State: Equatable {
        case idle
        /// 進捗 0...1。合計サイズが不明なら nil
        case downloading(Double?)
        case verifying
        case failed(String)
    }

    /// モデル id → 状態（載っていなければ idle）
    @Published private(set) var states: [String: State] = [:]
    /// 配置が済むたびに増える（表示側が配置状況を読み直す合図）
    @Published private(set) var installedCount = 0

    private var tasks: [String: URLSessionDownloadTask] = [:]

    private init() {}

    func state(of item: NagiModelItem) -> State {
        states[item.id] ?? .idle
    }

    func cancel(_ item: NagiModelItem) {
        tasks[item.id]?.cancel()
    }

    func download(_ item: NagiModelItem) async {
        switch state(of: item) {
        case .downloading, .verifying: return
        case .idle, .failed: break
        }
        let store = SharedStore.shared
        // App Group が取れなければ、このアプリ専用の領域に置く（キーボード拡張からは見えない。取り込みと同じ扱い）
        guard let modelsDir = store.containerURL?.appendingPathComponent("data/models", isDirectory: true)
            ?? DataPaths.hostLocalModelsDir() else {
            states[item.id] = .failed("モデルの保存先（App Group / Application Support）を取得できません")
            return
        }
        let inAppGroup = store.containerURL != nil
        let appGroupId = store.appGroupId
        let fm = FileManager.default
        let destURL = modelsDir.appendingPathComponent(item.fileName)
        let partialURL = modelsDir.appendingPathComponent(item.fileName + ".partial")

        states[item.id] = .downloading(nil)
        do {
            try fm.createDirectory(at: modelsDir, withIntermediateDirectories: true)
            try? fm.removeItem(at: partialURL)

            let itemId = item.id
            let delegate = ModelDownloadDelegate(partialURL: partialURL) { [weak self] fraction in
                Task { @MainActor in
                    guard let self, case .downloading = self.states[itemId] else { return }
                    self.states[itemId] = .downloading(fraction)
                }
            }
            let queue = OperationQueue()
            queue.maxConcurrentOperationCount = 1
            let session = URLSession(configuration: .default, delegate: delegate, delegateQueue: queue)
            defer { session.finishTasksAndInvalidate() }
            // 圧縮の自動展開を避け、配布元のバイト列そのものを受け取る（SHA-256 はそれに対するもの）
            var request = URLRequest(url: item.downloadURL)
            request.setValue("identity", forHTTPHeaderField: "Accept-Encoding")
            let task = session.downloadTask(with: request)
            tasks[item.id] = task
            defer { tasks[item.id] = nil }
            try await delegate.run(task)

            states[item.id] = .verifying
            let partialCopy = partialURL
            let actual = await Task.detached(priority: .utility) {
                OptionalData.sha256Hex(of: partialCopy)
            }.value
            guard actual == item.sha256 else {
                throw ModelDownloadError.checksumMismatch(String((actual ?? "読めません").prefix(12)))
            }

            // 検証に通ってから最終の場所へ置く（既存ファイルは置換が成功するまで温存される）
            if fm.fileExists(atPath: destURL.path) {
                _ = try fm.replaceItemAt(destURL, withItemAt: partialURL)
            } else {
                try fm.moveItem(at: partialURL, to: destURL)
            }
            afterInstall(item, appGroupId: appGroupId, inAppGroup: inAppGroup)
            states[item.id] = .idle
            installedCount += 1
        } catch {
            try? fm.removeItem(at: partialURL)
            if Self.isCancellation(error) {
                states[item.id] = .idle
            } else {
                states[item.id] = .failed(error.localizedDescription)
            }
        }
    }

    /// 取り込み（ContentView.importModel）と同じ後処理
    private func afterInstall(_ item: NagiModelItem, appGroupId: String, inAppGroup: Bool) {
        switch item.kind {
        case .style:
            DataPaths.registerStyleModelName(item.fileName, appGroupId: appGroupId)
            DataPaths.setPreferredStyleModelName(item.fileName, appGroupId: appGroupId)
        case .conversion:
            // コアは辞書が無いと LLM を読み込まないので、辞書も App Group に揃える（失敗しても取得自体は成功）
            if inAppGroup { _ = try? DataPaths.ensureDictInAppGroup(appGroupId: appGroupId) }
            GlideIndexBuilder.shared.dictionaryChanged()
        }
    }

    private static func isCancellation(_ error: Error) -> Bool {
        if error is CancellationError { return true }
        return (error as? URLError)?.code == .cancelled
    }
}

enum ModelDownloadError: LocalizedError {
    case http(Int)
    case checksumMismatch(String)

    var errorDescription: String? {
        switch self {
        case .http(let code): return "配布元がエラーを返しました（HTTP \(code)）"
        case .checksumMismatch(let actual):
            return "SHA-256 が一致しません（実際: \(actual)…）。ダウンロードをやり直してください"
        }
    }
}

/// 1 回のダウンロードの URLSession デリゲート。コールバックは直列のデリゲートキューで呼ばれる
private final class ModelDownloadDelegate: NSObject, URLSessionDownloadDelegate, @unchecked Sendable {
    private let partialURL: URL
    private let onProgress: @Sendable (Double?) -> Void
    private var continuation: CheckedContinuation<Void, Error>?
    /// 取得物を `.partial` へ移せなかった理由（完了通知で報告する）
    private var failure: Error?

    init(partialURL: URL, onProgress: @escaping @Sendable (Double?) -> Void) {
        self.partialURL = partialURL
        self.onProgress = onProgress
    }

    /// 取得を始め、完了（成功・失敗・キャンセル）まで待つ。継続はタスク開始前に設定する
    func run(_ task: URLSessionDownloadTask) async throws {
        try await withCheckedThrowingContinuation { (cont: CheckedContinuation<Void, Error>) in
            continuation = cont
            task.resume()
        }
    }

    func urlSession(
        _ session: URLSession, downloadTask: URLSessionDownloadTask,
        didWriteData bytesWritten: Int64, totalBytesWritten: Int64, totalBytesExpectedToWrite: Int64
    ) {
        if totalBytesExpectedToWrite > 0 {
            onProgress(min(1, Double(totalBytesWritten) / Double(totalBytesExpectedToWrite)))
        } else {
            onProgress(nil)
        }
    }

    // 一時ファイルはこのメソッドが戻ると消えるので、ここで同期的に移す
    func urlSession(_ session: URLSession, downloadTask: URLSessionDownloadTask, didFinishDownloadingTo location: URL) {
        if let http = downloadTask.response as? HTTPURLResponse, http.statusCode != 200 {
            failure = ModelDownloadError.http(http.statusCode)
            return
        }
        do {
            try? FileManager.default.removeItem(at: partialURL)
            try FileManager.default.moveItem(at: location, to: partialURL)
        } catch {
            failure = error
        }
    }

    func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
        guard let cont = continuation else { return }
        continuation = nil
        if let error = error ?? failure {
            cont.resume(throwing: error)
        } else {
            cont.resume()
        }
    }
}
