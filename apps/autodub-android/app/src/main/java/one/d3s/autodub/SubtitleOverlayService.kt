package one.d3s.autodub

import android.annotation.SuppressLint
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.Color
import android.graphics.PixelFormat
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.os.Build
import android.os.IBinder
import android.provider.Settings
import android.util.TypedValue
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.WindowManager
import android.widget.AdapterView
import android.widget.ArrayAdapter
import android.widget.LinearLayout
import android.widget.Spinner
import android.widget.TextView
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.launch
import one.d3s.autodub.ffi.AutoDubCore
import one.d3s.autodub.ffi.SupportedLanguage
import kotlin.math.roundToInt

class SubtitleOverlayService : Service() {

    companion object {
        private const val CHANNEL_ID = "autodub_playback"
        private const val NOTIF_ID = 1001
        private const val ACTION_TOGGLE_AUTO_DUB = "one.d3s.autodub.action.TOGGLE_AUTO_DUB"
        private const val ACTION_TOGGLE_VOICE = "one.d3s.autodub.action.TOGGLE_VOICE"
        private const val ACTION_TOGGLE_OVERLAY = "one.d3s.autodub.action.TOGGLE_OVERLAY"

        fun start(context: Context) {
            val i = Intent(context, SubtitleOverlayService::class.java)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                context.startForegroundService(i)
            } else {
                context.startService(i)
            }
        }
    }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private var wm: WindowManager? = null
    private var overlayRoot: LinearLayout? = null
    private var layoutParams: WindowManager.LayoutParams? = null
    private var cardBg: GradientDrawable? = null

    private var dragHintView: TextView? = null
    private var btnVoice: TextView? = null
    private var voiceSpinner: Spinner? = null
    private var langSpinner: Spinner? = null
    private var statusPill: TextView? = null
    private var subTrView: TextView? = null
    private var subSrcView: TextView? = null

    private var spinnerLangCodes: List<String> = emptyList()
    private val voiceCodes = listOf("auto", "google_tts", "system_tts", "google_online")
    private var suppressingSpinnerCallback = false
    private var lastNotifSig: String? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        AutoDubEngine.init(applicationContext)
        wm = getSystemService(Context.WINDOW_SERVICE) as WindowManager
        createChannel()
        val initialState = AutoDubEngine.state.value
        ServiceCompat.startForeground(
            this,
            NOTIF_ID,
            buildNotification(initialState),
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK
            } else {
                0
            }
        )

        scope.launch {
            AutoDubEngine.state.collectLatest { st ->
                updateOverlayFromState(st)
            }
        }
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_TOGGLE_AUTO_DUB -> {
                AutoDubEngine.updatePrefs { it.copy(autoDetectEnabled = !it.autoDetectEnabled) }
                AutoDubCore.analyticsTrack("feature_used", mapOf("feature_name" to "notif_toggle_autodub"))
            }
            ACTION_TOGGLE_VOICE -> {
                AutoDubEngine.updatePrefs { it.copy(voiceEnabled = !it.voiceEnabled) }
                AutoDubCore.analyticsTrack("feature_used", mapOf("feature_name" to "notif_toggle_voice"))
            }
            ACTION_TOGGLE_OVERLAY -> {
                AutoDubEngine.updatePrefs { it.copy(showOverlay = !it.showOverlay) }
                AutoDubCore.analyticsTrack("feature_used", mapOf("feature_name" to "notif_toggle_sub"))
            }
        }
        return START_STICKY
    }

    override fun onDestroy() {
        removeOverlayView()
        scope.cancel()
        super.onDestroy()
    }

    private fun createChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val mgr = getSystemService(NotificationManager::class.java)
            val ch = NotificationChannel(
                CHANNEL_ID,
                getString(R.string.app_name),
                NotificationManager.IMPORTANCE_LOW
            )
            mgr.createNotificationChannel(ch)
        }
    }

    private fun actionPendingIntent(action: String, requestCode: Int): PendingIntent {
        val intent = Intent(this, SubtitleOverlayService::class.java).setAction(action)
        return PendingIntent.getService(
            this,
            requestCode,
            intent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )
    }

    private fun buildNotification(st: DubUiState): Notification {
        val strs = PrefsStore.strings()
        val prefs = st.prefs
        val openIntent = PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )
        val stateLabel = if (prefs.autoDetectEnabled) strs.tileActive else strs.tilePaused
        val title = "${getString(R.string.tile_label)} · $stateLabel (${prefs.targetLang.uppercase()})"
        val content = if (!prefs.autoDetectEnabled) {
            strs.notifPaused
        } else {
            st.statusPhase.ifBlank { strs.readyNotification }
        }
        val toggleAutoLabel = if (prefs.autoDetectEnabled) strs.notifTurnOff else strs.notifTurnOn
        val toggleVoiceLabel = if (prefs.voiceEnabled) strs.notifMuteVoice else strs.notifUnmuteVoice
        val toggleSubLabel = if (prefs.showOverlay) strs.notifHideSub else strs.notifShowSub

        return NotificationCompat.Builder(this, CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_stat_dub)
            .setContentTitle(title)
            .setContentText(content)
            .setOngoing(true)
            .setSilent(true)
            .setContentIntent(openIntent)
            .addAction(0, toggleAutoLabel, actionPendingIntent(ACTION_TOGGLE_AUTO_DUB, 1))
            .addAction(0, toggleVoiceLabel, actionPendingIntent(ACTION_TOGGLE_VOICE, 2))
            .addAction(0, toggleSubLabel, actionPendingIntent(ACTION_TOGGLE_OVERLAY, 3))
            .build()
    }

    private fun dp(v: Int): Int {
        return TypedValue.applyDimension(
            TypedValue.COMPLEX_UNIT_DIP,
            v.toFloat(),
            resources.displayMetrics
        ).roundToInt()
    }

    @SuppressLint("ClickableViewAccessibility")
    private fun ensureOverlayView(langs: List<SupportedLanguage>) {
        if (overlayRoot != null) return
        if (!Settings.canDrawOverlays(this)) return

        val dm = resources.displayMetrics
        val cardWidth = (dm.widthPixels - dp(24)).coerceAtMost(dp(560))

        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(12), dp(8), dp(12), dp(10))
        }
        val bg = GradientDrawable().apply {
            cornerRadius = dp(12).toFloat()
            setColor(Color.argb((0.80f * 255).roundToInt(), 12, 13, 16))
            setStroke(1, Color.argb(38, 255, 255, 255))
        }
        root.background = bg
        cardBg = bg

        // Row 1: drag handle + opacity +/- + font +/- + hide
        val headerRow1 = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        // Row 2: voice toggle + voice engine spinner + target language spinner
        val headerRow2 = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(0, dp(4), 0, 0)
        }

        val hint = TextView(this).apply {
            text = "⋮⋮ 80%"
            setTextColor(Color.parseColor("#9CA3AF"))
            textSize = 11f
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
        }
        dragHintView = hint

        fun makeMiniButton(label: String, bgColor: Int = Color.argb(44, 255, 255, 255), onClick: () -> Unit): TextView {
            return TextView(this).apply {
                text = label
                textSize = 11f
                typeface = Typeface.DEFAULT_BOLD
                gravity = Gravity.CENTER
                setTextColor(Color.parseColor("#F1F5F9"))
                background = GradientDrawable().apply {
                    cornerRadius = dp(6).toFloat()
                    setColor(bgColor)
                }
                isClickable = true
                isFocusable = true
                setPadding(dp(8), dp(4), dp(8), dp(4))
                layoutParams = LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.WRAP_CONTENT,
                    dp(26)
                ).apply { marginStart = dp(4) }
                setOnClickListener { onClick() }
            }
        }

        val voiceBtn = makeMiniButton("🔊") {
            AutoDubEngine.updatePrefs { it.copy(voiceEnabled = !it.voiceEnabled) }
        }
        btnVoice = voiceBtn

        val strs = PrefsStore.strings()
        val vSpinner = Spinner(this).apply {
            layoutParams = LinearLayout.LayoutParams(
                0,
                dp(28),
                1f
            ).apply { marginStart = dp(6) }
        }
        val vLabels = listOf(strs.voiceAuto, strs.voiceGoogleTts, strs.voiceSystemTts, strs.voiceGoogleOnline)
        val vAdapter = ArrayAdapter(
            this,
            android.R.layout.simple_spinner_item,
            vLabels
        ).apply {
            setDropDownViewResource(android.R.layout.simple_spinner_dropdown_item)
        }
        vSpinner.adapter = vAdapter
        vSpinner.onItemSelectedListener = object : AdapterView.OnItemSelectedListener {
            override fun onItemSelected(parent: AdapterView<*>?, view: View?, pos: Int, id: Long) {
                (view as? TextView)?.apply {
                    setTextColor(Color.parseColor("#E2E8F0"))
                    textSize = 11f
                }
                if (suppressingSpinnerCallback) return
                val code = voiceCodes.getOrNull(pos) ?: return
                AutoDubEngine.updatePrefs { it.copy(voicePref = code) }
            }

            override fun onNothingSelected(parent: AdapterView<*>?) {}
        }
        voiceSpinner = vSpinner

        val spinner = Spinner(this).apply {
            layoutParams = LinearLayout.LayoutParams(
                0,
                dp(28),
                1f
            ).apply { marginStart = dp(6) }
        }
        val items = langs.ifEmpty {
            listOf(
                SupportedLanguage("vi", "Tiếng Việt", "Tiếng Việt"),
                SupportedLanguage("en", "English", "English"),
                SupportedLanguage("ja", "日本語", "日本語"),
                SupportedLanguage("ko", "한국어", "한국어"),
                SupportedLanguage("zh-CN", "中文 (简体)", "中文 (简体)")
            )
        }
        spinnerLangCodes = items.map { it.code }
        val adapter = ArrayAdapter(
            this,
            android.R.layout.simple_spinner_item,
            items.map { it.nativeName.ifBlank { it.code } }
        ).apply {
            setDropDownViewResource(android.R.layout.simple_spinner_dropdown_item)
        }
        spinner.adapter = adapter
        spinner.onItemSelectedListener = object : AdapterView.OnItemSelectedListener {
            override fun onItemSelected(parent: AdapterView<*>?, view: View?, pos: Int, id: Long) {
                (view as? TextView)?.apply {
                    setTextColor(Color.parseColor("#E2E8F0"))
                    textSize = 11f
                }
                if (suppressingSpinnerCallback) return
                val code = spinnerLangCodes.getOrNull(pos) ?: return
                AutoDubEngine.updatePrefs { it.copy(targetLang = code) }
            }

            override fun onNothingSelected(parent: AdapterView<*>?) {}
        }
        langSpinner = spinner

        val btnOpDown = makeMiniButton("◐-") {
            AutoDubEngine.updatePrefs {
                it.copy(overlayOpacity = (it.overlayOpacity - 0.10f).coerceIn(0f, 1f))
            }
        }
        val btnOpUp = makeMiniButton("◐+") {
            AutoDubEngine.updatePrefs {
                it.copy(overlayOpacity = (it.overlayOpacity + 0.10f).coerceIn(0f, 1f))
            }
        }
        val btnFontDown = makeMiniButton("A-") {
            AutoDubEngine.updatePrefs {
                it.copy(fontSizeSp = (it.fontSizeSp - 2f).coerceIn(12f, 26f))
            }
        }
        val btnFontUp = makeMiniButton("A+") {
            AutoDubEngine.updatePrefs {
                it.copy(fontSizeSp = (it.fontSizeSp + 2f).coerceIn(12f, 26f))
            }
        }
        val btnHide = makeMiniButton(strs.overlayHideBtn, Color.argb(72, 239, 68, 68)) {
            AutoDubEngine.updatePrefs { it.copy(showOverlay = false) }
            AutoDubCore.analyticsTrack("feature_used", mapOf("feature_name" to "overlay_hide_btn"))
        }

        headerRow1.addView(hint)
        headerRow1.addView(btnOpDown)
        headerRow1.addView(btnOpUp)
        headerRow1.addView(btnFontDown)
        headerRow1.addView(btnFontUp)
        headerRow1.addView(btnHide)

        headerRow2.addView(voiceBtn)
        headerRow2.addView(vSpinner)
        headerRow2.addView(spinner)

        root.addView(headerRow1)
        root.addView(headerRow2)

        val pill = TextView(this).apply {
            textSize = 11f
            setTextColor(Color.parseColor("#86EFAC"))
            gravity = Gravity.CENTER
            visibility = View.GONE
            setPadding(0, dp(4), 0, 0)
        }
        statusPill = pill
        root.addView(pill)

        val subTr = TextView(this).apply {
            setTextColor(Color.WHITE)
            setTypeface(null, Typeface.BOLD)
            textSize = 16f
            gravity = Gravity.CENTER
            setPadding(0, dp(4), 0, 0)
        }
        subTrView = subTr
        root.addView(subTr)

        val subSrc = TextView(this).apply {
            setTextColor(Color.parseColor("#D4D4D8"))
            textSize = 13f
            gravity = Gravity.CENTER
            setPadding(0, dp(2), 0, 0)
        }
        subSrcView = subSrc
        root.addView(subSrc)

        val type = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY
        } else {
            @Suppress("DEPRECATION")
            WindowManager.LayoutParams.TYPE_PHONE
        }

        val params = WindowManager.LayoutParams(
            cardWidth,
            WindowManager.LayoutParams.WRAP_CONTENT,
            type,
            WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE or WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN,
            PixelFormat.TRANSLUCENT
        ).apply {
            gravity = Gravity.TOP or Gravity.CENTER_HORIZONTAL
            x = 0
            y = (dm.heightPixels * 0.70f).roundToInt()
        }

        var startX = 0
        var startY = 0
        var touchX = 0f
        var touchY = 0f
        root.setOnTouchListener { _, ev ->
            when (ev.actionMasked) {
                MotionEvent.ACTION_DOWN -> {
                    startX = params.x
                    startY = params.y
                    touchX = ev.rawX
                    touchY = ev.rawY
                    true
                }
                MotionEvent.ACTION_MOVE -> {
                    params.x = startX + (ev.rawX - touchX).roundToInt()
                    params.y = startY + (ev.rawY - touchY).roundToInt()
                    runCatching { wm?.updateViewLayout(root, params) }
                    true
                }
                else -> false
            }
        }

        runCatching {
            wm?.addView(root, params)
            overlayRoot = root
            layoutParams = params
        }
    }

    private fun removeOverlayView() {
        val v = overlayRoot ?: return
        runCatching { wm?.removeView(v) }
        overlayRoot = null
        layoutParams = null
    }

    private fun updateOverlayFromState(st: DubUiState) {
        val prefs = st.prefs
        val notifSig = "${st.statusPhase}|${prefs.autoDetectEnabled}|${prefs.voiceEnabled}|${prefs.showOverlay}|${prefs.targetLang}"
        if (lastNotifSig != notifSig) {
            lastNotifSig = notifSig
            val mgr = getSystemService(NotificationManager::class.java)
            mgr.notify(NOTIF_ID, buildNotification(st))
        }

        if (!st.showOverlayNow || !MediaTracker.hasAllRequiredPermissions(this)) {
            overlayRoot?.visibility = View.GONE
            return
        }

        ensureOverlayView(st.languages)
        val root = overlayRoot ?: return
        root.visibility = View.VISIBLE

        val alpha = (st.prefs.overlayOpacity * 255f).roundToInt().coerceIn(0, 255)
        cardBg?.setColor(Color.argb(alpha, 12, 13, 16))
        cardBg?.setStroke(1, Color.argb((st.prefs.overlayOpacity * 46f).roundToInt(), 255, 255, 255))

        dragHintView?.text = "⋮⋮ ${(st.prefs.overlayOpacity * 100).roundToInt()}%"
        btnVoice?.text = if (st.prefs.voiceEnabled) "🔊" else "🔇"

        val vIdx = voiceCodes.indexOf(st.prefs.voicePref)
        if (vIdx >= 0 && voiceSpinner?.selectedItemPosition != vIdx) {
            suppressingSpinnerCallback = true
            voiceSpinner?.setSelection(vIdx, false)
            suppressingSpinnerCallback = false
        }

        val idx = spinnerLangCodes.indexOf(st.prefs.targetLang)
        if (idx >= 0 && langSpinner?.selectedItemPosition != idx) {
            suppressingSpinnerCallback = true
            langSpinner?.setSelection(idx, false)
            suppressingSpinnerCallback = false
        }

        subTrView?.textSize = st.prefs.fontSizeSp
        subSrcView?.textSize = (st.prefs.fontSizeSp * 0.78f).coerceAtLeast(11f)

        val strs = PrefsStore.strings()
        val seg = st.currentSegment
        when {
            seg != null && !seg.textTranslated.isNullOrBlank() -> {
                statusPill?.visibility = View.GONE
                subTrView?.text = seg.textTranslated
                subSrcView?.text = seg.textSrc
                subSrcView?.visibility = View.VISIBLE
            }
            st.overlayStage == OverlayStage.LOADING_SUB -> {
                statusPill?.text = strs.loadingSub
                statusPill?.visibility = View.VISIBLE
                subTrView?.text = st.activeTitle
                subSrcView?.visibility = View.GONE
            }
            st.overlayStage == OverlayStage.PREPARING_VOICE -> {
                statusPill?.text = strs.preparingVoice
                statusPill?.visibility = View.VISIBLE
                subTrView?.text = strs.subWaiting
                subSrcView?.text = st.activeTitle
                subSrcView?.visibility = View.VISIBLE
            }
            st.overlayStage == OverlayStage.TRANSLATING_SUB && seg != null -> {
                statusPill?.text = strs.translatingSub
                statusPill?.visibility = View.VISIBLE
                subTrView?.text = seg.textSrc
                subSrcView?.visibility = View.GONE
            }
            else -> {
                statusPill?.visibility = View.GONE
                subTrView?.text = strs.subWaiting
                subSrcView?.text = st.activeTitle
                subSrcView?.visibility = View.VISIBLE
            }
        }
    }
}
