import NagiClient
import XCTest

@testable import NagiIME

final class InputModeMappingTests: XCTestCase {
    func testFamilies() {
        XCTAssertEqual(InputModeMapping.osFamily(of: .katakana), .hiragana)
        XCTAssertEqual(InputModeMapping.osFamily(of: .hankakuKatakana), .hiragana)
        XCTAssertEqual(InputModeMapping.osFamily(of: .zenkakuAlnum), .hiragana)
        XCTAssertEqual(InputModeMapping.osFamily(of: .hankakuAlnum), .alphanumeric)
        XCTAssertEqual(InputModeMapping.osFamily(of: .alphanumeric), .alphanumeric)
    }

    func testOsSelectionDoesNotOverrideSameFamilyMode() {
        // コアがカタカナのとき、OS の「日本語」同期が来てもひらがなへ戻さない
        XCTAssertNil(InputModeMapping.modeToRequest(osSelected: .hiragana, current: .katakana))
        XCTAssertNil(InputModeMapping.modeToRequest(osSelected: .alphanumeric, current: .hankakuAlnum))
        XCTAssertEqual(InputModeMapping.modeToRequest(osSelected: .alphanumeric, current: .katakana), .alphanumeric)
        XCTAssertEqual(InputModeMapping.modeToRequest(osSelected: .hiragana, current: .hankakuAlnum), .hiragana)
    }

    func testMenuCoversEveryModeOnceWithNames() {
        XCTAssertEqual(Set(InputModeMapping.menuModes.map(\.rawValue)).count, 6)
        for m in InputModeMapping.menuModes { XCTAssertFalse(InputModeMapping.displayName(m).isEmpty) }
    }
}
