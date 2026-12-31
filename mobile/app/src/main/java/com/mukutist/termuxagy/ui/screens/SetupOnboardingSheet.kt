package com.mukutist.termuxagy.ui.screens

import android.content.Intent
import android.net.Uri
import android.provider.Settings
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.OpenInNew
import androidx.compose.material.icons.rounded.BatteryChargingFull
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Terminal
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.mukutist.termuxagy.network.TermuxIntentLauncher
import com.mukutist.termuxagy.ui.state.ConnectionStage
import com.mukutist.termuxagy.ui.theme.RgMonoFont
import com.mukutist.termuxagy.ui.theme.RgPalette

@Composable
fun SetupOnboardingOverlay(
    stage: ConnectionStage,
    setupCommand: String,
    setupNote: String?,
    onOpenTermux: () -> Unit,
    onRetry: () -> Unit,
    onCloseGuideOnly: (() -> Unit)? = null
) {
    val clipboard = LocalClipboardManager.current
    val context = LocalContext.current
    var copiedId by remember { mutableStateOf<String?>(null) }
    var showWizardSteps by remember { mutableStateOf(stage == ConnectionStage.NEEDS_SETUP) }

    val isAuthRequired = stage == ConnectionStage.AUTH_REQUIRED
    val isGuideOnly = onCloseGuideOnly != null
    val bridgeCmd = if (isAuthRequired) "agy login" else setupCommand

    val step1StorageCmd = "termux-setup-storage"
    val step2PkgCmd = """
        pkg update && pkg upgrade -y
        pkg install -y curl tar coreutils glibc-repo ca-certificates resolv-conf git unzip
        pkg install -y glibc
        grep -q atomics /proc/cpuinfo || pkg install -y qemu-user-aarch64
    """.trimIndent()
    val step3InstallAgyCmd =
        "curl -fsSL https://raw.githubusercontent.com/wallentx/antigravity-cli-termux/dev/install.sh | bash"

    val fullAutoCmd = buildString {
        appendLine("# 1) Pastikan sudah jalanin 'termux-setup-storage' (skip jika sudah)")
        appendLine("pkg update && pkg upgrade -y && \\")
        appendLine("pkg install -y curl tar coreutils glibc-repo ca-certificates resolv-conf git unzip && \\")
        appendLine("pkg install -y glibc && \\")
        appendLine("(grep -q atomics /proc/cpuinfo || pkg install -y qemu-user-aarch64) && \\")
        appendLine("AGY_INSTALL_SKIP_LAUNCH=1 curl -fsSL https://raw.githubusercontent.com/wallentx/antigravity-cli-termux/dev/install.sh | bash && \\")
        if (bridgeCmd.contains("/install.sh")) {
            appendLine("(agy --version >/dev/null 2>&1 || true) && \\")
            append(bridgeCmd)
        } else {
            append("agy login")
        }
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(RgPalette.BgCanvas.copy(alpha = 0.98f))
            .statusBarsPadding()
            .navigationBarsPadding()
            .padding(14.dp),
        contentAlignment = Alignment.Center
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(16.dp))
                .background(RgPalette.BgElevated)
                .border(1.dp, RgPalette.BorderCard, RoundedCornerShape(16.dp))
                .verticalScroll(rememberScrollState())
                .padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp)
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
                modifier = Modifier.fillMaxWidth()
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                    modifier = Modifier.weight(1f)
                ) {
                    Icon(
                        imageVector = Icons.Rounded.Terminal,
                        contentDescription = null,
                        tint = if (isAuthRequired) RgPalette.AccentAmber else RgPalette.AccentBlue,
                        modifier = Modifier.size(24.dp)
                    )
                    Column {
                        Text(
                            text = when {
                                isGuideOnly -> "Full Setup Termux + RustGravity"
                                isAuthRequired -> "Google Sign-In Required"
                                else -> "RustGravity · Setup Termux"
                            },
                            color = RgPalette.TextPrimary,
                            fontSize = 17.sp,
                            fontWeight = FontWeight.SemiBold
                        )
                        Text(
                            text = if (isAuthRequired) "Akun Google Antigravity di Termux belum login"
                            else "Daemon loopback 127.0.0.1 · Akun resmi Antigravity CLI",
                            color = RgPalette.TextMuted,
                            fontSize = 11.5.sp
                        )
                    }
                }
                if (onCloseGuideOnly != null) {
                    IconButton(onClick = onCloseGuideOnly, modifier = Modifier.size(30.dp)) {
                        Icon(Icons.Rounded.Close, contentDescription = "Close", tint = RgPalette.TextSecondary)
                    }
                }
            }

            if (stage == ConnectionStage.CHECKING && !isGuideOnly) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp)
                ) {
                    CircularProgressIndicator(strokeWidth = 2.dp, modifier = Modifier.size(18.dp), color = RgPalette.AccentBlue)
                    Text("Mengecek bridge RustGravity di 127.0.0.1...", color = RgPalette.TextSecondary, fontSize = 13.sp)
                }
            } else {
                Text(
                    text = setupNote ?: if (isAuthRequired) {
                        "Jalankan perintah di bawah di Termux lalu selesaikan login Google di browser, kemudian ketuk Check Now."
                    } else {
                        "Ikuti panduan lengkap di bawah untuk menghubungkan Termux lokal ke RustGravity Mobile."
                    },
                    color = RgPalette.TextSecondary,
                    fontSize = 12.5.sp,
                    lineHeight = 18.sp
                )

                // Source notice: F-Droid or GitHub official Termux ONLY
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(10.dp))
                        .background(Color(0x18F59E0B))
                        .border(1.dp, RgPalette.AccentAmber.copy(alpha = 0.55f), RoundedCornerShape(10.dp))
                        .padding(11.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp)
                    ) {
                        Icon(Icons.Rounded.Info, contentDescription = null, tint = RgPalette.AccentAmber, modifier = Modifier.size(16.dp))
                        Text(
                            text = "Wajib Termux F-Droid atau GitHub Resmi",
                            color = RgPalette.AccentAmber,
                            fontWeight = FontWeight.SemiBold,
                            fontSize = 12.5.sp
                        )
                    }
                    Text(
                        text = "Jangan pakai Termux dari Google Play Store (paket lama sering error). Gunakan Termux dari F-Droid atau github.com/termux/termux-app.",
                        color = RgPalette.TextSecondary,
                        fontSize = 11.5.sp,
                        lineHeight = 16.sp
                    )
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedButton(
                            onClick = {
                                runCatching {
                                    context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("https://f-droid.org/packages/com.termux/")).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                                }
                            }
                        ) {
                            Text("Buka F-Droid", fontSize = 11.5.sp)
                        }
                        OutlinedButton(
                            onClick = {
                                runCatching {
                                    context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("https://github.com/termux/termux-app/releases/latest")).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                                }
                            }
                        ) {
                            Text("GitHub Releases", fontSize = 11.5.sp)
                        }
                    }
                }

                // Quick bridge pair / login card
                CodeCommandBox(
                    title = if (isAuthRequired) "Perintah Login Google Antigravity" else "Perintah Cepat Connect Bridge",
                    command = bridgeCmd,
                    copied = copiedId == "bridge",
                    onCopy = {
                        clipboard.setText(AnnotatedString(bridgeCmd))
                        copiedId = "bridge"
                    }
                )

                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    Button(
                        onClick = {
                            clipboard.setText(AnnotatedString(bridgeCmd))
                            copiedId = "bridge"
                            onOpenTermux()
                        },
                        colors = ButtonDefaults.buttonColors(
                            containerColor = RgPalette.AccentBlue,
                            contentColor = Color.White
                        ),
                        modifier = Modifier.weight(1f)
                    ) {
                        Icon(
                            imageVector = if (copiedId == "bridge") Icons.Rounded.Check else Icons.AutoMirrored.Rounded.OpenInNew,
                            contentDescription = null,
                            modifier = Modifier.size(16.dp)
                        )
                        Spacer(modifier = Modifier.size(6.dp))
                        Text(if (copiedId == "bridge") "Copied · Buka Termux" else "Copy & Open Termux", fontSize = 12.5.sp)
                    }

                    OutlinedButton(onClick = { showWizardSteps = !showWizardSteps }) {
                        Text(if (showWizardSteps) "Sembunyikan Guide" else "Full Guide", fontSize = 12.sp)
                    }
                }

                if (showWizardSteps || isGuideOnly) {
                    HorizontalDivider(color = RgPalette.BorderSubtle)
                    Text(
                        text = "Panduan Setup Termux Lengkap (Pengguna Baru)",
                        color = RgPalette.TextPrimary,
                        fontWeight = FontWeight.SemiBold,
                        fontSize = 13.5.sp
                    )

                    Text(
                        text = "PENTING: Selama menjalankan pkg upgrade / install, jika muncul pertanyaan Yes/No ([Y/n]) atau prompt file konfigurasi dpkg, ketik Y lalu tekan Enter.",
                        color = RgPalette.AccentGreen,
                        fontSize = 11.5.sp,
                        lineHeight = 16.sp
                    )

                    CodeCommandBox(
                        title = "Langkah 1 — Izin Storage (Skip jika sudah pernah)",
                        command = step1StorageCmd,
                        copied = copiedId == "s1",
                        onCopy = {
                            clipboard.setText(AnnotatedString(step1StorageCmd))
                            copiedId = "s1"
                        }
                    )

                    CodeCommandBox(
                        title = "Langkah 2 — Update & Install Paket + glibc + git/qemu",
                        command = step2PkgCmd,
                        copied = copiedId == "s2",
                        onCopy = {
                            clipboard.setText(AnnotatedString(step2PkgCmd))
                            copiedId = "s2"
                        }
                    )

                    CodeCommandBox(
                        title = "Langkah 3 — Download Otomatis Antigravity CLI (agy)",
                        command = step3InstallAgyCmd,
                        copied = copiedId == "s3",
                        onCopy = {
                            clipboard.setText(AnnotatedString(step3InstallAgyCmd))
                            copiedId = "s3"
                        }
                    )

                    Text(
                        text = "Setelah install.sh selesai: jika agy langsung terbuka, selesaikan login Google atau ketik /exit lalu jalankan `agy login`, setelah itu jalankan Perintah Cepat Connect Bridge di atas.",
                        color = RgPalette.TextMuted,
                        fontSize = 11.5.sp,
                        lineHeight = 16.sp
                    )

                    CodeCommandBox(
                        title = "Atau Copy 1-Klik Full Bootstrap (Langkah 2 + 3 + Bridge)",
                        command = fullAutoCmd,
                        copied = copiedId == "all",
                        onCopy = {
                            clipboard.setText(AnnotatedString(fullAutoCmd))
                            copiedId = "all"
                        }
                    )

                    OutlinedButton(
                        onClick = {
                            runCatching {
                                val pkgIntent = Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS).apply {
                                    data = Uri.parse("package:${TermuxIntentLauncher.TERMUX_PACKAGE}")
                                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                                }
                                context.startActivity(pkgIntent)
                            }
                        },
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Icon(Icons.Rounded.BatteryChargingFull, contentDescription = null, modifier = Modifier.size(16.dp))
                        Spacer(modifier = Modifier.size(6.dp))
                        Text("Buka Info Termux → Set Baterai Unrestricted", fontSize = 12.sp)
                    }
                }

                if (!isGuideOnly) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp)
                        ) {
                            CircularProgressIndicator(strokeWidth = 2.dp, modifier = Modifier.size(14.dp), color = RgPalette.AccentGreen)
                            Text("Menunggu bridge terhubung...", color = RgPalette.TextMuted, fontSize = 11.5.sp)
                        }

                        OutlinedButton(onClick = onRetry) {
                            Icon(Icons.Rounded.Refresh, contentDescription = null, modifier = Modifier.size(15.dp))
                            Spacer(modifier = Modifier.size(4.dp))
                            Text("Check Now", fontSize = 12.sp)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun CodeCommandBox(
    title: String,
    command: String,
    copied: Boolean,
    onCopy: () -> Unit
) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(10.dp))
            .background(RgPalette.BgCode)
            .border(1.dp, RgPalette.BorderSubtle, RoundedCornerShape(10.dp))
            .padding(10.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp)
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically
        ) {
            Text(
                text = title,
                color = RgPalette.TextMuted,
                fontSize = 11.sp,
                fontWeight = FontWeight.Medium,
                modifier = Modifier.weight(1f)
            )
            Row(
                modifier = Modifier
                    .clip(RoundedCornerShape(6.dp))
                    .background(RgPalette.BgPill)
                    .clickable(onClick = onCopy)
                    .padding(horizontal = 8.dp, vertical = 3.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(4.dp)
            ) {
                Icon(
                    imageVector = if (copied) Icons.Rounded.Check else Icons.Rounded.ContentCopy,
                    contentDescription = "Copy",
                    tint = if (copied) RgPalette.AccentGreen else RgPalette.TextSecondary,
                    modifier = Modifier.size(13.dp)
                )
                Text(
                    text = if (copied) "Copied" else "Copy",
                    color = if (copied) RgPalette.AccentGreen else RgPalette.TextSecondary,
                    fontSize = 11.sp
                )
            }
        }
        Text(
            text = command,
            color = RgPalette.TextCode,
            fontFamily = RgMonoFont,
            fontSize = 11.5.sp,
            lineHeight = 16.sp
        )
    }
}
