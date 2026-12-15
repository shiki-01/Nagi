import Foundation

/// 設定画面の「モデル」タブに並べる取得対象（辞書と変換モデル 2 種・スタイル変換モデル 2 種）。OS 非依存（テスト可能）。
/// URL・ファイル名・SHA-256 の正は `core/datafetch/src/model.rs`。取得・検証・配置は同梱の `imserver` が行い、
/// ここは表示用の情報と `imserver` の引数だけを持つ（取得ロジックはフロントに持ち込まない）
struct ModelCatalogEntry: Equatable, Identifiable {
    enum Kind: Equatable {
        /// システム辞書（Mozc OSS）。英語語彙・カタカナ語データも併せて入る
        case dictionary
        /// 変換モデル（zenz）。`--install-data --model <name>`
        case conversion(model: String)
        /// スタイル変換モデル（Qwen2.5-Instruct）。`--install-style-model --preset <name>`
        case style(preset: String)
    }

    let id: String
    let kind: Kind
    let title: String
    let summary: String
    let sizeLabel: String
    let license: String
    /// データディレクトリ内の配置先（相対パス）。ここにファイルがあれば取得済み
    let relativePath: String
    /// 直接ダウンロードの URL（複数ファイルを組み立てる辞書は無し）
    let downloadURL: URL?
    let pageURL: URL
    /// 配置後のファイルの SHA-256（辞書は複数ファイルのため無し）
    let sha256: String?

    var isStyleModel: Bool {
        if case .style = kind { return true }
        return false
    }

    /// 取得済みか（配置先にファイルがあるか）
    func isInstalled(
        dataDir: String,
        fileExists: (String) -> Bool = { FileManager.default.fileExists(atPath: $0) }
    ) -> Bool {
        fileExists(dataDir + "/" + relativePath)
    }

    /// `imserver` に渡す引数
    func installArguments(dataDir: String) -> [String] {
        switch kind {
        case .dictionary:
            return ["--install-data", "--data-dir", dataDir, "--model", "none"]
        case .conversion(let model):
            return ["--install-data", "--data-dir", dataDir, "--model", model]
        case .style(let preset):
            return ["--install-style-model", "--data-dir", dataDir, "--preset", preset]
        }
    }
}

enum ModelCatalog {
    private static func url(_ string: String) -> URL {
        // 定数の URL のみ。誤りはテストで検出する
        URL(string: string)!
    }

    static let entries: [ModelCatalogEntry] = [
        ModelCatalogEntry(
            id: "dictionary",
            kind: .dictionary,
            title: "辞書（Mozc OSS）",
            summary: "漢字変換の元になる辞書。英語の語彙・カタカナ語の原語データも一緒に入ります",
            sizeLabel: "取得後に組み立て",
            license: "Mozc OSS 辞書（BSD 系）",
            relativePath: "dict/nagi-dict.bin",
            downloadURL: nil,
            pageURL: url("https://github.com/google/mozc/tree/master/src/data/dictionary_oss"),
            sha256: nil),
        ModelCatalogEntry(
            id: "zenz-small",
            kind: .conversion(model: "small"),
            title: "変換モデル（標準・推奨）zenz-v3.1-small",
            summary: "既定の変換モデル。辞書が無ければ辞書も一緒に入ります",
            sizeLabel: "約 70 MB",
            license: "CC BY-SA 4.0",
            relativePath: "models/zenz-v3.1-small-Q5_K_M.gguf",
            downloadURL: url(
                "https://huggingface.co/Miwa-Keita/zenz-v3.1-small-gguf/resolve/ddf6e44b2e05ab7ea9a3e31559c5e7948761365c/ggml-model-Q5_K_M.gguf"
            ),
            pageURL: url("https://huggingface.co/Miwa-Keita/zenz-v3.1-small-gguf"),
            sha256: "4de930c06bef8c263aa1aa40684af206db4ce1b96375b3b8ed0ea508e0b14f6c"),
        ModelCatalogEntry(
            id: "zenz-xsmall",
            kind: .conversion(model: "xsmall"),
            title: "変換モデル（軽量）zenz-v3.1-xsmall",
            summary: "メモリや容量を節約したいとき向けの軽量版。辞書が無ければ辞書も一緒に入ります",
            sizeLabel: "約 20 MB",
            license: "CC BY-SA 4.0",
            relativePath: "models/zenz-v3.1-xsmall-Q5_K_M.gguf",
            downloadURL: url(
                "https://huggingface.co/Miwa-Keita/zenz-v3.1-xsmall-gguf/resolve/5c0c4db8c8cc66a6ef01520475bebd56b41f6236/ggml-model-Q5_K_M.gguf"
            ),
            pageURL: url("https://huggingface.co/Miwa-Keita/zenz-v3.1-xsmall-gguf"),
            sha256: "189638370c43292fd54ba5e83854b24887ddd57e8914e19095514e663f60c7f5"),
        ModelCatalogEntry(
            id: "style-standard",
            kind: .style(preset: "standard"),
            title: "スタイル変換モデル（標準）Qwen2.5-1.5B-Instruct",
            summary: "文体の言い換え（スタイル変換）に使う標準のモデル",
            sizeLabel: "約 1.04 GB",
            license: "Apache-2.0",
            relativePath: "models/qwen2.5-1.5b-instruct-q4_k_m.gguf",
            downloadURL: url(
                "https://huggingface.co/Qwen/Qwen2.5-1.5B-Instruct-GGUF/resolve/main/qwen2.5-1.5b-instruct-q4_k_m.gguf"
            ),
            pageURL: url("https://huggingface.co/Qwen/Qwen2.5-1.5B-Instruct-GGUF"),
            sha256: "6a1a2eb6d15622bf3c96857206351ba97e1af16c30d7a74ee38970e434e9407e"),
        ModelCatalogEntry(
            id: "style-light",
            kind: .style(preset: "light"),
            title: "スタイル変換モデル（軽量）Qwen2.5-0.5B-Instruct",
            summary: "スタイル変換の軽量版。標準より小さく速い代わりに、言い換えの質は下がります",
            sizeLabel: "約 469 MB",
            license: "Apache-2.0",
            relativePath: "models/qwen2.5-0.5b-instruct-q4_k_m.gguf",
            downloadURL: url(
                "https://huggingface.co/Qwen/Qwen2.5-0.5B-Instruct-GGUF/resolve/main/qwen2.5-0.5b-instruct-q4_k_m.gguf"
            ),
            pageURL: url("https://huggingface.co/Qwen/Qwen2.5-0.5B-Instruct-GGUF"),
            sha256: "74a4da8c9fdbcd15bd1f6d01d621410d31c6fc00986f5eb687824e7b93d7a9db"),
    ]

    /// 入力メニュー・初回案内の既定の取得（辞書 + `zenz-v3.1-small`）
    static var recommended: ModelCatalogEntry { entries[1] }
}
