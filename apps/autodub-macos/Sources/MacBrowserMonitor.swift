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
    var positionMs: UInt64 = 0
    var durationMs: UInt64 = 0
    var supportsJsControl: Bool = false
    var safariJsBlocked: Bool = false
    var isWindowFrontmostOrVisible: Bool = false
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

        // Sort candidate apps: preferred active browser first, then frontmost app, then rest.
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

        // 1. Probe WebKit / Safari browsers (Safari, Safari Tech Preview, Orion)
        for app in sortedApps {
            guard let bid = app.bundleIdentifier, !isExcludedApp(bid) else { continue }
            let low = bid.lowercased()
            if low == "com.apple.safari" || low == "com.apple.safaritechnologypreview" || low == "com.kagi.kagimacos" {
                if let snap = probeWebKitBrowser(
                    bundleId: bid,
                    browserName: app.localizedName ?? "Safari",
                    isFront: bid == frontBundle,
                    duckVolume: targetVol
                ) {
                    return snap
                }
            }
        }

        // 2. Probe ALL Chromium-family browsers by bundle ID (Chrome, Edge, Brave, Cốc Cốc, Vivaldi, Opera, Arc...)
        for app in sortedApps {
            guard let bid = app.bundleIdentifier, !isExcludedApp(bid) else { continue }
            let low = bid.lowercased()
            if chromiumKeywords.contains(where: { low.contains($0) }) {
                if let snap = probeChromiumBrowser(
                    bundleId: bid,
                    browserName: app.localizedName ?? bid,
                    isFront: bid == frontBundle,
                    duckVolume: targetVol
                ) {
                    return snap
                }
            }
        }

        // 3. Universal Accessibility + CGWindow fallback for Firefox, Zen, Floorp, DuckDuckGo, or unknown browsers
        let axTrusted = isAccessibilityTrusted(prompt: false)
        for app in sortedApps {
            guard let bid = app.bundleIdentifier, !isExcludedApp(bid) else { continue }
            if axTrusted, let title = readYouTubeWindowTitleAX(pid: app.processIdentifier) {
                return MacBrowserMedia(
                    detected: true,
                    browserName: app.localizedName ?? bid,
                    bundleId: bid,
                    windowTitle: title,
                    url: nil,
                    videoId: nil,
                    isPlaying: true,
                    positionMs: 0,
                    durationMs: 0,
                    supportsJsControl: false,
                    safariJsBlocked: false,
                    isWindowFrontmostOrVisible: true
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

    private static func probeWebKitBrowser(
        bundleId: String,
        browserName: String,
        isFront: Bool,
        duckVolume: Float
    ) -> MacBrowserMedia? {
        let volStr = String(format: "%.2f", min(max(duckVolume, 0.05), 1.0))
        // Check current tab of front window first, then scan any tab containing youtube.com across windows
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
            set jsRes to "JSBLOCKED"
            try
                set jsRes to do JavaScript "(() => { const v = document.querySelector('video'); if (!v) return '0|0|0'; if (Math.abs(v.volume - \(volStr)) > 0.02) v.volume = \(volStr); return (v.paused ? '0' : '1') + '|' + Math.floor(v.currentTime * 1000) + '|' + Math.floor((v.duration || 0) * 1000); })()" in tab targetTab of window targetWin
            end try
            return "YT|" & foundUrl & "|" & foundTitle & "|" & jsRes
        end tell
        """
        return parseAppleScriptResult(runAppleScript(script), bundleId: bundleId, browserName: browserName, isFront: isFront)
    }

    private static func probeChromiumBrowser(
        bundleId: String,
        browserName: String,
        isFront: Bool,
        duckVolume: Float
    ) -> MacBrowserMedia? {
        let volStr = String(format: "%.2f", min(max(duckVolume, 0.05), 1.0))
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
            set jsRes to "JSBLOCKED"
            try
                set jsRes to execute tab targetTab of window targetWin javascript "(() => { const v = document.querySelector('video'); if (!v) return '0|0|0'; if (Math.abs(v.volume - \(volStr)) > 0.02) v.volume = \(volStr); return (v.paused ? '0' : '1') + '|' + Math.floor(v.currentTime * 1000) + '|' + Math.floor((v.duration || 0) * 1000); })()"
            end try
            return "YT|" & foundUrl & "|" & foundTitle & "|" & jsRes
        end tell
        """
        return parseAppleScriptResult(runAppleScript(script), bundleId: bundleId, browserName: browserName, isFront: isFront)
    }

    private static func parseAppleScriptResult(
        _ output: String?,
        bundleId: String,
        browserName: String,
        isFront: Bool
    ) -> MacBrowserMedia? {
        guard let output, !output.isEmpty else { return nil }
        let parts = output.split(separator: "|", omittingEmptySubsequences: false).map(String.init)
        guard parts.count >= 3, parts[0] == "YT" else { return nil }
        let url = parts[1]
        let title = parts[2]
        let vid = AutoDubCoreBridge.shared.extractVideoId(url)
        var playing = false
        var posMs: UInt64 = 0
        var durMs: UInt64 = 0
        var hasJs = false
        var jsBlocked = false

        if parts.count >= 6 {
            hasJs = true
            playing = parts[3] == "1"
            posMs = UInt64(parts[4]) ?? 0
            durMs = UInt64(parts[5]) ?? 0
        } else if parts.count >= 4 && parts[3] == "JSBLOCKED" {
            // Safari blocks AppleScript JS by default unless Develop -> Allow JS from Apple Events is enabled.
            // Keep detecting the URL & fall back to local playback clock so dubbing works immediately!
            jsBlocked = true
            playing = true
        }

        return MacBrowserMedia(
            detected: true,
            browserName: browserName,
            bundleId: bundleId,
            windowTitle: title,
            url: url,
            videoId: vid,
            isPlaying: playing,
            positionMs: posMs,
            durationMs: durMs,
            supportsJsControl: hasJs,
            safariJsBlocked: jsBlocked,
            isWindowFrontmostOrVisible: isFront || playing
        )
    }

    private static func runAppleScript(_ source: String) -> String? {
        var errInfo: NSDictionary?
        guard let script = NSAppleScript(source: source) else { return nil }
        let res = script.executeAndReturnError(&errInfo)
        return res.stringValue
    }

    private static func readYouTubeWindowTitleAX(pid: pid_t) -> String? {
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
                return title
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
            return MacBrowserMedia(
                detected: true,
                browserName: app.localizedName ?? bid,
                bundleId: bid,
                windowTitle: winName,
                url: nil,
                videoId: nil,
                isPlaying: true,
                positionMs: 0,
                durationMs: 0,
                supportsJsControl: false,
                safariJsBlocked: false,
                isWindowFrontmostOrVisible: true
            )
        }
        return nil
    }
}
