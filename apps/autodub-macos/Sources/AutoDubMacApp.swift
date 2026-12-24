import AppKit
import Combine
import Foundation
import SwiftUI

@MainActor
final class AutoDubViewModel: ObservableObject {
    @Published var autoDetectEnabled: Bool { didSet { UserDefaults.standard.set(autoDetectEnabled, forKey: "autoDetect") } }
    @Published var voiceEnabled: Bool { didSet { UserDefaults.standard.set(voiceEnabled, forKey: "voiceEnabled"); if !voiceEnabled { speech.stop() } } }
    @Published var showOverlay: Bool { didSet { UserDefaults.standard.set(showOverlay, forKey: "showOverlay"); overlay.update(state: self) } }
    @Published var targetLang: String { didSet { UserDefaults.standard.set(targetLang, forKey: "targetLang"); reloadForLanguageChange() } }
    @Published var voicePref: String { didSet { UserDefaults.standard.set(voicePref, forKey: "voicePref") } }
    @Published var speechRate: Float { didSet { UserDefaults.standard.set(speechRate, forKey: "speechRate") } }
    @Published var overlayOpacity: Float { didSet { UserDefaults.standard.set(overlayOpacity, forKey: "overlayOpacity") } }
    @Published var fontSize: CGFloat { didSet { UserDefaults.standard.set(Double(fontSize), forKey: "fontSize") } }
    @Published var duckVolume: Float { didSet { UserDefaults.standard.set(duckVolume, forKey: "duckVolume") } }

    @Published var browser = MacBrowserMedia()
    @Published var session: LoadedSession?
    @Published var phase: String = "Đang chờ bạn mở YouTube trên Safari / Chrome / Cốc Cốc..."
    @Published var primarySubtitleText: String = "Mở YouTube để Auto Dub tự động thuyết minh..."
    @Published var secondarySubtitleText: String = ""
    @Published var isSpeaking: Bool = false
    @Published var calibratedRate: Float = 1.20
    @Published var rateLocked: Bool = false
    @Published var loadingKey: String?
    @Published var errorText: String?
    @Published var languages: [SupportedLanguage] = []
    @Published var accessibilityGranted: Bool = false
    @Published var watchdogStatus: String = "Chờ YouTube"

    private let bridge = AutoDubCoreBridge.shared
    private let speech = NativeSpeechEngine()
    private let overlay = SubtitleOverlayController()
    private var timer: Timer?
    private var tickBusy = false
    private var titleToVideoId: [String: String] = [:]
    private var stableVidSeen: (vid: String, title: String, since: Date)?
    private var failedCooldown: [String: Date] = [:]
    private var lastSpokenIdx: Int?
    private var calibStartedAt: Date?
    private var translatingWindow = false
    private var lastPosMs: UInt64 = 0
    private var lastRawClockMs: UInt64 = 0
    private var lastRawClockAt: Date?
    private var fallbackClockExactMs: Double = 0
    private var lastTickDate = Date()
    private var wasAdPlaying = false
    private var appNapActivity: NSObjectProtocol?

    private var fallbackClockMs: UInt64 {
        UInt64(max(0, fallbackClockExactMs.rounded()))
    }

    var overlayVisibleNow: Bool {
        guard autoDetectEnabled, showOverlay else { return false }
        if let sess = session, sess.alreadyTargetLang { return false }
        return browser.detected && (browser.isPlaying || browser.isAdPlaying || loadingKey != nil || session != nil)
    }

    var currentVoiceSummary: String {
        speech.availableVoicesSummary(for: targetLang, voicePref: voicePref)
    }

    var overlayBadgeText: String {
        let lang = targetLang.uppercased()
        let pace = String(format: "%.2fx", calibratedRate)
        if browser.isAdPlaying { return "Auto Dub · \(lang) · Quảng cáo YouTube" }
        if loadingKey != nil { return "Auto Dub · \(lang) · Đang tải phụ đề..." }
        if !rateLocked && session != nil { return "Auto Dub · \(lang) · Đang căn tốc độ (\(pace))" }
        return "Auto Dub · \(lang) · \(speech.availableVoicesSummary(for: targetLang, voicePref: voicePref)) · \(pace)"
    }

    init() {
        let d = UserDefaults.standard
        self.autoDetectEnabled = d.object(forKey: "autoDetect") as? Bool ?? true
        self.voiceEnabled = d.object(forKey: "voiceEnabled") as? Bool ?? true
        self.showOverlay = d.object(forKey: "showOverlay") as? Bool ?? true
        self.targetLang = d.string(forKey: "targetLang") ?? "vi"
        self.voicePref = d.string(forKey: "voicePref") ?? "auto"
        self.speechRate = d.object(forKey: "speechRate") as? Float ?? 1.0
        self.overlayOpacity = d.object(forKey: "overlayOpacity") as? Float ?? 0.80
        let savedFont = d.double(forKey: "fontSize")
        self.fontSize = savedFont > 10 ? CGFloat(savedFont) : 16
        self.duckVolume = d.object(forKey: "duckVolume") as? Float ?? 0.20

        self.languages = bridge.supportedLanguages()
        let axNow = MacBrowserMonitor.isAccessibilityTrusted(prompt: false)
        if !axNow && !d.bool(forKey: "axPromptedOnce") {
            d.set(true, forKey: "axPromptedOnce")
            self.accessibilityGranted = MacBrowserMonitor.isAccessibilityTrusted(prompt: true)
        } else {
            self.accessibilityGranted = axNow
        }

        let appSupport = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first?
            .appendingPathComponent("AutoDubTranslate", isDirectory: true)
        if let dir = appSupport {
            try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
            bridge.analyticsInit(
                storageDir: dir.path,
                platform: "macos",
                targetLang: self.targetLang,
                voiceEngine: self.voicePref
            )
        }

        speech.onSpeechFinished = { [weak self] in
            self?.isSpeaking = false
        }
        appNapActivity = ProcessInfo.processInfo.beginActivity(
            options: [.userInitiated, .latencyCritical],
            reason: "Real-time YouTube subtitle and dubbing synchronization"
        )
        startMonitorLoop()
    }

    func requestAccessibility() {
        accessibilityGranted = MacBrowserMonitor.isAccessibilityTrusted(prompt: true)
    }

    func resetOverlayPosition() {
        overlay.resetPosition()
        overlay.update(state: self)
    }

    func openSpokenContentSettings() {
        if let url = URL(string: "x-apple.systempreferences:com.apple.Accessibility-Settings.extension?SpokenContent") {
            NSWorkspace.shared.open(url)
        }
    }

    func stopSpeechNow() {
        speech.stop()
        isSpeaking = false
    }

    func openSupportURL(_ urlStr: String) {
        if let url = URL(string: urlStr) {
            NSWorkspace.shared.open(url)
        }
    }

    func copyDiagnostics() {
        let diag = """
        Auto Dub Translate macOS v\(bridge.version())
        Browser: \(browser.browserName) (\(browser.videoId ?? "none"))
        Lang: \(targetLang) | Voice: \(speech.availableVoicesSummary(for: targetLang))
        Rate: \(calibratedRate)x (locked=\(rateLocked))
        Phase: \(phase)
        """
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(diag, forType: .string)
    }

    private func reloadForLanguageChange() {
        speech.stop()
        isSpeaking = false
        session = nil
        lastSpokenIdx = nil
        calibStartedAt = nil
        rateLocked = false
    }

    private func startMonitorLoop() {
        timer = Timer.scheduledTimer(withTimeInterval: 0.25, repeats: true) { [weak self] _ in
            Task { @MainActor [weak self] in
                await self?.tick()
            }
        }
    }

    private func tick() async {
        guard !tickBusy else { return }
        tickBusy = true
        defer {
            tickBusy = false
            let activeVid = browser.videoId ?? titleToVideoId[browser.windowTitle]
            let activePos = browser.positionMs > 0 ? browser.positionMs : fallbackClockMs
            if autoDetectEnabled {
                updateWatchdogSummary(detectedMedia: browser, resolvedVid: activeVid, posMs: activePos)
            } else {
                watchdogStatus = "Đã tạm tắt"
            }
            overlay.update(state: self)
        }

        accessibilityGranted = MacBrowserMonitor.isAccessibilityTrusted(prompt: false)

        let shouldDuck = autoDetectEnabled && voiceEnabled && (session?.alreadyTargetLang == false) && browser.isPlaying && !browser.isAdPlaying
        let duckVal = duckVolume
        let prefBundle = browser.bundleId.isEmpty ? nil : browser.bundleId
        let detectedMedia = await Task.detached(priority: .utility) {
            MacBrowserMonitor.detectActiveYouTube(preferredBundleId: prefBundle, duckVolume: duckVal, shouldDuck: shouldDuck)
        }.value

        let elapsedMs = max(0, Date().timeIntervalSince(lastTickDate) * 1000.0)
        lastTickDate = Date()
        browser = detectedMedia

        if let vid = detectedMedia.videoId, !detectedMedia.windowTitle.isEmpty {
            let now = Date()
            if let prev = stableVidSeen, prev.vid == vid, prev.title == detectedMedia.windowTitle {
                if now.timeIntervalSince(prev.since) >= 1.4 {
                    titleToVideoId[detectedMedia.windowTitle] = vid
                }
            } else {
                stableVidSeen = (vid: vid, title: detectedMedia.windowTitle, since: now)
            }
        } else {
            stableVidSeen = nil
        }

        if detectedMedia.isAdPlaying {
            wasAdPlaying = true
            if speech.isSpeaking {
                speech.stop()
                isSpeaking = false
            }
        } else {
            if wasAdPlaying {
                wasAdPlaying = false
                lastSpokenIdx = nil
                lastPosMs = 0
                lastRawClockMs = 0
                lastRawClockAt = nil
                fallbackClockExactMs = 0
                calibStartedAt = nil
                rateLocked = false
                speech.stop()
                isSpeaking = false
                primarySubtitleText = ""
                secondarySubtitleText = ""
            }

            if detectedMedia.positionMs > 0 {
                let prevPosMs = lastPosMs
                let rawPos = detectedMedia.positionMs
                let effectivePos: UInt64
                if detectedMedia.supportsJsControl {
                    effectivePos = rawPos
                } else {
                    // AX slider updates in 1s integer steps and can freeze at its last value when ytp-autohide hides the HUD.
                    // Only re-anchor when AX reports a NEW position; otherwise let wall clock advance smoothly while playing.
                    if rawPos != lastRawClockMs {
                        lastRawClockMs = rawPos
                        lastRawClockAt = Date()
                        let leadMs: Double = detectedMedia.isPlaying ? 350.0 : 0.0
                        let anchored = Double(rawPos) + leadMs
                        let jumped = prevPosMs > 0 && abs(anchored - fallbackClockExactMs) >= 1800.0
                        if prevPosMs == 0 || jumped || anchored > fallbackClockExactMs {
                            fallbackClockExactMs = anchored
                        }
                    } else if detectedMedia.isPlaying {
                        fallbackClockExactMs += elapsedMs
                    }
                    effectivePos = fallbackClockMs
                }

                let jumpedBack = prevPosMs > 0 && effectivePos + 1500 < prevPosMs
                let jumpedForward = prevPosMs > 0 && effectivePos > prevPosMs + 6500
                if jumpedBack || jumpedForward {
                    lastSpokenIdx = session?.segments.lastIndex(where: { $0.endMs < effectivePos })
                    speech.stop()
                    isSpeaking = false
                }
                lastPosMs = effectivePos
                fallbackClockExactMs = Double(effectivePos)
            } else if detectedMedia.isPlaying {
                fallbackClockExactMs += elapsedMs
                lastPosMs = fallbackClockMs
            }
        }

        guard autoDetectEnabled else {
            watchdogStatus = "Đã tạm tắt"
            phase = "Auto Dub đang tạm tắt"
            speech.stop()
            isSpeaking = false
            return
        }

        let resolvedVid = detectedMedia.videoId ?? titleToVideoId[detectedMedia.windowTitle]
        enforceVoiceWatchdog(detectedMedia: detectedMedia, resolvedVid: resolvedVid)

        if let vid = resolvedVid {
            if session?.videoId != vid || session?.targetLang != targetLang {
                if session != nil { resetActiveSession() }
            }
            let desiredKey = "\(vid):\(targetLang)"
            let coolingDown = failedCooldown[desiredKey].map { Date().timeIntervalSince($0) < 20 } ?? false
            if (session?.videoId != vid || session?.targetLang != targetLang) && loadingKey != desiredKey && !coolingDown {
                startLoadSession(videoId: vid, lang: targetLang, key: desiredKey)
                return
            }
            if session?.videoId != vid {
                return
            }
        } else if detectedMedia.detected, !detectedMedia.windowTitle.isEmpty {
            if session != nil { resetActiveSession() }
            let queryTitle = cleanWindowTitle(detectedMedia.windowTitle)
            if !queryTitle.isEmpty, failedCooldown[queryTitle].map({ Date().timeIntervalSince($0) < 15 }) != true {
                if let cachedVid = titleToVideoId[queryTitle] {
                    let desiredKey = "\(cachedVid):\(targetLang)"
                    if session?.videoId != cachedVid && loadingKey != desiredKey {
                        startLoadSession(videoId: cachedVid, lang: targetLang, key: desiredKey)
                    }
                } else {
                    resolveMetadata(title: queryTitle)
                }
            }
            return
        } else {
            if session != nil || loadingKey != nil {
                loadingKey = nil
                resetActiveSession()
            }
            phase = "Đang chờ bạn mở YouTube trên Safari / Chrome / Cốc Cốc..."
            return
        }

        guard let active = session else { return }
        if active.alreadyTargetLang {
            phase = "Video đã dùng đúng ngôn ngữ đích (\(targetLang)) — tự bỏ qua."
            return
        }

        if detectedMedia.isAdPlaying {
            phase = "Đang chiếu quảng cáo YouTube — chờ vào video chính..."
            primarySubtitleText = "Đang chiếu quảng cáo YouTube (phụ đề đã sẵn sàng)..."
            secondarySubtitleText = ""
            translateLookaheadIfNeeded(active: active, posMs: 0)
            return
        }

        let posMs = detectedMedia.positionMs > 0 ? lastPosMs : fallbackClockMs
        updateCurrentSubtitle(active: active, posMs: posMs)
        translateLookaheadIfNeeded(active: active, posMs: posMs)

        if !detectedMedia.isPlaying {
            if speech.isSpeaking {
                lastSpokenIdx = active.segments.lastIndex(where: { $0.endMs < posMs })
                speech.stop()
                isSpeaking = false
            }
            phase = "YouTube đang tạm dừng"
            return
        }

        if let started = speech.speakingStartedAt, speech.isSpeaking, Date().timeIntervalSince(started) > 28 {
            speech.stop()
            isSpeaking = false
        }

        if voiceEnabled && !speech.isSpeaking {
            if !rateLocked {
                if calibStartedAt == nil { calibStartedAt = Date() }
                calibratedRate = bridge.calibrateRate(segments: active.segments, anchorMs: posMs, targetLang: targetLang, baseRate: speechRate)
                if let s = calibStartedAt, Date().timeIntervalSince(s) >= 30 {
                    rateLocked = true
                }
            }
            if let dir = bridge.nextDirective(
                segments: active.segments,
                posMs: posMs,
                lastSpokenIdx: lastSpokenIdx,
                fixedRate: calibratedRate,
                duckVolume: duckVolume
            ) {
                if dir.segmentIndex < active.segments.count,
                   let tr = active.segments[dir.segmentIndex].textTranslated,
                   !tr.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
                   active.videoId == resolvedVid,
                   !detectedMedia.isAdPlaying,
                   detectedMedia.isPlaying
                {
                    let seg = active.segments[dir.segmentIndex]
                    let lagMs = posMs > seg.startMs ? (posMs - seg.startMs) : 0
                    let catchUpBoost: Float = lagMs > 900 ? 0.22 : (lagMs > 400 ? 0.12 : 0.0)
                    let effectiveRate = min(1.65, dir.speechRate + catchUpBoost)
                    lastSpokenIdx = seg.id
                    isSpeaking = true
                    speech.speak(
                        text: tr,
                        targetLang: targetLang,
                        rate: effectiveRate,
                        voicePref: voicePref,
                        videoId: active.videoId,
                        segmentId: seg.id
                    )
                    prefetchUpcomingSpeech(active: active, fromIdx: dir.segmentIndex + 1)
                }
            }
        }
    }

    private func resetActiveSession() {
        session = nil
        lastSpokenIdx = nil
        calibStartedAt = nil
        rateLocked = false
        lastPosMs = 0
        lastRawClockMs = 0
        lastRawClockAt = nil
        fallbackClockExactMs = 0
        speech.stop()
        isSpeaking = false
    }

    private func enforceVoiceWatchdog(detectedMedia: MacBrowserMedia, resolvedVid: String?) {
        guard speech.isSpeaking else { return }
        let mismatchVideo = (resolvedVid == nil) || (speech.speakingVideoId != resolvedVid) || (session?.videoId != resolvedVid)
        if !detectedMedia.detected || detectedMedia.isAdPlaying || !detectedMedia.isPlaying || !voiceEnabled || mismatchVideo {
            speech.stop()
            isSpeaking = false
        }
    }

    private func updateWatchdogSummary(detectedMedia: MacBrowserMedia, resolvedVid: String?, posMs: UInt64) {
        let mode: String
        if detectedMedia.supportsJsControl {
            mode = "Safari/Browser JS"
        } else if accessibilityGranted && detectedMedia.hasPositionClock {
            mode = "Accessibility UI (không cần JS)"
        } else if accessibilityGranted {
            mode = "URL + IOKit + AX"
        } else {
            mode = "URL + IOKit (không cần JS)"
        }
        let vidLabel = resolvedVid ?? "chưa rõ"
        let voiceState: String
        if speech.isSpeaking {
            let sv = speech.speakingVideoId ?? "?"
            let seg = speech.speakingSegmentId.map { "#\($0 + 1)" } ?? ""
            voiceState = sv == resolvedVid ? "Đọc khớp \(sv) \(seg)" : "Lệch (\(sv) != \(vidLabel)) → đã ngắt"
        } else {
            voiceState = "Chờ câu kế"
        }
        let sec = posMs / 1000
        watchdogStatus = "\(mode) · Video: \(vidLabel) (\(sec)s) · Voice: \(voiceState)"
    }

    private static func extractInitialSeekMs(from urlStr: String?) -> UInt64 {
        guard let urlStr, let comps = URLComponents(string: urlStr) else { return 0 }
        let raw = comps.queryItems?.first(where: { $0.name == "t" || $0.name == "start" })?.value
        guard let raw, !raw.isEmpty else { return 0 }
        let cleaned = raw.trimmingCharacters(in: CharacterSet(charactersIn: "sS"))
        if let secs = UInt64(cleaned) { return secs * 1000 }
        return 0
    }

    private func cleanWindowTitle(_ title: String) -> String {
        if let range = title.range(of: " - youtube", options: [.caseInsensitive, .backwards]) {
            return String(title[..<range.lowerBound]).trimmingCharacters(in: .whitespacesAndNewlines)
        }
        return title
    }

    private func resolveMetadata(title: String) {
        guard loadingKey != "meta:\(title)" else { return }
        loadingKey = "meta:\(title)"
        phase = "Đang nhận diện video: \(title)"
        let b = bridge
        Task { [weak self] in
            let found = await Task.detached {
                b.resolveVideoIdByMetadata(title: title, channel: "", durationMs: 0)
            }.value
            guard let self else { return }
            if self.loadingKey == "meta:\(title)" { self.loadingKey = nil }
            if let vid = found {
                self.titleToVideoId[title] = vid
            } else {
                self.failedCooldown[title] = Date()
            }
        }
    }

    private func startLoadSession(videoId: String, lang: String, key: String) {
        loadingKey = key
        errorText = nil
        speech.stop()
        isSpeaking = false
        session = nil
        lastSpokenIdx = nil
        calibStartedAt = nil
        rateLocked = false
        let seedMs = Self.extractInitialSeekMs(from: browser.url)
        lastPosMs = 0
        fallbackClockExactMs = Double(seedMs)
        phase = "Đang tải phụ đề (\(videoId))..."
        primarySubtitleText = phase
        secondarySubtitleText = ""

        let b = bridge
        let rate = speechRate
        let voiceEngine = voicePref
        Task { [weak self] in
            let result: Result<LoadedSession, Error> = await Task.detached {
                do {
                    var loaded = try b.loadVideoSession(videoIdOrUrl: videoId, targetLang: lang, baseRate: rate)
                    if !loaded.alreadyTargetLang && !loaded.segments.isEmpty {
                        let firstEnd = min(14, loaded.segments.count)
                        let inputs = loaded.segments[0..<firstEnd].map(\.textSrc)
                        if let lines = try? b.translateBatch(inputs: inputs, srcLang: loaded.sourceLang, targetLang: lang) {
                            for (i, line) in lines.enumerated() where i < firstEnd && !line.isEmpty {
                                loaded.segments[i].textTranslated = line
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
            case .success(let finalSession):
                self.session = finalSession
                self.calibratedRate = b.calibrateRate(segments: finalSession.segments, anchorMs: self.fallbackClockMs, targetLang: lang, baseRate: rate)
                self.phase = "Đang thuyết minh (\(finalSession.segments.count) câu)"
                self.prefetchUpcomingSpeech(active: finalSession, fromIdx: 0)
                b.analyticsTrack(eventName: "dub_session_start", params: [
                    "source_lang": finalSession.sourceLang,
                    "target_lang": lang,
                    "voice_engine": voiceEngine,
                    "segment_count": finalSession.segments.count,
                ])
            case .failure(let error):
                self.failedCooldown[key] = Date()
                self.errorText = error.localizedDescription
                self.phase = "Không tải được phụ đề: \(error.localizedDescription)"
            }
        }
    }

    private func translateLookaheadIfNeeded(active: LoadedSession, posMs: UInt64) {
        guard !translatingWindow else { return }
        let curIdx = active.segments.firstIndex(where: { $0.endMs >= posMs }) ?? 0
        let winEnd = min(curIdx + 14, active.segments.count)
        guard let rel = (curIdx..<winEnd).first(where: { active.segments[$0].textTranslated == nil }) else { return }
        let uEnd = min(rel + 10, active.segments.count)
        let inputs = active.segments[rel..<uEnd].map(\.textSrc)
        let vid = active.videoId
        let tgt = active.targetLang
        let src = active.sourceLang
        translatingWindow = true
        let b = bridge

        Task { [weak self] in
            let lines = await Task.detached {
                try? b.translateBatch(inputs: inputs, srcLang: src, targetLang: tgt)
            }.value
            guard let self else { return }
            self.translatingWindow = false
            guard var cur = self.session, cur.videoId == vid, cur.targetLang == tgt, let lines else { return }
            for (i, line) in lines.enumerated() where rel + i < cur.segments.count && !line.isEmpty {
                cur.segments[rel + i].textTranslated = line
            }
            self.session = cur
            self.prefetchUpcomingSpeech(active: cur, fromIdx: rel)
        }
    }

    private func prefetchUpcomingSpeech(active: LoadedSession, fromIdx: Int) {
        guard voiceEnabled, !active.alreadyTargetLang else { return }
        if voicePref == "google_tts" || voicePref == "auto" {
            let endIdx = min(fromIdx + 5, active.segments.count)
            guard fromIdx < endIdx else { return }
            let texts = active.segments[fromIdx..<endIdx].compactMap(\.textTranslated)
            if !texts.isEmpty {
                speech.prefetchGoogleTTS(texts: texts, targetLang: active.targetLang)
            }
        }
    }

    private func updateCurrentSubtitle(active: LoadedSession, posMs: UInt64) {
        let seg = active.segments.first(where: { posMs + 300 >= $0.startMs && posMs <= $0.endMs + 400 })
            ?? active.segments.last(where: { posMs > $0.endMs && posMs <= $0.endMs + 2200 })
        if let seg {
            primarySubtitleText = seg.textTranslated ?? seg.textSrc
            secondarySubtitleText = seg.textTranslated != nil ? seg.textSrc : ""
        }
    }
}

@main
struct AutoDubMacApp: App {
    @StateObject private var vm = AutoDubViewModel()

    var body: some Scene {
        Window("Auto Dub Translate", id: "main") {
            MacControlView(vm: vm)
                .frame(width: 480, height: 540)
        }
        .windowResizability(.contentSize)

        MenuBarExtra("Auto Dub", systemImage: vm.autoDetectEnabled ? "captions.bubble.fill" : "captions.bubble") {
            Button(vm.autoDetectEnabled ? "Tạm tắt Auto Dub" : "Bật Auto Dub") {
                vm.autoDetectEnabled.toggle()
            }
            Button(vm.showOverlay ? "Ẩn phụ đề nổi" : "Hiện phụ đề nổi") {
                vm.showOverlay.toggle()
            }
            Divider()
            Button("Mở bảng điều khiển") {
                NSApp.activate(ignoringOtherApps: true)
                if let win = NSApp.windows.first(where: { $0.title == "Auto Dub Translate" }) {
                    win.makeKeyAndOrderFront(nil)
                }
            }
            Divider()
            Button("Thoát Auto Dub") {
                NSApplication.shared.terminate(nil)
            }
        }
    }
}

struct MacControlView: View {
    @ObservedObject var vm: AutoDubViewModel

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                HStack {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("Auto Dub Translate")
                            .font(.title2.bold())
                        Text(vm.phase)
                            .font(.caption)
                            .foregroundColor(.secondary)
                    }
                    Spacer()
                    Toggle("Auto Dub", isOn: $vm.autoDetectEnabled)
                        .toggleStyle(.switch)
                        .labelsHidden()
                }
                .padding()
                .background(Color(NSColor.controlBackgroundColor))
                .cornerRadius(12)

                if !vm.accessibilityGranted {
                    HStack {
                        Text("Cấp quyền Accessibility (1 lần) để Auto Dub đọc chính xác timeline YouTube, khung video và tự tạm dừng khi có quảng cáo.")
                            .font(.caption)
                        Spacer()
                        Button("Cấp quyền") { vm.requestAccessibility() }
                    }
                    .padding(10)
                    .background(Color.orange.opacity(0.14))
                    .cornerRadius(10)
                }

                VStack(alignment: .leading, spacing: 4) {
                    Text("Giám sát đồng bộ (Watchdog): \(vm.watchdogStatus)")
                        .font(.caption2)
                        .foregroundColor(.secondary)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(10)
                .background(Color(NSColor.controlBackgroundColor))
                .cornerRadius(10)

                HStack {
                    Text("Giọng hiện tại: \(vm.currentVoiceSummary)")
                        .font(.caption)
                    Spacer()
                    Button("Tải giọng Siri nâng cao") { vm.openSpokenContentSettings() }
                }
                .padding(10)
                .background(Color.blue.opacity(0.10))
                .cornerRadius(10)

                VStack(alignment: .leading, spacing: 10) {
                    Picker("Ngôn ngữ dịch", selection: $vm.targetLang) {
                        ForEach(vm.languages) { lang in
                            Text(lang.label).tag(lang.code)
                        }
                    }

                    Picker("Giọng đọc", selection: $vm.voicePref) {
                        Text("Tự động (Google Online → Siri)").tag("auto")
                        Text("Google Online").tag("google_tts")
                        Text("macOS Nữ").tag("female")
                        Text("macOS Nam").tag("male")
                    }

                    HStack {
                        Toggle("Phụ đề nổi", isOn: $vm.showOverlay)
                        Spacer()
                        Toggle("Đọc thuyết minh", isOn: $vm.voiceEnabled)
                        Button("Dừng câu") { vm.stopSpeechNow() }
                    }

                    VStack(alignment: .leading, spacing: 4) {
                        Text(String(format: "Tốc độ gốc: %.2fx (Thích ứng: %.2fx)", vm.speechRate, vm.calibratedRate))
                            .font(.caption)
                        Slider(value: $vm.speechRate, in: 0.75...1.60, step: 0.05)
                    }

                    VStack(alignment: .leading, spacing: 4) {
                        Text("Âm lượng YouTube gốc khi đọc: \(Int((vm.duckVolume * 100).rounded()))%")
                            .font(.caption)
                        Slider(value: $vm.duckVolume, in: 0.05...1.0, step: 0.05)
                    }

                    VStack(alignment: .leading, spacing: 4) {
                        HStack {
                            Text("Độ mờ nền phụ đề: \(Int((vm.overlayOpacity * 100).rounded()))%")
                                .font(.caption)
                            Spacer()
                            Text("Cỡ chữ: \(Int(vm.fontSize))px")
                                .font(.caption)
                        }
                        Slider(value: $vm.overlayOpacity, in: 0.0...1.0, step: 0.05)
                        Slider(value: $vm.fontSize, in: 12...30, step: 1)
                    }

                    HStack {
                        Button("Cân lại vị trí phụ đề") { vm.resetOverlayPosition() }
                        Spacer()
                    }
                }
                .padding()
                .background(Color(NSColor.controlBackgroundColor))
                .cornerRadius(12)

                VStack(alignment: .leading, spacing: 8) {
                    Text("Ủng hộ & Hỗ trợ (admin@d3s.one)")
                        .font(.headline)
                    HStack {
                        Button("Coffee $2") {
                            vm.openSupportURL("https://www.paypal.com/cgi-bin/webscr?cmd=_xclick&business=admin%40d3s.one&item_name=Support+Auto+Dub+Translate&amount=2&currency_code=USD")
                        }
                        Button("Coffee $5") {
                            vm.openSupportURL("https://www.paypal.com/cgi-bin/webscr?cmd=_xclick&business=admin%40d3s.one&item_name=Support+Auto+Dub+Translate&amount=5&currency_code=USD")
                        }
                        Button("GitHub Thảo luận") {
                            vm.openSupportURL("https://github.com/vozinpro/autodub/discussions")
                        }
                        Button("Copy log") { vm.copyDiagnostics() }
                    }
                }
                .padding()
                .background(Color(NSColor.controlBackgroundColor))
                .cornerRadius(12)
            }
            .padding()
        }
    }
}
