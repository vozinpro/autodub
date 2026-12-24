import AppKit
import ApplicationServices
import Foundation

struct MacBrowserMedia {
    var detected: Bool = false
    var browserName: String = ""
    var windowTitle: String = ""
    var url: String?
    var videoId: String?
    var isPlaying: Bool = false
    var positionMs: UInt64 = 0
    var durationMs: UInt64 = 0
    var supportsJsControl: Bool = false
    var isWindowFrontmostOrVisible: Bool = false
}

enum MacBrowserMonitor {
    private static let chromiumBrowsers: [(bundleId: String, appName: String)] = [
        ("com.google.Chrome", "Google Chrome"),
        ("com.microsoft.edgemac", "Microsoft Edge"),
        ("com.brave.Browser", "Brave Browser"),
        ("com.coccoc.Browser", "CocCoc"),
        ("com.vivaldi.Vivaldi", "Vivaldi"),
        ("company.thebrowser.Browser", "Arc"),
        ("com.operasoftware.Opera", "Opera"),
    ]

    static func isAccessibilityTrusted(prompt: Bool = false) -> Bool {
        let key = kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String
        let options = [key: prompt] as CFDictionary
        return AXIsProcessTrustedWithOptions(options)
    }

    static func detectActiveYouTube(duckVolume: Float?, shouldDuck: Bool) -> MacBrowserMedia {
        let runningApps = NSWorkspace.shared.runningApplications
        let frontApp = NSWorkspace.shared.frontmostApplication

        // 1. Check Safari first if running
        if let safari = runningApps.first(where: { $0.bundleIdentifier == "com.apple.Safari" }) {
            if let snap = probeSafari(isFront: safari == frontApp, duckVolume: shouldDuck ? duckVolume : 1.0) {
                if snap.videoId != nil {
                    return snap
                }
            }
        }

        // 2. Check Chromium family via AppleScript
        for entry in chromiumBrowsers {
            if let app = runningApps.first(where: { $0.bundleIdentifier == entry.bundleId }) {
                if let snap = probeChromium(appName: entry.appName, isFront: app == frontApp, duckVolume: shouldDuck ? duckVolume : 1.0) {
                    if snap.videoId != nil {
                        return snap
                    }
                }
            }
        }

        // 3. Universal Accessibility (AXUIElement) fallback for Firefox / Zen / Floorp / unsupported browsers
        if isAccessibilityTrusted(prompt: false) {
            for app in runningApps where app.activationPolicy == .regular {
                guard let bundle = app.bundleIdentifier?.lowercased(),
                      !bundle.contains("autodub")
                else { continue }
                if let title = readYouTubeWindowTitleAX(pid: app.processIdentifier) {
                    return MacBrowserMedia(
                        detected: true,
                        browserName: app.localizedName ?? bundle,
                        windowTitle: title,
                        url: nil,
                        videoId: nil,
                        isPlaying: true,
                        positionMs: 0,
                        durationMs: 0,
                        supportsJsControl: false,
                        isWindowFrontmostOrVisible: true
                    )
                }
            }
        }

        return MacBrowserMedia()
    }

    private static func probeSafari(isFront: Bool, duckVolume: Float?) -> MacBrowserMedia? {
        let targetVol = String(format: "%.2f", (duckVolume ?? 1.0).clamp(to: 0.05...1.0))
        let script = """
        tell application "Safari"
            if (count of windows) = 0 then return ""
            set u to URL of current tab of front window
            set t to name of current tab of front window
            if u does not contain "youtube.com" and u does not contain "youtu.be" then
                return "NOTYT|" & u & "|" & t
            end if
            set jsRes to ""
            try
                set jsRes to do JavaScript "(() => { const v = document.querySelector('video'); if (!v) return '0|0|0'; if (Math.abs(v.volume - \(targetVol)) > 0.02) v.volume = \(targetVol); return (v.paused ? '0' : '1') + '|' + Math.floor(v.currentTime * 1000) + '|' + Math.floor((v.duration || 0) * 1000); })()" in current tab of front window
            end try
            return "YT|" & u & "|" & t & "|" & jsRes
        end tell
        """
        return parseAppleScriptResult(runAppleScript(script), browserName: "Safari", isFront: isFront)
    }

    private static func probeChromium(appName: String, isFront: Bool, duckVolume: Float?) -> MacBrowserMedia? {
        let targetVol = String(format: "%.2f", (duckVolume ?? 1.0).clamp(to: 0.05...1.0))
        let script = """
        tell application "\(appName)"
            if (count of windows) = 0 then return ""
            set u to URL of active tab of front window
            set t to title of active tab of front window
            if u does not contain "youtube.com" and u does not contain "youtu.be" then
                return "NOTYT|" & u & "|" & t
            end if
            set jsRes to ""
            try
                set jsRes to execute active tab of front window javascript "(() => { const v = document.querySelector('video'); if (!v) return '0|0|0'; if (Math.abs(v.volume - \(targetVol)) > 0.02) v.volume = \(targetVol); return (v.paused ? '0' : '1') + '|' + Math.floor(v.currentTime * 1000) + '|' + Math.floor((v.duration || 0) * 1000); })()"
            end try
            return "YT|" & u & "|" & t & "|" & jsRes
        end tell
        """
        return parseAppleScriptResult(runAppleScript(script), browserName: appName, isFront: isFront)
    }

    private static func parseAppleScriptResult(_ output: String?, browserName: String, isFront: Bool) -> MacBrowserMedia? {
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
        if parts.count >= 6 {
            hasJs = true
            playing = parts[3] == "1"
            posMs = UInt64(parts[4]) ?? 0
            durMs = UInt64(parts[5]) ?? 0
        }
        return MacBrowserMedia(
            detected: true,
            browserName: browserName,
            windowTitle: title,
            url: url,
            videoId: vid,
            isPlaying: playing,
            positionMs: posMs,
            durationMs: durMs,
            supportsJsControl: hasJs,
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
}

private extension Float {
    func clamp(to range: ClosedRange<Float>) -> Float {
        min(max(self, range.lowerBound), range.upperBound)
    }
}
