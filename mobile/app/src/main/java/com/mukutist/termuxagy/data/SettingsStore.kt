package com.mukutist.termuxagy.data

import android.content.Context
import android.content.SharedPreferences
import com.mukutist.termuxagy.model.ExecutionMode
import java.security.SecureRandom

class SettingsStore(context: Context) {
    private val prefs: SharedPreferences =
        context.applicationContext.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)

    fun getOrCreatePairingToken(): String {
        val existing = prefs.getString(KEY_PAIRING_TOKEN, null)?.trim()
        if (!existing.isNullOrEmpty() && existing.length >= 32) {
            return existing
        }
        val bytes = ByteArray(32)
        SecureRandom().nextBytes(bytes)
        val generated = bytes.joinToString("") { "%02x".format(it) }
        prefs.edit().putString(KEY_PAIRING_TOKEN, generated).apply()
        return generated
    }

    var bridgePort: Int
        get() = prefs.getInt(KEY_BRIDGE_PORT, DEFAULT_BRIDGE_PORT)
        set(value) = prefs.edit().putInt(KEY_BRIDGE_PORT, value).apply()

    var lastWorkspacePath: String
        get() = prefs.getString(KEY_WORKSPACE, DEFAULT_TERMUX_HOME) ?: DEFAULT_TERMUX_HOME
        set(value) = prefs.edit().putString(KEY_WORKSPACE, value).apply()

    var keepAliveEnabled: Boolean
        get() = prefs.getBoolean(KEY_KEEP_ALIVE, true)
        set(value) = prefs.edit().putBoolean(KEY_KEEP_ALIVE, value).apply()

    var defaultModelFamily: String
        get() = prefs.getString(KEY_DEFAULT_MODEL, "gemini-4-neon") ?: "gemini-4-neon"
        set(value) = prefs.edit().putString(KEY_DEFAULT_MODEL, value).apply()

    var defaultEffort: String
        get() = prefs.getString(KEY_DEFAULT_EFFORT, "high") ?: "high"
        set(value) = prefs.edit().putString(KEY_DEFAULT_EFFORT, value).apply()

    var defaultMode: ExecutionMode
        get() {
            val raw = prefs.getString(KEY_DEFAULT_MODE, ExecutionMode.REQUEST_REVIEW.name)
            return runCatching { ExecutionMode.valueOf(raw ?: "") }
                .getOrDefault(ExecutionMode.REQUEST_REVIEW)
        }
        set(value) = prefs.edit().putString(KEY_DEFAULT_MODE, value.name).apply()

    var sendOnEnter: Boolean
        get() = prefs.getBoolean(KEY_SEND_ON_ENTER, true)
        set(value) = prefs.edit().putBoolean(KEY_SEND_ON_ENTER, value).apply()

    companion object {
        const val PREFS_NAME = "termux_agy_prefs"
        const val DEFAULT_BRIDGE_PORT = 49220
        const val DEFAULT_TERMUX_HOME = "/data/data/com.termux/files/home"
        private const val KEY_PAIRING_TOKEN = "pairing_token"
        private const val KEY_BRIDGE_PORT = "bridge_port"
        private const val KEY_WORKSPACE = "last_workspace_path"
        private const val KEY_KEEP_ALIVE = "keep_alive_enabled"
        private const val KEY_DEFAULT_MODEL = "default_model_family"
        private const val KEY_DEFAULT_EFFORT = "default_effort"
        private const val KEY_DEFAULT_MODE = "default_mode"
        private const val KEY_SEND_ON_ENTER = "send_on_enter"
    }
}
