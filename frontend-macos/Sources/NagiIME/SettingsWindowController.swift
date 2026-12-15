#if os(macOS)
import AppKit
import NagiClient
import SwiftUI

/// 「Nagi 設定」ウィンドウ。閉じても破棄せず再利用し、開いていれば前面化する。メインスレッドからのみ使う。
@MainActor
final class SettingsWindowController {
    private let model: SettingsModel
    private let keymap: KeymapModel
    private let userDict: UserDictModel
    private let learning: LearningModel
    private lazy var window: NSWindow = {
        let controller = NSHostingController(
            rootView: SettingsView(general: model, keymap: keymap, userDict: userDict, learning: learning))
        let w = NSWindow(contentViewController: controller)
        w.title = "Nagi 設定"
        w.styleMask = [.titled, .closable, .miniaturizable, .resizable]
        w.isReleasedWhenClosed = false
        w.setContentSize(NSSize(width: 680, height: 560))
        w.contentMinSize = NSSize(width: 620, height: 480)
        w.center()
        return w
    }()

    init(supervisor: EngineSupervisor, onChange: (@MainActor () -> Void)? = nil) {
        model = SettingsModel(supervisor: supervisor, onChange: onChange)
        keymap = KeymapModel(supervisor: supervisor)
        userDict = UserDictModel(supervisor: supervisor)
        learning = LearningModel(supervisor: supervisor)
    }

    /// 表示して前面化し、最新の設定を読み込み直す
    func show() {
        model.load()
        keymap.load()
        userDict.load()
        learning.load()
        window.makeKeyAndOrderFront(nil)
        // LSUIElement アプリなので明示的にアクティブ化しないと背面に出る
        NSApp.activate(ignoringOtherApps: true)
    }
}
#endif
