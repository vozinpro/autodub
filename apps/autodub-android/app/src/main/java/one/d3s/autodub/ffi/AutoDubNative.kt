package one.d3s.autodub.ffi

import com.sun.jna.Library
import com.sun.jna.Native
import com.sun.jna.Pointer
import org.json.JSONArray
import org.json.JSONObject

interface AutoDubJna : Library {
    fun autodub_free_string(ptr: Pointer?)
    fun autodub_version(): Pointer?
    fun autodub_supported_languages_json(): Pointer?
    fun autodub_extract_video_id(url: String): Pointer?
    fun autodub_resolve_video_id_by_metadata(title: String, channel: String, durationMs: Long): Pointer?
    fun autodub_load_video_session_json(videoIdOrUrl: String, targetLang: String, baseRate: Float): Pointer?
    fun autodub_translate_batch_json(inputsJson: String, srcLang: String, targetLang: String): Pointer?
    fun autodub_calibrate_rate(segmentsJson: String, anchorMs: Long, targetLang: String, baseRate: Float): Float
    fun autodub_next_directive_json(
        segmentsJson: String,
        posMs: Long,
        lastSpokenIdx: Long,
        fixedRate: Float,
        duckVolume: Float
    ): Pointer?
    fun autodub_analytics_init(
        storageDir: String,
        platform: String,
        appVersion: String,
        targetLang: String,
        voiceEngine: String
    ): Pointer?
    fun autodub_analytics_set_user_props(
        targetLang: String,
        voiceEngine: String,
        planTier: String
    )
    fun autodub_analytics_track(
        eventName: String,
        paramsJson: String
    )
}

data class SupportedLanguage(
    val code: String,
    val name: String,
    val nativeName: String
)

data class MergedSegment(
    val id: Int,
    val startMs: Long,
    val endMs: Long,
    val textSrc: String,
    var textTranslated: String? = null
) {
    fun toJsonObject(): JSONObject = JSONObject().apply {
        put("id", id)
        put("startMs", startMs)
        put("endMs", endMs)
        put("textSrc", textSrc)
        if (textTranslated != null) {
            put("textTranslated", textTranslated)
        }
    }
}

data class LoadedSession(
    val videoId: String,
    val title: String,
    val sourceLang: String,
    val targetLang: String,
    val alreadyTargetLang: Boolean,
    val segments: MutableList<MergedSegment>
)

data class PlaybackDirective(
    val segmentIndex: Int,
    val speechRate: Float,
    val recommendedVideoVolume: Float
)

object AutoDubCore {
    private val lib: AutoDubJna by lazy {
        Native.load("autodub_ffi", AutoDubJna::class.java)
    }

    private fun takeString(ptr: Pointer?): String {
        if (ptr == null || ptr == Pointer.NULL) return ""
        return try {
            ptr.getString(0, "UTF-8") ?: ""
        } finally {
            lib.autodub_free_string(ptr)
        }
    }

    fun version(): String = runCatching { takeString(lib.autodub_version()) }.getOrDefault("0.1.12")

    fun supportedLanguages(): List<SupportedLanguage> {
        val raw = runCatching { takeString(lib.autodub_supported_languages_json()) }.getOrDefault("[]")
        val arr = runCatching { JSONArray(raw) }.getOrNull() ?: return emptyList()
        return buildList {
            for (i in 0 until arr.length()) {
                val o = arr.optJSONObject(i) ?: continue
                val code = o.optString("code", "en")
                val label = o.optString("label", "")
                    .ifBlank { o.optString("nativeName", "") }
                    .ifBlank { o.optString("name", "") }
                    .ifBlank { code }
                add(
                    SupportedLanguage(
                        code = code,
                        name = label,
                        nativeName = label
                    )
                )
            }
        }
    }

    fun extractVideoId(url: String): String? {
        val vid = runCatching { takeString(lib.autodub_extract_video_id(url)) }.getOrDefault("")
        return vid.ifBlank { null }
    }

    fun resolveVideoIdByMetadata(title: String, channel: String, durationMs: Long): String? {
        if (title.isBlank()) return null
        val vid = runCatching {
            takeString(lib.autodub_resolve_video_id_by_metadata(title, channel, durationMs))
        }.getOrDefault("")
        return vid.ifBlank { null }
    }

    fun loadVideoSession(videoIdOrUrl: String, targetLang: String, baseRate: Float): Result<LoadedSession> {
        val raw = runCatching {
            takeString(lib.autodub_load_video_session_json(videoIdOrUrl, targetLang, baseRate))
        }.getOrElse { return Result.failure(it) }
        val root = runCatching { JSONObject(raw) }.getOrElse { return Result.failure(it) }
        if (!root.optBoolean("ok", false)) {
            return Result.failure(IllegalStateException(root.optString("error", "Caption load failed")))
        }
        val s = root.getJSONObject("session")
        val segArr = s.optJSONArray("segments") ?: JSONArray()
        val segs = mutableListOf<MergedSegment>()
        for (i in 0 until segArr.length()) {
            val o = segArr.optJSONObject(i) ?: continue
            segs.add(
                MergedSegment(
                    id = o.optInt("id", i),
                    startMs = o.optLong("startMs", 0L),
                    endMs = o.optLong("endMs", 0L),
                    textSrc = o.optString("textSrc", ""),
                    textTranslated = if (o.has("textTranslated") && !o.isNull("textTranslated")) {
                        o.optString("textTranslated", "")
                    } else {
                        null
                    }
                )
            )
        }
        return Result.success(
            LoadedSession(
                videoId = s.optString("videoId", videoIdOrUrl),
                title = s.optString("title", ""),
                sourceLang = s.optString("sourceLang", "auto"),
                targetLang = s.optString("targetLang", targetLang),
                alreadyTargetLang = s.optBoolean("alreadyTargetLang", false),
                segments = segs
            )
        )
    }

    fun translateBatch(inputs: List<String>, srcLang: String, targetLang: String): Result<List<String>> {
        val arr = JSONArray()
        inputs.forEach { arr.put(it) }
        val raw = runCatching {
            takeString(lib.autodub_translate_batch_json(arr.toString(), srcLang, targetLang))
        }.getOrElse { return Result.failure(it) }
        val root = runCatching { JSONObject(raw) }.getOrElse { return Result.failure(it) }
        if (!root.optBoolean("ok", false)) {
            return Result.failure(IllegalStateException(root.optString("error", "Translate error")))
        }
        val linesArr = root.optJSONArray("lines") ?: JSONArray()
        return Result.success(List(linesArr.length()) { i -> linesArr.optString(i, "") })
    }

    fun segmentsToJson(segments: List<MergedSegment>): String {
        val arr = JSONArray()
        segments.forEach { arr.put(it.toJsonObject()) }
        return arr.toString()
    }

    fun calibrateRate(segmentsJson: String, anchorMs: Long, targetLang: String, baseRate: Float): Float {
        return runCatching {
            lib.autodub_calibrate_rate(segmentsJson, anchorMs, targetLang, baseRate)
        }.getOrDefault(baseRate)
    }

    fun nextDirective(
        segmentsJson: String,
        posMs: Long,
        lastSpokenIdx: Int?,
        fixedRate: Float,
        duckVolume: Float
    ): PlaybackDirective? {
        val lastArg = lastSpokenIdx?.toLong() ?: -1L
        val raw = runCatching {
            takeString(lib.autodub_next_directive_json(segmentsJson, posMs, lastArg, fixedRate, duckVolume))
        }.getOrDefault("")
        if (raw.isBlank()) return null
        val o = runCatching { JSONObject(raw) }.getOrNull() ?: return null
        return PlaybackDirective(
            segmentIndex = o.optInt("segmentIndex", -1),
            speechRate = o.optDouble("speechRate", fixedRate.toDouble()).toFloat(),
            recommendedVideoVolume = o.optDouble("recommendedVideoVolume", duckVolume.toDouble()).toFloat()
        ).takeIf { it.segmentIndex >= 0 }
    }

    fun analyticsInit(
        storageDir: String,
        platform: String,
        appVersion: String,
        targetLang: String,
        voiceEngine: String
    ) {
        runCatching {
            takeString(lib.autodub_analytics_init(storageDir, platform, appVersion, targetLang, voiceEngine))
        }
    }

    fun analyticsSetUserProps(
        targetLang: String = "",
        voiceEngine: String = "",
        planTier: String = ""
    ) {
        runCatching {
            lib.autodub_analytics_set_user_props(targetLang, voiceEngine, planTier)
        }
    }

    fun analyticsTrack(eventName: String, params: Map<String, Any?> = emptyMap()) {
        runCatching {
            val json = JSONObject().apply {
                params.forEach { (k, v) ->
                    if (v != null) put(k, v)
                }
            }.toString()
            lib.autodub_analytics_track(eventName, json)
        }
    }
}
