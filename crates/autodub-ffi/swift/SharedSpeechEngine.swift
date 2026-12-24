import AVFoundation
import Foundation

@MainActor
final class NativeSpeechEngine: NSObject, AVSpeechSynthesizerDelegate {
    private let synth = AVSpeechSynthesizer()
    private var audioPlayer: AVAudioPlayer?
    private(set) var isSpeaking: Bool = false
    private(set) var speakingStartedAt: Date?
    private(set) var speakingVideoId: String?
    private(set) var speakingSegmentId: Int?
    private var speakGen: UInt64 = 0
    private var googleAudioCache: [String: Data] = [:]
    private var googleCacheOrder: [String] = []
    private var googleInflight: Set<String> = []
    private var pendingChunks: [String] = []
    private var activeGoogleLang: String = "en"
    private var activeGoogleTargetCode: String = "en"
    private var activeGoogleRate: Float = 1.0
    private var activeGoogleFullText: String = ""
    private var activeGoogleVoicePref: String = "auto"
    private var googleConsecutiveFails: Int = 0
    private var googleBlockedUntil: Date?
    var onSpeechFinished: (() -> Void)?

    override init() {
        super.init()
        synth.delegate = self
        configureAudioSession(duck: false)
    }

    func configureAudioSession(duck: Bool) {
        #if os(iOS)
        let session = AVAudioSession.sharedInstance()
        let opts: AVAudioSession.CategoryOptions = duck ? [.mixWithOthers, .duckOthers] : [.mixWithOthers]
        try? session.setCategory(.playback, mode: .spokenAudio, options: opts)
        try? session.setActive(true)
        #endif
    }

    func availableVoicesSummary(for targetLang: String, voicePref: String = "auto") -> String {
        if voicePref == "female" || voicePref == "male" {
            return systemVoiceLabel(for: targetLang)
        }
        if let blocked = googleBlockedUntil, Date() < blocked {
            return "Google bị chặn → \(systemVoiceLabel(for: targetLang))"
        }
        return "Google Online"
    }

    private func systemVoiceLabel(for targetLang: String) -> String {
        let prefix = targetLang.split(separator: "-").first.map(String.init)?.lowercased() ?? "en"
        let matches = AVSpeechSynthesisVoice.speechVoices().filter {
            $0.language.lowercased().hasPrefix(prefix)
        }
        if let enhanced = matches.first(where: { $0.quality == .enhanced || $0.quality == .premium }) {
            return "Apple Siri · \(enhanced.name)"
        }
        if let first = matches.first {
            return "Apple TTS · \(first.name)"
        }
        return "Apple TTS"
    }

    func speak(text: String, targetLang: String, rate: Float, voicePref: String, videoId: String? = nil, segmentId: Int? = nil) {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }

        stop()
        speakGen &+= 1
        let myGen = speakGen
        isSpeaking = true
        speakingStartedAt = Date()
        speakingVideoId = videoId
        speakingSegmentId = segmentId
        configureAudioSession(duck: true)

        if voicePref == "female" || voicePref == "male" {
            if !speakViaSystemVoice(text: trimmed, targetLang: targetLang, rate: rate, voicePref: voicePref, gen: myGen) {
                speakViaGoogleOnline(text: trimmed, targetLang: targetLang, rate: rate, voicePref: voicePref, gen: myGen)
            }
            return
        }

        // Default ("auto" & "google_tts"): use Google Online TTS first, fallback to Apple Siri if blocked or failing.
        if let blocked = googleBlockedUntil, Date() < blocked {
            if !speakViaSystemVoice(text: trimmed, targetLang: targetLang, rate: rate, voicePref: voicePref, gen: myGen) {
                finishSpeech(expectedGen: myGen)
            }
            return
        }

        speakViaGoogleOnline(text: trimmed, targetLang: targetLang, rate: rate, voicePref: voicePref, gen: myGen)
    }

    @discardableResult
    private func speakViaSystemVoice(text: String, targetLang: String, rate: Float, voicePref: String, gen: UInt64) -> Bool {
        guard speakGen == gen, let voice = pickSystemVoice(for: targetLang, voicePref: voicePref) else {
            return false
        }
        let utterance = AVSpeechUtterance(string: text)
        utterance.voice = voice
        let mapped = AVSpeechUtteranceDefaultSpeechRate * powf(max(0.75, min(1.8, rate)), 0.72)
        utterance.rate = min(max(mapped, AVSpeechUtteranceMinimumSpeechRate), AVSpeechUtteranceMaximumSpeechRate)
        utterance.volume = 1.0
        synth.speak(utterance)
        return true
    }

    func stop() {
        speakGen &+= 1
        if synth.isSpeaking {
            synth.stopSpeaking(at: .immediate)
        }
        audioPlayer?.stop()
        audioPlayer = nil
        pendingChunks.removeAll()
        isSpeaking = false
        speakingStartedAt = nil
        speakingVideoId = nil
        speakingSegmentId = nil
        configureAudioSession(duck: false)
    }

    private func pickSystemVoice(for targetLang: String, voicePref: String) -> AVSpeechSynthesisVoice? {
        let base = targetLang.split(separator: "-").first.map(String.init)?.lowercased() ?? "en"
        let sorted = AVSpeechSynthesisVoice.speechVoices()
            .filter { $0.language.lowercased().hasPrefix(base) }
            .sorted { $0.quality.rawValue > $1.quality.rawValue }
        if sorted.isEmpty {
            return AVSpeechSynthesisVoice(language: bcp47(for: targetLang))
        }
        if voicePref == "male" {
            return sorted.first(where: { $0.gender == .male }) ?? sorted.first
        }
        if voicePref == "female" {
            return sorted.first(where: { $0.gender == .female }) ?? sorted.first
        }
        return sorted.first
    }

    private func bcp47(for code: String) -> String {
        switch code.lowercased() {
        case "vi": return "vi-VN"
        case "ja": return "ja-JP"
        case "ko": return "ko-KR"
        case "zh-cn": return "zh-CN"
        case "zh-tw": return "zh-TW"
        case "fr": return "fr-FR"
        case "de": return "de-DE"
        case "es": return "es-ES"
        case "pt": return "pt-BR"
        case "th": return "th-TH"
        case "id": return "id-ID"
        case "ru": return "ru-RU"
        case "hi": return "hi-IN"
        case "ar": return "ar-SA"
        default: return "en-US"
        }
    }

    func prefetchGoogleTTS(texts: [String], targetLang: String) {
        let tl = bcp47(for: targetLang)
        for text in texts {
            for chunk in splitSpeechChunks(text, maxLen: 180) {
                let key = "\(tl)|\(chunk)"
                if googleAudioCache[key] != nil || googleInflight.contains(key) { continue }
                fetchGoogleAudio(chunk: chunk, tl: tl, key: key) { _ in }
            }
        }
    }

    private func splitSpeechChunks(_ text: String, maxLen: Int) -> [String] {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return [] }
        if trimmed.count <= maxLen { return [trimmed] }

        var chunks: [String] = []
        var rem = trimmed
        while rem.count > maxLen {
            let limitIdx = rem.index(rem.startIndex, offsetBy: maxLen)
            let prefix = rem[..<limitIdx]
            let splitAt = prefix.lastIndex(where: { $0 == "." || $0 == "!" || $0 == "?" || $0 == "," || $0 == ";" || $0 == " " })
                ?? limitIdx
            let part = String(rem[..<splitAt]).trimmingCharacters(in: .whitespacesAndNewlines)
            if !part.isEmpty {
                chunks.append(part)
            }
            let nextStart = splitAt < rem.endIndex && rem[splitAt].isWhitespace ? rem.index(after: splitAt) : splitAt
            rem = String(rem[nextStart...]).trimmingCharacters(in: .whitespacesAndNewlines)
            if chunks.count >= 4 { break }
        }
        if !rem.isEmpty {
            chunks.append(String(rem.prefix(maxLen)))
        }
        return chunks
    }

    private func fetchGoogleAudio(chunk: String, tl: String, key: String, completion: @escaping (Data?) -> Void) {
        if let cached = googleAudioCache[key] {
            completion(cached)
            return
        }
        guard let q = chunk.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed),
              let url = URL(string: "https://translate.googleapis.com/translate_tts?ie=UTF-8&client=tw-ob&tl=\(tl)&q=\(q)")
        else {
            completion(nil)
            return
        }
        googleInflight.insert(key)
        var req = URLRequest(url: url)
        req.timeoutInterval = 4.0
        req.setValue("Mozilla/5.0", forHTTPHeaderField: "User-Agent")
        URLSession.shared.dataTask(with: req) { [weak self] data, response, _ in
            Task { @MainActor [weak self] in
                guard let self else { return }
                self.googleInflight.remove(key)
                let statusCode = (response as? HTTPURLResponse)?.statusCode ?? 0
                let isHtml = data?.first == UInt8(ascii: "<")
                guard statusCode == 200, !isHtml, let data, data.count > 256 else {
                    self.googleConsecutiveFails += 1
                    if statusCode == 429 || statusCode == 403 || self.googleConsecutiveFails >= 2 {
                        self.googleBlockedUntil = Date().addingTimeInterval(90)
                    }
                    completion(nil)
                    return
                }
                self.googleConsecutiveFails = 0
                self.googleBlockedUntil = nil
                self.googleAudioCache[key] = data
                self.googleCacheOrder.append(key)
                while self.googleCacheOrder.count > 48 {
                    let evicted = self.googleCacheOrder.removeFirst()
                    self.googleAudioCache.removeValue(forKey: evicted)
                }
                completion(data)
            }
        }.resume()
    }

    private func speakViaGoogleOnline(text: String, targetLang: String, rate: Float, voicePref: String, gen: UInt64) {
        let chunks = splitSpeechChunks(text, maxLen: 180)
        guard let first = chunks.first else {
            finishSpeech(expectedGen: gen)
            return
        }
        activeGoogleLang = bcp47(for: targetLang)
        activeGoogleTargetCode = targetLang
        activeGoogleRate = rate
        activeGoogleFullText = text
        activeGoogleVoicePref = voicePref
        pendingChunks = Array(chunks.dropFirst())
        playGoogleChunk(first, tl: activeGoogleLang, rate: rate, gen: gen, isFirstChunk: true)
    }

    private func playGoogleChunk(_ chunk: String, tl: String, rate: Float, gen: UInt64, isFirstChunk: Bool) {
        let key = "\(tl)|\(chunk)"
        fetchGoogleAudio(chunk: chunk, tl: tl, key: key) { [weak self] data in
            guard let self, self.speakGen == gen else { return }
            guard let data else {
                if isFirstChunk {
                    self.pendingChunks.removeAll()
                    if !self.speakViaSystemVoice(text: self.activeGoogleFullText, targetLang: self.activeGoogleTargetCode, rate: rate, voicePref: self.activeGoogleVoicePref, gen: gen) {
                        self.finishSpeech(expectedGen: gen)
                    }
                } else {
                    self.advanceOrFinishGoogle(gen: gen)
                }
                return
            }
            do {
                let player = try AVAudioPlayer(data: data)
                player.enableRate = true
                player.rate = max(0.8, min(1.85, rate))
                player.delegate = self
                self.audioPlayer = player
                player.play()
            } catch {
                if isFirstChunk {
                    self.pendingChunks.removeAll()
                    if !self.speakViaSystemVoice(text: self.activeGoogleFullText, targetLang: self.activeGoogleTargetCode, rate: rate, voicePref: self.activeGoogleVoicePref, gen: gen) {
                        self.finishSpeech(expectedGen: gen)
                    }
                } else {
                    self.advanceOrFinishGoogle(gen: gen)
                }
            }
        }
    }

    private func advanceOrFinishGoogle(gen: UInt64) {
        guard speakGen == gen else { return }
        if !pendingChunks.isEmpty {
            let next = pendingChunks.removeFirst()
            playGoogleChunk(next, tl: activeGoogleLang, rate: activeGoogleRate, gen: gen, isFirstChunk: false)
            return
        }
        finishSpeech(expectedGen: gen)
    }

    private func finishSpeech(expectedGen: UInt64? = nil) {
        if let expectedGen, speakGen != expectedGen { return }
        pendingChunks.removeAll()
        isSpeaking = false
        speakingStartedAt = nil
        speakingVideoId = nil
        speakingSegmentId = nil
        configureAudioSession(duck: false)
        onSpeechFinished?()
    }

    nonisolated func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didFinish utterance: AVSpeechUtterance) {
        Task { @MainActor [weak self] in
            self?.finishSpeech()
        }
    }

    nonisolated func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didCancel utterance: AVSpeechUtterance) {
        Task { @MainActor [weak self] in
            self?.isSpeaking = false
            self?.speakingStartedAt = nil
            self?.speakingVideoId = nil
            self?.speakingSegmentId = nil
            self?.configureAudioSession(duck: false)
        }
    }
}

extension NativeSpeechEngine: AVAudioPlayerDelegate {
    nonisolated func audioPlayerDidFinishPlaying(_ player: AVAudioPlayer, successfully flag: Bool) {
        Task { @MainActor [weak self] in
            guard let self else { return }
            self.advanceOrFinishGoogle(gen: self.speakGen)
        }
    }
}
