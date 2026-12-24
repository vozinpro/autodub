import Combine
import Foundation
import SwiftUI
import UIKit
import WebKit

@MainActor
final class IOSAutoDubViewModel: ObservableObject {
    @Published var urlInput: String = ""
    @Published var activeVideoId: String?
    @Published var session: LoadedSession?
    @Published var targetLang: String { didSet { UserDefaults.standard.set(targetLang, forKey: "targetLang"); reloadLanguage() } }
    @Published var voicePref: String { didSet { UserDefaults.standard.set(voicePref, forKey: "voicePref") } }
    @Published var voiceEnabled: Bool { didSet { UserDefaults.standard.set(voiceEnabled, forKey: "voiceEnabled"); if !voiceEnabled { speech.stop() } } }
    @Published var speechRate: Float { didSet { UserDefaults.standard.set(speechRate, forKey: "speechRate") } }
    @Published var overlayOpacity: Float { didSet { UserDefaults.standard.set(overlayOpacity, forKey: "overlayOpacity") } }
    @Published var fontSize: CGFloat { didSet { UserDefaults.standard.set(Double(fontSize), forKey: "fontSize") } }
    @Published var statusText: String = "Dán link YouTube hoặc chia sẻ từ ứng dụng YouTube"
    @Published var primarySubtitle: String = ""
    @Published var secondarySubtitle: String = ""
    @Published var isPlaying: Bool = false
    @Published var currentPosMs: UInt64 = 0
    @Published var calibratedRate: Float = 1.20
    @Published var rateLocked: Bool = false
    @Published var languages: [SupportedLanguage] = []
    @Published var loadingKey: String?

    private let bridge = AutoDubCoreBridge.shared
    private let speech = NativeSpeechEngine()
    private var lastSpokenIdx: Int?
    private var lastPosMs: UInt64 = 0
    private var calibStartedAt: Date?
    private var translatingWindow = false

    init() {
        let d = UserDefaults.standard
        self.targetLang = d.string(forKey: "targetLang") ?? "vi"
        self.voicePref = d.string(forKey: "voicePref") ?? "auto"
        self.voiceEnabled = d.object(forKey: "voiceEnabled") as? Bool ?? true
        self.speechRate = d.object(forKey: "speechRate") as? Float ?? 1.0
        self.overlayOpacity = d.object(forKey: "overlayOpacity") as? Float ?? 0.80
        let f = d.double(forKey: "fontSize")
        self.fontSize = f > 10 ? CGFloat(f) : 16
        self.languages = bridge.supportedLanguages()

        if let dir = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first {
            try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
            bridge.analyticsInit(storageDir: dir.path, platform: "ios", targetLang: targetLang, voiceEngine: voicePref)
        }
        speech.onFinished = { }
        consumeSharedLinkIfAny()
    }

    func consumeSharedLinkIfAny() {
        if let shared = UserDefaults(suiteName: "group.one.d3s.autodub")?.string(forKey: "pendingYouTubeURL"), !shared.isEmpty {
            UserDefaults(suiteName: "group.one.d3s.autodub")?.removeObject(forKey: "pendingYouTubeURL")
            openURLOrId(shared)
        }
    }

    func handleIncomingURL(_ url: URL) {
        if let vid = bridge.extractVideoId(url.absoluteString) {
            openURLOrId(vid)
        } else if let comps = URLComponents(url: url, resolvingAgainstBaseURL: false),
                  let v = comps.queryItems?.first(where: { $0.name == "v" || $0.name == "url" })?.value
        {
            openURLOrId(v)
        }
    }

    func openURLOrId(_ input: String) {
        guard let vid = bridge.extractVideoId(input) else {
            statusText = "Link YouTube không hợp lệ"
            return
        }
        urlInput = "https://www.youtube.com/watch?v=\(vid)"
        activeVideoId = vid
        loadSession(videoId: vid)
    }

    func reloadLanguage() {
        speech.stop()
        lastSpokenIdx = nil
        calibStartedAt = nil
        rateLocked = false
        if let vid = activeVideoId {
            loadSession(videoId: vid)
        }
    }

    func stopVoice() {
        speech.stop()
    }

    func onPlayerTick(posMs: UInt64, playing: Bool) {
        self.isPlaying = playing
        let jumpedBack = lastPosMs > 0 && posMs + 1500 < lastPosMs
        let jumpedForward = lastPosMs > 0 && posMs > lastPosMs + 6500
        if jumpedBack || jumpedForward {
            lastSpokenIdx = session?.segments.lastIndex(where: { $0.endMs < posMs })
            speech.stop()
        }
        lastPosMs = posMs
        currentPosMs = posMs

        guard let active = session, !active.alreadyTargetLang else { return }
        let seg = active.segments.first(where: { posMs >= $0.startMs && posMs <= $0.endMs + 400 })
            ?? active.segments.last(where: { posMs > $0.endMs && posMs <= $0.endMs + 2200 })
        if let seg {
            primarySubtitle = seg.textTranslated ?? seg.textSrc
            secondarySubtitle = seg.textTranslated != nil ? seg.textSrc : ""
        }

        translateLookahead(active: active, posMs: posMs)

        if !playing {
            if speech.isSpeaking {
                lastSpokenIdx = active.segments.lastIndex(where: { $0.endMs < posMs })
                speech.stop()
            }
            return
        }

        if let started = speech.speakingStartedAt, speech.isSpeaking, Date().timeIntervalSince(started) > 28 {
            speech.stop()
        }

        if voiceEnabled && !speech.isSpeaking {
            if !rateLocked {
                if calibStartedAt == nil { calibStartedAt = Date() }
                calibratedRate = bridge.calibrateRate(segments: active.segments, anchorMs: posMs, targetLang: targetLang, baseRate: speechRate)
                if let s = calibStartedAt, Date().timeIntervalSince(s) >= 30 { rateLocked = true }
            }
            if let dir = bridge.nextDirective(
                segments: active.segments,
                posMs: posMs,
                lastSpokenIdx: lastSpokenIdx,
                fixedRate: calibratedRate,
                duckVolume: 0.20
            ), dir.segmentIndex < active.segments.count,
               let tr = active.segments[dir.segmentIndex].textTranslated,
               !tr.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
            {
                lastSpokenIdx = active.segments[dir.segmentIndex].id
                speech.speak(text: tr, targetLang: targetLang, rate: dir.speechRate, voicePref: voicePref)
            }
        }
    }

    private func loadSession(videoId: String) {
        let key = "\(videoId):\(targetLang)"
        loadingKey = key
        speech.stop()
        session = nil
        lastSpokenIdx = nil
        calibStartedAt = nil
        rateLocked = false
        statusText = "Đang tải phụ đề..."
        primarySubtitle = statusText
        secondarySubtitle = ""

        let b = bridge
        let tgt = targetLang
        let rate = speechRate
        Task { [weak self] in
            let result: Result<LoadedSession, Error> = await Task.detached {
                do {
                    var loaded = try b.loadVideoSession(videoIdOrUrl: videoId, targetLang: tgt, baseRate: rate)
                    if !loaded.alreadyTargetLang && !loaded.segments.isEmpty {
                        let firstEnd = min(8, loaded.segments.count)
                        let inputs = loaded.segments[0..<firstEnd].map(\.textSrc)
                        if let lines = try? b.translateBatch(inputs: inputs, srcLang: loaded.sourceLang, targetLang: tgt) {
                            for (i, l) in lines.enumerated() where i < firstEnd && !l.isEmpty {
                                loaded.segments[i].textTranslated = l
                            }
                        }
                    }
                    return .success(loaded)
                } catch {
                    return .failure(error)
                }
            }.value

            guard let self, self.loadingKey == key else { return }
            self.loadingKey = nil
            switch result {
            case .success(let finalSess):
                self.session = finalSess
                self.calibratedRate = b.calibrateRate(segments: finalSess.segments, anchorMs: 0, targetLang: tgt, baseRate: rate)
                self.statusText = finalSess.alreadyTargetLang
                    ? "Video đã đúng ngôn ngữ đích (\(tgt))"
                    : "Sẵn sàng · \(finalSess.segments.count) câu"
            case .failure(let error):
                self.statusText = "Lỗi phụ đề: \(error.localizedDescription)"
            }
        }
    }

    private func translateLookahead(active: LoadedSession, posMs: UInt64) {
        guard !translatingWindow else { return }
        let curIdx = active.segments.firstIndex(where: { $0.endMs >= posMs }) ?? 0
        let winEnd = min(curIdx + 14, active.segments.count)
        guard let rel = (curIdx..<winEnd).first(where: { active.segments[$0].textTranslated == nil }) else { return }
        let uEnd = min(rel + 10, active.segments.count)
        let inputs = active.segments[rel..<uEnd].map(\.textSrc)
        translatingWindow = true
        let b = bridge
        let vid = active.videoId
        let tgt = active.targetLang
        let src = active.sourceLang

        Task { [weak self] in
            let lines = await Task.detached {
                try? b.translateBatch(inputs: inputs, srcLang: src, targetLang: tgt)
            }.value
            guard let self else { return }
            self.translatingWindow = false
            guard var cur = self.session, cur.videoId == vid, cur.targetLang == tgt, let lines else { return }
            for (i, l) in lines.enumerated() where rel + i < cur.segments.count && !l.isEmpty {
                cur.segments[rel + i].textTranslated = l
            }
            self.session = cur
        }
    }
}

struct YouTubeEmbedWebView: UIViewRepresentable {
    let videoId: String
    let onTick: (UInt64, Bool) -> Void
    let duckVolume: Float

    func makeCoordinator() -> Coordinator { Coordinator(onTick: onTick) }

    func makeUIView(context: Context) -> WKWebView {
        let cfg = WKWebViewConfiguration()
        cfg.allowsInlineMediaPlayback = true
        cfg.allowsPictureInPictureMediaPlayback = true
        cfg.mediaTypesRequiringUserActionForPlayback = []
        let web = WKWebView(frame: .zero, configuration: cfg)
        web.scrollView.isScrollEnabled = false
        context.coordinator.startPolling(webView: web, duckVolume: duckVolume)
        return web
    }

    func updateUIView(_ uiView: WKWebView, context: Context) {
        if context.coordinator.loadedVideoId != videoId {
            context.coordinator.loadedVideoId = videoId
            if let url = URL(string: "https://m.youtube.com/watch?v=\(videoId)") {
                uiView.load(URLRequest(url: url))
            }
        }
        context.coordinator.duckVolume = duckVolume
    }

    final class Coordinator: NSObject {
        var loadedVideoId: String?
        var duckVolume: Float = 0.20
        private var timer: Timer?
        private let onTick: (UInt64, Bool) -> Void

        init(onTick: @escaping (UInt64, Bool) -> Void) {
            self.onTick = onTick
        }

        func startPolling(webView: WKWebView, duckVolume: Float) {
            self.duckVolume = duckVolume
            timer = Timer.scheduledTimer(withTimeInterval: 0.25, repeats: true) { [weak self, weak webView] _ in
                guard let self, let webView else { return }
                let vol = String(format: "%.2f", self.duckVolume)
                let js = "(() => { const v = document.querySelector('video'); if (!v) return '0|0'; if (Math.abs(v.volume - \(vol)) > 0.03) v.volume = \(vol); return (v.paused ? '0' : '1') + '|' + Math.floor(v.currentTime * 1000); })()"
                webView.evaluateJavaScript(js) { res, _ in
                    guard let s = res as? String else { return }
                    let parts = s.split(separator: "|")
                    if parts.count == 2 {
                        let playing = parts[0] == "1"
                        let posMs = UInt64(parts[1]) ?? 0
                        DispatchQueue.main.async {
                            self.onTick(posMs, playing)
                        }
                    }
                }
            }
        }

        deinit { timer?.invalidate() }
    }
}

@main
struct AutoDubIOSApp: App {
    @StateObject private var vm = IOSAutoDubViewModel()

    var body: some Scene {
        WindowGroup {
            IOSContentView(vm: vm)
                .onOpenURL { url in
                    vm.handleIncomingURL(url)
                }
                .onReceive(NotificationCenter.default.publisher(for: UIApplication.willEnterForegroundNotification)) { _ in
                    vm.consumeSharedLinkIfAny()
                }
        }
    }
}

struct IOSContentView: View {
    @ObservedObject var vm: IOSAutoDubViewModel

    var body: some View {
        NavigationView {
            VStack(spacing: 12) {
                HStack(spacing: 8) {
                    TextField("Dán link YouTube...", text: $vm.urlInput)
                        .textFieldStyle(.roundedBorder)
                        .autocapitalization(.none)
                        .disableAutocorrection(true)
                    Button("Mở") {
                        vm.openURLOrId(vm.urlInput)
                    }
                    .buttonStyle(.borderedProminent)
                }
                .padding(.horizontal)

                if let vid = vm.activeVideoId {
                    ZStack(alignment: .bottom) {
                        YouTubeEmbedWebView(
                            videoId: vid,
                            onTick: { pos, playing in vm.onPlayerTick(posMs: pos, playing: playing) },
                            duckVolume: vm.voiceEnabled ? 0.20 : 1.0
                        )
                        .frame(height: 230)
                        .cornerRadius(12)

                        if !vm.primarySubtitle.isEmpty {
                            VStack(alignment: .leading, spacing: 4) {
                                Text(vm.primarySubtitle)
                                    .font(.system(size: vm.fontSize, weight: .semibold))
                                    .foregroundColor(.white)
                                if !vm.secondarySubtitle.isEmpty {
                                    Text(vm.secondarySubtitle)
                                        .font(.system(size: max(11, vm.fontSize - 3)))
                                        .foregroundColor(.white.opacity(0.72))
                                }
                            }
                            .padding(10)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .background(Color.black.opacity(Double(vm.overlayOpacity)))
                            .cornerRadius(10)
                            .padding(8)
                        }
                    }
                    .padding(.horizontal)
                } else {
                    VStack(spacing: 8) {
                        Image(systemName: "play.rectangle.on.rectangle")
                            .font(.system(size: 40))
                            .foregroundColor(.accentColor)
                        Text(vm.statusText)
                            .font(.subheadline)
                            .foregroundColor(.secondary)
                            .multilineTextAlignment(.center)
                    }
                    .frame(maxWidth: .infinity)
                    .frame(height: 200)
                    .background(Color(UIColor.secondarySystemBackground))
                    .cornerRadius(12)
                    .padding(.horizontal)
                }

                Form {
                    Section("Cài đặt thuyết minh") {
                        Picker("Ngôn ngữ dịch", selection: $vm.targetLang) {
                            ForEach(vm.languages) { lang in
                                Text(lang.label).tag(lang.code)
                            }
                        }
                        Picker("Giọng đọc", selection: $vm.voicePref) {
                            Text("Tự động (Google Online → Siri)").tag("auto")
                            Text("Google Online").tag("google_tts")
                            Text("Nữ").tag("female")
                            Text("Nam").tag("male")
                        }
                        Toggle("Bật thuyết minh", isOn: $vm.voiceEnabled)
                        VStack(alignment: .leading) {
                            Text(String(format: "Tốc độ: %.2fx (Thích ứng: %.2fx)", vm.speechRate, vm.calibratedRate))
                                .font(.caption)
                            Slider(value: $vm.speechRate, in: 0.75...1.60, step: 0.05)
                        }
                        VStack(alignment: .leading) {
                            Text("Độ mờ nền sub: \(Int(vm.overlayOpacity * 100))%")
                                .font(.caption)
                            Slider(value: $vm.overlayOpacity, in: 0.15...1.0, step: 0.05)
                        }
                    }

                    Section("Hỗ trợ & Cộng đồng") {
                        Link("Ủng hộ Coffee (PayPal)", destination: URL(string: "https://www.paypal.com/cgi-bin/webscr?cmd=_xclick&business=admin%40d3s.one&item_name=Support+Auto+Dub+Translate&currency_code=USD")!)
                        Link("Thảo luận & Báo lỗi (GitHub)", destination: URL(string: "https://github.com/vozinpro/autodub/discussions")!)
                    }
                }
            }
            .navigationTitle("Auto Dub Translate")
            .navigationBarTitleDisplayMode(.inline)
        }
    }
}
