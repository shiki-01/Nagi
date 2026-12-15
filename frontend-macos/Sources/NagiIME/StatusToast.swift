#if os(macOS)
import AppKit

/// 状態の通知（エンジン停止・設定エラー等）を画面右上に数秒だけ出す小さなパネル。
/// フォーカスを奪わず、マウス操作も受けない。メインスレッドからのみ使う
final class StatusToast: NSPanel {
    private let label = NSTextField(wrappingLabelWithString: "")
    private var hideWork: DispatchWorkItem?
    private var throttle = ToastThrottle()
    private var isPersistent = false
    /// 表示時間（秒）
    var duration: TimeInterval = 4

    init() {
        super.init(
            contentRect: NSRect(x: 0, y: 0, width: 320, height: 60),
            styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: true)
        isFloatingPanel = true
        level = .statusBar
        hidesOnDeactivate = false
        hasShadow = true
        isOpaque = false
        backgroundColor = .clear
        ignoresMouseEvents = true

        let background = NSVisualEffectView()
        background.material = .hudWindow
        background.state = .active
        background.wantsLayer = true
        background.layer?.cornerRadius = 10
        background.layer?.masksToBounds = true
        label.font = .systemFont(ofSize: 13)
        label.textColor = .labelColor
        label.translatesAutoresizingMaskIntoConstraints = false
        background.addSubview(label)
        NSLayoutConstraint.activate([
            label.leadingAnchor.constraint(equalTo: background.leadingAnchor, constant: 14),
            label.trailingAnchor.constraint(equalTo: background.trailingAnchor, constant: -14),
            label.topAnchor.constraint(equalTo: background.topAnchor, constant: 10),
            label.bottomAnchor.constraint(equalTo: background.bottomAnchor, constant: -10),
        ])
        contentView = background
    }

    override var canBecomeKey: Bool { false }
    override var canBecomeMain: Bool { false }

    /// `message` を出す。同じ文言は一定時間内に繰り返さない
    func show(_ message: String) {
        guard throttle.shouldShow(message) else { return }
        isPersistent = false
        present(message, duration: duration)
    }

    /// 完了通知まで出し続けるメッセージ（`style_pending` 等。間引きしない）
    func showPersistent(_ message: String) {
        isPersistent = true
        present(message, duration: 60)
    }

    /// `showPersistent` で出しているときだけ隠す
    func hidePersistent() {
        guard isPersistent else { return }
        isPersistent = false
        hideWork?.cancel()
        hideWork = nil
        orderOut(nil)
    }

    private func present(_ message: String, duration: TimeInterval) {
        let display = "Nagi: \(message)"
        label.stringValue = display
        label.setAccessibilityLabel(display)
        label.preferredMaxLayoutWidth = 292
        let size = NSSize(width: 320, height: max(label.intrinsicContentSize.height + 20, 40))
        setContentSize(size)
        if let visible = (NSScreen.main ?? NSScreen.screens.first)?.visibleFrame {
            setFrameOrigin(NSPoint(x: visible.maxX - size.width - 16, y: visible.maxY - size.height - 12))
        }
        orderFrontRegardless()

        hideWork?.cancel()
        let work = DispatchWorkItem { [weak self] in
            self?.isPersistent = false
            self?.orderOut(nil)
        }
        hideWork = work
        DispatchQueue.main.asyncAfter(deadline: .now() + duration, execute: work)
    }
}
#endif
