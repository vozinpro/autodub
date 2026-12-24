import AppKit
import SwiftUI

private final class DraggableHostingView<Content: View>: NSHostingView<Content> {
    var onDragBegin: (() -> Void)?
    var onDragEnd: (() -> Void)?
    var onDoubleTapReset: (() -> Void)?

    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override var mouseDownCanMoveWindow: Bool { true }

    override func mouseDown(with event: NSEvent) {
        let pt = convert(event.locationInWindow, from: nil)
        // Leave the top-right (-, +, X) button cluster interactive.
        if pt.y >= bounds.height - 38 && pt.x >= bounds.width - 104 {
            super.mouseDown(with: event)
            return
        }
        if event.clickCount == 2 {
            onDoubleTapReset?()
            return
        }
        onDragBegin?()
        window?.performDrag(with: event)
        onDragEnd?()
    }
}

@MainActor
final class SubtitleOverlayController {
    private var panel: NSPanel?
    private var hostingView: DraggableHostingView<SubtitleOverlayView>?
    private var lastAppliedRect: NSRect = .zero
    private var lastAutoOrigin: NSPoint?
    private var lastVideoId: String?
    private var lastIsFullscreen: Bool?
    private var userDragOffset: CGSize = .zero
    private var isDragging = false

    func update(state: AutoDubViewModel) {
        let shouldShow = state.autoDetectEnabled && state.showOverlay && state.overlayVisibleNow
        if !shouldShow {
            panel?.orderOut(nil)
            return
        }

        if panel == nil {
            createPanel(state: state)
        }

        if lastVideoId != state.session?.videoId {
            lastVideoId = state.session?.videoId
            lastAppliedRect = .zero
        }
        if lastIsFullscreen != state.browser.isFullscreen {
            lastIsFullscreen = state.browser.isFullscreen
            userDragOffset = .zero
            lastAppliedRect = .zero
        }

        repositionPanel(state: state)
        panel?.orderFrontRegardless()
    }

    func resetPosition() {
        userDragOffset = .zero
        lastAppliedRect = .zero
    }

    private func handleDragBegin() {
        isDragging = true
    }

    private func handleDragEnd() {
        isDragging = false
        guard let panel, let autoOrigin = lastAutoOrigin else { return }
        userDragOffset = CGSize(
            width: panel.frame.origin.x - autoOrigin.x,
            height: panel.frame.origin.y - autoOrigin.y
        )
        lastAppliedRect = panel.frame
    }

    private func createPanel(state: AutoDubViewModel) {
        let view = SubtitleOverlayView(vm: state)
        let hosting = DraggableHostingView(rootView: view)
        hosting.onDragBegin = { [weak self] in self?.handleDragBegin() }
        hosting.onDragEnd = { [weak self] in self?.handleDragEnd() }
        hosting.onDoubleTapReset = { [weak self] in self?.resetPosition() }

        let screen = NSScreen.main?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1280, height: 800)
        let width: CGFloat = min(820, max(520, screen.width * 0.56))
        let height: CGFloat = 128
        let originX = screen.midX - width / 2
        let originY = screen.minY + 46

        let p = NSPanel(
            contentRect: NSRect(x: originX, y: originY, width: width, height: height),
            styleMask: [.borderless, .nonactivatingPanel],
            backing: .buffered,
            defer: false
        )
        p.isOpaque = false
        p.backgroundColor = .clear
        p.hasShadow = true
        // PopUpMenu level ensures the subtitle overlay stays visible above native macOS Fullscreen browser Spaces & HUD.
        p.level = .popUpMenu
        p.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
        p.isMovable = true
        p.isMovableByWindowBackground = true
        p.contentView = hosting
        self.panel = p
        self.hostingView = hosting
    }

    private func repositionPanel(state: AutoDubViewModel) {
        guard !isDragging, let panel, let rect = state.browser.videoRectNS, rect.width >= 260, rect.height >= 140 else {
            return
        }

        let hostScreen = NSScreen.screens.first(where: { $0.frame.intersects(rect) }) ?? NSScreen.main
        let bounds = state.browser.isFullscreen ? (hostScreen?.frame ?? rect) : (hostScreen?.visibleFrame ?? rect)

        let desiredW = min(max(rect.width * 0.78, 360), min(860, rect.width - 20))
        let desiredH = max(92, min(148, panel.frame.height))
        let baseX = max(bounds.minX + 8, min(rect.midX - desiredW / 2, bounds.maxX - desiredW - 8))
        let bottomPad: CGFloat = state.browser.isFullscreen ? 44 : 18
        let baseY = max(bounds.minY + 8, min(rect.minY + bottomPad, bounds.maxY - desiredH - 8))
        lastAutoOrigin = NSPoint(x: baseX.rounded(), y: baseY.rounded())

        let targetX = max(bounds.minX + 8, min(baseX + userDragOffset.width, bounds.maxX - desiredW - 8))
        let targetY = max(bounds.minY + 8, min(baseY + userDragOffset.height, bounds.maxY - desiredH - 8))

        let newFrame = NSRect(x: targetX.rounded(), y: targetY.rounded(), width: desiredW.rounded(), height: desiredH.rounded())
        if abs(newFrame.origin.x - lastAppliedRect.origin.x) > 4
            || abs(newFrame.origin.y - lastAppliedRect.origin.y) > 4
            || abs(newFrame.width - lastAppliedRect.width) > 6
        {
            lastAppliedRect = newFrame
            panel.setFrame(newFrame, display: true)
        }
    }
}

struct SubtitleOverlayView: View {
    @ObservedObject var vm: AutoDubViewModel

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 8) {
                Image(systemName: "line.3.horizontal")
                    .font(.system(size: 10, weight: .semibold))
                    .foregroundColor(.white.opacity(0.55))
                Circle()
                    .fill(vm.browser.isAdPlaying ? Color.orange : (vm.isSpeaking ? Color.green : (vm.browser.detected ? Color.blue : Color.gray)))
                    .frame(width: 7, height: 7)
                Text(vm.overlayBadgeText)
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundColor(.white.opacity(0.85))
                Spacer()
                Button("-") { vm.fontSize = max(12, vm.fontSize - 1) }
                    .buttonStyle(.plain)
                    .font(.system(size: 11, weight: .bold))
                    .foregroundColor(.white.opacity(0.8))
                Button("+") { vm.fontSize = min(26, vm.fontSize + 1) }
                    .buttonStyle(.plain)
                    .font(.system(size: 11, weight: .bold))
                    .foregroundColor(.white.opacity(0.8))
                Button(action: { vm.showOverlay = false }) {
                    Image(systemName: "xmark")
                        .font(.system(size: 10, weight: .bold))
                        .foregroundColor(.white.opacity(0.75))
                }
                .buttonStyle(.plain)
            }

            Text(vm.primarySubtitleText)
                .font(.system(size: vm.fontSize, weight: .semibold))
                .foregroundColor(.white)
                .lineLimit(3)
                .fixedSize(horizontal: false, vertical: true)

            if !vm.secondarySubtitleText.isEmpty {
                Text(vm.secondarySubtitleText)
                    .font(.system(size: max(11, vm.fontSize - 3)))
                    .foregroundColor(.white.opacity(0.68))
                    .lineLimit(2)
            }
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(
            RoundedRectangle(cornerRadius: 14, style: .continuous)
                .fill(Color.black.opacity(Double(vm.overlayOpacity)))
        )
        .overlay(
            RoundedRectangle(cornerRadius: 14, style: .continuous)
                .stroke(Color.white.opacity(0.14), lineWidth: 1)
        )
        .padding(4)
    }
}
