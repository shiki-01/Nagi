import XCTest

/// ダウンロード対象モデルのカタログ（`NagiModelCatalog`）。`core/datafetch/src/model.rs` との整合を固定する
final class ModelCatalogTests: XCTestCase {
    func testHasFourModelsTwoPerKind() {
        XCTAssertEqual(NagiModelCatalog.all.count, 4)
        XCTAssertEqual(NagiModelCatalog.items(of: .conversion).count, 2)
        XCTAssertEqual(NagiModelCatalog.items(of: .style).count, 2)
    }

    func testIdsAndFileNamesAreUnique() {
        XCTAssertEqual(Set(NagiModelCatalog.all.map(\.id)).count, 4)
        XCTAssertEqual(Set(NagiModelCatalog.all.map(\.fileName)).count, 4)
    }

    func testSha256IsLowercaseHex64() {
        let hex = Set("0123456789abcdef")
        for item in NagiModelCatalog.all {
            XCTAssertEqual(item.sha256.count, 64, item.id)
            XCTAssertTrue(item.sha256.allSatisfy { hex.contains($0) }, item.id)
        }
    }

    func testURLsAreHTTPSOnHuggingFace() {
        for item in NagiModelCatalog.all {
            XCTAssertEqual(item.downloadURL.scheme, "https", item.id)
            XCTAssertEqual(item.downloadURL.host, "huggingface.co", item.id)
            XCTAssertEqual(item.pageURL.scheme, "https", item.id)
            XCTAssertEqual(item.pageURL.host, "huggingface.co", item.id)
            // ダウンロード URL は配布ページ配下の resolve/<rev>/<ファイル>
            XCTAssertTrue(item.downloadURL.absoluteString.hasPrefix(item.pageURL.absoluteString + "/resolve/"), item.id)
        }
    }

    func testFileNamesAreGGUFAndClassifiedByDataPaths() {
        for item in NagiModelCatalog.all {
            XCTAssertTrue(item.fileName.hasSuffix(".gguf"), item.id)
            // ファイル名で変換用 / スタイル用に振り分けられるので、カタログの種別と食い違わないこと
            XCTAssertEqual(DataPaths.isStyleModelFileName(item.fileName), item.kind == .style, item.id)
        }
    }

    func testPinnedValues() {
        let small = NagiModelCatalog.all.first { $0.id == "zenz-v3.1-small" }
        XCTAssertEqual(small?.fileName, "zenz-v3.1-small-Q5_K_M.gguf")
        XCTAssertEqual(small?.sha256, "4de930c06bef8c263aa1aa40684af206db4ce1b96375b3b8ed0ea508e0b14f6c")
        let qwen = NagiModelCatalog.all.first { $0.id == "qwen2.5-1.5b-instruct" }
        XCTAssertEqual(qwen?.fileName, DataPaths.defaultStyleModelFileName)
        XCTAssertEqual(qwen?.sha256, "6a1a2eb6d15622bf3c96857206351ba97e1af16c30d7a74ee38970e434e9407e")
    }
}
