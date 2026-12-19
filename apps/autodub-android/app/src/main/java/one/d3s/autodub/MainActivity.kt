package one.d3s.autodub

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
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
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.ContextCompat
import one.d3s.autodub.ffi.AutoDubCore
import java.util.Locale
import kotlin.math.roundToInt

class MainActivity : ComponentActivity() {

    private val notifPermLauncher = registerForActivityResult(
        ActivityResultContracts.RequestPermission()
    ) {
        SubtitleOverlayService.start(this)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        AutoDubEngine.init(applicationContext)

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS)
            != PackageManager.PERMISSION_GRANTED
        ) {
            notifPermLauncher.launch(Manifest.permission.POST_NOTIFICATIONS)
        } else {
            SubtitleOverlayService.start(this)
        }

        handleIncomingShareIntent(intent)

        setContent {
            val state by AutoDubEngine.state.collectAsState()
            var canDrawOverlays by remember { mutableStateOf(Settings.canDrawOverlays(this)) }
            var mediaListenerEnabled by remember { mutableStateOf(MediaTracker.isListenerEnabled(this)) }
            val lifecycleOwner = LocalLifecycleOwner.current
            DisposableEffect(lifecycleOwner) {
                val obs = LifecycleEventObserver { _, event ->
                    if (event == Lifecycle.Event.ON_RESUME) {
                        canDrawOverlays = Settings.canDrawOverlays(this@MainActivity)
                        mediaListenerEnabled = MediaTracker.isListenerEnabled(this@MainActivity)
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
                    AutoDubScreen(
                        state = state,
                        canDrawOverlays = canDrawOverlays,
                        mediaListenerEnabled = mediaListenerEnabled,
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
                        onOpenDonate = {
                            val url = "https://www.paypal.com/cgi-bin/webscr?cmd=_xclick&business=admin%40d3s.one&item_name=Support+Auto+Dub+Translate&no_shipping=1&currency_code=USD"
                            startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)))
                        },
                        onOpenReleases = {
                            startActivity(
                                Intent(
                                    Intent.ACTION_VIEW,
                                    Uri.parse("https://github.com/vozinpro/autodub/releases/latest")
                                )
                            )
                        }
                    )
                }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handleIncomingShareIntent(intent)
    }

    private fun handleIncomingShareIntent(intent: Intent?) {
        if (intent?.action == Intent.ACTION_SEND && intent.type == "text/plain") {
            val sharedText = intent.getStringExtra(Intent.EXTRA_TEXT) ?: return
            AutoDubEngine.submitSharedYouTubeUrl(sharedText)
            SubtitleOverlayService.start(this)
        }
    }
}

@Composable
private fun AutoDubScreen(
    state: DubUiState,
    canDrawOverlays: Boolean,
    mediaListenerEnabled: Boolean,
    onGrantOverlay: () -> Unit,
    onGrantMediaListener: () -> Unit,
    onOpenYoutube: () -> Unit,
    onOpenDonate: () -> Unit,
    onOpenReleases: () -> Unit
) {
    val s = PrefsStore.strings()
    val scroll = rememberScrollState()
    var langExpanded by remember { mutableStateOf(false) }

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

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text(s.targetLangLabel, color = Color.White, fontSize = 14.sp)
                Column {
                    OutlinedButton(onClick = { langExpanded = true }) {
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
                                    AutoDubEngine.updatePrefs { it.copy(targetLang = lang.code) }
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

        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween
        ) {
            TextButton(onClick = onOpenDonate) {
                Text(s.supportPaypal, fontSize = 12.sp, color = Color(0xFF9CA3AF))
            }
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
