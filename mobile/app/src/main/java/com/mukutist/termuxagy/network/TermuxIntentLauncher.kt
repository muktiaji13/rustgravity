package com.mukutist.termuxagy.network

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import androidx.core.content.ContextCompat

sealed interface WakeResult {
    data object Launched : WakeResult
    data object MissingPermission : WakeResult
    data object TermuxNotInstalled : WakeResult
    data class Blocked(val reason: String) : WakeResult
}

object TermuxIntentLauncher {
    const val TERMUX_PACKAGE = "com.termux"
    const val PERMISSION_RUN_COMMAND = "com.termux.permission.RUN_COMMAND"
    private const val ACTION_RUN_COMMAND = "com.termux.RUN_COMMAND"
    private const val SERVICE_RUN_COMMAND = "com.termux.app.RunCommandService"
    private const val EXTRA_COMMAND_PATH = "com.termux.RUN_COMMAND_PATH"
    private const val EXTRA_ARGUMENTS = "com.termux.RUN_COMMAND_ARGUMENTS"
    private const val EXTRA_WORKDIR = "com.termux.RUN_COMMAND_WORKDIR"
    private const val EXTRA_BACKGROUND = "com.termux.RUN_COMMAND_BACKGROUND"
    private const val TERMUX_HOME = "/data/data/com.termux/files/home"
    private const val TERMUX_SH = "/data/data/com.termux/files/usr/bin/sh"

    fun isTermuxInstalled(context: Context): Boolean {
        return runCatching {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                context.packageManager.getPackageInfo(
                    TERMUX_PACKAGE,
                    PackageManager.PackageInfoFlags.of(0)
                )
            } else {
                @Suppress("DEPRECATION")
                context.packageManager.getPackageInfo(TERMUX_PACKAGE, 0)
            }
        }.isSuccess
    }

    fun hasRunCommandPermission(context: Context): Boolean =
        ContextCompat.checkSelfPermission(context, PERMISSION_RUN_COMMAND) ==
            PackageManager.PERMISSION_GRANTED

    fun wakeBridge(context: Context): WakeResult =
        launchTermuxCommand(context, "$TERMUX_HOME/.termux-agy/start.sh", null)

    fun runShellCommand(context: Context, shellCmd: String): WakeResult =
        launchTermuxCommand(context, TERMUX_SH, arrayOf("-c", shellCmd))

    private fun launchTermuxCommand(
        context: Context,
        commandPath: String,
        args: Array<String>?
    ): WakeResult {
        if (!isTermuxInstalled(context)) {
            return WakeResult.TermuxNotInstalled
        }
        if (!hasRunCommandPermission(context)) {
            return WakeResult.MissingPermission
        }
        val intent = Intent().apply {
            setClassName(TERMUX_PACKAGE, SERVICE_RUN_COMMAND)
            action = ACTION_RUN_COMMAND
            putExtra(EXTRA_COMMAND_PATH, commandPath)
            if (args != null) {
                putExtra(EXTRA_ARGUMENTS, args)
            }
            putExtra(EXTRA_WORKDIR, TERMUX_HOME)
            putExtra(EXTRA_BACKGROUND, true)
        }
        return try {
            val started: ComponentName? = context.startService(intent)
            if (started != null) WakeResult.Launched
            else WakeResult.Blocked("Termux service returned null")
        } catch (_: IllegalStateException) {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                try {
                    context.startForegroundService(intent)
                    WakeResult.Launched
                } catch (e: Throwable) {
                    WakeResult.Blocked(e.message ?: "Background start blocked by system")
                }
            } else {
                WakeResult.Blocked("Background service blocked")
            }
        } catch (se: SecurityException) {
            WakeResult.Blocked(se.message ?: "Enable allow-external-apps=true in ~/.termux/termux.properties")
        } catch (t: Throwable) {
            WakeResult.Blocked(t.message ?: "Failed waking Termux bridge")
        }
    }

    fun openTermuxApp(context: Context): Boolean {
        val launch = context.packageManager.getLaunchIntentForPackage(TERMUX_PACKAGE) ?: return false
        launch.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        return runCatching {
            context.startActivity(launch)
            true
        }.getOrDefault(false)
    }

    fun manualStartCommand(): String = "sh ~/.termux-agy/start.sh"
}
