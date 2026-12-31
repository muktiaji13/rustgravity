package com.mukutist.termuxagy.ui.theme

import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp
import com.mukutist.termuxagy.R

val RgSansFont = FontFamily(
    Font(R.font.inter_regular, FontWeight.Normal),
    Font(R.font.inter_medium, FontWeight.Medium),
    Font(R.font.inter_semibold, FontWeight.SemiBold),
    Font(R.font.inter_bold, FontWeight.Bold)
)

val RgMonoFont = FontFamily(
    Font(R.font.jetbrains_mono_regular, FontWeight.Normal),
    Font(R.font.jetbrains_mono_medium, FontWeight.Medium),
    Font(R.font.jetbrains_mono_bold, FontWeight.Bold)
)

object RgPalette {
    val BgCanvas = Color(0xFF050608)
    val BgTopBar = Color(0xFF0B0C0F)
    val BgSidebar = Color(0xFF0D0E12)
    val BgElevated = Color(0xFF111318)
    val BgPill = Color(0xFF1A1D24)
    val BgPillHover = Color(0xFF222630)
    val BgCode = Color(0xFF0F1116)
    val BgCodeHeader = Color(0xFF14171E)
    val BgInlineCode = Color(0xFF161922)

    val BorderSubtle = Color(0xFF1A1C23)
    val BorderCard = Color(0xFF1E222A)
    val BorderComposer = Color(0xFF262932)

    val TextPrimary = Color(0xFFE8EAED)
    val TextSecondary = Color(0xFFC4C7CC)
    val TextMuted = Color(0xFF7C828D)
    val TextCode = Color(0xFF8AB4F8)

    val AccentBlue = Color(0xFF3B82F6)
    val AccentBlueSubtle = Color(0x243B82F6)
    val AccentGreen = Color(0xFF22C55E)
    val AccentAmber = Color(0xFFF59E0B)
    val AccentRed = Color(0xFFEF4444)
}

private val RgDarkColorScheme = darkColorScheme(
    primary = RgPalette.AccentBlue,
    onPrimary = Color.White,
    secondary = RgPalette.AccentGreen,
    onSecondary = Color.Black,
    tertiary = RgPalette.AccentAmber,
    background = RgPalette.BgCanvas,
    onBackground = RgPalette.TextPrimary,
    surface = RgPalette.BgElevated,
    onSurface = RgPalette.TextPrimary,
    surfaceVariant = RgPalette.BgPill,
    onSurfaceVariant = RgPalette.TextSecondary,
    outline = RgPalette.BorderCard,
    outlineVariant = RgPalette.BorderSubtle,
    error = RgPalette.AccentRed,
    onError = Color.White
)

private val BaseSans = TextStyle(fontFamily = RgSansFont, color = RgPalette.TextPrimary)

private val RgTypography = Typography(
    displayLarge = BaseSans.copy(fontWeight = FontWeight.Bold, fontSize = 32.sp, lineHeight = 38.sp),
    displayMedium = BaseSans.copy(fontWeight = FontWeight.Bold, fontSize = 26.sp, lineHeight = 32.sp),
    displaySmall = BaseSans.copy(fontWeight = FontWeight.SemiBold, fontSize = 22.sp, lineHeight = 28.sp),
    headlineLarge = BaseSans.copy(fontWeight = FontWeight.Bold, fontSize = 22.sp, lineHeight = 28.sp),
    headlineMedium = BaseSans.copy(fontWeight = FontWeight.SemiBold, fontSize = 18.sp, lineHeight = 24.sp),
    headlineSmall = BaseSans.copy(fontWeight = FontWeight.SemiBold, fontSize = 16.sp, lineHeight = 22.sp),
    titleLarge = BaseSans.copy(fontWeight = FontWeight.SemiBold, fontSize = 18.sp, lineHeight = 24.sp),
    titleMedium = BaseSans.copy(fontWeight = FontWeight.SemiBold, fontSize = 16.sp, lineHeight = 22.sp),
    titleSmall = BaseSans.copy(fontWeight = FontWeight.Medium, fontSize = 14.sp, lineHeight = 20.sp),
    bodyLarge = BaseSans.copy(fontWeight = FontWeight.Normal, fontSize = 14.5.sp, lineHeight = 21.sp),
    bodyMedium = BaseSans.copy(fontWeight = FontWeight.Normal, fontSize = 14.sp, lineHeight = 21.sp),
    bodySmall = BaseSans.copy(fontWeight = FontWeight.Normal, fontSize = 12.sp, lineHeight = 17.sp, color = RgPalette.TextMuted),
    labelLarge = BaseSans.copy(fontWeight = FontWeight.Medium, fontSize = 13.sp, lineHeight = 18.sp),
    labelMedium = BaseSans.copy(fontWeight = FontWeight.Medium, fontSize = 12.sp, lineHeight = 16.sp),
    labelSmall = BaseSans.copy(fontWeight = FontWeight.Medium, fontSize = 10.5.sp, lineHeight = 14.sp)
)

@Composable
fun TermuxAgyTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = RgDarkColorScheme,
        typography = RgTypography
    ) {
        CompositionLocalProvider(LocalTextStyle provides RgTypography.bodyMedium) {
            content()
        }
    }
}
