package one.d3s.autodub

import android.content.Context
import java.util.Locale

data class AppPrefs(
    val autoDetectEnabled: Boolean = true,
    val voiceEnabled: Boolean = true,
    val showOverlay: Boolean = true,
    val targetLang: String = "vi",
    val voicePref: String = "auto",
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
    val voicePrefLabel: String,
    val voiceAuto: String,
    val voiceGoogleTts: String,
    val voiceSystemTts: String,
    val voiceGoogleOnline: String,
    val speedLabel: String,
    val opacityLabel: String,
    val voiceLabel: String,
    val subOverlayLabel: String,
    val checkUpdate: String,
    val supportPaypal: String,
    val wizardTitle: String,
    val wizardSubtitle: String,
    val wizardProgress: String,
    val wizardStep1Title: String,
    val wizardStep1Desc: String,
    val wizardStep1Btn: String,
    val wizardStep2Title: String,
    val wizardStep2Desc: String,
    val wizardStep2Btn: String,
    val wizardStep3Title: String,
    val wizardStep3Desc: String,
    val wizardStep3Tip: String,
    val wizardStep3Btn: String,
    val wizardAppInfoBtn: String,
    val wizardFinishBtn: String,
    val tileActive: String,
    val tilePaused: String,
    val notifPaused: String,
    val notifTurnOn: String,
    val notifTurnOff: String,
    val notifMuteVoice: String,
    val notifUnmuteVoice: String,
    val notifHideSub: String,
    val notifShowSub: String,
    val overlayHideBtn: String,
    val dubLangHighlightHint: String,
    val addQuickTileBtn: String,
    val addQuickTileAlready: String,
    val addQuickTileAdded: String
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
                voicePrefLabel = "Nguồn giọng đọc",
                voiceAuto = "Tự động",
                voiceGoogleTts = "Google TTS (máy)",
                voiceSystemTts = "Giọng hệ thống",
                voiceGoogleOnline = "Google Online",
                speedLabel = "Tốc độ đọc",
                opacityLabel = "Độ mờ nền sub",
                voiceLabel = "Thuyết minh",
                subOverlayLabel = "Hiện phụ đề nổi",
                checkUpdate = "Kiểm tra cập nhật",
                supportPaypal = "Ủng hộ qua PayPal · admin@d3s.one",
                wizardTitle = "Thiết lập quyền bắt buộc",
                wizardSubtitle = "Cấp đủ 3 quyền dưới đây để Auto Dub tự động nhận diện YouTube và hiển thị phụ đề nổi.",
                wizardProgress = "Đã cấp %d/3 quyền bắt buộc",
                wizardStep1Title = "1. Thông báo hoạt động nền",
                wizardStep1Desc = "Giữ dịch vụ dịch và đọc thuyết minh không bị hệ thống ngắt khi mở YouTube.",
                wizardStep1Btn = "Cho phép thông báo",
                wizardStep2Title = "2. Hiển thị phụ đề trên ứng dụng khác",
                wizardStep2Desc = "Vẽ hộp phụ đề nổi trong suốt trực tiếp phía trên video YouTube. Bật công tắc Auto Dub Translate (nếu Samsung không tự quay lại, bấm nút Quay lại).",
                wizardStep2Btn = "Cấp quyền Overlay",
                wizardStep3Title = "3. Tự động phát hiện YouTube Play/Pause",
                wizardStep3Desc = "Nhận biết khi bạn mở, phát, tạm dừng hoặc tua video trong app YouTube.",
                wizardStep3Tip = "Mẹo Samsung/Android 14+: Nếu mục Auto Dub Translate bị mờ (Cài đặt bị hạn chế), bấm 'Mở Thông tin ứng dụng' → biểu tượng ⋮ góc trên phải → 'Cho phép cài đặt bị hạn chế'.",
                wizardStep3Btn = "Bật đọc Media (Truy cập thông báo)",
                wizardAppInfoBtn = "Mở Thông tin ứng dụng (nếu bị khóa)",
                wizardFinishBtn = "Hoàn tất & Bắt đầu sử dụng",
                tileActive = "Đang bật",
                tilePaused = "Đã tắt",
                notifPaused = "Auto Dub đang tắt · Nhấn Bật Auto Dub để tiếp tục",
                notifTurnOn = "Bật Auto Dub",
                notifTurnOff = "Tắt Auto Dub",
                notifMuteVoice = "Tắt tiếng",
                notifUnmuteVoice = "Bật tiếng",
                notifHideSub = "Ẩn sub",
                notifShowSub = "Hiện sub",
                overlayHideBtn = "✕ Ẩn",
                dubLangHighlightHint = "👆 Chọn ngôn ngữ bạn muốn nghe thuyết minh",
                addQuickTileBtn = "Thêm nút Auto Dub vào thanh Cài đặt nhanh",
                addQuickTileAlready = "Nút Auto Dub đã có sẵn trên thanh Cài đặt nhanh!",
                addQuickTileAdded = "Đã thêm nút Auto Dub vào thanh Cài đặt nhanh!"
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
                voicePrefLabel = "音声エンジン",
                voiceAuto = "自動",
                voiceGoogleTts = "Google TTS",
                voiceSystemTts = "システム音声",
                voiceGoogleOnline = "Google オンライン",
                speedLabel = "読み上げ速度",
                opacityLabel = "字幕背景の不透明度",
                voiceLabel = "音声吹き替え",
                subOverlayLabel = "字幕オーバーレイ",
                checkUpdate = "アップデート確認",
                supportPaypal = "PayPal で支援 · admin@d3s.one",
                wizardTitle = "初期権限のセットアップ",
                wizardSubtitle = "YouTube の自動検出と字幕オーバーレイを使用するため、次の3つの権限を許可してください。",
                wizardProgress = "必須権限 %d/3 許可済み",
                wizardStep1Title = "1. バックグラウンド通知",
                wizardStep1Desc = "YouTube 視聴中も翻訳・音声サービスを安定して維持します。",
                wizardStep1Btn = "通知を許可",
                wizardStep2Title = "2. 他のアプリの上に重ねて表示",
                wizardStep2Desc = "YouTube 動画の上に透過の字幕オーバーレイを表示します。",
                wizardStep2Btn = "オーバーレイを許可",
                wizardStep3Title = "3. YouTube 再生状態の自動検出",
                wizardStep3Desc = "YouTube アプリの再生・一時停止・シークを自動検出します。",
                wizardStep3Tip = "Android 14+ ヒント: 制限付き設定でグレー表示される場合は「アプリ情報」→ 右上 ⋮ →「制限付き設定を許可」を有効にしてください。",
                wizardStep3Btn = "メディア検出を有効化",
                wizardAppInfoBtn = "アプリ情報を開く",
                wizardFinishBtn = "完了して開始",
                tileActive = "オン",
                tilePaused = "一時停止",
                notifPaused = "Auto Dub はオフです · タップして再開",
                notifTurnOn = "Auto Dub オン",
                notifTurnOff = "Auto Dub オフ",
                notifMuteVoice = "音声オフ",
                notifUnmuteVoice = "音声オン",
                notifHideSub = "字幕オフ",
                notifShowSub = "字幕オン",
                overlayHideBtn = "✕ 非表示",
                dubLangHighlightHint = "👆 吹き替えたい言語を選択してください",
                addQuickTileBtn = "クイック設定パネルに Auto Dub ボタンを追加",
                addQuickTileAlready = "クイック設定にすでに追加されています",
                addQuickTileAdded = "クイック設定に Auto Dub を追加しました！"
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
                voicePrefLabel = "Voice Engine",
                voiceAuto = "Auto",
                voiceGoogleTts = "Google TTS",
                voiceSystemTts = "System TTS",
                voiceGoogleOnline = "Google Online",
                speedLabel = "Speech Speed",
                opacityLabel = "Sub Background",
                voiceLabel = "Dubbed Voice",
                subOverlayLabel = "Floating Subtitles",
                checkUpdate = "Check for Updates",
                supportPaypal = "Support via PayPal · admin@d3s.one",
                wizardTitle = "Required Permission Setup",
                wizardSubtitle = "Grant all 3 permissions below so Auto Dub can auto-detect YouTube and display floating subtitles.",
                wizardProgress = "%d of 3 required permissions granted",
                wizardStep1Title = "1. Background Notifications",
                wizardStep1Desc = "Keeps subtitle syncing and dubbed narration active while watching YouTube.",
                wizardStep1Btn = "Allow Notifications",
                wizardStep2Title = "2. Display Over Other Apps",
                wizardStep2Desc = "Draws the transparent floating subtitle bar directly over the YouTube player. Toggle Auto Dub Translate ON (press Back if Settings stays open).",
                wizardStep2Btn = "Grant Overlay Permission",
                wizardStep3Title = "3. Auto-Detect YouTube Play / Pause",
                wizardStep3Desc = "Detects when you play, pause, or seek videos inside the YouTube app automatically.",
                wizardStep3Tip = "Android 14+ tip: If Auto Dub Translate is grayed out under Restricted Settings, tap 'Open App Info' → top-right ⋮ menu → 'Allow restricted settings'.",
                wizardStep3Btn = "Enable Notification Access",
                wizardAppInfoBtn = "Open App Info (if locked)",
                wizardFinishBtn = "Finish & Start Using Auto Dub",
                tileActive = "Active",
                tilePaused = "Paused",
                notifPaused = "Auto Dub is paused · Tap Resume to continue",
                notifTurnOn = "Resume Auto Dub",
                notifTurnOff = "Pause Auto Dub",
                notifMuteVoice = "Mute Voice",
                notifUnmuteVoice = "Unmute Voice",
                notifHideSub = "Hide Sub",
                notifShowSub = "Show Sub",
                overlayHideBtn = "✕ Hide",
                dubLangHighlightHint = "👆 Pick the language you want to hear",
                addQuickTileBtn = "Add Auto Dub button to Quick Settings",
                addQuickTileAlready = "Auto Dub is already in Quick Settings!",
                addQuickTileAdded = "Added Auto Dub button to Quick Settings!"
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
            voicePref = sp.getString("voicePref", null) ?: "auto",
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
            .putString("voicePref", prefs.voicePref)
            .putFloat("speechRate", prefs.speechRate.coerceIn(0.80f, 1.60f))
            .putFloat("overlayOpacity", prefs.overlayOpacity.coerceIn(0.0f, 1.0f))
            .putFloat("fontSizeSp", prefs.fontSizeSp.coerceIn(12f, 26f))
            .apply()
    }
}
