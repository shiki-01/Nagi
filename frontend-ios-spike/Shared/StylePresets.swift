import Foundation

/// スタイル変換の既定プリセット（`config/default.toml` の `[[style.actions]]` 推奨プリセットと同じ内容。
/// iOS にはその TOML を同梱しないため、`config.toml` 生成時に書き出す）。`id` はコアの `StyleAction` に渡す
struct StylePreset: Equatable {
    let id: String
    /// 設定ファイルの `name`
    let name: String
    /// キーボードのチップに出す短い名前
    let chipLabel: String
    /// TOML の基本文字列に入れる本文（`\n` は TOML のエスケープのまま）
    let tomlPrompt: String
}

enum StylePresets {
    static let all: [StylePreset] = [
        StylePreset(
            id: "polite", name: "敬語化", chipLabel: "敬語",
            tomlPrompt: #"次の文を、意味を変えずに自然な丁寧語（です・ます調）に書き換えてください。{persona}\n固有名詞・数字・日時はそのまま残し、内容を足したり省いたりしないでください。\n出力は書き換えた文だけにし、前置き・説明・引用符・括弧は付けないでください。\n\n{text}"#),
        StylePreset(
            id: "casual", name: "カジュアル化", chipLabel: "くだけた",
            tomlPrompt: #"次の文を、親しい友人に話すような口語のくだけた表現に書き換えてください。{persona}\n意味・固有名詞・数字・日時は変えず、絵文字や顔文字は付けないでください。\n出力は書き換えた文だけにし、前置き・説明・引用符・括弧は付けないでください。\n例: 明日提出いたします。 → 明日出すよ。\n\n{text}"#),
        StylePreset(
            id: "concise", name: "簡潔化", chipLabel: "簡潔",
            tomlPrompt: #"次の文の意味を保ったまま、できるだけ短く簡潔に言い換えてください。{persona}\n重要な固有名詞・数字・日時は省かず、元の文より長くしないでください。\n出力は言い換えた文だけにし、前置き・説明・引用符・括弧は付けないでください。\n例: 本日の会議は午後3時から開始する予定です。 → 本日の会議は15時開始予定です。\n\n{text}"#),
        StylePreset(
            id: "proofread", name: "校正", chipLabel: "校正",
            tomlPrompt: #"次の文の誤字・脱字・誤変換・助詞の誤りだけを直してください。{persona}\n文体・語彙・内容は変えず、誤りが無ければ元の文をそのまま出力してください。\n出力は直した文だけにし、前置き・説明・引用符・括弧は付けないでください。\n\n{text}"#),
    ]

    /// `config.toml` に追記する `[[style.actions]]` ブロック（`[style]` 節の直後に置く）
    static var tomlActions: String {
        all.map {
            "\n[[style.actions]]\nid = \"\($0.id)\"\nname = \"\($0.name)\"\nprompt = \"\($0.tomlPrompt)\"\nmodel = \"style\"\n"
        }.joined()
    }
}
