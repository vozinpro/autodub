import AutodubFFI
import Foundation

struct SupportedLanguage: Identifiable, Codable, Hashable {
    let code: String
    let label: String
    let short: String
    let bcp47: String
    let charsPerSec: Double

    var id: String { code }

    enum CodingKeys: String, CodingKey {
        case code, label, short, bcp47
        case charsPerSec = "chars_per_sec"
    }
}

struct MergedSegment: Identifiable, Codable {
    let id: Int
    let startMs: UInt64
    let endMs: UInt64
    let textSrc: String
    var textTranslated: String?
}

struct LoadedSession: Codable {
    let videoId: String
    let title: String
    let sourceLang: String
    let targetLang: String
    let alreadyTargetLang: Bool
    var segments: [MergedSegment]
    let initialRate: Float
}

struct PlaybackDirective: Codable {
    let segmentIndex: Int
    let speechRate: Float
    let recommendedVideoVolume: Float
}

private struct SessionResponse: Codable {
    let ok: Bool
    let error: String?
    let session: LoadedSession?
}

private struct TranslateResponse: Codable {
    let ok: Bool
    let error: String?
    let lines: [String]?
}

enum AutoDubFFIError: LocalizedError {
    case message(String)
    case emptyResponse

    var errorDescription: String? {
        switch self {
        case .message(let msg): return msg
        case .emptyResponse: return "Empty response from AutoDub Core"
        }
    }
}

final class AutoDubCoreBridge: @unchecked Sendable {
    static let shared = AutoDubCoreBridge()
    private init() {}

    private func takeString(_ ptr: UnsafeMutablePointer<CChar>?) -> String {
        guard let ptr else { return "" }
        defer { autodub_free_string(ptr) }
        return String(cString: ptr)
    }

    func version() -> String {
        let v = takeString(autodub_version())
        return v.isEmpty ? "0.1.12" : v
    }

    func supportedLanguages() -> [SupportedLanguage] {
        let raw = takeString(autodub_supported_languages_json())
        guard let data = raw.data(using: .utf8),
              let langs = try? JSONDecoder().decode([SupportedLanguage].self, from: data)
        else {
            return [
                SupportedLanguage(code: "vi", label: "Tiếng Việt", short: "VI", bcp47: "vi-VN", charsPerSec: 15.5),
                SupportedLanguage(code: "en", label: "English", short: "EN", bcp47: "en-US", charsPerSec: 16.0),
                SupportedLanguage(code: "ja", label: "日本語", short: "JA", bcp47: "ja-JP", charsPerSec: 6.5),
                SupportedLanguage(code: "ko", label: "한국어", short: "KO", bcp47: "ko-KR", charsPerSec: 6.5),
            ]
        }
        return langs
    }

    func extractVideoId(_ url: String) -> String? {
        let out = url.withCString { takeString(autodub_extract_video_id($0)) }
        return out.isEmpty ? nil : out
    }

    func resolveVideoIdByMetadata(title: String, channel: String, durationMs: UInt64) -> String? {
        let out = title.withCString { tPtr in
            channel.withCString { cPtr in
                takeString(autodub_resolve_video_id_by_metadata(tPtr, cPtr, durationMs))
            }
        }
        return out.isEmpty ? nil : out
    }

    func loadVideoSession(videoIdOrUrl: String, targetLang: String, baseRate: Float) throws -> LoadedSession {
        let raw = videoIdOrUrl.withCString { vPtr in
            targetLang.withCString { lPtr in
                takeString(autodub_load_video_session_json(vPtr, lPtr, baseRate))
            }
        }
        guard let data = raw.data(using: .utf8) else {
            throw AutoDubFFIError.emptyResponse
        }
        let resp = try JSONDecoder().decode(SessionResponse.self, from: data)
        if resp.ok, let session = resp.session {
            return session
        }
        throw AutoDubFFIError.message(resp.error ?? "Failed to load video captions")
    }

    func translateBatch(inputs: [String], srcLang: String, targetLang: String) throws -> [String] {
        let encoded = try JSONEncoder().encode(inputs)
        guard let jsonStr = String(data: encoded, encoding: .utf8) else {
            throw AutoDubFFIError.emptyResponse
        }
        let raw = jsonStr.withCString { inPtr in
            srcLang.withCString { sPtr in
                targetLang.withCString { tPtr in
                    takeString(autodub_translate_batch_json(inPtr, sPtr, tPtr))
                }
            }
        }
        guard let data = raw.data(using: .utf8) else {
            throw AutoDubFFIError.emptyResponse
        }
        let resp = try JSONDecoder().decode(TranslateResponse.self, from: data)
        if resp.ok, let lines = resp.lines {
            return lines
        }
        throw AutoDubFFIError.message(resp.error ?? "Translation failed")
    }

    func calibrateRate(segments: [MergedSegment], anchorMs: UInt64, targetLang: String, baseRate: Float) -> Float {
        guard let data = try? JSONEncoder().encode(segments),
              let jsonStr = String(data: data, encoding: .utf8)
        else { return baseRate }
        return jsonStr.withCString { segPtr in
            targetLang.withCString { langPtr in
                autodub_calibrate_rate(segPtr, anchorMs, langPtr, baseRate)
            }
        }
    }

    func nextDirective(
        segments: [MergedSegment],
        posMs: UInt64,
        lastSpokenIdx: Int?,
        fixedRate: Float,
        duckVolume: Float
    ) -> PlaybackDirective? {
        guard let data = try? JSONEncoder().encode(segments),
              let jsonStr = String(data: data, encoding: .utf8)
        else { return nil }
        let lastVal = Int64(lastSpokenIdx ?? -1)
        let raw = jsonStr.withCString { segPtr in
            takeString(autodub_next_directive_json(segPtr, posMs, lastVal, fixedRate, duckVolume))
        }
        guard !raw.isEmpty, let outData = raw.data(using: .utf8) else { return nil }
        return try? JSONDecoder().decode(PlaybackDirective.self, from: outData)
    }

    func analyticsInit(storageDir: String, platform: String, targetLang: String, voiceEngine: String) {
        let ver = version()
        storageDir.withCString { dirPtr in
            platform.withCString { platPtr in
                ver.withCString { verPtr in
                    targetLang.withCString { langPtr in
                        voiceEngine.withCString { voicePtr in
                            _ = takeString(autodub_analytics_init(dirPtr, platPtr, verPtr, langPtr, voicePtr))
                        }
                    }
                }
            }
        }
    }

    func analyticsTrack(eventName: String, params: [String: Any] = [:]) {
        let jsonStr: String
        if let data = try? JSONSerialization.data(withJSONObject: params),
           let s = String(data: data, encoding: .utf8) {
            jsonStr = s
        } else {
            jsonStr = "{}"
        }
        eventName.withCString { evPtr in
            jsonStr.withCString { pPtr in
                autodub_analytics_track(evPtr, pPtr)
            }
        }
    }
}
