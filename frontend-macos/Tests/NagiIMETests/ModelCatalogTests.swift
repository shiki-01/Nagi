import Foundation
import XCTest

@testable import NagiIME

final class ModelCatalogTests: XCTestCase {
    private func entry(_ id: String) -> ModelCatalogEntry {
        ModelCatalog.entries.first { $0.id == id }!
    }

    func testCatalogHasDictionaryAndFourModels() {
        XCTAssertEqual(
            ModelCatalog.entries.map(\.id),
            ["dictionary", "zenz-small", "zenz-xsmall", "style-standard", "style-light"])
        XCTAssertEqual(Set(ModelCatalog.entries.map(\.id)).count, ModelCatalog.entries.count)
        XCTAssertEqual(ModelCatalog.recommended.id, "zenz-small")
    }

    func testInstallArguments() {
        XCTAssertEqual(
            entry("dictionary").installArguments(dataDir: "/d"),
            ["--install-data", "--data-dir", "/d", "--model", "none"])
        XCTAssertEqual(
            entry("zenz-small").installArguments(dataDir: "/d"),
            ["--install-data", "--data-dir", "/d", "--model", "small"])
        XCTAssertEqual(
            entry("zenz-xsmall").installArguments(dataDir: "/d"),
            ["--install-data", "--data-dir", "/d", "--model", "xsmall"])
        XCTAssertEqual(
            entry("style-standard").installArguments(dataDir: "/d"),
            ["--install-style-model", "--data-dir", "/d", "--preset", "standard"])
        XCTAssertEqual(
            entry("style-light").installArguments(dataDir: "/d"),
            ["--install-style-model", "--data-dir", "/d", "--preset", "light"])
        XCTAssertFalse(entry("zenz-small").isStyleModel)
        XCTAssertTrue(entry("style-light").isStyleModel)
    }

    /// `core/datafetch/src/model.rs` の定義との一致（URL・SHA-256・配置先）
    func testDownloadURLsAndChecksums() {
        XCTAssertEqual(
            entry("zenz-small").downloadURL?.absoluteString,
            "https://huggingface.co/Miwa-Keita/zenz-v3.1-small-gguf/resolve/ddf6e44b2e05ab7ea9a3e31559c5e7948761365c/ggml-model-Q5_K_M.gguf"
        )
        XCTAssertEqual(
            entry("zenz-xsmall").downloadURL?.absoluteString,
            "https://huggingface.co/Miwa-Keita/zenz-v3.1-xsmall-gguf/resolve/5c0c4db8c8cc66a6ef01520475bebd56b41f6236/ggml-model-Q5_K_M.gguf"
        )
        XCTAssertEqual(
            entry("style-standard").downloadURL?.absoluteString,
            "https://huggingface.co/Qwen/Qwen2.5-1.5B-Instruct-GGUF/resolve/main/qwen2.5-1.5b-instruct-q4_k_m.gguf"
        )
        XCTAssertEqual(
            entry("style-light").downloadURL?.absoluteString,
            "https://huggingface.co/Qwen/Qwen2.5-0.5B-Instruct-GGUF/resolve/main/qwen2.5-0.5b-instruct-q4_k_m.gguf"
        )
        XCTAssertEqual(
            entry("zenz-small").sha256,
            "4de930c06bef8c263aa1aa40684af206db4ce1b96375b3b8ed0ea508e0b14f6c")
        XCTAssertEqual(
            entry("zenz-xsmall").sha256,
            "189638370c43292fd54ba5e83854b24887ddd57e8914e19095514e663f60c7f5")
        XCTAssertEqual(
            entry("style-standard").sha256,
            "6a1a2eb6d15622bf3c96857206351ba97e1af16c30d7a74ee38970e434e9407e")
        XCTAssertEqual(
            entry("style-light").sha256,
            "74a4da8c9fdbcd15bd1f6d01d621410d31c6fc00986f5eb687824e7b93d7a9db")
        XCTAssertEqual(entry("zenz-small").relativePath, "models/zenz-v3.1-small-Q5_K_M.gguf")
        XCTAssertEqual(entry("style-light").relativePath, "models/qwen2.5-0.5b-instruct-q4_k_m.gguf")
        XCTAssertNil(entry("dictionary").downloadURL)
    }

    func testPageURLsAreHuggingFaceRepositories() {
        for e in ModelCatalog.entries where e.id != "dictionary" {
            XCTAssertEqual(e.pageURL.host, "huggingface.co")
            XCTAssertTrue(e.downloadURL!.absoluteString.hasPrefix(e.pageURL.absoluteString + "/resolve/"))
            XCTAssertEqual(e.sha256?.count, 64)
        }
    }

    func testIsInstalledUsesRelativePath() {
        var asked: [String] = []
        let installed = entry("style-standard").isInstalled(dataDir: "/data") { path in
            asked.append(path)
            return true
        }
        XCTAssertTrue(installed)
        XCTAssertEqual(asked, ["/data/models/qwen2.5-1.5b-instruct-q4_k_m.gguf"])
        XCTAssertFalse(entry("dictionary").isInstalled(dataDir: "/data") { _ in false })
    }

    func testParsesStyleModelProgress() {
        XCTAssertEqual(
            DataInstallProgress.parse(#"{"stage":"style_model_fetch","bytes":10,"total":40}"#),
            .styleModelFetch(bytes: 10, total: 40, skipped: false))
        var quarter = -1
        XCTAssertEqual(
            DataInstallProgress.styleModelFetch(bytes: 20, total: 40, skipped: false)
                .message(lastModelQuarter: &quarter),
            "スタイル変換モデルをダウンロードしています（50%）")
    }
}
