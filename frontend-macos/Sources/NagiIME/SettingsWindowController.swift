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
    private let backup: BackupModel
    private let models = ModelDownloadsModel()
    private let update: UpdateCheckModel
    private lazy var window: NSWindow = {
        let controller = NSHostingController(
            rootView: SettingsView(general: model, keymap: keymap, userDict: userDict, learning: learning, backup: backup, models: models, update: update))
        let w = NSWindow(contentViewController: controller)
        w.title = "Nagi 設定"
        w.styleMask = [.titled, .closable, .miniaturizable, .resizable]
        w.isReleasedWhenClosed = false
        w.setContentSize(NSSize(width: 720, height: 580))
        w.contentMinSize = NSSize(width: 720, height: 580)
        w.center()
        return w
    }()

    init(
        supervisor: EngineSupervisor, onChange: (@MainActor () -> Void)? = nil,
        checkUpdates: @escaping @MainActor () async -> UpdateCheckStatus
    ) {
        update = UpdateCheckModel(check: checkUpdates)
        let general = SettingsModel(supervisor: supervisor, onChange: onChange)
        let keymapModel = KeymapModel(supervisor: supervisor)
        let userDictModel = UserDictModel(supervisor: supervisor)
        let learningModel = LearningModel(supervisor: supervisor)
        model = general
        keymap = keymapModel
        userDict = userDictModel
        learning = learningModel
        // バックアップの適用・復元で内容が変わるので、各タブを読み直す
        backup = BackupModel(supervisor: supervisor) {
            general.load()
            keymapModel.load()
            userDictModel.load()
            learningModel.load()
        }
    }

    /// 表示して前面化し、最新の設定を読み込み直す
    func show() {
        model.load()
        keymap.load()
        userDict.load()
        learning.load()
        backup.load()
        models.refresh()
        window.makeKeyAndOrderFront(nil)
        // LSUIElement アプリなので明示的にアクティブ化しないと背面に出る
        NSApp.activate(ignoringOtherApps: true)
    }
}
#endif
