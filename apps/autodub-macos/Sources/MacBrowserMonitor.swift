import AppKit
import ApplicationServices
import CoreGraphics
import Foundation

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
    var safariJsBlocked: Bool = false
    var isWindowFrontmostOrVisible: Bool = false
    var videoRectNS: NSRect? = nil
    var isFullscreen: Bool = false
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

    static func isAccessibilityTrusted(prompt: Bool = false) -> Bool {
        let key = kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String
        let options = [key: prompt] as CFDictionary
        return AXIsProcessTrustedWithOptions(options)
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

        let targetVol = shouldDuck ? (duckVolume ?? 0.20) : 1.0

        // 1. WebKit / Safari browsers
        for app in sortedApps {
            guard let bid = app.bundleIdentifier, !isExcludedApp(bid) else { continue }
            let low = bid.lowercased()
            if low == "com.apple.safari" || low == "com.apple.safaritechnologypreview" || low == "com.kagi.kagimacos" {
                if let snap = probeWebKitBrowser(
                    bundleId: bid,
                    pid: app.processIdentifier,
                    browserName: app.localizedName ?? "Safari",
                    isFront: bid == frontBundle,
                    duckVolume: targetVol
                ) {
                    return snap
                }
            }
        }

        // 2. All Chromium-family browsers (Chrome, Edge, Brave, Cốc Cốc, Vivaldi, Opera, Arc...)
        for app in sortedApps {
            guard let bid = app.bundleIdentifier, !isExcludedApp(bid) else { continue }
            let low = bid.lowercased()
            if chromiumKeywords.contains(where: { low.contains($0) }) {
                if let snap = probeChromiumBrowser(
                    bundleId: bid,
                    pid: app.processIdentifier,
                    browserName: app.localizedName ?? bid,
                    isFront: bid == frontBundle,
                    duckVolume: targetVol
                ) {
                    return snap
                }
            }
        }

        // 3. Universal Accessibility + CGWindow fallback for Firefox / Zen / Floorp / other browsers
        let axTrusted = isAccessibilityTrusted(prompt: false)
        for app in sortedApps {
            guard let bid = app.bundleIdentifier, !isExcludedApp(bid) else { continue }
            if axTrusted, let (title, rectNS) = readYouTubeWindowAX(pid: app.processIdentifier) {
                return MacBrowserMedia(
                    detected: true,
                    browserName: app.localizedName ?? bid,
                    bundleId: bid,
                    windowTitle: title,
                    url: nil,
                    videoId: nil,
                    isPlaying: true,
                    isAdPlaying: false,
                    positionMs: 0,
                    durationMs: 0,
                    supportsJsControl: false,
                    safariJsBlocked: false,
                    isWindowFrontmostOrVisible: true,
                    videoRectNS: rectNS,
                    isFullscreen: false
                )
            }
        }

        if let cgHit = readYouTubeFromCGWindows(runningApps: sortedApps) {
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
        duckVolume: Float
    ) -> MacBrowserMedia? {
        let volStr = String(format: "%.2f", min(max(duckVolume, 0.05), 1.0))
        let jsEscaped = ytProbeJavascript(volStr: volStr)
        let script = """
        tell application id "\(bundleId)"
            if (count of windows) = 0 then return ""
            set foundUrl to ""
            set foundTitle to ""
            set targetWin to 1
            set targetTab to 1
            try
                set u0 to URL of current tab of front window
                if u0 contains "youtube.com" or u0 contains "youtu.be" then
                    set foundUrl to u0
                    set foundTitle to name of current tab of front window
                    set targetTab to index of current tab of front window
                end if
            end try
            if foundUrl is "" then
                repeat with wi from 1 to (count of windows)
                    try
                        set w to window wi
                        set tabCount to count of tabs of w
                        repeat with ti from 1 to tabCount
                            set tu to URL of tab ti of w
                            if tu contains "youtube.com/watch" or tu contains "youtube.com/shorts" or tu contains "youtu.be/" then
                                set foundUrl to tu
                                set foundTitle to name of tab ti of w
                                set targetWin to wi
                                set targetTab to ti
                                exit repeat
                            end if
                        end repeat
                    end try
                    if foundUrl is not "" then exit repeat
                end repeat
            end if
            if foundUrl is "" then return ""
            set winBoundsStr to ""
            try
                set b to bounds of window targetWin
                set winBoundsStr to ((item 1 of b) as text) & "," & ((item 2 of b) as text) & "," & ((item 3 of b) as text) & "," & ((item 4 of b) as text)
            end try
            set jsRes to "JSBLOCKED"
            try
                set jsRes to do JavaScript "\(jsEscaped)" in tab targetTab of window targetWin
            end try
            return "YT~~~ADSEP~~~" & foundUrl & "~~~ADSEP~~~" & foundTitle & "~~~ADSEP~~~" & winBoundsStr & "~~~ADSEP~~~" & jsRes
        end tell
        """
        return parseAppleScriptResult(runAppleScript(script), bundleId: bundleId, pid: pid, browserName: browserName, isFront: isFront)
    }

    private static func probeChromiumBrowser(
        bundleId: String,
        pid: pid_t,
        browserName: String,
        isFront: Bool,
        duckVolume: Float
    ) -> MacBrowserMedia? {
        let volStr = String(format: "%.2f", min(max(duckVolume, 0.05), 1.0))
        let jsEscaped = ytProbeJavascript(volStr: volStr)
        let script = """
        tell application id "\(bundleId)"
            if (count of windows) = 0 then return ""
            set foundUrl to ""
            set foundTitle to ""
            set targetWin to 1
            set targetTab to 1
            try
                set u0 to URL of active tab of front window
                if u0 contains "youtube.com" or u0 contains "youtu.be" then
                    set foundUrl to u0
                    set foundTitle to title of active tab of front window
                    set targetTab to active tab index of front window
                end if
            end try
            if foundUrl is "" then
                repeat with wi from 1 to (count of windows)
                    try
                        set w to window wi
                        set tabCount to count of tabs of w
                        repeat with ti from 1 to tabCount
                            set tu to URL of tab ti of w
                            if tu contains "youtube.com/watch" or tu contains "youtube.com/shorts" or tu contains "youtu.be/" then
                                set foundUrl to tu
                                set foundTitle to title of tab ti of w
                                set targetWin to wi
                                set targetTab to ti
                                exit repeat
                            end if
                        end repeat
                    end try
                    if foundUrl is not "" then exit repeat
                end repeat
            end if
            if foundUrl is "" then return ""
            set winBoundsStr to ""
            try
                set b to bounds of window targetWin
                set winBoundsStr to ((item 1 of b) as text) & "," & ((item 2 of b) as text) & "," & ((item 3 of b) as text) & "," & ((item 4 of b) as text)
            end try
            set jsRes to "JSBLOCKED"
            try
                set jsRes to execute tab targetTab of window targetWin javascript "\(jsEscaped)"
            end try
            return "YT~~~ADSEP~~~" & foundUrl & "~~~ADSEP~~~" & foundTitle & "~~~ADSEP~~~" & winBoundsStr & "~~~ADSEP~~~" & jsRes
        end tell
        """
        return parseAppleScriptResult(runAppleScript(script), bundleId: bundleId, pid: pid, browserName: browserName, isFront: isFront)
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

    private static func parseAppleScriptResult(
        _ output: String?,
        bundleId: String,
        pid: pid_t,
        browserName: String,
        isFront: Bool
    ) -> MacBrowserMedia? {
        guard let output, !output.isEmpty else { return nil }
        let outer = output.components(separatedBy: "~~~ADSEP~~~")
        // Format: YT ~~~ADSEP~~~ url ~~~ADSEP~~~ title ~~~ADSEP~~~ l,t,r,b ~~~ADSEP~~~ jsRes
        guard outer.count >= 5, outer[0] == "YT" else { return nil }
        let url = outer[1]
        let title = outer[2]
        let winBounds = parseBoundsCSV(outer[3])
        let vid = AutoDubCoreBridge.shared.extractVideoId(url)

        var playing = false
        var isAd = false
        var posMs: UInt64 = 0
        var durMs: UInt64 = 0
        var hasJs = false
        var jsBlocked = false
        var videoRectNS: NSRect? = winBounds ?? cgWindowBoundsForPid(pid: pid)
        var isFullscreen = false

        let jsField = outer[4]
        let jsParts = jsField.split(separator: "|", omittingEmptySubsequences: false).map(String.init)
        if jsParts.count >= 9 {
            hasJs = true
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
            playing = true
        }

        if let rect = videoRectNS,
           let scr = NSScreen.screens.first(where: { $0.frame.intersects(rect) }) ?? NSScreen.main
        {
            if rect.width >= scr.frame.width - 8 && rect.height >= scr.frame.height - 8 {
                isFullscreen = true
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

    private static func readYouTubeWindowAX(pid: pid_t) -> (String, NSRect?)? {
        let appElem = AXUIElementCreateApplication(pid)
        var windowsRef: CFTypeRef?
        guard AXUIElementCopyAttributeValue(appElem, kAXWindowsAttribute as CFString, &windowsRef) == .success,
              let windows = windowsRef as? [AXUIElement]
        else { return nil }

        for win in windows {
            var titleRef: CFTypeRef?
            if AXUIElementCopyAttributeValue(win, kAXTitleAttribute as CFString, &titleRef) == .success,
               let title = titleRef as? String,
               title.localizedCaseInsensitiveContains("youtube")
            {
                var posRef: CFTypeRef?
                var sizeRef: CFTypeRef?
                var rectNS: NSRect?
                if AXUIElementCopyAttributeValue(win, kAXPositionAttribute as CFString, &posRef) == .success,
                   AXUIElementCopyAttributeValue(win, kAXSizeAttribute as CFString, &sizeRef) == .success,
                   let pVal = posRef, let sVal = sizeRef
                {
                    var pt = CGPoint.zero
                    var sz = CGSize.zero
                    AXValueGetValue(pVal as! AXValue, .cgPoint, &pt)
                    AXValueGetValue(sVal as! AXValue, .cgSize, &sz)
                    if sz.width >= 300, sz.height >= 200 {
                        rectNS = convertTopDownToAppKitRect(x: pt.x, yTop: pt.y, width: sz.width, height: sz.height)
                    }
                }
                return (title, rectNS ?? cgWindowBoundsForPid(pid: pid))
            }
        }
        return nil
    }

    private static func readYouTubeFromCGWindows(runningApps: [NSRunningApplication]) -> MacBrowserMedia? {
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
                rectNS = convertTopDownToAppKitRect(x: x, yTop: y, width: w, height: h)
            }
            return MacBrowserMedia(
                detected: true,
                browserName: app.localizedName ?? bid,
                bundleId: bid,
                windowTitle: winName,
                url: nil,
                videoId: nil,
                isPlaying: true,
                isAdPlaying: false,
                positionMs: 0,
                durationMs: 0,
                supportsJsControl: false,
                safariJsBlocked: false,
                isWindowFrontmostOrVisible: true,
                videoRectNS: rectNS,
                isFullscreen: false
            )
        }
        return nil
    }
}
