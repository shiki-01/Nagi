import Foundation

// キーボード拡張からの単語登録（ホストで選択中の文字列をユーザー辞書へ入れる）の、画面に依存しない部分。

/// 登録ビューの入力内容
struct WordRegisterDraft: Equatable {
    var surface = ""
    var reading = ""
    /// 品詞の初期値（`NagiUserDictStore.posChoices` の先頭と同じ）
    var pos = "名詞"
}

/// 登録の結果（登録ビューに出す）
enum WordRegisterResult: Equatable {
    case saved
    case failed(String)
}

enum WordRegisterLogic {
    /// 登録できる表記の長さ（文字数）
    static let maxLength = 64

    /// 選択文字列が単語登録の対象ならそのまま返す。未入力でパスワード欄でないときだけ。
    /// 空白だけ・長さ 1〜64 文字の外・改行や制御文字を含むものは対象外。前後の空白は含めずに返す
    static func candidate(selected: String?, hasPreedit: Bool, isSecure: Bool) -> String? {
        guard !hasPreedit, !isSecure, let raw = selected else { return nil }
        let text = raw.trimmingCharacters(in: .whitespaces)
        guard (1...maxLength).contains(text.count) else { return nil }
        guard !text.unicodeScalars.contains(where: { CharacterSet.controlCharacters.contains($0) || CharacterSet.newlines.contains($0) })
        else { return nil }
        return text
    }

    /// 表記がかな（ひらがな・カタカナ・長音）だけなら、そのひらがなを読みの初期値にする。漢字などを含むなら nil
    static func kanaReading(of surface: String) -> String? {
        let hira = NagiMozcTSV.toHiragana(surface)
        guard !hira.isEmpty else { return nil }
        let allKana = hira.unicodeScalars.allSatisfy { ($0.value >= 0x3041 && $0.value <= 0x3096) || $0.value == 0x30FC }
        return allKana ? hira : nil
    }
}
