package one.d3s.autodub

import android.Manifest
import android.app.StatusBarManager
import android.content.ClipData
import android.content.ClipboardManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.drawable.Icon
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.lifecycleScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import one.d3s.autodub.ffi.AutoDubCore
import java.net.URLEncoder
import java.util.Locale
import kotlin.math.roundToInt

class MainActivity : ComponentActivity() {

    private var refreshPermsSignal by mutableStateOf(0)

    private val notifPermLauncher = registerForActivityResult(
        ActivityResultContracts.RequestPermission()
    ) {
        refreshPermsSignal++
        if (MediaTracker.hasAllRequiredPermissions(this)) {
            SubtitleOverlayService.start(this)
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        AutoDubEngine.init(applicationContext)

        if (MediaTracker.hasAllRequiredPermissions(this)) {
            SubtitleOverlayService.start(this)
        }

        handleIncomingShareIntent(intent)

        setContent {
            val state by AutoDubEngine.state.collectAsState()
            val signal = refreshPermsSignal
            var notifGranted by remember(signal) {
                mutableStateOf(MediaTracker.isNotificationGranted(this))
            }
            var canDrawOverlays by remember(signal) {
                mutableStateOf(MediaTracker.isOverlayGranted(this))
            }
            var mediaListenerEnabled by remember(signal) {
                mutableStateOf(MediaTracker.isListenerEnabled(this))
            }
            val allGranted = notifGranted && canDrawOverlays && mediaListenerEnabled
            var wizardPassed by remember { mutableStateOf(allGranted) }
            var highlightDubLang by remember { mutableStateOf(false) }
            var notifPromptedOnce by remember { mutableStateOf(false) }
            var waitPermJob by remember { mutableStateOf<Job?>(null) }
            if (!allGranted) {
                wizardPassed = false
            }

            fun completeWizardTransition() {
                if (!wizardPassed) {
                    Toast.makeText(
                        this@MainActivity,
                        PrefsStore.strings().readyNotification,
                        Toast.LENGTH_LONG
                    ).show()
                    wizardPassed = true
                    highlightDubLang = true
                }
            }

            fun syncPermissionsNow() {
                val n = MediaTracker.isNotificationGranted(this@MainActivity)
                val o = MediaTracker.isOverlayGranted(this@MainActivity)
                val m = MediaTracker.isListenerEnabled(this@MainActivity)
                notifGranted = n
                canDrawOverlays = o
                mediaListenerEnabled = m
                if (n && o && m) {
                    SubtitleOverlayService.start(this@MainActivity)
                    completeWizardTransition()
                }
            }

            // Uses lifecycleScope (not Compose frame clock) so polling runs while Settings is foregrounded.
            fun watchSettingsGrant(checkGranted: () -> Boolean) {
                waitPermJob?.cancel()
                waitPermJob = lifecycleScope.launch {
                    repeat(120) {
                        delay(400)
                        if (checkGranted()) {
                            syncPermissionsNow()
                            startActivity(
                                Intent(this@MainActivity, MainActivity::class.java).apply {
                                    addFlags(Intent.FLAG_ACTIVITY_REORDER_TO_FRONT or Intent.FLAG_ACTIVITY_SINGLE_TOP)
                                }
                            )
                            return@launch
                        }
                    }
                }
            }

            val lifecycleOwner = LocalLifecycleOwner.current
            DisposableEffect(lifecycleOwner) {
                val obs = LifecycleEventObserver { _, event ->
                    if (event == Lifecycle.Event.ON_RESUME) {
                        waitPermJob?.cancel()
                        syncPermissionsNow()
                        lifecycleScope.launch {
                            delay(350)
                            syncPermissionsNow()
                            delay(550)
                            syncPermissionsNow()
                        }
                    }
                }
                lifecycleOwner.lifecycle.addObserver(obs)
                onDispose { lifecycleOwner.lifecycle.removeObserver(obs) }
            }

            MaterialTheme(
                colorScheme = darkColorScheme(
                    background = Color(0xFF0C0E12),
                    surface = Color(0xFF151921),
                    primary = Color(0xFF30D158)
                )
            ) {
                Surface(modifier = Modifier.fillMaxSize(), color = Color(0xFF0C0E12)) {
                    if (!wizardPassed || !allGranted) {
                        PermissionWizardScreen(
                            notifGranted = notifGranted,
                            overlayGranted = canDrawOverlays,
                            mediaGranted = mediaListenerEnabled,
                            onRequestNotif = {
                                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
                                    (!notifPromptedOnce || shouldShowRequestPermissionRationale(Manifest.permission.POST_NOTIFICATIONS))
                                ) {
                                    notifPromptedOnce = true
                                    notifPermLauncher.launch(Manifest.permission.POST_NOTIFICATIONS)
                                } else {
                                    startActivity(
                                        Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).apply {
                                            putExtra(Settings.EXTRA_APP_PACKAGE, packageName)
                                        }
                                    )
                                }
                            },
                            onRequestOverlay = {
                                watchSettingsGrant { MediaTracker.isOverlayGranted(this@MainActivity) }
                                startActivity(
                                    Intent(
                                        Settings.ACTION_MANAGE_OVERLAY_PERMISSION,
                                        Uri.parse("package:$packageName")
                                    )
                                )
                            },
                            onRequestMedia = {
                                watchSettingsGrant { MediaTracker.isListenerEnabled(this@MainActivity) }
                                startActivity(Intent(Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS))
                            },
                            onOpenAppInfo = {
                                startActivity(
                                    Intent(
                                        Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                                        Uri.parse("package:$packageName")
                                    )
                                )
                            },
                            onFinish = {
                                if (MediaTracker.hasAllRequiredPermissions(this@MainActivity)) {
                                    SubtitleOverlayService.start(this@MainActivity)
                                    completeWizardTransition()
                                }
                            }
                        )
                    } else {
                        AutoDubScreen(
                            state = state,
                            canDrawOverlays = canDrawOverlays,
                            mediaListenerEnabled = mediaListenerEnabled,
                            highlightDubLang = highlightDubLang,
                            onDismissDubLangHighlight = { highlightDubLang = false },
                            onGrantOverlay = {
                                startActivity(
                                    Intent(
                                        Settings.ACTION_MANAGE_OVERLAY_PERMISSION,
                                        Uri.parse("package:$packageName")
                                    )
                                )
                            },
                            onGrantMediaListener = {
                                startActivity(Intent(Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS))
                            },
                            onOpenYoutube = {
                                val yt = packageManager.getLaunchIntentForPackage("com.google.android.youtube")
                                    ?: Intent(Intent.ACTION_VIEW, Uri.parse("https://m.youtube.com"))
                                startActivity(yt)
                            },
                            onDonateAmount = { amountUsd ->
                                if (BuildConfig.USE_PLAY_BILLING) {
                                    PlayBillingHelper.launchTip(this@MainActivity, amountUsd)
                                } else {
                                    AutoDubCore.analyticsTrack(
                                        "donate_click",
                                        mapOf("platform" to "android_direct", "amount_usd" to amountUsd)
                                    )
                                    val amtQuery = if (amountUsd > 0) "&amount=$amountUsd" else ""
                                    val url = "https://www.paypal.com/cgi-bin/webscr?cmd=_xclick&business=admin%40d3s.one&item_name=Support+Auto+Dub+Translate&no_shipping=1&currency_code=USD$amtQuery"
                                    startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)))
                                }
                            },
                            onOpenDiscussions = {
                                AutoDubCore.analyticsTrack("feature_used", mapOf("feature_name" to "support_discussions"))
                                startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("https://github.com/vozinpro/autodub/discussions")))
                            },
                            onOpenReportBug = {
                                AutoDubCore.analyticsTrack("feature_used", mapOf("feature_name" to "support_issue"))
                                val diag = buildAndroidDiagnostics(state)
                                val title = URLEncoder.encode("[Android] Feedback / Bug Report", "UTF-8")
                                val body = URLEncoder.encode("### Environment\n`$diag`\n\n### Description\n", "UTF-8")
                                startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("https://github.com/vozinpro/autodub/issues/new?title=$title&body=$body")))
                            },
                            onCopyDiagnostics = {
                                val diag = buildAndroidDiagnostics(state)
                                val cm = getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                                cm?.setPrimaryClip(ClipData.newPlainText("AutoDub Diagnostics", diag))
                                Toast.makeText(this@MainActivity, PrefsStore.strings().copiedToast, Toast.LENGTH_SHORT).show()
                            },
                            onOpenEmailSupport = {
                                AutoDubCore.analyticsTrack("feature_used", mapOf("feature_name" to "support_email"))
                                val cm = getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                                cm?.setPrimaryClip(ClipData.newPlainText("Support Email", "admin@d3s.one"))
                                val mail = Intent(Intent.ACTION_SENDTO, Uri.parse("mailto:admin@d3s.one")).apply {
                                    putExtra(Intent.EXTRA_SUBJECT, "Auto Dub Translate Android Support")
                                    putExtra(Intent.EXTRA_TEXT, "\n\n---\n${buildAndroidDiagnostics(state)}")
                                }
                                runCatching { startActivity(mail) }.onFailure {
                                    Toast.makeText(this@MainActivity, "admin@d3s.one", Toast.LENGTH_SHORT).show()
                                }
                            },
                            onOpenReleases = {
                                AutoDubCore.analyticsTrack("feature_used", mapOf("feature_name" to "check_update"))
                                if (BuildConfig.USE_PLAY_BILLING) {
                                    val market = Intent(Intent.ACTION_VIEW, Uri.parse("market://details?id=$packageName"))
                                    runCatching { startActivity(market) }.onFailure {
                                        startActivity(
                                            Intent(
                                                Intent.ACTION_VIEW,
                                                Uri.parse("https://play.google.com/store/apps/details?id=$packageName")
                                            )
                                        )
                                    }
                                } else {
                                    startActivity(
                                        Intent(
                                            Intent.ACTION_VIEW,
                                            Uri.parse("https://github.com/vozinpro/autodub/releases/latest")
                                        )
                                    )
                                }
                            },
                            onAddQuickTile = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                                {
                                    AutoDubCore.analyticsTrack("feature_used", mapOf("feature_name" to "add_quick_tile"))
                                    val s = PrefsStore.strings()
                                    val sbm = getSystemService(StatusBarManager::class.java)
                                    sbm?.requestAddTileService(
                                        ComponentName(this@MainActivity, AutoDubTileService::class.java),
                                        getString(R.string.tile_label),
                                        Icon.createWithResource(this@MainActivity, R.drawable.ic_stat_dub),
                                        mainExecutor
                                    ) { result ->
                                        val msg = when (result) {
                                            StatusBarManager.TILE_ADD_REQUEST_RESULT_TILE_ADDED -> s.addQuickTileAdded
                                            StatusBarManager.TILE_ADD_REQUEST_RESULT_TILE_ALREADY_ADDED -> s.addQuickTileAlready
                                            else -> null
                                        }
                                        if (!msg.isNullOrBlank()) {
                                            Toast.makeText(this@MainActivity, msg, Toast.LENGTH_SHORT).show()
                                        }
                                    }
                                }
                            } else {
                                null
                            }
                        )
                    }
                }
            }
        }
    }

    private fun buildAndroidDiagnostics(state: DubUiState): String {
        val flavor = if (BuildConfig.USE_PLAY_BILLING) "play" else "direct"
        return "Auto Dub Android v${BuildConfig.VERSION_NAME} ($flavor) | ${Build.MANUFACTURER} ${Build.MODEL} (SDK ${Build.VERSION.SDK_INT}) | Target: ${state.prefs.targetLang} | Voice: ${state.prefs.voicePref} | Rate: ${String.format(Locale.US, "%.2fx", state.prefs.speechRate)}"
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handleIncomingShareIntent(intent)
    }

    private fun handleIncomingShareIntent(intent: Intent?) {
        if (intent?.action == Intent.ACTION_SEND && intent.type == "text/plain") {
            val sharedText = intent.getStringExtra(Intent.EXTRA_TEXT) ?: return
            AutoDubEngine.submitSharedYouTubeUrl(sharedText)
            if (MediaTracker.hasAllRequiredPermissions(this)) {
                SubtitleOverlayService.start(this)
            }
        }
    }
}

@Composable
private fun PermissionWizardScreen(
    notifGranted: Boolean,
    overlayGranted: Boolean,
    mediaGranted: Boolean,
    onRequestNotif: () -> Unit,
    onRequestOverlay: () -> Unit,
    onRequestMedia: () -> Unit,
    onOpenAppInfo: () -> Unit,
    onFinish: () -> Unit
) {
    val s = PrefsStore.strings()
    val scroll = rememberScrollState()
    val grantedCount = listOf(notifGranted, overlayGranted, mediaGranted).count { it }
    val allGranted = grantedCount == 3

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(scroll)
            .padding(18.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        Text(
            text = s.wizardTitle,
            fontSize = 22.sp,
            fontWeight = FontWeight.Bold,
            color = Color.White
        )
        Text(
            text = s.wizardSubtitle,
            fontSize = 13.sp,
            color = Color(0xFF9CA3AF)
        )
        Text(
            text = String.format(Locale.US, s.wizardProgress, grantedCount),
            fontSize = 12.sp,
            fontWeight = FontWeight.SemiBold,
            color = if (allGranted) Color(0xFF30D158) else Color(0xFF86EFAC)
        )
        LinearProgressIndicator(
            progress = { grantedCount / 3f },
            modifier = Modifier.fillMaxWidth().height(6.dp),
            color = Color(0xFF30D158),
            trackColor = Color(0xFF1F242D)
        )

        WizardStepCard(
            title = s.wizardStep1Title,
            description = s.wizardStep1Desc,
            granted = notifGranted,
            active = !notifGranted,
            buttonLabel = s.wizardStep1Btn,
            grantedLabel = s.permGranted,
            onAction = onRequestNotif
        )

        WizardStepCard(
            title = s.wizardStep2Title,
            description = s.wizardStep2Desc,
            granted = overlayGranted,
            active = notifGranted && !overlayGranted,
            buttonLabel = s.wizardStep2Btn,
            grantedLabel = s.permGranted,
            onAction = onRequestOverlay
        )

        WizardStepCard(
            title = s.wizardStep3Title,
            description = s.wizardStep3Desc,
            tip = if (!mediaGranted) s.wizardStep3Tip else null,
            granted = mediaGranted,
            active = notifGranted && overlayGranted && !mediaGranted,
            buttonLabel = s.wizardStep3Btn,
            secondaryLabel = if (!mediaGranted) s.wizardAppInfoBtn else null,
            grantedLabel = s.permGranted,
            onAction = onRequestMedia,
            onSecondary = onOpenAppInfo
        )

        Spacer(modifier = Modifier.height(6.dp))

        Button(
            onClick = onFinish,
            enabled = allGranted,
            modifier = Modifier.fillMaxWidth().height(50.dp),
            colors = ButtonDefaults.buttonColors(
                containerColor = Color(0xFF30D158),
                disabledContainerColor = Color(0xFF1F242D)
            )
        ) {
            Text(
                text = s.wizardFinishBtn,
                color = if (allGranted) Color.Black else Color(0xFF6B7280),
                fontWeight = FontWeight.Bold,
                fontSize = 14.sp
            )
        }
    }
}

@Composable
private fun WizardStepCard(
    title: String,
    description: String,
    tip: String? = null,
    granted: Boolean,
    active: Boolean,
    buttonLabel: String,
    secondaryLabel: String? = null,
    grantedLabel: String,
    onAction: () -> Unit,
    onSecondary: (() -> Unit)? = null
) {
    val borderColor = when {
        granted -> Color(0xFF30D158)
        active -> Color(0xFF60A5FA)
        else -> Color(0xFF262B36)
    }
    Card(
        modifier = Modifier.fillMaxWidth(),
        shape = RoundedCornerShape(14.dp),
        colors = CardDefaults.cardColors(containerColor = Color(0xFF151921)),
        border = BorderStroke(if (active || granted) 1.5.dp else 1.dp, borderColor)
    ) {
        Column(
            modifier = Modifier.padding(14.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text(
                    text = title,
                    color = Color.White,
                    fontSize = 15.sp,
                    fontWeight = FontWeight.SemiBold,
                    modifier = Modifier.weight(1f).padding(end = 8.dp)
                )
                if (granted) {
                    Text(
                        text = "✓ $grantedLabel",
                        color = Color(0xFF30D158),
                        fontSize = 12.sp,
                        fontWeight = FontWeight.Bold
                    )
                }
            }
            Text(
                text = description,
                color = Color(0xFFD1D5DB),
                fontSize = 13.sp
            )
            if (!tip.isNullOrBlank()) {
                Text(
                    text = tip,
                    color = Color(0xFFFBBF24),
                    fontSize = 12.sp
                )
            }
            if (!granted) {
                Button(
                    onClick = onAction,
                    modifier = Modifier.fillMaxWidth(),
                    colors = ButtonDefaults.buttonColors(
                        containerColor = if (active) Color(0xFF30D158) else Color(0xFF262B36)
                    )
                ) {
                    Text(
                        text = buttonLabel,
                        color = if (active) Color.Black else Color.White,
                        fontWeight = FontWeight.SemiBold
                    )
                }
                if (!secondaryLabel.isNullOrBlank() && onSecondary != null) {
                    OutlinedButton(
                        onClick = onSecondary,
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Text(text = secondaryLabel, color = Color(0xFFD1D5DB), fontSize = 12.sp)
                    }
                }
            }
        }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun AutoDubScreen(
    state: DubUiState,
    canDrawOverlays: Boolean,
    mediaListenerEnabled: Boolean,
    highlightDubLang: Boolean,
    onDismissDubLangHighlight: () -> Unit,
    onGrantOverlay: () -> Unit,
    onGrantMediaListener: () -> Unit,
    onOpenYoutube: () -> Unit,
    onDonateAmount: (Int) -> Unit,
    onOpenDiscussions: () -> Unit,
    onOpenReportBug: () -> Unit,
    onCopyDiagnostics: () -> Unit,
    onOpenEmailSupport: () -> Unit,
    onOpenReleases: () -> Unit,
    onAddQuickTile: (() -> Unit)? = null
) {
    val s = PrefsStore.strings()
    val scroll = rememberScrollState()
    var langExpanded by remember { mutableStateOf(false) }
    var voiceExpanded by remember { mutableStateOf(false) }
    val voiceOptions = listOf(
        "auto" to s.voiceAuto,
        "google_tts" to s.voiceGoogleTts,
        "system_tts" to s.voiceSystemTts,
        "google_online" to s.voiceGoogleOnline
    )

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(scroll)
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically
        ) {
            Column {
                Text(
                    text = "Auto Dub Translate",
                    fontSize = 20.sp,
                    fontWeight = FontWeight.Bold,
                    color = Color.White
                )
                Text(
                    text = "Core v${AutoDubCore.version()} · Android",
                    fontSize = 12.sp,
                    color = Color(0xFF9CA3AF)
                )
            }
            Switch(
                checked = state.prefs.autoDetectEnabled,
                onCheckedChange = { enabled ->
                    AutoDubEngine.updatePrefs { it.copy(autoDetectEnabled = enabled) }
                }
            )
        }

        // Now status card
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .background(Color(0xFF151921), RoundedCornerShape(14.dp))
                .padding(14.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp)
        ) {
            Text(
                text = state.activeTitle.ifBlank { s.waitingTitle },
                fontSize = 15.sp,
                fontWeight = FontWeight.SemiBold,
                color = Color.White
            )
            Text(
                text = state.statusPhase.ifBlank { s.waitingHint },
                fontSize = 13.sp,
                color = Color(0xFF86EFAC)
            )
            Spacer(modifier = Modifier.height(4.dp))
            Button(
                onClick = onOpenYoutube,
                modifier = Modifier.fillMaxWidth(),
                colors = ButtonDefaults.buttonColors(containerColor = Color(0xFF30D158))
            ) {
                Text(s.openYoutube, color = Color.Black, fontWeight = FontWeight.Bold)
            }
            if (onAddQuickTile != null) {
                OutlinedButton(
                    onClick = onAddQuickTile,
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text(s.addQuickTileBtn, color = Color(0xFFD1D5DB), fontSize = 12.sp)
                }
            }
        }

        // Required Android runtime permissions
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .background(Color(0xFF151921), RoundedCornerShape(14.dp))
                .padding(14.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp)
        ) {
            PermissionRow(
                label = s.permOverlayTitle,
                granted = canDrawOverlays,
                actionLabel = s.permOverlayAction,
                grantedLabel = s.permGranted,
                onAction = onGrantOverlay
            )
            PermissionRow(
                label = s.permMediaTitle,
                granted = mediaListenerEnabled,
                actionLabel = s.permMediaAction,
                grantedLabel = s.permGranted,
                onAction = onGrantMediaListener
            )
        }

        // Settings card
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .background(Color(0xFF151921), RoundedCornerShape(14.dp))
                .padding(14.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp)
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text(s.voiceLabel, color = Color.White, fontSize = 14.sp)
                Switch(
                    checked = state.prefs.voiceEnabled,
                    onCheckedChange = { v ->
                        AutoDubEngine.updatePrefs { it.copy(voiceEnabled = v) }
                    }
                )
            }

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text(s.subOverlayLabel, color = Color.White, fontSize = 14.sp)
                Switch(
                    checked = state.prefs.showOverlay,
                    onCheckedChange = { v ->
                        AutoDubEngine.updatePrefs { it.copy(showOverlay = v) }
                    }
                )
            }

            val langBringIntoView = remember { BringIntoViewRequester() }
            val pulseAlpha = if (highlightDubLang) {
                val transition = rememberInfiniteTransition(label = "dubLangPulse")
                transition.animateFloat(
                    initialValue = 0.25f,
                    targetValue = 1.0f,
                    animationSpec = infiniteRepeatable(
                        animation = tween(durationMillis = 600),
                        repeatMode = RepeatMode.Reverse
                    ),
                    label = "dubLangPulseAlpha"
                ).value
            } else {
                0f
            }

            LaunchedEffect(highlightDubLang) {
                if (highlightDubLang) {
                    delay(250)
                    runCatching { langBringIntoView.bringIntoView() }
                    delay(15_000)
                    onDismissDubLangHighlight()
                }
            }

            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .bringIntoViewRequester(langBringIntoView)
                    .then(
                        if (highlightDubLang) {
                            Modifier
                                .background(
                                    Color(0xFF30D158).copy(alpha = pulseAlpha * 0.16f),
                                    RoundedCornerShape(10.dp)
                                )
                                .border(
                                    1.5.dp,
                                    Color(0xFF30D158).copy(alpha = pulseAlpha),
                                    RoundedCornerShape(10.dp)
                                )
                                .padding(horizontal = 10.dp, vertical = 8.dp)
                        } else {
                            Modifier
                        }
                    ),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Column(modifier = Modifier.weight(1f).padding(end = 8.dp)) {
                    Text(
                        s.targetLangLabel,
                        color = if (highlightDubLang) Color(0xFF86EFAC) else Color.White,
                        fontSize = 14.sp,
                        fontWeight = if (highlightDubLang) FontWeight.Bold else FontWeight.Normal
                    )
                    if (highlightDubLang) {
                        Text(
                            s.dubLangHighlightHint,
                            color = Color(0xFF86EFAC),
                            fontSize = 11.sp
                        )
                    }
                }
                Column {
                    OutlinedButton(
                        onClick = {
                            onDismissDubLangHighlight()
                            langExpanded = true
                        },
                        border = if (highlightDubLang) {
                            BorderStroke(1.5.dp, Color(0xFF30D158).copy(alpha = pulseAlpha))
                        } else {
                            BorderStroke(1.dp, Color(0xFF4B5563))
                        }
                    ) {
                        val label = state.languages.firstOrNull { it.code == state.prefs.targetLang }?.nativeName
                            ?: state.prefs.targetLang
                        Text(label, color = Color.White)
                    }
                    DropdownMenu(
                        expanded = langExpanded,
                        onDismissRequest = { langExpanded = false }
                    ) {
                        state.languages.forEach { lang ->
                            DropdownMenuItem(
                                text = { Text("${lang.nativeName} (${lang.code})") },
                                onClick = {
                                    langExpanded = false
                                    onDismissDubLangHighlight()
                                    AutoDubEngine.updatePrefs { it.copy(targetLang = lang.code) }
                                }
                            )
                        }
                    }
                }
            }

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text(s.voicePrefLabel, color = Color.White, fontSize = 14.sp)
                Column {
                    OutlinedButton(onClick = { voiceExpanded = true }) {
                        val vLabel = voiceOptions.firstOrNull { it.first == state.prefs.voicePref }?.second
                            ?: s.voiceAuto
                        Text(vLabel, color = Color.White)
                    }
                    DropdownMenu(
                        expanded = voiceExpanded,
                        onDismissRequest = { voiceExpanded = false }
                    ) {
                        voiceOptions.forEach { (code, label) ->
                            DropdownMenuItem(
                                text = { Text(label) },
                                onClick = {
                                    voiceExpanded = false
                                    AutoDubEngine.updatePrefs { it.copy(voicePref = code) }
                                }
                            )
                        }
                    }
                }
            }

            Text(
                text = "${s.speedLabel}: ${String.format(Locale.US, "%.2fx", state.prefs.speechRate)}",
                color = Color(0xFFD1D5DB),
                fontSize = 13.sp
            )
            Slider(
                value = state.prefs.speechRate,
                onValueChange = { r ->
                    AutoDubEngine.updatePrefs { it.copy(speechRate = r) }
                },
                valueRange = 0.80f..1.60f
            )

            Text(
                text = "${s.opacityLabel}: ${(state.prefs.overlayOpacity * 100).roundToInt()}%",
                color = Color(0xFFD1D5DB),
                fontSize = 13.sp
            )
            Slider(
                value = state.prefs.overlayOpacity,
                onValueChange = { o ->
                    AutoDubEngine.updatePrefs { it.copy(overlayOpacity = o) }
                },
                valueRange = 0f..1f
            )
        }

        // Coffee / Donation Card (Play Billing on Play Store build; PayPal on direct APK)
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .background(Color(0xFF151921), RoundedCornerShape(14.dp))
                .padding(14.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            Text(s.coffeeCardTitle, color = Color(0xFFFBBF24), fontSize = 14.sp, fontWeight = FontWeight.SemiBold)
            Text(
                text = if (BuildConfig.USE_PLAY_BILLING) s.coffeeCardDescPlay else s.coffeeCardDescDirect,
                color = Color(0xFF9CA3AF),
                fontSize = 12.sp
            )
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                listOf(2, 5, 10).forEach { amt ->
                    OutlinedButton(
                        onClick = { onDonateAmount(amt) },
                        modifier = Modifier.weight(1f),
                        contentPadding = PaddingValues(horizontal = 6.dp, vertical = 6.dp),
                        border = BorderStroke(1.dp, Color(0xFFF59E0B).copy(alpha = 0.55f))
                    ) {
                        Text("$$amt", color = Color(0xFFFCD34D), fontWeight = FontWeight.Bold, fontSize = 13.sp)
                    }
                }
                if (!BuildConfig.USE_PLAY_BILLING) {
                    OutlinedButton(
                        onClick = { onDonateAmount(0) },
                        modifier = Modifier.weight(1.2f),
                        contentPadding = PaddingValues(horizontal = 6.dp, vertical = 6.dp),
                        border = BorderStroke(1.dp, Color(0xFFF59E0B).copy(alpha = 0.55f))
                    ) {
                        Text("PayPal", color = Color(0xFFFCD34D), fontWeight = FontWeight.SemiBold, fontSize = 12.sp)
                    }
                }
            }
        }

        // Community & Support Card
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .background(Color(0xFF151921), RoundedCornerShape(14.dp))
                .padding(14.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            Text(s.supportCardTitle, color = Color.White, fontSize = 14.sp, fontWeight = FontWeight.SemiBold)
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                OutlinedButton(
                    onClick = onOpenDiscussions,
                    modifier = Modifier.weight(1f),
                    contentPadding = PaddingValues(horizontal = 6.dp, vertical = 6.dp)
                ) {
                    Text(s.btnDiscussions, color = Color.White, fontSize = 12.sp)
                }
                OutlinedButton(
                    onClick = onOpenReportBug,
                    modifier = Modifier.weight(1f),
                    contentPadding = PaddingValues(horizontal = 6.dp, vertical = 6.dp)
                ) {
                    Text(s.btnReportBug, color = Color.White, fontSize = 12.sp)
                }
            }
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                OutlinedButton(
                    onClick = onCopyDiagnostics,
                    modifier = Modifier.weight(1f),
                    contentPadding = PaddingValues(horizontal = 6.dp, vertical = 6.dp)
                ) {
                    Text(s.btnCopyInfo, color = Color(0xFFD1D5DB), fontSize = 12.sp)
                }
                OutlinedButton(
                    onClick = onOpenEmailSupport,
                    modifier = Modifier.weight(1f),
                    contentPadding = PaddingValues(horizontal = 6.dp, vertical = 6.dp)
                ) {
                    Text(s.btnEmailSupport, color = Color(0xFFD1D5DB), fontSize = 12.sp)
                }
            }
        }

        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically
        ) {
            Text("admin@d3s.one", fontSize = 12.sp, color = Color(0xFF6B7280))
            TextButton(onClick = onOpenReleases) {
                Text(s.checkUpdate, fontSize = 12.sp, color = Color(0xFF30D158))
            }
        }
    }
}

@Composable
private fun PermissionRow(
    label: String,
    granted: Boolean,
    actionLabel: String,
    grantedLabel: String,
    onAction: () -> Unit
) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically
    ) {
        Text(
            text = label,
            color = Color.White,
            fontSize = 13.sp,
            modifier = Modifier.weight(1f).padding(end = 8.dp)
        )
        if (granted) {
            Text("✓ $grantedLabel", color = Color(0xFF30D158), fontSize = 12.sp, fontWeight = FontWeight.Bold)
        } else {
            OutlinedButton(onClick = onAction) {
                Text(actionLabel, fontSize = 12.sp, color = Color.White)
            }
        }
    }
}
