import Foundation

/// ホームの「ダウンロード」ボタンで取得できるモデルの一覧（純粋なデータ。UI・通信・ファイル操作には依存しない）。
/// URL・ファイル名・SHA-256 は `core/datafetch/src/model.rs` の定義と一致させる（唯一の正はそちら）。
struct NagiModelItem: Identifiable, Equatable {
    enum Kind: Equatable {
        case conversion
        case style
    }

    let id: String
    let kind: Kind
    let displayName: String
    /// App Group の `data/models/` に置くときのファイル名
    let fileName: String
    let sizeLabel: String
    let license: String
    let downloadURL: URL
    let pageURL: URL
    /// 小文字 16 進 64 桁
    let sha256: String
}

enum NagiModelCatalog {
    private static func url(_ string: String) -> URL {
        guard let url = URL(string: string) else { preconditionFailure("不正な URL: \(string)") }
        return url
    }

    static let all: [NagiModelItem] = [
        NagiModelItem(
            id: "zenz-v3.1-small",
            kind: .conversion,
            displayName: "zenz-v3.1-small（標準推奨）",
            fileName: "zenz-v3.1-small-Q5_K_M.gguf",
            sizeLabel: "約 70MB",
            license: "CC BY-SA 4.0",
            downloadURL: url("https://huggingface.co/Miwa-Keita/zenz-v3.1-small-gguf/resolve/ddf6e44b2e05ab7ea9a3e31559c5e7948761365c/ggml-model-Q5_K_M.gguf"),
            pageURL: url("https://huggingface.co/Miwa-Keita/zenz-v3.1-small-gguf"),
            sha256: "4de930c06bef8c263aa1aa40684af206db4ce1b96375b3b8ed0ea508e0b14f6c"
        ),
        NagiModelItem(
            id: "zenz-v3.1-xsmall",
            kind: .conversion,
            displayName: "zenz-v3.1-xsmall（軽量）",
            fileName: "zenz-v3.1-xsmall-Q5_K_M.gguf",
            sizeLabel: "約 20MB",
            license: "CC BY-SA 4.0",
            downloadURL: url("https://huggingface.co/Miwa-Keita/zenz-v3.1-xsmall-gguf/resolve/5c0c4db8c8cc66a6ef01520475bebd56b41f6236/ggml-model-Q5_K_M.gguf"),
            pageURL: url("https://huggingface.co/Miwa-Keita/zenz-v3.1-xsmall-gguf"),
            sha256: "189638370c43292fd54ba5e83854b24887ddd57e8914e19095514e663f60c7f5"
        ),
        NagiModelItem(
            id: "qwen2.5-1.5b-instruct",
            kind: .style,
            displayName: "Qwen2.5-1.5B-Instruct（標準）",
            fileName: "qwen2.5-1.5b-instruct-q4_k_m.gguf",
            sizeLabel: "約 1.04GB",
            license: "Apache-2.0",
            downloadURL: url("https://huggingface.co/Qwen/Qwen2.5-1.5B-Instruct-GGUF/resolve/main/qwen2.5-1.5b-instruct-q4_k_m.gguf"),
            pageURL: url("https://huggingface.co/Qwen/Qwen2.5-1.5B-Instruct-GGUF"),
            sha256: "6a1a2eb6d15622bf3c96857206351ba97e1af16c30d7a74ee38970e434e9407e"
        ),
        NagiModelItem(
            id: "qwen2.5-0.5b-instruct",
            kind: .style,
            displayName: "Qwen2.5-0.5B-Instruct（軽量）",
            fileName: "qwen2.5-0.5b-instruct-q4_k_m.gguf",
            sizeLabel: "約 469MB",
            license: "Apache-2.0",
            downloadURL: url("https://huggingface.co/Qwen/Qwen2.5-0.5B-Instruct-GGUF/resolve/main/qwen2.5-0.5b-instruct-q4_k_m.gguf"),
            pageURL: url("https://huggingface.co/Qwen/Qwen2.5-0.5B-Instruct-GGUF"),
            sha256: "74a4da8c9fdbcd15bd1f6d01d621410d31c6fc00986f5eb687824e7b93d7a9db"
        ),
    ]

    static func items(of kind: NagiModelItem.Kind) -> [NagiModelItem] {
        all.filter { $0.kind == kind }
    }
}
