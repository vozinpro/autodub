package one.d3s.autodub

import android.content.Context
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.media.MediaPlayer
import android.media.PlaybackParams
import android.os.Build
import android.os.Bundle
import android.speech.tts.TextToSpeech
import android.speech.tts.UtteranceProgressListener
import android.util.Log
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import one.d3s.autodub.ffi.AutoDubCore
import one.d3s.autodub.ffi.LoadedSession
import one.d3s.autodub.ffi.MergedSegment
import one.d3s.autodub.ffi.SupportedLanguage
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLEncoder
import java.util.Locale
import kotlin.math.abs

enum class OverlayStage {
    NONE,
    LOADING_SUB,
    PREPARING_VOICE,
    TRANSLATING_SUB,
    SUB_READY,
    SUB_WAITING
}

data class DubUiState(
    val prefs: AppPrefs = AppPrefs(),
    val languages: List<SupportedLanguage> = emptyList(),
    val media: ActiveMediaSnapshot = ActiveMediaSnapshot(),
    val activeVideoId: String? = null,
    val activeTitle: String = "",
    val sourceLang: String = "",
    val alreadyTargetLang: Boolean = false,
    val totalSegments: Int = 0,
    val translatedSegments: Int = 0,
    val currentSegment: MergedSegment? = null,
    val overlayStage: OverlayStage = OverlayStage.NONE,
    val showOverlayNow: Boolean = false,
    val statusPhase: String = "",
    val error: String? = null,
    val effectiveSpeechRate: Float = 1.20f,
    val isSpeaking: Boolean = false
)

object AutoDubEngine {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    private val _state = MutableStateFlow(DubUiState())
    val state: StateFlow<DubUiState> = _state.asStateFlow()

    @Volatile private var appContext: Context? = null
    @Volatile private var initialized = false
    @Volatile private var loopJob: Job? = null
    @Volatile private var loadJob: Job? = null
    @Volatile private var translateJob: Job? = null

    private var tts: TextToSpeech? = null
    @Volatile private var ttsReady = false
    @Volatile private var ttsEngineInUse: String? = null
    @Volatile private var onlinePlayer: MediaPlayer? = null
    @Volatile private var onlineSpeakJob: Job? = null
    @Volatile private var speakingStartedAt = 0L
    private var audioManager: AudioManager? = null
    private var focusRequest: AudioFocusRequest? = null

    @Volatile private var session: LoadedSession? = null
    @Volatile private var loadingKey: String? = null
    @Volatile private var explicitUrlVideoId: String? = null
    @Volatile private var explicitUrlTitleHint: String? = null
    private val titleToVideoId = mutableMapOf<String, String>()
    private val failedTitleCooldown = mutableMapOf<String, Long>()

    @Volatile private var calibratedRate = 1.20f
    @Volatile private var rateLocked = false
    @Volatile private var lastSpokenIdx: Int? = null
    @Volatile private var spokenEndMs: Long? = null
    @Volatile private var lastPosMs = 0L
    @Volatile private var fallbackClockMs = 0L
    @Volatile private var lastTickAt = System.currentTimeMillis()
    @Volatile private var speakingNow = false

    fun init(context: Context) {
        appContext = context.applicationContext
        if (initialized) return
        initialized = true

        val prefs = PrefsStore.load(context)
        val langs = AutoDubCore.supportedLanguages()
        _state.value = _state.value.copy(
            prefs = prefs,
            languages = langs,
            statusPhase = PrefsStore.strings().readyNotification
        )

        audioManager = context.getSystemService(Context.AUDIO_SERVICE) as? AudioManager
        AutoDubCore.analyticsInit(
            storageDir = context.filesDir.absolutePath,
            platform = "android",
            appVersion = AutoDubCore.version(),
            targetLang = prefs.targetLang,
            voiceEngine = prefs.voicePref
        )
        initTtsForPref(prefs.voicePref)
        startLoop()
    }

    private fun mediaSpeechAttrs(): AudioAttributes {
        return AudioAttributes.Builder()
            .setUsage(AudioAttributes.USAGE_MEDIA)
            .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH)
            .build()
    }

    private fun initTtsForPref(voicePref: String) {
        val ctx = appContext ?: return
        val enginePkg: String? = when (voicePref) {
            "google_tts" -> "com.google.android.tts"
            "auto" -> "com.google.android.tts"
            "system_tts" -> null
            "google_online" -> return
            else -> null
        }
        if (tts != null && ttsReady && ttsEngineInUse == (enginePkg ?: "__default__")) return

        runCatching { tts?.stop(); tts?.shutdown() }
        tts = null
        ttsReady = false

        val listener = TextToSpeech.OnInitListener { status ->
            if (status == TextToSpeech.SUCCESS) {
                ttsReady = true
                ttsEngineInUse = enginePkg ?: "__default__"
                tts?.setAudioAttributes(mediaSpeechAttrs())
                configureTtsLocale(_state.value.prefs.targetLang)
                Log.d("AutoDubEngine", "TTS initialized engine=${ttsEngineInUse} lang=${_state.value.prefs.targetLang}")
            } else if (enginePkg != null) {
                // Fallback automatically to device default TTS (e.g., Samsung SMT) if Google TTS failed to bind.
                Log.w("AutoDubEngine", "TTS init failed for $enginePkg (status=$status), falling back to default engine")
                ttsEngineInUse = "__default__"
                val fallback = TextToSpeech(ctx) { st2 ->
                    ttsReady = (st2 == TextToSpeech.SUCCESS)
                    if (ttsReady) {
                        tts?.setAudioAttributes(mediaSpeechAttrs())
                        configureTtsLocale(_state.value.prefs.targetLang)
                    }
                    Log.d("AutoDubEngine", "Fallback TTS init status=$st2 ready=$ttsReady")
                }
                fallback.setOnUtteranceProgressListener(makeTtsProgressListener())
                tts = fallback
            } else {
                Log.e("AutoDubEngine", "Default TTS init failed status=$status")
            }
        }

        val created = if (enginePkg != null) {
            TextToSpeech(ctx, listener, enginePkg)
        } else {
            TextToSpeech(ctx, listener)
        }
        created.setOnUtteranceProgressListener(makeTtsProgressListener())
        tts = created
    }

    private fun makeTtsProgressListener(): UtteranceProgressListener {
        return object : UtteranceProgressListener() {
            override fun onStart(utteranceId: String?) {
                speakingNow = true
                speakingStartedAt = System.currentTimeMillis()
                requestDuckFocus()
            }

            override fun onDone(utteranceId: String?) {
                speakingNow = false
                abandonDuckFocus()
            }

            @Deprecated("Deprecated in Java")
            override fun onError(utteranceId: String?) {
                speakingNow = false
                abandonDuckFocus()
            }

            override fun onError(utteranceId: String?, errorCode: Int) {
                Log.w("AutoDubEngine", "TTS utterance error code=$errorCode id=$utteranceId")
                speakingNow = false
                abandonDuckFocus()
            }
        }
    }

    fun updatePrefs(transform: (AppPrefs) -> AppPrefs) {
        val ctx = appContext ?: return
        val prev = _state.value.prefs
        val next = transform(prev)
        PrefsStore.save(ctx, next)

        if (prev.targetLang != next.targetLang) {
            configureTtsLocale(next.targetLang)
            session = null
            loadingKey = null
            rateLocked = false
            lastSpokenIdx = null
            stopSpeaking()
        } else if (abs(prev.speechRate - next.speechRate) > 0.01f) {
            calibratedRate = next.speechRate
            rateLocked = false
        }
        if (prev.voicePref != next.voicePref) {
            stopSpeaking()
            initTtsForPref(next.voicePref)
        }
        if (prev.targetLang != next.targetLang || prev.voicePref != next.voicePref) {
            AutoDubCore.analyticsSetUserProps(
                targetLang = next.targetLang,
                voiceEngine = next.voicePref
            )
        }
        if (!next.voiceEnabled || !next.autoDetectEnabled) {
            stopSpeaking()
        }
        _state.value = _state.value.copy(prefs = next)
        AutoDubTileService.requestTileSync(ctx)
        refreshSnapshot()
    }

    fun submitSharedYouTubeUrl(urlOrText: String) {
        val vid = AutoDubCore.extractVideoId(urlOrText) ?: return
        AutoDubCore.analyticsTrack("feature_used", mapOf("feature_name" to "share_intent"))
        explicitUrlVideoId = vid
        explicitUrlTitleHint = _state.value.media.title.takeIf { it.isNotBlank() }
        session = null
        loadingKey = null
        startVideoLoad(vid, _state.value.prefs.targetLang)
    }

    private fun configureTtsLocale(langCode: String): Boolean {
        val engine = tts ?: return false
        if (!ttsReady) return false
        val locale = Locale.forLanguageTag(langCode)
        val res = engine.setLanguage(locale)
        return res != TextToSpeech.LANG_MISSING_DATA && res != TextToSpeech.LANG_NOT_SUPPORTED
    }

    private fun requestDuckFocus() {
        val am = audioManager ?: return
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val req = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT_MAY_DUCK)
                .setAudioAttributes(mediaSpeechAttrs())
                .setOnAudioFocusChangeListener { }
                .build()
            focusRequest = req
            am.requestAudioFocus(req)
        }
    }

    private fun abandonDuckFocus() {
        val am = audioManager ?: return
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            focusRequest?.let { am.abandonAudioFocusRequest(it) }
            focusRequest = null
        }
    }

    private fun stopSpeaking() {
        onlineSpeakJob?.cancel()
        onlineSpeakJob = null
        runCatching { onlinePlayer?.stop(); onlinePlayer?.release() }
        onlinePlayer = null
        runCatching { tts?.stop() }
        speakingNow = false
        speakingStartedAt = 0L
        abandonDuckFocus()
    }

    private fun speakPhrase(text: String, targetLang: String, rate: Float, voicePref: String, segIdx: Int) {
        speakingNow = true
        speakingStartedAt = System.currentTimeMillis()
        if (voicePref != "google_online" && ttsReady && configureTtsLocale(targetLang)) {
            val engine = tts
            if (engine != null) {
                engine.setAudioAttributes(mediaSpeechAttrs())
                engine.setSpeechRate(rate.coerceIn(0.6f, 2.0f))
                val params = Bundle().apply {
                    putFloat(TextToSpeech.Engine.KEY_PARAM_VOLUME, 1.0f)
                }
                val rc = engine.speak(text, TextToSpeech.QUEUE_FLUSH, params, "seg_$segIdx")
                if (rc == TextToSpeech.SUCCESS) {
                    requestDuckFocus()
                    return
                }
                Log.w("AutoDubEngine", "Native TTS speak() returned $rc, falling back to Google Online")
            }
        }
        speakViaGoogleOnline(text, targetLang, rate)
    }

    private fun speakViaGoogleOnline(text: String, targetLang: String, rate: Float) {
        val ctx = appContext ?: run { speakingNow = false; return }
        onlineSpeakJob?.cancel()
        onlineSpeakJob = scope.launch {
            try {
                val tl = URLEncoder.encode(targetLang, "UTF-8")
                val q = URLEncoder.encode(text.take(240), "UTF-8")
                val url = URL("https://translate.googleapis.com/translate_tts?ie=UTF-8&client=tw-ob&tl=$tl&q=$q")
                val conn = (url.openConnection() as HttpURLConnection).apply {
                    connectTimeout = 6000
                    readTimeout = 8000
                    setRequestProperty("User-Agent", "Mozilla/5.0")
                }
                val bytes = conn.inputStream.use { it.readBytes() }
                conn.disconnect()
                if (bytes.size < 256) {
                    speakingNow = false
                    return@launch
                }
                val tmp = File(ctx.cacheDir, "tts_seg.mp3")
                tmp.writeBytes(bytes)

                runCatching { onlinePlayer?.release() }
                val mp = MediaPlayer()
                onlinePlayer = mp
                mp.setAudioAttributes(mediaSpeechAttrs())
                mp.setDataSource(tmp.absolutePath)
                mp.setOnCompletionListener {
                    speakingNow = false
                    abandonDuckFocus()
                    runCatching { it.release() }
                    if (onlinePlayer === it) onlinePlayer = null
                }
                mp.setOnErrorListener { player, what, extra ->
                    Log.w("AutoDubEngine", "MediaPlayer error what=$what extra=$extra")
                    speakingNow = false
                    abandonDuckFocus()
                    runCatching { player.release() }
                    if (onlinePlayer === player) onlinePlayer = null
                    true
                }
                mp.prepare()
                runCatching {
                    mp.playbackParams = PlaybackParams().setSpeed(rate.coerceIn(0.6f, 2.0f))
                }
                requestDuckFocus()
                mp.start()
            } catch (e: Exception) {
                Log.w("AutoDubEngine", "Google Online TTS failed: ${e.message}")
                speakingNow = false
                abandonDuckFocus()
            }
        }
    }

    private fun startLoop() {
        if (loopJob?.isActive == true) return
        loopJob = scope.launch {
            while (isActive) {
                delay(200)
                val ctx = appContext ?: continue
                val prefs = _state.value.prefs
                val now = System.currentTimeMillis()
                val elapsed = (now - lastTickAt).coerceIn(0L, 1000L)
                lastTickAt = now

                if (!MediaTracker.hasAllRequiredPermissions(ctx)) {
                    stopSpeaking()
                    _state.value = _state.value.copy(showOverlayNow = false)
                    continue
                }

                val media = MediaTracker.poll(ctx)

                if (media.positionMs > 0L) {
                    if (abs(media.positionMs - lastPosMs) > 2500L) {
                        val s = session
                        if (s != null) {
                            lastSpokenIdx = s.segments.indexOfLast { it.endMs < media.positionMs }
                                .takeIf { it >= 0 }
                        }
                        stopSpeaking()
                    }
                    lastPosMs = media.positionMs
                    fallbackClockMs = media.positionMs
                } else if (media.isPlaying) {
                    fallbackClockMs += elapsed
                }

                if (!prefs.autoDetectEnabled) {
                    refreshSnapshot(media)
                    continue
                }

                // Resolve active video_id: explicit Share URL takes precedence; otherwise auto-resolve from MediaSession title/channel/duration.
                val explicitVid = explicitUrlVideoId
                if (explicitVid != null && media.title.isNotBlank() && explicitUrlTitleHint == null) {
                    titleToVideoId[media.title] = explicitVid
                    explicitUrlTitleHint = media.title
                } else if (explicitUrlTitleHint != null && media.title.isNotBlank() && media.title != explicitUrlTitleHint) {
                    explicitUrlVideoId = null
                    explicitUrlTitleHint = null
                }

                val mappedVid = explicitUrlVideoId ?: titleToVideoId[media.title]
                if (mappedVid == null && media.detected && media.title.isNotBlank()) {
                    val cooldownAt = failedTitleCooldown[media.title] ?: 0L
                    if (now - cooldownAt > 20_000L && loadingKey == null && loadJob?.isActive != true) {
                        resolveAndLoadFromMedia(media, prefs.targetLang)
                    }
                } else if (mappedVid != null) {
                    val curSess = session
                    val desiredKey = "$mappedVid:${prefs.targetLang}"
                    if ((curSess == null || curSess.videoId != mappedVid || curSess.targetLang != prefs.targetLang) &&
                        loadingKey != desiredKey
                    ) {
                        startVideoLoad(mappedVid, prefs.targetLang)
                    }
                }

                val activeSess = session
                val posMs = if (media.positionMs > 0L) media.positionMs else fallbackClockMs
                if (activeSess != null && !activeSess.alreadyTargetLang) {
                    if (!media.isPlaying && MediaTracker.isListenerEnabled(ctx)) {
                        if (speakingNow) {
                            lastSpokenIdx = activeSess.segments.indexOfLast { it.endMs < posMs }
                                .takeIf { it >= 0 }
                            stopSpeaking()
                        }
                    } else if (media.isPlaying || explicitUrlVideoId != null) {
                        ensureWindowTranslated(activeSess, posMs)
                        if (speakingNow && speakingStartedAt > 0L && (now - speakingStartedAt) > 25_000L) {
                            stopSpeaking()
                        }
                        if (prefs.voiceEnabled && !speakingNow) {
                            val json = AutoDubCore.segmentsToJson(activeSess.segments)
                            if (!rateLocked && posMs > 8_000L) {
                                calibratedRate = AutoDubCore.calibrateRate(
                                    json,
                                    0L,
                                    activeSess.targetLang,
                                    prefs.speechRate
                                )
                                rateLocked = posMs > 28_000L
                            }
                            val dir = AutoDubCore.nextDirective(
                                json,
                                posMs,
                                lastSpokenIdx,
                                calibratedRate,
                                0.20f
                            )
                            if (dir != null) {
                                val seg = activeSess.segments.getOrNull(dir.segmentIndex)
                                val textToSpeak = seg?.textTranslated?.trim().orEmpty()
                                if (textToSpeak.isNotEmpty()) {
                                    lastSpokenIdx = seg?.id ?: dir.segmentIndex
                                    spokenEndMs = seg?.endMs
                                    Log.d(
                                        "AutoDubEngine",
                                        "Speaking seg=${dir.segmentIndex} lang=${activeSess.targetLang} pref=${prefs.voicePref} rate=${dir.speechRate}"
                                    )
                                    speakPhrase(
                                        textToSpeak,
                                        activeSess.targetLang,
                                        dir.speechRate,
                                        prefs.voicePref,
                                        dir.segmentIndex
                                    )
                                }
                            }
                        }
                    }
                }

                refreshSnapshot(media)
            }
        }
    }

    private fun resolveAndLoadFromMedia(media: ActiveMediaSnapshot, targetLang: String) {
        val title = media.title
        loadingKey = "search:$title"
        session = null
        loadJob?.cancel()
        loadJob = scope.launch {
            val vid = AutoDubCore.resolveVideoIdByMetadata(title, media.channel, media.durationMs)
            if (vid == null) {
                failedTitleCooldown[title] = System.currentTimeMillis()
                loadingKey = null
                _state.value = _state.value.copy(
                    statusPhase = PrefsStore.strings().waitingHint
                )
                return@launch
            }
            titleToVideoId[title] = vid
            startVideoLoadInternal(vid, targetLang)
        }
    }

    private fun startVideoLoad(videoId: String, targetLang: String) {
        val key = "$videoId:$targetLang"
        if (loadingKey == key) return
        loadingKey = key
        session = null
        stopSpeaking()
        loadJob?.cancel()
        loadJob = scope.launch {
            startVideoLoadInternal(videoId, targetLang)
        }
    }

    private suspend fun startVideoLoadInternal(videoId: String, targetLang: String) {
        val key = "$videoId:$targetLang"
        loadingKey = key
        val rate = _state.value.prefs.speechRate
        calibratedRate = rate
        rateLocked = false
        lastSpokenIdx = null
        spokenEndMs = null

        val res = AutoDubCore.loadVideoSession(videoId, targetLang, rate)
        res.onSuccess { loaded ->
            if (loadingKey != key) return@onSuccess
            session = loaded
            loadingKey = null
            if (!loaded.alreadyTargetLang) {
                AutoDubCore.analyticsTrack(
                    "dub_session_start",
                    mapOf(
                        "source_lang" to loaded.sourceLang,
                        "target_lang" to loaded.targetLang,
                        "voice_engine" to _state.value.prefs.voicePref,
                        "segment_count" to loaded.segments.size
                    )
                )
                ensureWindowTranslated(loaded, _state.value.media.positionMs)
            }
            refreshSnapshot()
        }.onFailure { err ->
            if (loadingKey == key) {
                loadingKey = null
                _state.value = _state.value.copy(error = err.message, statusPhase = err.message ?: "Error")
            }
        }
    }

    private fun ensureWindowTranslated(sess: LoadedSession, posMs: Long) {
        if (translateJob?.isActive == true) return
        val curIdx = sess.segments.indexOfFirst { it.endMs >= posMs }.takeIf { it >= 0 } ?: 0
        val winEnd = (curIdx + 12).coerceAtMost(sess.segments.size)
        val relMissing = (curIdx until winEnd).firstOrNull { sess.segments[it].textTranslated.isNullOrBlank() }
            ?: return
        val uEnd = (relMissing + 10).coerceAtMost(sess.segments.size)
        val inputs = (relMissing until uEnd).map { sess.segments[it].textSrc }
        val vid = sess.videoId
        val tgt = sess.targetLang

        translateJob = scope.launch {
            AutoDubCore.translateBatch(inputs, sess.sourceLang, tgt).onSuccess { lines ->
                val cur = session
                if (cur != null && cur.videoId == vid && cur.targetLang == tgt) {
                    lines.forEachIndexed { offset, line ->
                        val targetIdx = relMissing + offset
                        if (targetIdx < cur.segments.size && line.isNotBlank()) {
                            cur.segments[targetIdx].textTranslated = line
                        }
                    }
                    refreshSnapshot()
                }
            }
        }
    }

    private fun refreshSnapshot(latestMedia: ActiveMediaSnapshot = _state.value.media) {
        val prefs = _state.value.prefs
        val sess = session
        val posMs = if (latestMedia.positionMs > 0L) latestMedia.positionMs else fallbackClockMs
        val curSeg = if (sess != null && !sess.alreadyTargetLang) {
            sess.segments.firstOrNull { posMs in it.startMs..(it.endMs + 350L) }
                ?: sess.segments.lastOrNull { posMs > it.endMs + 350L && posMs <= it.endMs + 2500L }
        } else {
            null
        }

        val stage = when {
            !prefs.autoDetectEnabled || (sess?.alreadyTargetLang == true) -> OverlayStage.NONE
            loadingKey != null || (sess == null && latestMedia.detected && latestMedia.title.isNotBlank()) -> OverlayStage.LOADING_SUB
            curSeg?.textTranslated?.isNotBlank() == true -> OverlayStage.SUB_READY
            curSeg?.textSrc?.isNotBlank() == true -> OverlayStage.TRANSLATING_SUB
            sess != null && prefs.voiceEnabled && !rateLocked -> OverlayStage.PREPARING_VOICE
            sess != null -> OverlayStage.SUB_WAITING
            else -> OverlayStage.NONE
        }

        val playingNow = latestMedia.isPlaying || (explicitUrlVideoId != null && sess != null)
        val hasTarget = sess != null || loadingKey != null || (latestMedia.detected && latestMedia.title.isNotBlank())
        val showOverlay = prefs.autoDetectEnabled &&
            prefs.showOverlay &&
            hasTarget &&
            playingNow &&
            sess?.alreadyTargetLang != true

        val trCount = sess?.segments?.count { !it.textTranslated.isNullOrBlank() } ?: 0
        val strings = PrefsStore.strings()
        val phase = when {
            !prefs.autoDetectEnabled -> strings.tilePaused
            stage == OverlayStage.LOADING_SUB -> strings.loadingSub
            sess?.alreadyTargetLang == true -> "Same language (${prefs.targetLang})"
            sess != null -> "$trCount/${sess.segments.size}"
            latestMedia.detected -> latestMedia.title
            else -> strings.readyNotification
        }

        _state.value = _state.value.copy(
            media = latestMedia,
            activeVideoId = sess?.videoId,
            activeTitle = sess?.title ?: latestMedia.title,
            sourceLang = sess?.sourceLang ?: "",
            alreadyTargetLang = sess?.alreadyTargetLang ?: false,
            totalSegments = sess?.segments?.size ?: 0,
            translatedSegments = trCount,
            currentSegment = curSeg,
            overlayStage = stage,
            showOverlayNow = showOverlay,
            statusPhase = phase,
            effectiveSpeechRate = calibratedRate,
            isSpeaking = speakingNow
        )
    }
}
