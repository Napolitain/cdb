package io.github.napolitain.cdb

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.ExperimentalTextApi
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.sp

/** The colours of a camera body: silver in the light theme, black in the dark one. */
class Look(
    val body: Color,
    val plate: Color,
    val edge: Color,
    val shine: Color,
    val ink: Color,
    val soft: Color,
    val red: Color,
)

private val silver = Look(
    body = Color(0xFFE3E6E7), plate = Color(0xFFF3F5F5), edge = Color(0xFFC4C9CB), shine = Color.White,
    ink = Color(0xFF141718), soft = Color(0xFF525A5D), red = Color(0xFFCF2A14),
)
private val black = Look(
    body = Color(0xFF17191A), plate = Color(0xFF222526), edge = Color(0xFF363A3C), shine = Color(0xFF3A3F41),
    ink = Color(0xFFF1F3F3), soft = Color(0xFFA4ABAD), red = Color(0xFFFF5B42),
)

/** The look in use. */
val LocalLook = staticCompositionLocalOf { silver }

/** Shows [content] in the colours of the phone's theme. */
@Composable
fun Themed(dark: Boolean = isSystemInDarkTheme(), content: @Composable () -> Unit) {
    CompositionLocalProvider(LocalLook provides if (dark) black else silver, content = content)
}

@OptIn(ExperimentalTextApi::class)
private fun archivo(weight: Int, width: Float) = Font(
    R.font.archivo,
    FontWeight(weight),
    variationSettings = FontVariation.Settings(FontVariation.weight(weight), FontVariation.width(width)),
)

private val regular = FontFamily(archivo(400, 100f), archivo(500, 100f), archivo(600, 100f), archivo(700, 100f))
private val wide = FontFamily(archivo(650, 112f))
private val narrow = FontFamily(archivo(600, 88f))

/** How wide the letters are: names are engraved wide, numbers narrow. */
enum class Cut(val family: FontFamily) { REGULAR(regular), WIDE(wide), NARROW(narrow) }

/** Text in the app's typeface. */
@Composable
fun Words(
    text: String,
    modifier: Modifier = Modifier,
    size: TextUnit = 16.sp,
    color: Color = LocalLook.current.ink,
    weight: Int = 400,
    cut: Cut = Cut.REGULAR,
    align: TextAlign = TextAlign.Start,
    lines: Int = Int.MAX_VALUE,
) {
    val real = when (cut) {
        Cut.REGULAR -> weight
        Cut.WIDE -> 650
        Cut.NARROW -> 600
    }
    val style = TextStyle(
        color = color, fontSize = size, lineHeight = size * 1.3f, fontFamily = cut.family,
        fontWeight = FontWeight(real), textAlign = align, fontFeatureSettings = "tnum",
    )
    BasicText(text, modifier, style, maxLines = lines, overflow = TextOverflow.Ellipsis)
}
