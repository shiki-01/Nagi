import Foundation
import NagiClient

/// コアの入力モード（6 種）と OS の入力モード（日本語 / 英数の 2 系統）の対応。純粋ロジック（OS 非依存）。
/// `initialize` で `extended_input_modes` を宣言するため、コアはカタカナ・半角カナ・全角英数・半角英数も返す。
/// OS の入力ソースは Info.plist の 2 系統のままなので、各モードを所属する系統へ寄せて同期する。
public enum InputModeMapping {
    /// メニューに並べる順序
    public static let menuModes: [InputMode] = [
        .hiragana, .katakana, .hankakuKatakana, .zenkakuAlnum, .hankakuAlnum, .alphanumeric,
    ]

    /// OS の入力ソースとして表すモード（日本語系統は `.hiragana`、英数系統は `.alphanumeric`）
    public static func osFamily(of mode: InputMode) -> InputMode {
        switch mode {
        case .hiragana, .katakana, .hankakuKatakana, .zenkakuAlnum: return .hiragana
        case .alphanumeric, .hankakuAlnum: return .alphanumeric
        }
    }

    /// OS 側で `selected`（日本語 / 英数）が選ばれたとき、コアへ切替を要求するモード。
    /// すでに同じ系統の別モード（カタカナ等）なら nil（OS のメニュー同期の反映をコアへ打ち返さない）
    public static func modeToRequest(osSelected selected: InputMode, current: InputMode) -> InputMode? {
        osFamily(of: current) == osFamily(of: selected) ? nil : selected
    }

    /// メニュー・状態表示の名前
    public static func displayName(_ mode: InputMode) -> String {
        switch mode {
        case .hiragana: return "ひらがな"
        case .katakana: return "全角カタカナ"
        case .hankakuKatakana: return "半角カナ"
        case .zenkakuAlnum: return "全角英数"
        case .hankakuAlnum: return "半角英数"
        case .alphanumeric: return "英数（直接入力）"
        }
    }
}
