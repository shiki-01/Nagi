import XCTest

/// 使うモデルの選び方（`DataPaths.selectModel`）。ホームの表示と、拡張が読むモデルが一致する決め方
final class ModelSelectionTests: XCTestCase {
    private func file(_ name: String, size: Int64 = 1) -> DataPaths.ModelFile {
        DataPaths.ModelFile(name: name, path: "/models/\(name)", sizeBytes: size)
    }

    private let small = "zenz-v3.1-small-Q5_K_M.gguf"
    private let xsmall = "zenz-v3.1-xsmall-Q5_K_M.gguf"

    private let mb: Int64 = 1024 * 1024

    /// 未選択で予算に余裕があれば small（推奨）
    func testUnselectedUsesRecommendedSmall() {
        let files = [file(small, size: 70 * mb), file(xsmall, size: 20 * mb)]
        XCTAssertEqual(DataPaths.selectModel(from: files, preferredName: nil, budgetMB: 177)?.name, small)
    }

    /// 未選択で予算が小さければ xsmall、どれも載らなければもっとも小さいもの
    func testUnselectedFallsToXSmallOnSmallBudget() {
        let files = [file(small, size: 70 * mb), file(xsmall, size: 20 * mb)]
        XCTAssertEqual(DataPaths.selectModel(from: files, preferredName: nil, budgetMB: 110)?.name, xsmall)
        XCTAssertEqual(DataPaths.selectModel(from: files, preferredName: nil, budgetMB: 50)?.name, xsmall)
    }

    /// ユーザーが明示選択していれば、推奨に関係なくそれを使う
    func testUserSelectionWinsOverRecommendation() {
        let files = [file(small, size: 70 * mb), file(xsmall, size: 20 * mb)]
        XCTAssertEqual(DataPaths.selectModel(from: files, preferredName: xsmall, budgetMB: 177)?.name, xsmall)
        XCTAssertEqual(DataPaths.selectModel(from: files, preferredName: small, budgetMB: 110)?.name, small)
    }

    /// 選択したファイルが無くなっていたら（選択が残っているだけ）、推奨（予算なしなら既定名）に落ちる
    func testMissingSelectionFallsBackToDefault() {
        let files = [file(small, size: 70 * mb), file(xsmall, size: 20 * mb)]
        XCTAssertEqual(DataPaths.selectModel(from: files, preferredName: "gone.gguf")?.name, small)
        XCTAssertEqual(DataPaths.selectModel(from: files, preferredName: "gone.gguf", budgetMB: 110)?.name, xsmall)
    }

    func testDefaultNameThenLargest() {
        XCTAssertEqual(DataPaths.selectModel(from: [file("a.gguf", size: 5), file(small, size: 1)], preferredName: nil)?.name, small)
        XCTAssertEqual(DataPaths.selectModel(from: [file("a.gguf", size: 5), file("b.gguf", size: 9)], preferredName: nil)?.name, "b.gguf")
        XCTAssertNil(DataPaths.selectModel(from: [], preferredName: nil))
    }

    // MARK: スタイル変換モデル（変換モデルの挙動とは独立）

    func testStyleModelDetectionDoesNotAffectConversionModels() throws {
        let qwenLight = DataPaths.lightStyleModelFileName
        let qwenStd = DataPaths.defaultStyleModelFileName

        XCTAssertFalse(DataPaths.isStyleModelFileName(small))
        XCTAssertFalse(DataPaths.isStyleModelFileName(xsmall))
        XCTAssertFalse(DataPaths.isStyleModelFileName("a.gguf"))
        XCTAssertTrue(DataPaths.isStyleModelFileName(qwenStd))
        XCTAssertTrue(DataPaths.isStyleModelFileName(qwenLight))
        XCTAssertTrue(DataPaths.isStyleModelFileName("Qwen2.5-1.5B-Instruct-Q4_K_M.gguf"))

        XCTAssertEqual(DataPaths.styleModelKind(fileName: qwenStd), "1.5B (標準)")
        XCTAssertEqual(DataPaths.styleModelKind(fileName: qwenLight), "0.5B (軽量)")

        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("nagi-model-scan-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }

        for name in [small, xsmall, qwenStd, qwenLight, "custom-style.gguf"] {
            FileManager.default.createFile(atPath: dir.appendingPathComponent(name).path, contents: Data([1, 2, 3]))
        }

        let conv = DataPaths.modelFiles(in: dir, styleOnly: false, registeredStyleNames: ["custom-style.gguf"])
        XCTAssertEqual(conv.map(\.name), [small, xsmall])

        let style = DataPaths.modelFiles(in: dir, styleOnly: true, registeredStyleNames: ["custom-style.gguf"])
        XCTAssertEqual(style.map(\.name), ["custom-style.gguf", qwenLight, qwenStd])
    }

    func testSelectStyleModelPrefersExplicitThenLightThenDefault() {
        let std = file(DataPaths.defaultStyleModelFileName, size: 1100 * mb)
        let light = file(DataPaths.lightStyleModelFileName, size: 490 * mb)
        let other = file("custom-instruct.gguf", size: 300 * mb)

        XCTAssertEqual(DataPaths.selectStyleModel(from: [std, light], preferredName: nil)?.name, light.name)
        XCTAssertEqual(DataPaths.selectStyleModel(from: [std, light], preferredName: std.name)?.name, std.name)
        XCTAssertEqual(DataPaths.selectStyleModel(from: [std, other], preferredName: "missing.gguf")?.name, std.name)
        XCTAssertEqual(DataPaths.selectStyleModel(from: [other], preferredName: nil)?.name, other.name)
        XCTAssertNil(DataPaths.selectStyleModel(from: [], preferredName: nil))
    }
}
