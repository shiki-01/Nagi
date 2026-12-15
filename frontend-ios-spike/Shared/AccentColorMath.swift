import Foundation

/// 任意アクセント色（`keyboard.accent_custom_hex`）の純粋な処理。UIKit 非依存。
enum AccentColorMath {
    static let defaultHex = "#007AFF"

    /// `#RRGGBB` / `RRGGBB`（大小どちらも）を `#RRGGBB`（大文字）にそろえる。不正なら nil
    static func normalizedHex(_ text: String) -> String? {
        var hex = text.trimmingCharacters(in: .whitespaces)
        if hex.hasPrefix("#") { hex.removeFirst() }
        guard hex.count == 6, hex.allSatisfy({ $0.isHexDigit && $0.isASCII }) else { return nil }
        return "#" + hex.uppercased()
    }

    /// `#RRGGBB` から 0〜255 の成分。不正なら nil
    static func rgb(hex: String) -> (r: Int, g: Int, b: Int)? {
        guard let normalized = normalizedHex(hex), let value = Int(normalized.dropFirst(), radix: 16) else { return nil }
        return ((value >> 16) & 0xFF, (value >> 8) & 0xFF, value & 0xFF)
    }

    /// `r` `g` `b`（0〜255）から `#RRGGBB`
    static func hex(r: Int, g: Int, b: Int) -> String {
        func clamp(_ v: Int) -> Int { min(max(v, 0), 255) }
        return String(format: "#%02X%02X%02X", clamp(r), clamp(g), clamp(b))
    }

    /// WCAG の相対輝度（0〜1）
    static func relativeLuminance(r: Int, g: Int, b: Int) -> Double {
        func channel(_ v: Int) -> Double {
            let s = Double(min(max(v, 0), 255)) / 255
            return s <= 0.03928 ? s / 12.92 : pow((s + 0.055) / 1.055, 2.4)
        }
        return 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)
    }

    /// WCAG のコントラスト比（1〜21）
    static func contrastRatio(_ a: Double, _ b: Double) -> Double {
        (max(a, b) + 0.05) / (min(a, b) + 0.05)
    }

    /// アクセント色の上に置く文字を白にするか（false なら黒）。
    /// iOS システムブルー（`#007AFF`、白とのコントラスト比 約 4.0:1）など濃いアクセント上で白文字を選べるよう
    /// WCAG AA 大文字/UI 部品基準（白との比 >= 3.0）を採用する。
    static func prefersWhiteForeground(hex: String) -> Bool {
        guard let c = rgb(hex: hex) else { return true }
        let l = relativeLuminance(r: c.r, g: c.g, b: c.b)
        return contrastRatio(1, l) >= 3.0
    }
}
