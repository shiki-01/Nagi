import XCTest

final class WordRegisterTests: XCTestCase {
    func testCandidateAcceptsPlainWordsAndTrimsSpaces() {
        XCTAssertEqual(WordRegisterLogic.candidate(selected: "東京タワー", hasPreedit: false, isSecure: false), "東京タワー")
        XCTAssertEqual(WordRegisterLogic.candidate(selected: " なぎ ", hasPreedit: false, isSecure: false), "なぎ")
        XCTAssertEqual(WordRegisterLogic.candidate(selected: "あ", hasPreedit: false, isSecure: false), "あ")
    }

    func testCandidateRejectsInvalidSelections() {
        XCTAssertNil(WordRegisterLogic.candidate(selected: nil, hasPreedit: false, isSecure: false))
        XCTAssertNil(WordRegisterLogic.candidate(selected: "", hasPreedit: false, isSecure: false))
        XCTAssertNil(WordRegisterLogic.candidate(selected: "   ", hasPreedit: false, isSecure: false))
        XCTAssertNil(WordRegisterLogic.candidate(selected: "今日\n明日", hasPreedit: false, isSecure: false))
        XCTAssertNil(WordRegisterLogic.candidate(selected: "\n今日", hasPreedit: false, isSecure: false))
        XCTAssertNil(WordRegisterLogic.candidate(selected: "a\u{0007}b", hasPreedit: false, isSecure: false))
        XCTAssertNil(WordRegisterLogic.candidate(selected: String(repeating: "あ", count: 65), hasPreedit: false, isSecure: false))
        XCTAssertEqual(
            WordRegisterLogic.candidate(selected: String(repeating: "あ", count: 64), hasPreedit: false, isSecure: false)?.count, 64)
    }

    func testCandidateIsOffWhileComposingOrSecure() {
        XCTAssertNil(WordRegisterLogic.candidate(selected: "東京", hasPreedit: true, isSecure: false))
        XCTAssertNil(WordRegisterLogic.candidate(selected: "東京", hasPreedit: false, isSecure: true))
    }

    func testKanaReading() {
        XCTAssertEqual(WordRegisterLogic.kanaReading(of: "なぎ"), "なぎ")
        XCTAssertEqual(WordRegisterLogic.kanaReading(of: "ナギ"), "なぎ")
        XCTAssertEqual(WordRegisterLogic.kanaReading(of: "コーヒー"), "こーひー")
        XCTAssertNil(WordRegisterLogic.kanaReading(of: "凪"))
        XCTAssertNil(WordRegisterLogic.kanaReading(of: "Nagi"))
    }

    func testStylePresetsEmitOneActionBlockEach() {
        XCTAssertEqual(StylePresets.all.map { $0.id }, ["polite", "casual", "concise", "proofread"])
        let toml = StylePresets.tomlActions
        XCTAssertEqual(toml.components(separatedBy: "[[style.actions]]").count - 1, 4)
        for preset in StylePresets.all {
            XCTAssertTrue(toml.contains("id = \"\(preset.id)\""))
            XCTAssertTrue(preset.tomlPrompt.contains("{text}"))
        }
    }
}
