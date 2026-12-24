// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

package app.concat.editor.export

import android.Manifest
import app.concat.editor.R
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat
import app.concat.editor.MainActivity
import app.concat.editor.concat
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch

/**
 * Keeps the process in the foreground while an export renders, so the
 * screen going off or the user leaving the app does not stop it, and shows
 * its progress in a notification with a Cancel action. The render itself
 * runs in the engine; this only watches [ExportManager.state].
 * `mediaProcessing` on API 35, `dataSync` before it.
 */
class ExportService : Service() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private var watching: Job? = null
    /** The last start asked for, which [end] answers. */
    private var asked = 0

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val exports = concat.exports
        asked = startId
        if (intent?.action == ACTION_CANCEL) {
            exports.cancel()
            return START_NOT_STICKY
        }
        channel()
        val running = exports.state.value as? ExportState.Running
        startInForeground(progress(running?.title ?: getString(R.string.common_export), running?.stage ?: "starting", running?.fraction ?: 0f))
        // Afresh for every start: one whose export has ended already is told so.
        watching?.cancel()
        watching = scope.launch {
            exports.items.collect { items ->
                for (item in items) if (item.phase.ended && told.add(item.job)) notify(finished(item.title, ending(item)), DONE_ID + told.size)
                val state = items.state()
                if (state is ExportState.Running) notify(progress(state.title, state.stage, state.fraction)) else end()
            }
        }
        return START_NOT_STICKY
    }

    override fun onDestroy() {
        scope.cancel()
        super.onDestroy()
    }

    /**
     * Android's own call, not ServiceCompat's: androidx.core masks the type
     * with the types it knew of when it was built, and 1.15 predates
     * mediaProcessing (Android 15), so it passed "none", which Android 14
     * and later refuse with a crash - every export closed the app.
     */
    private fun startInForeground(notification: Notification) {
        when {
            Build.VERSION.SDK_INT >= 35 ->
                startForeground(PROGRESS_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROCESSING)
            Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q ->
                startForeground(PROGRESS_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
            else -> startForeground(PROGRESS_ID, notification)
        }
    }

    private fun ending(item: ExportItem): String = when (val phase = item.phase) {
        is ExportPhase.Done -> phase.note ?: getString(if (item.kind == ExportKind.Video) R.string.phoneExport_savedToMovies else R.string.phoneExport_savedToPictures)
        is ExportPhase.Failed -> if (phase.cancelled) getString(R.string.phoneExport_cancelled) else phase.message
        else -> ""
    }

    private fun end() {
        ServiceCompat.stopForeground(this, ServiceCompat.STOP_FOREGROUND_REMOVE)
        watching?.cancel()
        watching = null
        // By number: an export begun this moment has asked for the service again.
        stopSelf(asked)
    }

    private fun notify(notification: Notification, id: Int = PROGRESS_ID) {
        val allowed = Build.VERSION.SDK_INT < 33 ||
            ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED
        if (allowed) NotificationManagerCompat.from(this).notify(id, notification)
    }

    private fun openApp(): PendingIntent = PendingIntent.getActivity(
        this, 0,
        Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
        PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )

    private fun progress(title: String, stage: String, fraction: Float): Notification {
        val cancel = PendingIntent.getService(
            this, 1,
            Intent(this, ExportService::class.java).setAction(ACTION_CANCEL),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        return NotificationCompat.Builder(this, CHANNEL)
            .setSmallIcon(android.R.drawable.stat_sys_upload)
            .setContentTitle(getString(R.string.phoneSheets_exporting, title))
            .setContentText(getString(R.string.phoneSheets_progress, (fraction * 100).toInt(), getString(stageLabel(stage))))
            .setProgress(1000, (fraction * 1000).toInt(), fraction <= 0f)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setContentIntent(openApp())
            .addAction(android.R.drawable.ic_menu_close_clear_cancel, getString(R.string.common_cancel), cancel)
            .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
            .build()
    }

    private fun finished(title: String, text: String): Notification =
        NotificationCompat.Builder(this, CHANNEL)
            .setSmallIcon(android.R.drawable.stat_sys_upload_done)
            .setContentTitle(title)
            .setContentText(text)
            .setAutoCancel(true)
            .setContentIntent(openApp())
            .build()

    private fun channel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            getSystemService(NotificationManager::class.java).createNotificationChannel(
                NotificationChannel(CHANNEL, getString(R.string.phoneExport_channel), NotificationManager.IMPORTANCE_LOW),
            )
        }
    }

    companion object {
        const val ACTION_CANCEL = "app.concat.editor.export.CANCEL"
        private const val CHANNEL = "exports"
        private const val PROGRESS_ID = 1
        private const val DONE_ID = 2
        /** The jobs whose end has had its notification. */
        private val told = HashSet<String>()
    }
}
