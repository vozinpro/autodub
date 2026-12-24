import AppKit
import SwiftUI

@MainActor
final class SubtitleOverlayController {
    private var panel: NSPanel?
    private var hostingView: NSHostingView<SubtitleOverlayView>?
    private var lastAppliedRect: NSRect = .zero
    private var lastVideoId: String?
    private var userDragOffset: CGSize = .zero
    private var dragStartOrigin: NSPoint?
    private var dragBaseOffset: CGSize = .zero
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

        repositionPanel(state: state)
        panel?.orderFrontRegardless()
    }

    func handleDragChanged(translation: CGSize) {
        guard let panel else { return }
        if !isDragging {
            isDragging = true
            dragStartOrigin = panel.frame.origin
            dragBaseOffset = userDragOffset
        }
        guard let startOrigin = dragStartOrigin else { return }
        let nextOffset = CGSize(
            width: dragBaseOffset.width + translation.width,
            height: dragBaseOffset.height - translation.height
        )
        userDragOffset = nextOffset
        let newOrigin = NSPoint(
            x: (startOrigin.x + translation.width).rounded(),
            y: (startOrigin.y - translation.height).rounded()
        )
        panel.setFrameOrigin(newOrigin)
        lastAppliedRect = panel.frame
    }

    func handleDragEnded() {
        isDragging = false
        dragStartOrigin = nil
    }

    func resetPosition() {
        userDragOffset = .zero
        lastAppliedRect = .zero
    }

    private func createPanel(state: AutoDubViewModel) {
        let view = SubtitleOverlayView(
            vm: state,
            onDragChanged: { [weak self] tr in self?.handleDragChanged(translation: tr) },
            onDragEnded: { [weak self] in self?.handleDragEnded() },
            onDoubleTapReset: { [weak self] in self?.resetPosition() }
        )
        let hosting = NSHostingView(rootView: view)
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
        // Status bar level ensures the subtitle overlay stays visible even above native macOS Fullscreen browser Spaces.
        p.level = .statusBar
        p.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary]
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
        var targetX = rect.midX - desiredW / 2 + userDragOffset.width
        let bottomPad: CGFloat = state.browser.isFullscreen ? 62 : 18
        var targetY = rect.minY + bottomPad + userDragOffset.height

        targetX = max(bounds.minX + 8, min(targetX, bounds.maxX - desiredW - 8))
        targetY = max(bounds.minY + 8, min(targetY, rect.maxY - desiredH - 8))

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
    var onDragChanged: (CGSize) -> Void = { _ in }
    var onDragEnded: () -> Void = {}
    var onDoubleTapReset: () -> Void = {}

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
        .contentShape(Rectangle())
        .gesture(
            DragGesture(minimumDistance: 2, coordinateSpace: .global)
                .onChanged { value in
                    onDragChanged(value.translation)
                }
                .onEnded { _ in
                    onDragEnded()
                }
        )
        .onTapGesture(count: 2) {
            onDoubleTapReset()
        }
        .padding(4)
    }
}
