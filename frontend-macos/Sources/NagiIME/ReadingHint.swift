import Foundation
import NagiClient

/// 変換された文節の読み（ふりがな）ヒントの純粋ロジック（表示するかどうか・文字列の組み立て・設定の読み取り）。
/// 描画は `ReadingHintPanel`、表示の出し分けは `NagiInputController` が行う
public enum ReadingHint {
    /// 設定キー（`config/default.toml` の `input.show_reading`）
    public static let settingKey = "input.show_reading"
    /// 文節どうしの区切り
    public static let separator = "｜"

    /// 表示する読みの行。かなのまま変換されなかった文節・英数字・部分確定の文節は含めず、文節順に並べる。
    /// 変換された文節が 1 つも無ければ nil（表示しない。未入力・Direct・全文節がかなのままのとき）
    public static func text(for preedit: PreeditView) -> String? {
        let readings = preedit.segments
            .filter { $0.kind == .japanese && $0.surface != $0.reading }
            .map(\.reading)
        guard !readings.isEmpty else { return nil }
        return readings.joined(separator: separator)
    }

    /// ルビ風の整形結果。`text` は「今日（きょう）｜天気（てんき）」の形で、注目文節の範囲を UTF-16 で持つ
    public struct Ruby: Equatable {
        public let text: String
        /// 注目文節（変換中）の範囲。注目が無い・読みを出さない文節なら nil
        public let focus: NSRange?
    }

    /// 変換された文節ごとに「表記（読み）」を並べる。どの語がどの読みかが対応して見える。
    /// 対象の文節は `text(for:)` と同じ（かなのまま・英数字・部分確定などは含めない）
    public static func ruby(for preedit: PreeditView) -> Ruby? {
        var out = ""
        var focus: NSRange?
        var first = true
        for (index, seg) in preedit.segments.enumerated() where seg.kind == .japanese && seg.surface != seg.reading {
            if !first { out += separator }
            first = false
            let part = "\(seg.surface)（\(seg.reading)）"
            if let f = preedit.focus, Int(f) == index {
                focus = NSRange(location: (out as NSString).length, length: (part as NSString).length)
            }
            out += part
        }
        return first ? nil : Ruby(text: out, focus: focus)
    }

    /// 設定スナップショットから `input.show_reading` を読む。項目が無い・値が取れなければ false（既定）
    public static func isEnabled(in snapshot: SettingsSnapshot) -> Bool {
        guard let item = snapshot.items.first(where: { $0.key == settingKey }),
            case .bool(let on)? = item.value
        else { return false }
        return on
    }
}
