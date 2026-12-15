import SwiftUI

// ホームタブのデータ状況。辞書・モデルの有無とサイズ・場所、メモリ状況、LLM が使える見込みを表示する。
// 取り込み操作はホームタブの「取り込み」セクション（辞書のコピー・モデルのインポート）にある。
// 学習データ・ユーザー辞書の場所と全削除は設定タブ側にある。

/// バイト数の表示用整形（ContentView の private な formatBytes と重複させない別名）
enum NagiFormat {
    static func bytes(_ bytes: Int64) -> String {
        ByteCountFormatter().string(fromByteCount: bytes)
    }

    static func megabytes(_ mb: Double) -> String {
        String(format: "%.0f MB", mb)
    }
}

/// 辞書・モデルの配置状況のスナップショット（オンボーディングとホームのデータ欄で共有）
struct NagiDataSnapshot {
    var dictPath: String?
    var dictSource: String
    var dictSizeBytes: Int64
    var modelStatus: DataPaths.ModelStatus
    var modelFiles: [DataPaths.ModelFile]
    var usedModel: DataPaths.ModelFile?
    var styleModelStatus: DataPaths.ModelStatus = .noContainer
    var styleModelFiles: [DataPaths.ModelFile] = []
    var usedStyleModel: DataPaths.ModelFile? = nil
    var hasAppGroupContainer: Bool

    var hasDict: Bool { dictPath != nil }
    var hasModel: Bool { !modelFiles.isEmpty }
    var hasStyleModel: Bool { !styleModelFiles.isEmpty }

    static func load() -> NagiDataSnapshot {
        let store = SharedStore.shared
        let (dictPath, dictSource) = store.dictPath()
        let dictSize: Int64 = dictPath.flatMap {
            (try? FileManager.default.attributesOfItem(atPath: $0))?[.size] as? Int64
        } ?? 0
        let status = DataPaths.modelStatus(appGroupId: store.appGroupId)
        var files: [DataPaths.ModelFile] = []
        var used: DataPaths.ModelFile?
        if case .found(_, let found, _) = status {
            files = found
            used = DataPaths.selectModel(
                from: found,
                preferredName: DataPaths.preferredModelName(appGroupId: store.appGroupId),
                budgetMB: DataPaths.selectionBudgetMB(appGroupId: store.appGroupId)
            )
        }
        let styleStatus = DataPaths.styleModelStatus(appGroupId: store.appGroupId)
        var styleFiles: [DataPaths.ModelFile] = []
        var usedStyle: DataPaths.ModelFile?
        if case .found(_, let found, _) = styleStatus {
            styleFiles = found
            usedStyle = DataPaths.selectStyleModel(
                from: found,
                preferredName: DataPaths.preferredStyleModelName(appGroupId: store.appGroupId)
            )
        }
        return NagiDataSnapshot(
            dictPath: dictPath,
            dictSource: dictSource,
            dictSizeBytes: dictSize,
            modelStatus: status,
            modelFiles: files,
            usedModel: used,
            styleModelStatus: styleStatus,
            styleModelFiles: styleFiles,
            usedStyleModel: usedStyle,
            hasAppGroupContainer: store.containerURL != nil
        )
    }

    /// ファイル名からモデルの種類を推定する（zenz-v3.1-xsmall / zenz-v3.1-small）
    static func modelKind(fileName: String) -> String {
        let lower = fileName.lowercased()
        if lower.contains("xsmall") { return "xsmall" }
        if lower.contains("small") { return "small" }
        return "不明（ファイル名から判別できません）"
    }
}

/// ホームタブに埋め込む、辞書・モデル・メモリ・LLM の見込みのセクション群（List の中で使う）
struct NagiDataStatusSections: View {
    /// 値が変わったら再読み込みする（辞書のコピー・モデルのインポートのあとにホームが増やす）
    let reloadToken: Int

    /// LLM を読み込める最低限のメモリ上限（MB）の目安
    private static let llmMinBudgetMB: UInt64 = 150

    /// メモリ状況（計測）は開発者モードがオンのときだけ出す
    @ObservedObject private var developer = NagiDeveloperMode.shared
    @ObservedObject private var downloader = ModelDownloader.shared
    @State private var snapshot = NagiDataSnapshot.load()
    @State private var stats = MemoryProbe.getStats()
    @State private var budgetMB = MemoryProbe.processBudgetMB()

    var body: some View {
        Group {
            dictSection
            modelSection
            styleModelSection
            if developer.isEnabled { memorySection }
            llmSection
        }
        .onAppear { reload() }
        .onChange(of: reloadToken) { _ in reload() }
        .onChange(of: downloader.installedCount) { _ in reload() }
    }

    // MARK: - セクション

    private var dictSection: some View {
        Section("システム辞書") {
            if let path = snapshot.dictPath {
                statusRow("状態", "あり", ok: true)
                statusRow("サイズ", NagiFormat.bytes(snapshot.dictSizeBytes))
                statusRow("読み込み元", sourceLabel(snapshot.dictSource))
                pathText(path)
            } else {
                statusRow("状態", "なし", ok: false)
                Text("辞書がないと読みをそのまま返します（LLM も読み込まれません）")
                    .font(.caption)
                    .foregroundColor(.orange)
            }
        }
    }

    private var modelSection: some View {
        Section("変換モデル") {
            if snapshot.modelFiles.isEmpty {
                statusRow("状態", "なし", ok: false)
                Text(modelMissingReason())
                    .font(.caption)
                    .foregroundColor(.orange)
            } else {
                statusRow("状態", "あり（\(snapshot.modelFiles.count) 個）", ok: true)
                ForEach(snapshot.modelFiles, id: \.name) { file in
                    VStack(alignment: .leading, spacing: 2) {
                        HStack {
                            Text(file.name).font(.callout)
                            Spacer()
                            if file.name == snapshot.usedModel?.name {
                                Text("使用").font(.caption).foregroundColor(.green)
                            }
                        }
                        Text("種類: \(NagiDataSnapshot.modelKind(fileName: file.name)) / \(NagiFormat.bytes(file.sizeBytes))")
                            .font(.caption)
                            .foregroundColor(.secondary)
                    }
                }
                // 拡張のメモリ予算（拡張が一度でも起動していれば記録済みの値、なければ実測に基づく仮定値）で計算する。
                // ホストアプリ自身の上限（数 GB）ではない。Picker で明示選択した場合は選択が優先される
                Text(NagiModelRecommendation.summary(
                    budgetMB: DataPaths.selectionBudgetMB(appGroupId: SharedStore.shared.appGroupId),
                    available: snapshot.modelFiles
                ))
                .font(.caption)
                .foregroundColor(.secondary)
                if case .found(let dir, _, let source) = snapshot.modelStatus {
                    statusRow("読み込み元", sourceLabel(source))
                    pathText(dir)
                    if source == "local" {
                        Text("App Group が使えないため、このアプリ専用の領域に保存されています。キーボード拡張からは見えません")
                            .font(.caption)
                            .foregroundColor(.orange)
                    }
                }
            }
            ForEach(NagiModelCatalog.items(of: .conversion)) { item in
                NagiModelDownloadRow(item: item, installed: snapshot.modelFiles.contains { $0.name == item.fileName })
            }
        }
    }

    private var styleModelSection: some View {
        Section("スタイル変換モデル（任意）") {
            if snapshot.styleModelFiles.isEmpty {
                statusRow("状態", "なし")
                Text("スタイル変換（Qwen2.5-1.5B-Instruct / 0.5B などの指示追従 GGUF）を使う場合は、下の「ダウンロード」、または「取り込み」の「スタイルモデルをインポート」で追加してください。未配置でも通常の変換動作には影響しません。")
                    .font(.caption)
                    .foregroundColor(.secondary)
            } else {
                statusRow("状態", "あり（\(snapshot.styleModelFiles.count) 個）", ok: true)
                ForEach(snapshot.styleModelFiles, id: \.name) { file in
                    VStack(alignment: .leading, spacing: 2) {
                        HStack {
                            Text(file.name).font(.callout)
                            Spacer()
                            if file.name == snapshot.usedStyleModel?.name {
                                Text("使用").font(.caption).foregroundColor(.green)
                            }
                        }
                        Text("種類: \(DataPaths.styleModelKind(fileName: file.name)) / \(NagiFormat.bytes(file.sizeBytes))")
                            .font(.caption)
                            .foregroundColor(.secondary)
                    }
                }
                if case .found(let dir, _, let source) = snapshot.styleModelStatus {
                    statusRow("読み込み元", sourceLabel(source))
                    pathText(dir)
                    if source == "local" {
                        Text("App Group が使えないため、このアプリ専用の領域に保存されています。キーボード拡張からは見えません")
                            .font(.caption)
                            .foregroundColor(.orange)
                    }
                }
            }
            ForEach(NagiModelCatalog.items(of: .style)) { item in
                NagiModelDownloadRow(item: item, installed: snapshot.styleModelFiles.contains { $0.name == item.fileName })
            }
        }
    }

    private var memorySection: some View {
        Section("メモリ状況（このアプリ）") {
            statusRow("使用中", NagiFormat.megabytes(stats.physFootprintMB))
            statusRow("あと使える量", NagiFormat.megabytes(stats.availableMemoryMB))
            statusRow("上限の推定", "\(budgetMB) MB")
            Button("再計測") { reload() }
                .buttonStyle(.borderless)
            Text("キーボード拡張はこのアプリより厳しい上限（実機で約 177MB）で動きます。拡張側の実測値は診断ログや実機計測で確認してください。")
                .font(.caption)
                .foregroundColor(.secondary)
        }
    }

    private var llmSection: some View {
        let verdict = llmVerdict()
        return Section("LLM が使える見込み") {
            HStack(alignment: .top) {
                Image(systemName: verdict.ok ? "checkmark.circle.fill" : "exclamationmark.triangle.fill")
                    .foregroundColor(verdict.ok ? .green : .orange)
                Text(verdict.message).font(.callout)
            }
            Text("判定: 辞書あり・モデルあり・メモリ上限の推定が \(Self.llmMinBudgetMB) MB 以上。実際に使えるかは、拡張が起動時に空きメモリを見て決めます。フルアクセスがオフの場合の機能は端末により異なる場合があり、辞書とモデルの利用に許可が必要になる場合があります。")
                .font(.caption)
                .foregroundColor(.secondary)
        }
    }

    // MARK: - 部品

    private func statusRow(_ title: String, _ value: String, ok: Bool? = nil) -> some View {
        HStack {
            Text(title)
            Spacer()
            if let ok = ok {
                Image(systemName: ok ? "checkmark.circle.fill" : "xmark.circle.fill")
                    .foregroundColor(ok ? .green : .red)
            }
            Text(value).foregroundColor(.secondary)
        }
    }

    private func pathText(_ path: String) -> some View {
        Text(path)
            .font(.system(.caption2, design: .monospaced))
            .foregroundColor(.secondary)
            .textSelection(.enabled)
    }

    private func sourceLabel(_ source: String) -> String {
        switch source {
        case "appgroup": return "App Group（拡張と共有）"
        case "bundle": return "アプリに同梱"
        case "local": return "このアプリ専用の領域"
        default: return source
        }
    }

    private func modelMissingReason() -> String {
        switch snapshot.modelStatus {
        case .noContainer:
            return "App Group コンテナが取得できません。「取り込み」の「モデルをインポート」でこのアプリ専用の領域には置けますが、拡張からは見えません"
        case .noModelsDir(let path):
            return "\(path) がありません。「取り込み」の「モデルをインポート」で .gguf を選んでください"
        case .noGGUF(let path):
            return "\(path) に .gguf がありません。「取り込み」の「モデルをインポート」で選んでください"
        case .found:
            return ""
        }
    }

    private func llmVerdict() -> (ok: Bool, message: String) {
        if !snapshot.hasDict {
            return (false, "辞書がないため LLM は読み込まれません。先に辞書を取り込んでください")
        }
        if !snapshot.hasModel {
            return (false, "モデルがありません。辞書のみで変換します")
        }
        if budgetMB < Self.llmMinBudgetMB {
            return (false, "メモリ上限の推定が \(budgetMB) MB で、\(Self.llmMinBudgetMB) MB に届きません。LLM は使えない見込みです（辞書のみで変換します）")
        }
        return (true, "使える見込みです（上限の推定 \(budgetMB) MB）")
    }

    private func reload() {
        snapshot = NagiDataSnapshot.load()
        stats = MemoryProbe.getStats()
        budgetMB = MemoryProbe.processBudgetMB()
    }
}

/// カタログのモデル 1 件の行: 取得済みの表示・ダウンロード（進捗とキャンセル）・配布ページへのリンク
struct NagiModelDownloadRow: View {
    let item: NagiModelItem
    /// すでに配置済み（再取得もできる）
    let installed: Bool

    @ObservedObject private var downloader = ModelDownloader.shared

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text(item.displayName).font(.callout)
                Spacer()
                if installed {
                    Text("取得済み").font(.caption).foregroundColor(.green)
                }
            }
            Text("\(item.sizeLabel) / \(item.license)")
                .font(.caption)
                .foregroundColor(.secondary)
            switch downloader.state(of: item) {
            case .downloading(let fraction):
                if let fraction {
                    ProgressView(value: fraction)
                    Text("ダウンロード中 \(Int(fraction * 100))%")
                        .font(.caption)
                        .foregroundColor(.secondary)
                } else {
                    ProgressView()
                }
                Button("キャンセル", role: .destructive) { downloader.cancel(item) }
                    .buttonStyle(.borderless)
            case .verifying:
                HStack {
                    ProgressView()
                    Text("SHA-256 を検証しています").font(.caption)
                }
            case .idle, .failed:
                Button(installed ? "再ダウンロード" : "ダウンロード") {
                    Task { await downloader.download(item) }
                }
                .buttonStyle(.borderless)
                if case .failed(let message) = downloader.state(of: item) {
                    Text(message).font(.caption).foregroundColor(.red)
                }
            }
            Link("配布ページを開く", destination: item.pageURL)
                .font(.caption)
        }
    }
}
