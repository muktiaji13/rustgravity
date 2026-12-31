package com.mukutist.termuxagy.service

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import androidx.core.app.NotificationCompat
import androidx.core.content.ContextCompat

class KeepAliveService : Service() {

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        ensureChannels(this)
        val runningCount = intent?.getIntExtra(EXTRA_RUNNING_COUNT, 0) ?: 0
        val waitingCount = intent?.getIntExtra(EXTRA_WAITING_COUNT, 0) ?: 0
        val notif = buildOngoingNotification(this, runningCount, waitingCount)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            startForeground(
                NOTIFICATION_ID_ONGOING,
                notif,
                ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC
            )
        } else {
            startForeground(NOTIFICATION_ID_ONGOING, notif)
        }
        return START_NOT_STICKY
    }

    override fun onTimeout(startId: Int, fgsType: Int) {
        synchronized(syncLock) {
            lastSynced = null
        }
        stopSelf(startId)
    }

    override fun onDestroy() {
        synchronized(syncLock) {
            lastSynced = null
        }
        super.onDestroy()
    }

    companion object {
        private const val CHANNEL_STATUS = "rustgravity_status"
        private const val CHANNEL_ALERTS = "rustgravity_alerts"
        private const val NOTIFICATION_ID_ONGOING = 4921
        private const val NOTIFICATION_ID_ALERT = 4922
        const val EXTRA_RUNNING_COUNT = "running_count"
        const val EXTRA_WAITING_COUNT = "waiting_count"
        const val EXTRA_SESSION_ID = "target_session_id"
        private val syncLock = Any()
        private var lastSynced: Triple<Boolean, Int, Int>? = null

        fun syncForeground(context: Context, enabled: Boolean, runningCount: Int, waitingCount: Int) {
            val desired = Triple(enabled, runningCount, waitingCount)
            synchronized(syncLock) {
                if (lastSynced == desired) return
                lastSynced = desired
            }
            if (!enabled || (runningCount == 0 && waitingCount == 0)) {
                context.stopService(Intent(context, KeepAliveService::class.java))
                return
            }
            val intent = Intent(context, KeepAliveService::class.java).apply {
                putExtra(EXTRA_RUNNING_COUNT, runningCount)
                putExtra(EXTRA_WAITING_COUNT, waitingCount)
            }
            runCatching {
                ContextCompat.startForegroundService(context, intent)
            }
        }

        fun notifyBackgroundEvent(
            context: Context,
            sessionId: String,
            title: String,
            body: String,
            isPermissionAlert: Boolean
        ) {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
                ContextCompat.checkSelfPermission(
                    context,
                    android.Manifest.permission.POST_NOTIFICATIONS
                ) != PackageManager.PERMISSION_GRANTED
            ) {
                return
            }
            ensureChannels(context)
            val openIntent = Intent().apply {
                setClassName(context.packageName, "${context.packageName}.MainActivity")
                flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
                putExtra(EXTRA_SESSION_ID, sessionId)
            }
            val pending = PendingIntent.getActivity(
                context,
                sessionId.hashCode(),
                openIntent,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
            )
            val cleanBody = body.replace('\n', ' ').trim().take(140)
            val notif = NotificationCompat.Builder(context, CHANNEL_ALERTS)
                .setSmallIcon(android.R.drawable.stat_notify_chat)
                .setContentTitle(title)
                .setContentText(cleanBody)
                .setContentIntent(pending)
                .setAutoCancel(true)
                .setPriority(
                    if (isPermissionAlert) NotificationCompat.PRIORITY_HIGH
                    else NotificationCompat.PRIORITY_DEFAULT
                )
                .build()
            val mgr = context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
            mgr.notify(sessionId, NOTIFICATION_ID_ALERT, notif)
        }

        private fun ensureChannels(context: Context) {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                val mgr = context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
                mgr.createNotificationChannel(
                    NotificationChannel(
                        CHANNEL_STATUS,
                        "RustGravity Background Sync",
                        NotificationManager.IMPORTANCE_LOW
                    ).apply {
                        setShowBadge(false)
                    }
                )
                mgr.createNotificationChannel(
                    NotificationChannel(
                        CHANNEL_ALERTS,
                        "RustGravity Alerts & Approvals",
                        NotificationManager.IMPORTANCE_HIGH
                    )
                )
            }
        }

        private fun buildOngoingNotification(
            context: Context,
            runningCount: Int,
            waitingCount: Int
        ): Notification {
            val openIntent = Intent().apply {
                setClassName(context.packageName, "${context.packageName}.MainActivity")
                flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
            }
            val pending = PendingIntent.getActivity(
                context,
                0,
                openIntent,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
            )
            val summary = buildString {
                if (runningCount > 0) append("$runningCount active")
                if (waitingCount > 0) {
                    if (isNotEmpty()) append(" · ")
                    append("$waitingCount needs approval")
                }
                if (isEmpty()) append("Connected to Termux")
            }
            return NotificationCompat.Builder(context, CHANNEL_STATUS)
                .setSmallIcon(android.R.drawable.stat_sys_data_bluetooth)
                .setContentTitle("RustGravity Mobile")
                .setContentText(summary)
                .setContentIntent(pending)
                .setOngoing(true)
                .build()
        }
    }
}
