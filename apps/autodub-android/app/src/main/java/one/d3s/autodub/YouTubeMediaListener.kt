package one.d3s.autodub

import android.Manifest
import android.app.AppOpsManager
import android.content.ComponentName
import android.content.Context
import android.content.pm.PackageManager
import android.media.MediaMetadata
import android.media.session.MediaController
import android.media.session.MediaSessionManager
import android.media.session.PlaybackState
import android.os.Build
import android.os.Process
import android.os.SystemClock
import android.provider.Settings
import android.service.notification.NotificationListenerService
import android.service.notification.StatusBarNotification
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

data class ActiveMediaSnapshot(
    val detected: Boolean = false,
    val packageName: String = "",
    val title: String = "",
    val channel: String = "",
    val durationMs: Long = 0L,
    val positionMs: Long = 0L,
    val isPlaying: Boolean = false
)

object MediaTracker {
    private val KNOWN_YOUTUBE_AND_BROWSER_PACKAGES = setOf(
        "com.google.android.youtube",
        "app.revanced.android.youtube",
        "app.rvx.android.youtube",
        "com.vanced.android.youtube",
        "com.android.chrome",
        "com.chrome.beta",
        "com.chrome.dev",
        "com.chrome.canary",
        "com.microsoft.emmx",
        "org.mozilla.firefox",
        "org.mozilla.firefox_beta",
        "org.mozilla.fenix",
        "com.brave.browser",
        "com.coccoc.trinhduyet",
        "com.coccoc.trinhduyet_beta",
        "com.sec.android.app.sbrowser",
        "com.opera.browser",
        "com.opera.gx",
        "com.opera.mini.native",
        "com.vivaldi.browser",
        "com.duckduckgo.mobile.android",
        "com.kiwibrowser.browser",
        "com.yandex.browser",
        "com.ucmobile.intl",
        "mark.via.gp"
    )

    private val EXCLUDED_MEDIA_KEYWORDS = listOf(
        "spotify", "apple.android.music", "soundcloud", "zingmp3", "nhaccuatui",
        "shazam", "deezer", "tidal", "audible", "podcast", "foobar", "poweramp"
    )

    private fun isCandidateMediaPackage(pkg: String, title: String, subtitle: String): Boolean {
        if (pkg.isEmpty() || pkg.contains("one.d3s.autodub")) return false
        if (pkg in KNOWN_YOUTUBE_AND_BROWSER_PACKAGES) return true
        if (EXCLUDED_MEDIA_KEYWORDS.any { pkg.contains(it) }) return false
        if (pkg.contains("youtube") || pkg.contains("browser") || pkg.contains("chrome") || pkg.contains("firefox")) {
            return true
        }
        return title.contains("youtube", ignoreCase = true) || subtitle.contains("youtube", ignoreCase = true)
    }

    private val _media = MutableStateFlow(ActiveMediaSnapshot())
    val media: StateFlow<ActiveMediaSnapshot> = _media.asStateFlow()

    fun isNotificationGranted(context: Context): Boolean {
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) ==
                PackageManager.PERMISSION_GRANTED
        } else {
            true
        }
    }

    fun isOverlayGranted(context: Context): Boolean {
        if (Settings.canDrawOverlays(context)) return true
        return runCatching {
            val ops = context.getSystemService(Context.APP_OPS_SERVICE) as? AppOpsManager
                ?: return false
            val mode = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                ops.unsafeCheckOpNoThrow(
                    AppOpsManager.OPSTR_SYSTEM_ALERT_WINDOW,
                    Process.myUid(),
                    context.packageName
                )
            } else {
                @Suppress("DEPRECATION")
                ops.checkOpNoThrow(
                    AppOpsManager.OPSTR_SYSTEM_ALERT_WINDOW,
                    Process.myUid(),
                    context.packageName
                )
            }
            mode == AppOpsManager.MODE_ALLOWED
        }.getOrDefault(false)
    }

    fun isListenerEnabled(context: Context): Boolean {
        return NotificationManagerCompat.getEnabledListenerPackages(context)
            .contains(context.packageName)
    }

    fun hasAllRequiredPermissions(context: Context): Boolean {
        return isNotificationGranted(context) &&
            isOverlayGranted(context) &&
            isListenerEnabled(context)
    }

    fun poll(context: Context): ActiveMediaSnapshot {
        val snap = runCatching {
            val mgr = context.getSystemService(Context.MEDIA_SESSION_SERVICE) as? MediaSessionManager
                ?: return ActiveMediaSnapshot()
            val comp = ComponentName(context, YouTubeMediaListener::class.java)
            val controllers = mgr.getActiveSessions(comp)
            pickBestYouTubeController(controllers)
        }.getOrDefault(ActiveMediaSnapshot())
        _media.value = snap
        return snap
    }

    private fun pickBestYouTubeController(controllers: List<MediaController>): ActiveMediaSnapshot {
        var bestScore = -1
        var best = ActiveMediaSnapshot()

        for (c in controllers) {
            val pkg = c.packageName.orEmpty().lowercase()
            val meta = c.metadata
            val pb = c.playbackState
            val title = meta?.getString(MediaMetadata.METADATA_KEY_TITLE).orEmpty().trim()
            val channel = (meta?.getString(MediaMetadata.METADATA_KEY_ARTIST)
                ?: meta?.getString(MediaMetadata.METADATA_KEY_AUTHOR)
                ?: meta?.getString(MediaMetadata.METADATA_KEY_DISPLAY_SUBTITLE)).orEmpty().trim()
            if (!isCandidateMediaPackage(pkg, title, channel)) continue

            val dur = meta?.getLong(MediaMetadata.METADATA_KEY_DURATION)?.coerceAtLeast(0L) ?: 0L
            val stateCode = pb?.state ?: PlaybackState.STATE_NONE
            val playing = stateCode == PlaybackState.STATE_PLAYING || stateCode == PlaybackState.STATE_BUFFERING
            val isYtApp = pkg.contains("youtube")

            val basePos = pb?.position?.coerceAtLeast(0L) ?: 0L
            val pos = if (playing && pb != null && pb.lastPositionUpdateTime > 0L) {
                val elapsed = (SystemClock.elapsedRealtime() - pb.lastPositionUpdateTime).coerceIn(0L, 120_000L)
                val speed = pb.playbackSpeed.takeIf { it > 0.2f && it < 4f } ?: 1.0f
                (basePos + (elapsed * speed).toLong()).let { p -> if (dur > 0L) p.coerceAtMost(dur) else p }
            } else {
                basePos
            }

            val score = (if (playing) 100 else 0) +
                (if (isYtApp) 40 else 0) +
                (if (title.isNotEmpty()) 10 else 0) +
                (if (dur > 10_000L) 5 else 0)

            if (score > bestScore) {
                bestScore = score
                best = ActiveMediaSnapshot(
                    detected = true,
                    packageName = pkg,
                    title = title,
                    channel = channel,
                    durationMs = dur,
                    positionMs = pos,
                    isPlaying = stateCode == PlaybackState.STATE_PLAYING
                )
            }
        }
        return best
    }
}

class YouTubeMediaListener : NotificationListenerService() {
    override fun onListenerConnected() {
        super.onListenerConnected()
        MediaTracker.poll(applicationContext)
    }

    override fun onNotificationPosted(sbn: StatusBarNotification?) {
        MediaTracker.poll(applicationContext)
    }

    override fun onNotificationRemoved(sbn: StatusBarNotification?) {
        MediaTracker.poll(applicationContext)
    }
}
