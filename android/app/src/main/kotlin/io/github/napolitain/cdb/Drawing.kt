package io.github.napolitain.cdb

import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.scale

/** A camera joined to a phone by a cable, drawn on 320 by 170 units. */
fun DrawScope.drawConnection(look: Look) = scale(size.width / 320f, Offset.Zero) {
    val cable = Path().apply {
        moveTo(160f, 112f)
        cubicTo(194f, 112f, 184f, 146f, 212f, 146f)
        cubicTo(240f, 146f, 232f, 118f, 250f, 118f)
    }
    drawPath(cable, look.red, style = Stroke(5f, cap = StrokeCap.Round))
    fun box(color: Color, x: Float, y: Float, width: Float, height: Float, round: Float) =
        drawRoundRect(color, Offset(x, y), Size(width, height), CornerRadius(round))
    box(look.red, 126f, 27f, 24f, 20f, 3f)
    val hump = Path().apply {
        moveTo(48f, 42f)
        lineTo(61f, 20f)
        lineTo(105f, 20f)
        lineTo(118f, 42f)
        close()
    }
    drawPath(hump, look.ink)
    box(look.ink, 12f, 39f, 148f, 100f, 9f)
    val lens = Offset(83f, 88f)
    drawCircle(look.edge, 40f, lens)
    drawCircle(Color(0xFF0C1013), 31f, lens)
    drawCircle(Color(0xFF27445C), 19f, lens)
    drawCircle(Color(0xFFBCD6E6), 6f, Offset(75f, 79f))
    box(look.ink, 246f, 30f, 62f, 118f, 11f)
    box(look.plate, 251f, 36f, 52f, 106f, 6f)
    drawRect(Color(0xFF33507A), Offset(251f, 52f), Size(52f, 35f))
    val hills = Path().apply {
        moveTo(251f, 87f)
        lineTo(251f, 76f)
        quadraticTo(262f, 60f, 273f, 73f)
        quadraticTo(288f, 62f, 303f, 78f)
        lineTo(303f, 87f)
        close()
    }
    drawPath(hills, Color(0xFFD98F7B))
    drawCircle(look.red, 10f, Offset(277f, 116f))
}
