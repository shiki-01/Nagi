#if os(macOS)
import AppKit

/// 確定後の見直し（`retro_review`）の「もしかして: …」を未確定文字の下に出す小パネル。
/// フォーカスを奪わないが、クリックで採用できる。メインスレッドからのみ使う
final class RetroReviewPanel: NSPanel {
    private let button = NSButton(title: "", target: nil, action: nil)
    private var onAccept: (() -> Void)?
    private static let padding: CGFloat = 6

    init() {
        super.init(
            contentRect: NSRect(x: 0, y: 0, width: 100, height: 30),
            styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: true)
        isFloatingPanel = true
        level = .popUpMenu
        hidesOnDeactivate = false
        hasShadow = true
        isOpaque = false
        backgroundColor = .clear

        let background = NSVisualEffectView()
        background.material = .hudWindow
        background.state = .active
        background.wantsLayer = true
        background.layer?.cornerRadius = 6
        background.layer?.masksToBounds = true
        button.isBordered = false
        button.font = .systemFont(ofSize: 12)
        button.target = self
        button.action = #selector(accepted)
        background.addSubview(button)
        contentView = background
    }

    override var canBecomeKey: Bool { false }
    override var canBecomeMain: Bool { false }

    @objc private func accepted() {
        let handler = onAccept
        hide()
        handler?()
    }

    func show(text: String, near caret: NSRect, onAccept: @escaping () -> Void) {
        self.onAccept = onAccept
        button.title = text
        button.sizeToFit()
        let size = NSSize(
            width: button.frame.width + Self.padding * 2, height: button.frame.height + Self.padding)
        button.frame = NSRect(
            x: Self.padding, y: Self.padding / 2, width: button.frame.width, height: button.frame.height)
        setContentSize(size)
        setFrameOrigin(PanelPlacement.origin(for: size, below: PanelPlacement.anchor(for: caret)))
        orderFrontRegardless()
    }

    func hide() {
        onAccept = nil
        orderOut(nil)
    }
}
#endif
