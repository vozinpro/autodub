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
        // Top control bar (excluding the left drag-hint pill) goes to interactive buttons/menus.
        if pt.y >= bounds.height - 40 && pt.x > 72 {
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
        let view = SubtitleOverlayView(
            vm: state,
            onSnapPosition: { [weak state] in
                state?.resetOverlayPosition()
            }
        )
        let hosting = DraggableHostingView(rootView: view)
        hosting.onDragBegin = { [weak self] in self?.handleDragBegin() }
        hosting.onDragEnd = { [weak self] in self?.handleDragEnd() }
        hosting.onDoubleTapReset = { [weak state] in
            state?.resetOverlayPosition()
        }

        let screen = NSScreen.main?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1280, height: 800)
        let width: CGFloat = min(840, max(560, screen.width * 0.58))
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

        let desiredW = min(max(rect.width * 0.80, 520), min(900, bounds.width - 16))
        let desiredH = max(96, min(156, panel.frame.height))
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
    var onSnapPosition: () -> Void = {}

    private var shortVoiceLabel: String {
        switch vm.voicePref {
        case "google_tts": return "Google"
        case "female": return "macOS Nữ"
        case "male": return "macOS Nam"
        default: return "Auto"
        }
    }

    var body: some View {
        let bgAlpha = Double(vm.overlayOpacity)
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 6) {
                HStack(spacing: 4) {
                    Image(systemName: "line.3.horizontal")
                        .font(.system(size: 10, weight: .semibold))
                    Text("\(Int((vm.overlayOpacity * 100).rounded()))%")
                        .font(.system(size: 10, weight: .semibold, design: .monospaced))
                }
                .foregroundColor(.white.opacity(0.70))

                Circle()
                    .fill(vm.browser.isAdPlaying ? Color.orange : (vm.isSpeaking ? Color.green : (vm.browser.detected ? Color.blue : Color.gray)))
                    .frame(width: 7, height: 7)

                Text(vm.overlayBadgeText)
                    .font(.system(size: 10.5, weight: .medium))
                    .foregroundColor(.white.opacity(0.82))
                    .lineLimit(1)
                    .truncationMode(.tail)

                Spacer(minLength: 4)

                Button(action: { vm.voiceEnabled.toggle() }) {
                    Image(systemName: vm.voiceEnabled ? "speaker.wave.2.fill" : "speaker.slash.fill")
                        .font(.system(size: 11, weight: .semibold))
                        .foregroundColor(vm.voiceEnabled ? .green : .white.opacity(0.55))
                        .padding(.horizontal, 5)
                        .padding(.vertical, 3)
                        .background(Color.white.opacity(0.10))
                        .cornerRadius(5)
                }
                .buttonStyle(.plain)
                .help("Bật / Tắt giọng thuyết minh")

                Menu {
                    Button("Tự động (Google → Siri)") { vm.voicePref = "auto" }
                    Button("Google Online") { vm.voicePref = "google_tts" }
                    Button("macOS Nữ") { vm.voicePref = "female" }
                    Button("macOS Nam") { vm.voicePref = "male" }
                } label: {
                    Text(shortVoiceLabel)
                        .font(.system(size: 10.5, weight: .semibold))
                        .foregroundColor(.white.opacity(0.9))
                        .padding(.horizontal, 6)
                        .padding(.vertical, 3)
                        .background(Color.white.opacity(0.10))
                        .cornerRadius(5)
                }
                .menuStyle(.borderlessButton)
                .fixedSize()
                .help("Chọn giọng đọc")

                Menu {
                    ForEach(vm.languages) { lang in
                        Button(lang.label) { vm.targetLang = lang.code }
                    }
                } label: {
                    Text(vm.targetLang.uppercased())
                        .font(.system(size: 10.5, weight: .semibold))
                        .foregroundColor(.white.opacity(0.9))
                        .padding(.horizontal, 6)
                        .padding(.vertical, 3)
                        .background(Color.white.opacity(0.10))
                        .cornerRadius(5)
                }
                .menuStyle(.borderlessButton)
                .fixedSize()
                .help("Chọn ngôn ngữ dịch")

                Button(action: onSnapPosition) {
                    Image(systemName: "scope")
                        .font(.system(size: 11, weight: .semibold))
                        .foregroundColor(.white.opacity(0.85))
                        .padding(.horizontal, 4)
                        .padding(.vertical, 3)
                }
                .buttonStyle(.plain)
                .help("Tự căn dưới video")

                Button("◐-") {
                    vm.overlayOpacity = max(0.0, (vm.overlayOpacity - 0.10).roundedToTwoDecimals())
                }
                .buttonStyle(.plain)
                .font(.system(size: 10.5, weight: .bold))
                .foregroundColor(.white.opacity(0.85))
                .help("Giảm độ mờ nền")

                Button("◐+") {
                    vm.overlayOpacity = min(1.0, (vm.overlayOpacity + 0.10).roundedToTwoDecimals())
                }
                .buttonStyle(.plain)
                .font(.system(size: 10.5, weight: .bold))
                .foregroundColor(.white.opacity(0.85))
                .help("Tăng độ mờ nền")

                Button("A-") { vm.fontSize = max(12, vm.fontSize - 1) }
                    .buttonStyle(.plain)
                    .font(.system(size: 10.5, weight: .bold))
                    .foregroundColor(.white.opacity(0.85))
                    .help("Chữ nhỏ")

                Button("A+") { vm.fontSize = min(30, vm.fontSize + 1) }
                    .buttonStyle(.plain)
                    .font(.system(size: 10.5, weight: .bold))
                    .foregroundColor(.white.opacity(0.85))
                    .help("Chữ lớn")

                Button(action: { vm.showOverlay = false }) {
                    Image(systemName: "xmark")
                        .font(.system(size: 10.5, weight: .bold))
                        .foregroundColor(.white.opacity(0.75))
                        .padding(.horizontal, 3)
                }
                .buttonStyle(.plain)
                .help("Ẩn phụ đề")
            }

            Text(vm.primarySubtitleText)
                .font(.system(size: vm.fontSize, weight: .semibold))
                .foregroundColor(.white)
                .shadow(color: .black.opacity(bgAlpha < 0.25 ? 0.9 : 0.2), radius: 2, x: 0, y: 1)
                .lineLimit(3)
                .fixedSize(horizontal: false, vertical: true)

            if !vm.secondarySubtitleText.isEmpty {
                Text(vm.secondarySubtitleText)
                    .font(.system(size: max(11, vm.fontSize - 3)))
                    .foregroundColor(.white.opacity(0.72))
                    .shadow(color: .black.opacity(bgAlpha < 0.25 ? 0.85 : 0.15), radius: 2, x: 0, y: 1)
                    .lineLimit(2)
            }
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 10)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(
            RoundedRectangle(cornerRadius: 14, style: .continuous)
                .fill(Color.black.opacity(max(0.01, bgAlpha)))
        )
        .overlay(
            RoundedRectangle(cornerRadius: 14, style: .continuous)
                .stroke(Color.white.opacity(max(0.06, bgAlpha * 0.18)), lineWidth: 1)
        )
        .padding(4)
    }
}

private extension Float {
    func roundedToTwoDecimals() -> Float {
        (self * 100).rounded() / 100
    }
}
