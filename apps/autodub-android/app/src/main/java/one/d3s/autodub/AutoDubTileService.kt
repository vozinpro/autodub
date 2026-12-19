package one.d3s.autodub

import android.app.PendingIntent
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.drawable.Icon
import android.os.Build
import android.service.quicksettings.Tile
import android.service.quicksettings.TileService
import one.d3s.autodub.ffi.AutoDubCore

/**
 * Quick Settings tile in the notification shade (alongside Wi-Fi / Bluetooth / Airplane mode)
 * for one-tap toggling of Auto Dub detection and dubbing.
 */
class AutoDubTileService : TileService() {

    companion object {
        fun requestTileSync(context: Context) {
            runCatching {
                requestListeningState(
                    context.applicationContext,
                    ComponentName(context.applicationContext, AutoDubTileService::class.java)
                )
            }
        }
    }

    override fun onTileAdded() {
        super.onTileAdded()
        AutoDubEngine.init(applicationContext)
        updateTileUi()
    }

    override fun onStartListening() {
        super.onStartListening()
        AutoDubEngine.init(applicationContext)
        updateTileUi()
    }

    override fun onClick() {
        super.onClick()
        AutoDubEngine.init(applicationContext)

        if (!MediaTracker.hasAllRequiredPermissions(applicationContext)) {
            openMainActivityAndCollapse()
            return
        }

        val current = AutoDubEngine.state.value.prefs.autoDetectEnabled
        val next = !current
        AutoDubEngine.updatePrefs { it.copy(autoDetectEnabled = next) }
        AutoDubCore.analyticsTrack(
            "feature_used",
            mapOf("feature_name" to "quick_settings_tile", "enabled" to next)
        )
        if (next) {
            runCatching { SubtitleOverlayService.start(applicationContext) }
        }
        updateTileUi()
    }

    private fun openMainActivityAndCollapse() {
        val intent = Intent(this, MainActivity::class.java).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            val pi = PendingIntent.getActivity(
                this,
                100,
                intent,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
            )
            startActivityAndCollapse(pi)
        } else {
            @Suppress("DEPRECATION")
            startActivityAndCollapse(intent)
        }
    }

    private fun updateTileUi() {
        val tile = qsTile ?: return
        val st = AutoDubEngine.state.value
        val enabled = st.prefs.autoDetectEnabled
        val permsReady = MediaTracker.hasAllRequiredPermissions(applicationContext)
        val strs = PrefsStore.strings()

        tile.icon = Icon.createWithResource(this, R.drawable.ic_stat_dub)
        tile.label = getString(R.string.tile_label)
        tile.state = when {
            !permsReady -> Tile.STATE_INACTIVE
            enabled -> Tile.STATE_ACTIVE
            else -> Tile.STATE_INACTIVE
        }
        val langTag = st.prefs.targetLang.uppercase()
        val detail = if (enabled && permsReady) "${strs.tileActive} · $langTag" else strs.tilePaused
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            tile.subtitle = detail
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            tile.stateDescription = detail
        }
        runCatching { tile.updateTile() }
    }
}
