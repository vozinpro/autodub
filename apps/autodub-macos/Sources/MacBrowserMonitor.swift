import AppKit
import ApplicationServices
import CoreGraphics
import Foundation
import IOKit.pwr_mgt

struct MacBrowserMedia: Sendable {
    var detected: Bool = false
    var browserName: String = ""
    var bundleId: String = ""
    var windowTitle: String = ""
    var url: String?
    var videoId: String?
    var isPlaying: Bool = false
    var isAdPlaying: Bool = false
    var positionMs: UInt64 = 0
    var durationMs: UInt64 = 0
    var supportsJsControl: Bool = false
    var hasPositionClock: Bool = false
    var safariJsBlocked: Bool = false
    var isWindowFrontmostOrVisible: Bool = false
    var videoRectNS: NSRect? = nil
    var isFullscreen: Bool = false
}

private struct NowPlayingSnapshot {
    var title: String = ""
    var artist: String = ""
    var elapsedMs: UInt64 = 0
    var durationMs: UInt64 = 0
    var isPlaying: Bool = false
    var hasPlayingState: Bool = false
    var hasData: Bool = false
}

enum MacBrowserMonitor {
    private static let nonBrowserBundleKeywords = [
        "autodub", "apple.finder", "apple.terminal", "iterm2", "vscode", "cursor",
        "xcode", "jetbrains", "slack", "discord", "telegram", "whatsapp", "zoom",
        "spotify", "apple.music", "vlc", "iina", "notion", "obsidian",
    ]

    private static let chromiumKeywords = [
        "chrome", "edge", "brave", "coccoc", "vivaldi", "opera", "chromium",
        "thebrowser.browser", "arc", "thorium", "yandex", "whale",
    ]

    private final class MediaRemoteLoader {
        static let shared = MediaRemoteLoader()
        private let handle: UnsafeMutableRawPointer?
        private let getPlayingSym: UnsafeMutableRawPointer?

        private init() {
            handle = dlopen("/System/Library/PrivateFrameworks/MediaRemote.framework/MediaRemote", RTLD_NOW)
            getPlayingSym = handle.flatMap { dlsym($0, "MRMediaRemoteGetNowPlayingApplicationIsPlaying") }
        }

        func snapshot() -> NowPlayingSnapshot {
            var snap = NowPlayingSnapshot()
            if let sym = getPlayingSym {
                typealias Fn = @convention(c) (DispatchQueue, @escaping @convention(block) (Bool) -> Void) -> Void
                let fn = unsafeBitCast(sym, to: Fn.self)
                let sema = DispatchSemaphore(value: 0)
                fn(DispatchQueue.global(qos: .userInitiated)) { playing in
                    snap.isPlaying = playing
                    snap.hasPlayingState = true
                    sema.signal()
                }
                _ = sema.wait(timeout: .now() + 0.35)
            }
            return snap
        }
    }

    private static func isBrowserMediaPlayingViaPowerAssertions(pid: pid_t) -> Bool? {
        var ref: Unmanaged<CFDictionary>?
        guard IOPMCopyAssertionsByProcess(&ref) == kIOReturnSuccess,
              let dict = ref?.takeRetainedValue() as? [NSNumber: [[String: Any]]]
        else {
            return nil
        }
        let pidToken = ":\(pid)-"
        for (ownerPid, assertions) in dict {
            let pidInt = ownerPid.int32Value
            for item in assertions {
                let name = (item["AssertName"] as? String ?? "").lowercased()
                if pidInt == pid {
                    if name.contains("htmlmediaelement") || name.contains("playing video") || name.contains("playing audio") || name.contains("video wake lock") || name.contains("media playback") {
                        return true
                    }
                } else if name.contains(pidToken) && name.contains("media playback") {
                    return true
                }
            }
        }
        return false
    }

    static func isAccessibilityTrusted(prompt: Bool = false) -> Bool {
        let key = kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String
        let options = [key: prompt] as CFDictionary
        return AXIsProcessTrustedWithOptions(options)
    }

    private static var lastDiagWrite = Date.distantPast
    private static func writeAXDiag(_ text: String) {
        let now = Date()
        guard now.timeIntervalSince(lastDiagWrite) >= 1.5 else { return }
        lastDiagWrite = now
        if let dir = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first?
            .appendingPathComponent("AutoDubTranslate", isDirectory: true)
        {
            try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
            let url = dir.appendingPathComponent("ax_diag.txt")
            try? text.write(to: url, atomically: true, encoding: .utf8)
        }
    }

    static func detectActiveYouTube(
        preferredBundleId: String?,
        duckVolume: Float?,
        shouldDuck: Bool
    ) -> MacBrowserMedia {
        let runningApps = NSWorkspace.shared.runningApplications
            .filter { $0.activationPolicy == .regular }
        let frontBundle = NSWorkspace.shared.frontmostApplication?.bundleIdentifier ?? ""

        let sortedApps = runningApps.sorted { a, b in
            let ab = a.bundleIdentifier ?? ""
            let bb = b.bundleIdentifier ?? ""
            if ab == preferredBundleId && bb != preferredBundleId { return true }
            if bb == preferredBundleId && ab != preferredBundleId { return false }
            if ab == frontBundle && bb != frontBundle { return true }
            if bb == frontBundle && ab != frontBundle { return false }
            return false
        }

        let nowPlaying = MediaRemoteLoader.shared.snapshot()
        let targetVol = shouldDuck ? (duckVolume ?? 0.20) : 1.0

        // 1. WebKit / Safari browsers — ONLY check current active tab of front window (never stale background tabs!)
        for app in sortedApps {
            guard let bid = app.bundleIdentifier, !isExcludedApp(bid) else { continue }
            let low = bid.lowercased()
            if low == "com.apple.safari" || low == "com.apple.safaritechnologypreview" || low == "com.kagi.kagimacos" {
                if let snap = probeWebKitBrowser(
                    bundleId: bid,
                    pid: app.processIdentifier,
                    browserName: app.localizedName ?? "Safari",
                    isFront: bid == frontBundle,
                    duckVolume: targetVol,
                    shouldDuck: shouldDuck,
                    nowPlaying: nowPlaying
                ) {
                    return snap
                }
            }
        }

        // 2. Chromium-family browsers — ONLY check active tab of front window
        for app in sortedApps {
            guard let bid = app.bundleIdentifier, !isExcludedApp(bid) else { continue }
            let low = bid.lowercased()
            if chromiumKeywords.contains(where: { low.contains($0) }) {
                if let snap = probeChromiumBrowser(
                    bundleId: bid,
                    pid: app.processIdentifier,
                    browserName: app.localizedName ?? bid,
                    isFront: bid == frontBundle,
                    duckVolume: targetVol,
                    shouldDuck: shouldDuck,
                    nowPlaying: nowPlaying
                ) {
                    return snap
                }
            }
        }

        // 3. Universal Accessibility + CGWindow fallback ONLY for non-Safari/non-Chromium browsers (e.g. Firefox / Zen)
        let axTrusted = isAccessibilityTrusted(prompt: false)
        let nonScriptableApps = sortedApps.filter { app in
            guard let bid = app.bundleIdentifier?.lowercased() else { return false }
            if isExcludedApp(bid) { return false }
            if bid == "com.apple.safari" || bid == "com.apple.safaritechnologypreview" || bid == "com.kagi.kagimacos" { return false }
            if chromiumKeywords.contains(where: { bid.contains($0) }) { return false }
            return true
        }
        for app in nonScriptableApps {
            guard let bid = app.bundleIdentifier else { continue }
            if axTrusted, let (title, winRectNS, axPlayer) = readYouTubeWindowAX(pid: app.processIdentifier) {
                let rect = axPlayer.rect ?? winRectNS.map { estimateYouTubePlayerRect(fromWinBoundsNS: $0, isWatchPage: true) }
                let isAd = axPlayer.isAd || detectAdFromNowPlaying(tabTitle: title, nowPlaying: nowPlaying)
                let pos = axPlayer.positionMs ?? (nowPlaying.hasData ? nowPlaying.elapsedMs : 0)
                let dur = axPlayer.durationMs ?? nowPlaying.durationMs
                return MacBrowserMedia(
                    detected: true,
                    browserName: app.localizedName ?? bid,
                    bundleId: bid,
                    windowTitle: title,
                    url: nil,
                    videoId: nil,
                    isPlaying: (isBrowserMediaPlayingViaPowerAssertions(pid: app.processIdentifier) ?? false) || ((nowPlaying.hasData || nowPlaying.hasPlayingState) ? nowPlaying.isPlaying : true),
                    isAdPlaying: isAd,
                    positionMs: isAd ? 0 : pos,
                    durationMs: dur,
                    supportsJsControl: false,
                    hasPositionClock: axPlayer.positionMs != nil || nowPlaying.hasData,
                    safariJsBlocked: false,
                    isWindowFrontmostOrVisible: true,
                    videoRectNS: rect,
                    isFullscreen: false
                )
            }
        }

        if let cgHit = readYouTubeFromCGWindows(runningApps: nonScriptableApps, nowPlaying: nowPlaying) {
            return cgHit
        }

        return MacBrowserMedia()
    }

    private static func isExcludedApp(_ bundleId: String) -> Bool {
        let low = bundleId.lowercased()
        return nonBrowserBundleKeywords.contains(where: { low.contains($0) })
    }

    private static func ytProbeJavascript(volStr: String) -> String {
        """
        (() => {
          const p = document.querySelector('#movie_player') || document.querySelector('.html5-video-player');
          const v = (p && p.querySelector('video')) || document.querySelector('video.html5-main-video') || document.querySelector('video');
          if (!v) return '0|0|0|0|0|0|0|0|0';
          const isAd = p ? (p.classList.contains('ad-showing') || p.classList.contains('ad-interrupting') || !!document.querySelector('.ytp-ad-player-overlay,.ytp-ad-skip-button-modern,.ytp-ad-skip-button')) : false;
          if (!isAd && Math.abs(v.volume - \(volStr)) > 0.02) { v.volume = \(volStr); }
          if (isAd && Math.abs(v.volume - 1.0) > 0.05) { v.volume = 1.0; }
          const target = p || v;
          const r = target.getBoundingClientRect();
          const fs = !!document.fullscreenElement || (r.width >= window.screen.width - 10 && r.height >= window.screen.height - 10);
          const topChrome = fs ? 0 : Math.max(0, window.outerHeight - window.innerHeight);
          const sx = (typeof window.screenX === 'number' ? window.screenX : 0);
          const sy = (typeof window.screenY === 'number' ? window.screenY : 0);
          const vx = Math.round(sx + r.left);
          const vy = Math.round(sy + topChrome + r.top);
          const vw = Math.round(r.width);
          const vh = Math.round(r.height);
          const dur = isFinite(v.duration) ? Math.floor(v.duration * 1000) : 0;
          return (v.paused ? '0' : '1') + '|' + Math.floor(v.currentTime * 1000) + '|' + dur + '|' + (isAd ? '1' : '0') + '|' + vx + '|' + vy + '|' + vw + '|' + vh + '|' + (fs ? '1' : '0');
        })()
        """.replacingOccurrences(of: "\n", with: " ").replacingOccurrences(of: "\"", with: "\\\"")
    }

    private static func probeWebKitBrowser(
        bundleId: String,
        pid: pid_t,
        browserName: String,
        isFront: Bool,
        duckVolume: Float,
        shouldDuck: Bool,
        nowPlaying: NowPlayingSnapshot
    ) -> MacBrowserMedia? {
        let volStr = String(format: "%.2f", min(max(duckVolume, 0.05), 1.0))
        let jsEscaped = ytProbeJavascript(volStr: volStr)
        let script = """
        tell application id "\(bundleId)"
            if (count of windows) = 0 then return ""
            set foundUrl to ""
            set foundTitle to ""
            try
                set u0 to URL of current tab of front window
                if u0 contains "youtube.com/watch" or u0 contains "youtube.com/shorts" or u0 contains "youtube.com/live" or u0 contains "youtu.be/" then
                    set foundUrl to u0
                    set foundTitle to name of current tab of front window
                end if
            end try
            if foundUrl is "" then return ""
            set winBoundsStr to ""
            try
                set b to bounds of front window
                set winBoundsStr to ((item 1 of b) as text) & "," & ((item 2 of b) as text) & "," & ((item 3 of b) as text) & "," & ((item 4 of b) as text)
            end try
            set jsRes to "JSBLOCKED"
            try
                set jsRes to do JavaScript "\(jsEscaped)" in current tab of front window
            end try
            return "YT~~~ADSEP~~~" & foundUrl & "~~~ADSEP~~~" & foundTitle & "~~~ADSEP~~~" & winBoundsStr & "~~~ADSEP~~~" & jsRes
        end tell
        """
        return parseAppleScriptResult(runAppleScript(script), bundleId: bundleId, pid: pid, browserName: browserName, isFront: isFront, duckVolume: duckVolume, shouldDuck: shouldDuck, nowPlaying: nowPlaying)
    }

    private static func probeChromiumBrowser(
        bundleId: String,
        pid: pid_t,
        browserName: String,
        isFront: Bool,
        duckVolume: Float,
        shouldDuck: Bool,
        nowPlaying: NowPlayingSnapshot
    ) -> MacBrowserMedia? {
        let volStr = String(format: "%.2f", min(max(duckVolume, 0.05), 1.0))
        let jsEscaped = ytProbeJavascript(volStr: volStr)
        let script = """
        tell application id "\(bundleId)"
            if (count of windows) = 0 then return ""
            set foundUrl to ""
            set foundTitle to ""
            try
                set u0 to URL of active tab of front window
                if u0 contains "youtube.com/watch" or u0 contains "youtube.com/shorts" or u0 contains "youtube.com/live" or u0 contains "youtu.be/" then
                    set foundUrl to u0
                    set foundTitle to title of active tab of front window
                end if
            end try
            if foundUrl is "" then return ""
            set winBoundsStr to ""
            try
                set b to bounds of front window
                set winBoundsStr to ((item 1 of b) as text) & "," & ((item 2 of b) as text) & "," & ((item 3 of b) as text) & "," & ((item 4 of b) as text)
            end try
            set jsRes to "JSBLOCKED"
            try
                set jsRes to execute active tab of front window javascript "\(jsEscaped)"
            end try
            return "YT~~~ADSEP~~~" & foundUrl & "~~~ADSEP~~~" & foundTitle & "~~~ADSEP~~~" & winBoundsStr & "~~~ADSEP~~~" & jsRes
        end tell
        """
        return parseAppleScriptResult(runAppleScript(script), bundleId: bundleId, pid: pid, browserName: browserName, isFront: isFront, duckVolume: duckVolume, shouldDuck: shouldDuck, nowPlaying: nowPlaying)
    }

    private static func convertTopDownToAppKitRect(x: CGFloat, yTop: CGFloat, width: CGFloat, height: CGFloat) -> NSRect {
        let primaryMaxY = NSScreen.screens.first?.frame.maxY ?? NSScreen.main?.frame.maxY ?? 900
        return NSRect(x: x, y: primaryMaxY - (yTop + height), width: width, height: height)
    }

    private static func parseBoundsCSV(_ csv: String) -> NSRect? {
        let nums = csv.split(separator: ",").compactMap { Double($0.trimmingCharacters(in: .whitespaces)) }
        guard nums.count == 4 else { return nil }
        let l = CGFloat(nums[0])
        let t = CGFloat(nums[1])
        let r = CGFloat(nums[2])
        let b = CGFloat(nums[3])
        guard r > l + 120, b > t + 100 else { return nil }
        return convertTopDownToAppKitRect(x: l, yTop: t, width: r - l, height: b - t)
    }

    /// Estimates the YouTube 16:9 `#movie_player` bounding rectangle inside a browser window
    /// when DOM JS and Accessibility tree inspection are unavailable.
    private static func estimateYouTubePlayerRect(fromWinBoundsNS win: NSRect, isWatchPage: Bool) -> NSRect {
        if let scr = NSScreen.screens.first(where: { $0.frame.intersects(win) }) ?? NSScreen.main {
            if win.width >= scr.frame.width - 8 && win.height >= scr.frame.height - 8 {
                return win
            }
        }
        let chromeTop: CGFloat = 88
        let webTop = win.maxY - chromeTop
        let webH = max(240, win.height - chromeTop)
        let playerW: CGFloat
        let playerX: CGFloat
        let topPad: CGFloat
        if win.width >= 1016 {
            // Desktop 2-column YouTube layout (video on upper-left, suggestions column on right ~426pt)
            let maxByWidth = max(460, win.width - 474)
            let maxByHeight = max(320, (webH - 110) * (16.0 / 9.0))
            playerW = min(maxByWidth, maxByHeight)
            playerX = win.minX + 24
            topPad = 24
        } else {
            playerW = max(280, win.width - 32)
            playerX = win.minX + 16
            topPad = 16
        }
        let playerH = (playerW * 9.0 / 16.0).rounded()
        let playerBottomY = max(win.minY + 12, webTop - topPad - playerH)
        return NSRect(x: playerX.rounded(), y: playerBottomY.rounded(), width: playerW.rounded(), height: playerH)
    }

    private static func cleanTabBaseTitle(_ title: String) -> String {
        var t = title.trimmingCharacters(in: .whitespacesAndNewlines)
        if let r = t.range(of: " - youtube", options: [.caseInsensitive, .backwards]) {
            t = String(t[..<r.lowerBound]).trimmingCharacters(in: .whitespacesAndNewlines)
        }
        return t.lowercased()
    }

    private static func detectAdFromNowPlaying(tabTitle: String, nowPlaying: NowPlayingSnapshot) -> Bool {
        guard nowPlaying.hasData else { return false }
        let np = nowPlaying.title.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        if np.isEmpty { return false }
        if np.contains("advertisement") || np.contains("sponsored") || np.contains("quảng cáo") {
            return true
        }
        let tabBase = cleanTabBaseTitle(tabTitle)
        guard tabBase.count >= 4, np.count >= 3 else { return false }
        if tabBase == np || tabBase.contains(np) || np.contains(tabBase) {
            return false
        }
        // Check significant word overlap before declaring mismatch (ad titles differ completely from video title!)
        let npWords = Set(np.split(whereSeparator: { !$0.isLetter && !$0.isNumber }).map(String.init).filter { $0.count >= 2 })
        let tabWords = Set(tabBase.split(whereSeparator: { !$0.isLetter && !$0.isNumber }).map(String.init).filter { $0.count >= 2 })
        if npWords.isEmpty || tabWords.isEmpty { return false }
        let overlap = npWords.intersection(tabWords).count
        return overlap == 0
    }

    private static func parseAppleScriptResult(
        _ output: String?,
        bundleId: String,
        pid: pid_t,
        browserName: String,
        isFront: Bool,
        duckVolume: Float,
        shouldDuck: Bool,
        nowPlaying: NowPlayingSnapshot
    ) -> MacBrowserMedia? {
        guard let output, !output.isEmpty else { return nil }
        let outer = output.components(separatedBy: "~~~ADSEP~~~")
        guard outer.count >= 5, outer[0] == "YT" else { return nil }
        let url = outer[1]
        let title = outer[2]
        let winBounds = parseBoundsCSV(outer[3]) ?? cgWindowBoundsForPid(pid: pid)
        let vid = AutoDubCoreBridge.shared.extractVideoId(url)

        var playing = false
        var isAd = false
        var posMs: UInt64 = 0
        var durMs: UInt64 = 0
        var hasJs = false
        var hasClock = false
        var jsBlocked = false
        var videoRectNS: NSRect?
        var isFullscreen = false

        let jsField = outer[4]
        let jsParts = jsField.split(separator: "|", omittingEmptySubsequences: false).map(String.init)
        if jsParts.count >= 9 {
            hasJs = true
            hasClock = true
            playing = jsParts[0] == "1"
            posMs = UInt64(jsParts[1]) ?? 0
            durMs = UInt64(jsParts[2]) ?? 0
            isAd = jsParts[3] == "1"
            if let vx = Double(jsParts[4]), let vy = Double(jsParts[5]),
               let vw = Double(jsParts[6]), let vh = Double(jsParts[7]),
               vw >= 200, vh >= 120
            {
                videoRectNS = convertTopDownToAppKitRect(
                    x: CGFloat(vx),
                    yTop: CGFloat(vy),
                    width: CGFloat(vw),
                    height: CGFloat(vh)
                )
            }
            isFullscreen = jsParts[8] == "1"
        } else if jsField == "JSBLOCKED" {
            jsBlocked = true
            isAd = detectAdFromNowPlaying(tabTitle: title, nowPlaying: nowPlaying)
            let powerPlaying = isBrowserMediaPlayingViaPowerAssertions(pid: pid)
            if nowPlaying.hasData {
                hasClock = true
                playing = (powerPlaying == true) || nowPlaying.isPlaying
                posMs = isAd ? 0 : nowPlaying.elapsedMs
                durMs = nowPlaying.durationMs
            } else if let pp = powerPlaying {
                playing = pp || nowPlaying.isPlaying
            } else if nowPlaying.hasPlayingState {
                playing = nowPlaying.isPlaying
            } else {
                playing = true
            }
            let axTrusted = isAccessibilityTrusted(prompt: false)
            var diagLines = ["axTrusted=\(axTrusted) pid=\(pid) tabTitle=\(title)"]
            if axTrusted,
               let (axWinTitle, _, axPlayer) = readYouTubeWindowAX(pid: pid, expectedTitle: title, diag: &diagLines)
            {
                diagLines.append("axWin=\(axWinTitle) rect=\(String(describing: axPlayer.rect)) posMs=\(String(describing: axPlayer.positionMs)) durMs=\(String(describing: axPlayer.durationMs)) isAd=\(axPlayer.isAd) axPlay=\(String(describing: axPlayer.isPlaying))")
                if let pr = axPlayer.rect {
                    videoRectNS = pr
                }
                if axPlayer.isAd {
                    isAd = true
                }
                if axPlayer.isFullscreen {
                    isFullscreen = true
                }
                if let axPlay = axPlayer.isPlaying {
                    playing = axPlay
                }
                if let axPos = axPlayer.positionMs {
                    hasClock = true
                    posMs = isAd ? 0 : axPos
                }
                if let axDur = axPlayer.durationMs, durMs == 0 {
                    durMs = axDur
                }
                applyVolumeDuckAX(
                    pid: pid,
                    slider: axPlayer.volumeSlider,
                    currentPct: axPlayer.volumePct,
                    shouldDuck: shouldDuck && !isAd && playing,
                    duckPct: Int(min(90, max(5, duckVolume * 100))),
                    diag: &diagLines
                )
            }
            writeAXDiag(diagLines.joined(separator: "\n"))
        }

        if videoRectNS == nil, let wb = winBounds {
            videoRectNS = estimateYouTubePlayerRect(fromWinBoundsNS: wb, isWatchPage: true)
        }

        if let rect = videoRectNS,
           let scr = NSScreen.screens.first(where: { $0.frame.intersects(rect) }) ?? NSScreen.main
        {
            if isFullscreen || (rect.width >= scr.frame.width - 24 && rect.height >= scr.frame.height - 72) {
                isFullscreen = true
                if rect.width < scr.frame.width - 24 || rect.height < scr.frame.height - 72 {
                    videoRectNS = scr.frame
                }
            }
        }

        return MacBrowserMedia(
            detected: true,
            browserName: browserName,
            bundleId: bundleId,
            windowTitle: title,
            url: url,
            videoId: vid,
            isPlaying: playing,
            isAdPlaying: isAd,
            positionMs: posMs,
            durationMs: durMs,
            supportsJsControl: hasJs,
            hasPositionClock: hasClock,
            safariJsBlocked: jsBlocked,
            isWindowFrontmostOrVisible: isFront || playing,
            videoRectNS: videoRectNS,
            isFullscreen: isFullscreen
        )
    }

    private static func runAppleScript(_ source: String) -> String? {
        var errInfo: NSDictionary?
        guard let script = NSAppleScript(source: source) else { return nil }
        let res = script.executeAndReturnError(&errInfo)
        return res.stringValue
    }

    private static func cgWindowBoundsForPid(pid: pid_t) -> NSRect? {
        guard let infoList = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] else {
            return nil
        }
        for item in infoList {
            guard let owner = item[kCGWindowOwnerPID as String] as? pid_t, owner == pid,
                  let dict = item[kCGWindowBounds as String] as? [String: Any],
                  let x = dict["X"] as? CGFloat,
                  let y = dict["Y"] as? CGFloat,
                  let w = dict["Width"] as? CGFloat,
                  let h = dict["Height"] as? CGFloat,
                  w >= 300, h >= 200
            else { continue }
            return convertTopDownToAppKitRect(x: x, yTop: y, width: w, height: h)
        }
        return nil
    }

    private static func axRect(_ el: AXUIElement) -> NSRect? {
        var posRef: CFTypeRef?
        var sizeRef: CFTypeRef?
        guard AXUIElementCopyAttributeValue(el, kAXPositionAttribute as CFString, &posRef) == .success,
              AXUIElementCopyAttributeValue(el, kAXSizeAttribute as CFString, &sizeRef) == .success,
              let pVal = posRef, let sVal = sizeRef
        else { return nil }
        var pt = CGPoint.zero
        var sz = CGSize.zero
        AXValueGetValue(pVal as! AXValue, .cgPoint, &pt)
        AXValueGetValue(sVal as! AXValue, .cgSize, &sz)
        guard sz.width >= 200, sz.height >= 120 else { return nil }
        return convertTopDownToAppKitRect(x: pt.x, yTop: pt.y, width: sz.width, height: sz.height)
    }

    private struct AXPlayerInfo {
        var rect: NSRect?
        var isAd: Bool = false
        var isFullscreen: Bool = false
        var isPlaying: Bool? = nil
        var positionMs: UInt64?
        var durationMs: UInt64?
        var volumeSlider: AXUIElement?
        var volumePct: Int?
    }

    private final class VolumeDuckTracker: @unchecked Sendable {
        static let shared = VolumeDuckTracker()
        private let lock = NSLock()
        private var savedOriginalPct: [pid_t: Int] = [:]
        private var lastAttemptAt: [pid_t: Date] = [:]
        private var lastAttemptDuck: [pid_t: Bool] = [:]
        private var setValueFailedForPid: Set<pid_t> = []

        func apply(
            pid: pid_t,
            slider: AXUIElement?,
            currentPct: Int?,
            shouldDuck: Bool,
            duckPct: Int,
            diag: inout [String]
        ) {
            guard let slider, let cur = currentPct else { return }
            lock.lock()
            let now = Date()
            if lastAttemptDuck[pid] == shouldDuck,
               let last = lastAttemptAt[pid],
               now.timeIntervalSince(last) < 0.65
            {
                let orig = savedOriginalPct[pid]
                lock.unlock()
                diag.append("volPct=\(cur) targetDuck=\(shouldDuck ? duckPct : (orig ?? cur)) throttled")
                return
            }
            lastAttemptDuck[pid] = shouldDuck

            if shouldDuck {
                if savedOriginalPct[pid] == nil && cur > duckPct + 8 {
                    savedOriginalPct[pid] = cur
                }
                guard cur > duckPct + 6 else {
                    lock.unlock()
                    diag.append("volPct=\(cur) duckedOK")
                    return
                }
                lastAttemptAt[pid] = now
                let useDecrement = setValueFailedForPid.contains(pid)
                lock.unlock()

                var settable: DarwinBoolean = false
                let canSet = AXUIElementIsAttributeSettable(slider, kAXValueAttribute as CFString, &settable) == .success && settable.boolValue
                if !useDecrement && canSet {
                    let err = AXUIElementSetAttributeValue(slider, kAXValueAttribute as CFString, NSNumber(value: duckPct))
                    diag.append("volPct=\(cur) settable=\(canSet) setValue(\(duckPct)) err=\(err.rawValue)")
                    // Re-check immediately whether WebKit actually updated aria-valuenow
                    var afterRef: CFTypeRef?
                    if AXUIElementCopyAttributeValue(slider, kAXValueAttribute as CFString, &afterRef) == .success,
                       let afterNum = (afterRef as? NSNumber)?.intValue,
                       afterNum > duckPct + 8
                    {
                        lock.lock()
                        setValueFailedForPid.insert(pid)
                        lock.unlock()
                        stepVolumeSlider(slider: slider, targetPct: duckPct, currentPct: cur, diag: &diag)
                    }
                } else {
                    stepVolumeSlider(slider: slider, targetPct: duckPct, currentPct: cur, diag: &diag)
                }
            } else {
                guard let orig = savedOriginalPct[pid] else {
                    lock.unlock()
                    return
                }
                if cur >= orig - 6 {
                    savedOriginalPct.removeValue(forKey: pid)
                    lock.unlock()
                    diag.append("volPct=\(cur) restoredOK")
                    return
                }
                lastAttemptAt[pid] = now
                let useInc = setValueFailedForPid.contains(pid)
                lock.unlock()

                var settable: DarwinBoolean = false
                let canSet = AXUIElementIsAttributeSettable(slider, kAXValueAttribute as CFString, &settable) == .success && settable.boolValue
                if !useInc && canSet {
                    let err = AXUIElementSetAttributeValue(slider, kAXValueAttribute as CFString, NSNumber(value: orig))
                    diag.append("volPct=\(cur) restoreSet(\(orig)) err=\(err.rawValue)")
                } else {
                    stepVolumeSlider(slider: slider, targetPct: orig, currentPct: cur, diag: &diag)
                }
                lock.lock()
                savedOriginalPct.removeValue(forKey: pid)
                lock.unlock()
            }
        }

        private func stepVolumeSlider(slider: AXUIElement, targetPct: Int, currentPct: Int, diag: inout [String]) {
            let diff = targetPct - currentPct
            let steps = min(16, max(1, (abs(diff) + 4) / 5))
            let action = diff < 0 ? kAXDecrementAction : kAXIncrementAction
            var lastErr: AXError = .success
            for _ in 0..<steps {
                lastErr = AXUIElementPerformAction(slider, action as CFString)
                if lastErr != .success { break }
            }
            diag.append("volStep action=\(diff < 0 ? "DEC" : "INC") steps=\(steps) err=\(lastErr.rawValue)")
        }
    }

    private static func applyVolumeDuckAX(
        pid: pid_t,
        slider: AXUIElement?,
        currentPct: Int?,
        shouldDuck: Bool,
        duckPct: Int,
        diag: inout [String]
    ) {
        VolumeDuckTracker.shared.apply(
            pid: pid,
            slider: slider,
            currentPct: currentPct,
            shouldDuck: shouldDuck,
            duckPct: duckPct,
            diag: &diag
        )
    }

    private static func parseClockStringToMs(_ raw: String) -> UInt64? {
        let cleaned = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !cleaned.isEmpty else { return nil }
        let parts = cleaned.split(separator: ":").compactMap { UInt64($0.trimmingCharacters(in: .whitespaces)) }
        guard parts.count == 2 || parts.count == 3 else { return nil }
        if parts.count == 2 {
            return (parts[0] * 60 + parts[1]) * 1000
        }
        return (parts[0] * 3600 + parts[1] * 60 + parts[2]) * 1000
    }

    private static func findWebAreaAX(root: AXUIElement, depth: Int = 0) -> AXUIElement? {
        if depth > 14 { return nil }
        var roleRef: CFTypeRef?
        if AXUIElementCopyAttributeValue(root, kAXRoleAttribute as CFString, &roleRef) == .success,
           let role = roleRef as? String,
           role == "AXWebArea"
        {
            return root
        }
        var childrenRef: CFTypeRef?
        guard AXUIElementCopyAttributeValue(root, kAXChildrenAttribute as CFString, &childrenRef) == .success,
              let children = childrenRef as? [AXUIElement]
        else { return nil }
        for child in children {
            if let hit = findWebAreaAX(root: child, depth: depth + 1) {
                return hit
            }
        }
        return nil
    }

    private static func findMoviePlayerAX(root: AXUIElement, depth: Int = 0, budget: UnsafeMutablePointer<Int>? = nil, diag: inout [String]) -> AXPlayerInfo {
        if depth > 28 { return AXPlayerInfo() }
        if let b = budget {
            if b.pointee <= 0 { return AXPlayerInfo() }
            b.pointee -= 1
        }
        var domIdRef: CFTypeRef?
        let domId = (AXUIElementCopyAttributeValue(root, "AXDOMIdentifier" as CFString, &domIdRef) == .success) ? (domIdRef as? String ?? "") : ""
        var roleRef: CFTypeRef?
        let role = (AXUIElementCopyAttributeValue(root, kAXRoleAttribute as CFString, &roleRef) == .success) ? (roleRef as? String ?? "") : ""

        if domId == "masthead-container" || domId == "guide" || domId == "related" || domId == "comments" || domId == "below" || domId == "secondary" || domId == "chat" {
            return AXPlayerInfo()
        }

        if domId == "movie_player" {
            var info = AXPlayerInfo()
            info.rect = axRect(root)
            var clsRef: CFTypeRef?
            if AXUIElementCopyAttributeValue(root, "AXDOMClassList" as CFString, &clsRef) == .success,
               let classes = clsRef as? [String]
            {
                info.isAd = classes.contains("ad-showing") || classes.contains("ad-interrupting")
                info.isFullscreen = classes.contains("ytp-fullscreen")
                if classes.contains("playing-mode") {
                    info.isPlaying = true
                } else if classes.contains("paused-mode") {
                    info.isPlaying = false
                }
                diag.append("found movie_player classes=\(classes.joined(separator: ","))")
            } else {
                diag.append("found movie_player (no classList)")
            }
            inspectPlayerChildrenAX(root: root, depth: 0, info: &info, diag: &diag)
            return info
        }
        if role == "AXSlider" {
            diag.append("loose AXSlider at depth=\(depth) dom=\(domId)")
        }
        var childrenRef: CFTypeRef?
        guard AXUIElementCopyAttributeValue(root, kAXChildrenAttribute as CFString, &childrenRef) == .success,
              let children = childrenRef as? [AXUIElement]
        else { return AXPlayerInfo() }
        for child in children.prefix(48) {
            let hit = findMoviePlayerAX(root: child, depth: depth + 1, budget: budget, diag: &diag)
            if hit.rect != nil || hit.isAd || hit.positionMs != nil {
                return hit
            }
        }
        return AXPlayerInfo()
    }

    private static func readAXText(_ el: AXUIElement) -> String? {
        for attr in [kAXValueAttribute, kAXTitleAttribute, kAXDescriptionAttribute] {
            var ref: CFTypeRef?
            if AXUIElementCopyAttributeValue(el, attr as CFString, &ref) == .success,
               let str = ref as? String, !str.isEmpty
            {
                return str
            }
        }
        return nil
    }

    private static func findFirstClockInSubtree(_ el: AXUIElement, depth: Int = 0) -> UInt64? {
        if let txt = readAXText(el), let ms = parseClockStringToMs(txt) {
            return ms
        }
        if depth >= 3 { return nil }
        var chRef: CFTypeRef?
        guard AXUIElementCopyAttributeValue(el, kAXChildrenAttribute as CFString, &chRef) == .success,
              let children = chRef as? [AXUIElement]
        else { return nil }
        for child in children.prefix(6) {
            if let ms = findFirstClockInSubtree(child, depth: depth + 1) {
                return ms
            }
        }
        return nil
    }

    private static func parseAXClockPartToMs(_ part: String) -> UInt64? {
        let lower = part.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        if let colonMs = parseClockStringToMs(lower) { return colonMs }
        var hours: UInt64 = 0
        var mins: UInt64 = 0
        var secs: UInt64 = 0
        let tokens = lower.split(whereSeparator: { $0.isWhitespace })
        for (i, tok) in tokens.enumerated() where i > 0 {
            guard let n = UInt64(tokens[i - 1]) else { continue }
            if tok.hasPrefix("hour") || tok.hasPrefix("giờ") || tok.hasPrefix("hr") { hours = n }
            else if tok.hasPrefix("min") || tok.hasPrefix("phút") { mins = n }
            else if tok.hasPrefix("sec") || tok.hasPrefix("giây") { secs = n }
        }
        let total = hours * 3600 + mins * 60 + secs
        return total > 0 ? total * 1000 : nil
    }

    private static func parseAXProgressDescription(_ desc: String) -> (posMs: UInt64?, durMs: UInt64?) {
        let sep = desc.contains(" / ") ? " / " : (desc.lowercased().contains(" of ") ? " of " : nil)
        guard let sep else {
            return (parseAXClockPartToMs(desc), nil)
        }
        let parts = desc.components(separatedBy: sep)
        let p = parts.first.flatMap { parseAXClockPartToMs($0) }
        let d = parts.count > 1 ? parseAXClockPartToMs(parts[1]) : nil
        return (p, d)
    }

    private static func inspectPlayerChildrenAX(root: AXUIElement, depth: Int, info: inout AXPlayerInfo, diag: inout [String]) {
        if depth > 12 { return }
        var clsRef: CFTypeRef?
        let classes: [String] = (AXUIElementCopyAttributeValue(root, "AXDOMClassList" as CFString, &clsRef) == .success)
            ? (clsRef as? [String] ?? [])
            : []

        // Check visible Skip Ad button / ad preview only when element actually has non-zero bounds
        if classes.contains("ytp-ad-skip-button") || classes.contains("ytp-ad-skip-button-modern") || classes.contains("ytp-ad-preview-text") {
            var szRef: CFTypeRef?
            if AXUIElementCopyAttributeValue(root, kAXSizeAttribute as CFString, &szRef) == .success, let sv = szRef {
                var sz = CGSize.zero
                AXValueGetValue(sv as! AXValue, .cgSize, &sz)
                if sz.width > 4 && sz.height > 4 {
                    info.isAd = true
                }
            }
        }

        if classes.contains("ytp-volume-panel") {
            info.volumeSlider = root
            var valRef: CFTypeRef?
            if AXUIElementCopyAttributeValue(root, kAXValueAttribute as CFString, &valRef) == .success {
                if let v = (valRef as? NSNumber)?.doubleValue {
                    info.volumePct = Int(v.rounded())
                } else if let s = valRef as? String, let v = Double(s) {
                    info.volumePct = Int(v.rounded())
                }
            }
        }

        // Only read YouTube's timeline slider (`ytp-progress-bar`), never `ytp-volume-panel`!
        if classes.contains("ytp-progress-bar") {
            var valRef: CFTypeRef?
            let valOk = AXUIElementCopyAttributeValue(root, kAXValueAttribute as CFString, &valRef)
            var descRef: CFTypeRef?
            let descOk = AXUIElementCopyAttributeValue(root, kAXValueDescriptionAttribute as CFString, &descRef)
            diag.append("progressSlider valOk=\(valOk == .success) val=\(String(describing: valRef)) desc=\(String(describing: descRef))")
            if valOk == .success {
                if let secs = (valRef as? NSNumber)?.doubleValue, secs >= 0 {
                    info.positionMs = UInt64(secs * 1000.0)
                } else if let str = valRef as? String, let secs = Double(str), secs >= 0 {
                    info.positionMs = UInt64(secs * 1000.0)
                }
            }
            if descOk == .success, let desc = descRef as? String {
                let parsed = parseAXProgressDescription(desc)
                if info.positionMs == nil { info.positionMs = parsed.posMs }
                if info.durationMs == nil { info.durationMs = parsed.durMs }
            }
            var maxRef: CFTypeRef?
            if AXUIElementCopyAttributeValue(root, kAXMaxValueAttribute as CFString, &maxRef) == .success,
               let durSecs = (maxRef as? NSNumber)?.doubleValue, durSecs > 0
            {
                info.durationMs = UInt64(durSecs * 1000.0)
            }
        }

        if info.positionMs == nil, classes.contains("ytp-time-current"), let ms = findFirstClockInSubtree(root) {
            info.positionMs = ms
        }

        if info.durationMs == nil, classes.contains("ytp-time-duration"), let ms = findFirstClockInSubtree(root) {
            info.durationMs = ms
        }

        for attr in [kAXTitleAttribute, kAXDescriptionAttribute] {
            var valRef: CFTypeRef?
            if AXUIElementCopyAttributeValue(root, attr as CFString, &valRef) == .success,
               let text = (valRef as? String)?.lowercased(),
               !text.isEmpty
            {
                if text.contains("skip ad") || text.contains("bỏ qua quảng cáo") {
                    info.isAd = true
                }
            }
        }

        var childrenRef: CFTypeRef?
        guard AXUIElementCopyAttributeValue(root, kAXChildrenAttribute as CFString, &childrenRef) == .success,
              let children = childrenRef as? [AXUIElement]
        else { return }
        for child in children.prefix(48) {
            inspectPlayerChildrenAX(root: child, depth: depth + 1, info: &info, diag: &diag)
        }
    }

    private static func readYouTubeWindowAX(pid: pid_t, expectedTitle: String? = nil, diag: inout [String]) -> (String, NSRect?, AXPlayerInfo)? {
        let appElem = AXUIElementCreateApplication(pid)
        var windowsRef: CFTypeRef?
        let winErr = AXUIElementCopyAttributeValue(appElem, kAXWindowsAttribute as CFString, &windowsRef)
        guard winErr == .success,
              let windows = windowsRef as? [AXUIElement]
        else {
            diag.append("kAXWindows err=\(winErr.rawValue)")
            return nil
        }
        diag.append("axWindows count=\(windows.count)")
        // Prioritize any fullscreen Safari/browser window first (HTML5 fullscreen windows can have an empty AXTitle).
        let orderedWindows = windows.sorted { a, b in
            var fsA: CFTypeRef?; var fsB: CFTypeRef?
            let aFull = (AXUIElementCopyAttributeValue(a, "AXFullScreen" as CFString, &fsA) == .success) && ((fsA as? NSNumber)?.boolValue == true)
            let bFull = (AXUIElementCopyAttributeValue(b, "AXFullScreen" as CFString, &fsB) == .success) && ((fsB as? NSNumber)?.boolValue == true)
            if aFull != bFull { return aFull }
            return false
        }
        var fullscreenFallbackRect: NSRect?
        for (idx, win) in orderedWindows.enumerated() {
            var titleRef: CFTypeRef?
            let title = (AXUIElementCopyAttributeValue(win, kAXTitleAttribute as CFString, &titleRef) == .success) ? (titleRef as? String ?? "") : ""
            var fsRef: CFTypeRef?
            let winIsFull = (AXUIElementCopyAttributeValue(win, "AXFullScreen" as CFString, &fsRef) == .success) && ((fsRef as? NSNumber)?.boolValue == true)
            let winRect = axRect(win) ?? cgWindowBoundsForPid(pid: pid)
            let looksFullscreenRect: Bool = {
                guard let wr = winRect,
                      let scr = NSScreen.screens.first(where: { $0.frame.intersects(wr) }) ?? NSScreen.main
                else { return false }
                return wr.width >= scr.frame.width - 24 && wr.height >= scr.frame.height - 72
            }()
            diag.append("win[\(idx)] full=\(winIsFull || looksFullscreenRect) title=\(title)")
            if winIsFull || looksFullscreenRect, let wr = winRect {
                fullscreenFallbackRect = wr
            }
            let matchesExpected = expectedTitle.map { !$0.isEmpty && title == $0 } ?? false
            if !winIsFull && !looksFullscreenRect && !matchesExpected && !title.localizedCaseInsensitiveContains("youtube") {
                continue
            }
            if let wa = findWebAreaAX(root: win) {
                var budget = 6000
                var playerInfo = findMoviePlayerAX(root: wa, depth: 0, budget: &budget, diag: &diag)
                if winIsFull || looksFullscreenRect || fullscreenFallbackRect != nil {
                    playerInfo.isFullscreen = true
                    if let fr = fullscreenFallbackRect {
                        playerInfo.rect = fr
                    } else if playerInfo.rect == nil {
                        playerInfo.rect = winRect
                    }
                }
                diag.append("budgetLeft=\(budget)")
                return (title, winRect, playerInfo)
            } else {
                diag.append("no AXWebArea in win[\(idx)]")
            }
        }
        if let fr = fullscreenFallbackRect {
            var fallbackInfo = AXPlayerInfo()
            fallbackInfo.isFullscreen = true
            fallbackInfo.rect = fr
            return (expectedTitle ?? "YouTube", fr, fallbackInfo)
        }
        return nil
    }

    private static func readYouTubeWindowAX(pid: pid_t) -> (String, NSRect?, AXPlayerInfo)? {
        var dummy: [String] = []
        return readYouTubeWindowAX(pid: pid, expectedTitle: nil, diag: &dummy)
    }

    private static func readYouTubeFromCGWindows(runningApps: [NSRunningApplication], nowPlaying: NowPlayingSnapshot) -> MacBrowserMedia? {
        guard let infoList = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] else {
            return nil
        }
        for item in infoList {
            guard let pid = item[kCGWindowOwnerPID as String] as? pid_t,
                  let winName = item[kCGWindowName as String] as? String,
                  winName.localizedCaseInsensitiveContains("youtube")
            else { continue }
            guard let app = runningApps.first(where: { $0.processIdentifier == pid }),
                  let bid = app.bundleIdentifier,
                  !isExcludedApp(bid)
            else { continue }
            var rectNS: NSRect?
            if let dict = item[kCGWindowBounds as String] as? [String: Any],
               let x = dict["X"] as? CGFloat,
               let y = dict["Y"] as? CGFloat,
               let w = dict["Width"] as? CGFloat,
               let h = dict["Height"] as? CGFloat
            {
                let winRect = convertTopDownToAppKitRect(x: x, yTop: y, width: w, height: h)
                rectNS = estimateYouTubePlayerRect(fromWinBoundsNS: winRect, isWatchPage: true)
            }
            let isAd = detectAdFromNowPlaying(tabTitle: winName, nowPlaying: nowPlaying)
            return MacBrowserMedia(
                detected: true,
                browserName: app.localizedName ?? bid,
                bundleId: bid,
                windowTitle: winName,
                url: nil,
                videoId: nil,
                isPlaying: nowPlaying.hasData ? nowPlaying.isPlaying : true,
                isAdPlaying: isAd,
                positionMs: isAd ? 0 : nowPlaying.elapsedMs,
                durationMs: nowPlaying.durationMs,
                supportsJsControl: false,
                hasPositionClock: nowPlaying.hasData,
                safariJsBlocked: false,
                isWindowFrontmostOrVisible: true,
                videoRectNS: rectNS,
                isFullscreen: false
            )
        }
        return nil
    }
}
