package one.d3s.autodub

import android.content.Context
import java.util.Locale

data class AppPrefs(
    val autoDetectEnabled: Boolean = true,
    val voiceEnabled: Boolean = true,
    val showOverlay: Boolean = true,
    val targetLang: String = "vi",
    val speechRate: Float = 1.20f,
    val overlayOpacity: Float = 0.80f,
    val fontSizeSp: Float = 16f
)

data class LocalizedStrings(
    val readyNotification: String,
    val waitingTitle: String,
    val waitingHint: String,
    val loadingSub: String,
    val preparingVoice: String,
    val translatingSub: String,
    val subWaiting: String,
    val permOverlayTitle: String,
    val permOverlayAction: String,
    val permMediaTitle: String,
    val permMediaAction: String,
    val permGranted: String,
    val openYoutube: String,
    val targetLangLabel: String,
    val speedLabel: String,
    val opacityLabel: String,
    val voiceLabel: String,
    val subOverlayLabel: String,
    val checkUpdate: String,
    val supportPaypal: String
)

object PrefsStore {
    private const val PREFS_NAME = "autodub_prefs"

    fun defaultSystemLang(): String {
        val loc = Locale.getDefault()
        val lang = loc.language.lowercase()
        val country = loc.country.uppercase()
        return when {
            lang == "zh" && (country == "TW" || country == "HK") -> "zh-TW"
            lang == "zh" -> "zh-CN"
            lang == "pt" && country == "BR" -> "pt"
            lang.isNotBlank() -> lang
            else -> "en"
        }
    }

    fun strings(): LocalizedStrings {
        val lang = Locale.getDefault().language.lowercase()
        return when (lang) {
            "vi" -> LocalizedStrings(
                readyNotification = "Auto dub đã sẵn sàng, hãy mở youtube để trải nghiệm!",
                waitingTitle = "Đang chờ video YouTube",
                waitingHint = "Mở app YouTube hoặc bấm Chia sẻ -> Auto Dub",
                loadingSub = "Đang lấy & dịch phụ đề...",
                preparingVoice = "Đang chuẩn bị giọng đọc...",
                translatingSub = "Đang dịch câu hiện tại...",
                subWaiting = "Phụ đề sẵn sàng — chờ lời thoại...",
                permOverlayTitle = "Hiển thị phụ đề nổi trên YouTube",
                permOverlayAction = "Cấp quyền Overlay",
                permMediaTitle = "Tự động phát hiện YouTube Play/Pause",
                permMediaAction = "Bật đọc Media",
                permGranted = "Đã bật",
                openYoutube = "Mở YouTube ngay",
                targetLangLabel = "Ngôn ngữ dịch",
                speedLabel = "Tốc độ đọc",
                opacityLabel = "Độ mờ nền sub",
                voiceLabel = "Thuyết minh",
                subOverlayLabel = "Hiện phụ đề nổi",
                checkUpdate = "Kiểm tra cập nhật",
                supportPaypal = "Ủng hộ qua PayPal · admin@d3s.one"
            )
            "ja" -> LocalizedStrings(
                readyNotification = "Auto Dub の準備が整いました。YouTube を開いて体験してください！",
                waitingTitle = "YouTube 動画を待機中",
                waitingHint = "YouTube アプリを開くか「共有 -> Auto Dub」",
                loadingSub = "字幕を取得・翻訳中...",
                preparingVoice = "音声エンジンを準備中...",
                translatingSub = "現在の文を翻訳中...",
                subWaiting = "字幕の準備完了 — 発話待機中...",
                permOverlayTitle = "YouTube 上に字幕オーバーレイを表示",
                permOverlayAction = "権限を許可",
                permMediaTitle = "YouTube の再生・一時停止を自動検出",
                permMediaAction = "メディア検出を有効化",
                permGranted = "許可済み",
                openYoutube = "YouTube を開く",
                targetLangLabel = "翻訳言語",
                speedLabel = "読み上げ速度",
                opacityLabel = "字幕背景の不透明度",
                voiceLabel = "音声吹き替え",
                subOverlayLabel = "字幕オーバーレイ",
                checkUpdate = "アップデート確認",
                supportPaypal = "PayPal で支援 · admin@d3s.one"
            )
            else -> LocalizedStrings(
                readyNotification = "Auto Dub is ready — open YouTube to experience it!",
                waitingTitle = "Waiting for YouTube video",
                waitingHint = "Open YouTube app or use Share -> Auto Dub",
                loadingSub = "Fetching & translating subtitles...",
                preparingVoice = "Preparing voice synthesis...",
                translatingSub = "Translating current line...",
                subWaiting = "Subtitles ready — waiting for dialogue...",
                permOverlayTitle = "Display floating subtitles over YouTube",
                permOverlayAction = "Grant Overlay",
                permMediaTitle = "Auto-detect YouTube Play / Pause",
                permMediaAction = "Enable Media Access",
                permGranted = "Enabled",
                openYoutube = "Open YouTube",
                targetLangLabel = "Dubbing Language",
                speedLabel = "Speech Speed",
                opacityLabel = "Sub Background",
                voiceLabel = "Dubbed Voice",
                subOverlayLabel = "Floating Subtitles",
                checkUpdate = "Check for Updates",
                supportPaypal = "Support via PayPal · admin@d3s.one"
            )
        }
    }

    fun load(context: Context): AppPrefs {
        val sp = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        return AppPrefs(
            autoDetectEnabled = sp.getBoolean("autoDetectEnabled", true),
            voiceEnabled = sp.getBoolean("voiceEnabled", true),
            showOverlay = sp.getBoolean("showOverlay", true),
            targetLang = sp.getString("targetLang", null) ?: defaultSystemLang(),
            speechRate = sp.getFloat("speechRate", 1.20f).coerceIn(0.80f, 1.60f),
            overlayOpacity = sp.getFloat("overlayOpacity", 0.80f).coerceIn(0.0f, 1.0f),
            fontSizeSp = sp.getFloat("fontSizeSp", 16f).coerceIn(12f, 26f)
        )
    }

    fun save(context: Context, prefs: AppPrefs) {
        context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .edit()
            .putBoolean("autoDetectEnabled", prefs.autoDetectEnabled)
            .putBoolean("voiceEnabled", prefs.voiceEnabled)
            .putBoolean("showOverlay", prefs.showOverlay)
            .putString("targetLang", prefs.targetLang)
            .putFloat("speechRate", prefs.speechRate.coerceIn(0.80f, 1.60f))
            .putFloat("overlayOpacity", prefs.overlayOpacity.coerceIn(0.0f, 1.0f))
            .putFloat("fontSizeSp", prefs.fontSizeSp.coerceIn(12f, 26f))
            .apply()
    }
}
