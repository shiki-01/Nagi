import UIKit

/// キーボードのテーマ（設定 `keyboard.theme` / `keyboard.accent`）。値の対応だけを持つ純粋な処理
enum NagiTheme {
    /// `keyboard.theme` に対応する外観。system は端末に従う（上書きしない）
    static func interfaceStyle(_ theme: String) -> UIUserInterfaceStyle {
        switch theme {
        case "light": return .light
        case "dark": return .dark
        default: return .unspecified
        }
    }

    /// `keyboard.accent` に対応する色（ライト/ダークで自動的に調整されるシステムカラー）。知らない名前は青
    static func accentUIColor(_ name: String, customHex: String = AccentColorMath.defaultHex) -> UIColor {
        switch name {
        case "custom":
            let c = AccentColorMath.rgb(hex: customHex) ?? (0, 122, 255)
            return UIColor(red: CGFloat(c.r) / 255, green: CGFloat(c.g) / 255, blue: CGFloat(c.b) / 255, alpha: 1)
        case "green": return .systemGreen
        case "orange": return .systemOrange
        case "pink": return .systemPink
        case "gray": return .systemGray
        default: return .systemBlue
        }
    }

    /// アクセント色を背景に置く文字・アイコンの色（明るいカスタム色のときは黒、それ以外は白）
    static func accentForegroundUIColor(_ name: String, customHex: String = AccentColorMath.defaultHex) -> UIColor {
        if name == "custom", !AccentColorMath.prefersWhiteForeground(hex: customHex) {
            return .black
        }
        return .white
    }
}
