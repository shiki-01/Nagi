#if os(macOS)
import AppKit

/// 確定後の見直し（`retro_review`）の「もしかして: …」を未確定文字の下に出す小パネル。
/// フォーカスを奪わないが、クリックで採用できる。メインスレッドからのみ使う
final class RetroReviewPanel: NSPanel {
    private let button = NSButton(title: "", target: nil, action: nil)
    private let closeButton = NSButton(title: "×", target: nil, action: nil)
    private var onAccept: (() -> Void)?
    private var onDismiss: (() -> Void)?
    private static let padding: CGFloat = 6
    private static let spacing: CGFloat = 4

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
        closeButton.isBordered = false
        closeButton.font = .systemFont(ofSize: 12, weight: .semibold)
        closeButton.target = self
        closeButton.action = #selector(dismissed)
        closeButton.setAccessibilityLabel("見直し候補を閉じる")
        background.addSubview(button)
        background.addSubview(closeButton)
        contentView = background
    }

    override var canBecomeKey: Bool { false }
    override var canBecomeMain: Bool { false }

    @objc private func accepted() {
        let handler = onAccept
        hide()
        handler?()
    }

    @objc private func dismissed() {
        let handler = onDismiss
        hide()
        handler?()
    }

    func show(
        text: String,
        near caret: NSRect,
        onAccept: @escaping () -> Void,
        onDismiss: (() -> Void)? = nil
    ) {
        self.onAccept = onAccept
        self.onDismiss = onDismiss
        button.title = text
        button.setAccessibilityLabel(text)
        button.sizeToFit()
        closeButton.sizeToFit()
        let contentHeight = max(button.frame.height, closeButton.frame.height)
        let size = NSSize(
            width: button.frame.width + Self.spacing + closeButton.frame.width + Self.padding * 2,
            height: contentHeight + Self.padding)
        button.frame = NSRect(
            x: Self.padding,
            y: Self.padding / 2 + (contentHeight - button.frame.height) / 2,
            width: button.frame.width,
            height: button.frame.height)
        closeButton.frame = NSRect(
            x: button.frame.maxX + Self.spacing,
            y: Self.padding / 2 + (contentHeight - closeButton.frame.height) / 2,
            width: closeButton.frame.width,
            height: closeButton.frame.height)
        setContentSize(size)
        setFrameOrigin(PanelPlacement.origin(for: size, below: PanelPlacement.anchor(for: caret)))
        orderFrontRegardless()
    }

    func hide() {
        onAccept = nil
        onDismiss = nil
        orderOut(nil)
    }
}
#endif
