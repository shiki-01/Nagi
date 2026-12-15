import Foundation

/// 切替キー（`modeSwitch`）で順に回るレイアウトの並び（設定 `keyboard.switch_order`）の解決。純粋関数。
/// 要素は `kana` / `alpha`（各モードに割り当てたレイアウト）または `numbers` / `symbols` / `emoji`（同梱レイアウトの id）。
enum LayoutSwitchOrder {
    static let choices: [(value: String, label: String)] = [
        ("kana", "かな"), ("alpha", "英字"), ("numbers", "数字"), ("symbols", "記号"), ("emoji", "絵文字"),
    ]
    /// 既定の並び。従来の「かな ⇄ 英字」と同じ動き
    static let defaultOrder = ["kana", "alpha"]

    /// 表示中のレイアウトが、並びのどの要素に当たるか。当たらなければ nil
    static func element(mode: LayoutMode, id: String) -> String? {
        switch mode {
        case .kana: return "kana"
        case .alpha: return "alpha"
        default:
            return choices.contains(where: { $0.value == id }) ? id : nil
        }
    }

    /// 次に切り替える先。並びが空なら既定。表示中が並びに無いときは先頭へ。1 要素だけなら、その要素
    static func next(order: [String], mode: LayoutMode, id: String) -> String {
        candidates(order: order, mode: mode, id: id)[0]
    }

    /// 切替先の候補順（先頭から試し、存在するレイアウトに最初に着地させる）。
    /// 並びが空なら既定。表示中が並びに無いときは先頭から順、あるときは次の要素から一周する
    static func candidates(order: [String], mode: LayoutMode, id: String) -> [String] {
        let list = order.isEmpty ? defaultOrder : order
        guard let current = element(mode: mode, id: id), let index = list.firstIndex(of: current) else {
            return list
        }
        return (1...list.count).map { offset in
            list[(index + offset) % list.count]
        }
    }
}
