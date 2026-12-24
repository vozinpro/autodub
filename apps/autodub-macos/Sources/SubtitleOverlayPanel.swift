import AppKit
import SwiftUI

@MainActor
final class SubtitleOverlayController {
    private var panel: NSPanel?
    private var hostingView: NSHostingView<SubtitleOverlayView>?

    func update(state: AutoDubViewModel) {
        let shouldShow = state.autoDetectEnabled && state.showOverlay && state.overlayVisibleNow
        if !shouldShow {
            panel?.orderOut(nil)
            return
        }

        if panel == nil {
            createPanel(state: state)
        }
        panel?.orderFrontRegardless()
    }

    private func createPanel(state: AutoDubViewModel) {
        let view = SubtitleOverlayView(vm: state)
        let hosting = NSHostingView(rootView: view)
        let screen = NSScreen.main?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1280, height: 800)
        let width: CGFloat = min(820, max(540, screen.width * 0.56))
        let height: CGFloat = 136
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
        p.level = .floating
        p.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
        p.isMovableByWindowBackground = true
        p.contentView = hosting
        self.panel = p
        self.hostingView = hosting
    }
}

struct SubtitleOverlayView: View {
    @ObservedObject var vm: AutoDubViewModel

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 8) {
                Circle()
                    .fill(vm.isSpeaking ? Color.green : (vm.browser.detected ? Color.blue : Color.gray))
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
