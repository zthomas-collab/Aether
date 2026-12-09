package net.mulenet.app

import androidx.compose.foundation.Canvas
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipRect

@Composable
internal fun Radar(modifier: Modifier = Modifier) {
    Canvas(modifier) {
        val center = Offset(size.width * 0.70f, size.height * 0.53f)
        val unit = size.minDimension / 8
        clipRect {
            for (index in 0..15) {
                val x = center.x + (index - 8) * unit
                val y = center.y + (index - 8) * unit
                drawLine(Mint.copy(alpha = 0.075f), Offset(x, 0f), Offset(x, size.height))
                drawLine(Mint.copy(alpha = 0.075f), Offset(0f, y), Offset(size.width, y))
            }
            drawCircle(
                Brush.radialGradient(listOf(Mint.copy(alpha = 0.17f), Color.Transparent), center, unit * 5),
                radius = unit * 5, center = center,
            )
            for (ring in 1..4) {
                drawCircle(Mint.copy(alpha = 0.27f - ring * 0.037f), unit * ring, center, style = Stroke(1.2f))
            }
            val radius = unit * 3
            drawArc(
                brush = Brush.sweepGradient(
                    0.64f to Color.Transparent, 0.88f to Mint.copy(alpha = 0.16f),
                    1f to Color.Transparent, center = center,
                ),
                startAngle = 222f, sweepAngle = 112f, useCenter = true,
                topLeft = center - Offset(radius, radius), size = Size(radius * 2, radius * 2),
            )
            val nodes = listOf(Offset(-2f, -1.3f), Offset(1.6f, -1.1f), Offset(0.9f, 2.2f))
            nodes.forEachIndexed { index, point ->
                val node = center + point * unit
                drawLine(Mint.copy(alpha = 0.41f), center, node, 1.4f, StrokeCap.Round)
                drawCircle(Mint.copy(alpha = 0.13f), unit * 0.45f, node)
                drawCircle(Mint.copy(alpha = 0.89f - index * 0.17f), unit * 0.15f, node)
            }
            val shield = Path().apply {
                moveTo(center.x, center.y - unit * 0.78f)
                lineTo(center.x + unit * 0.61f, center.y - unit * 0.53f)
                lineTo(center.x + unit * 0.55f, center.y + unit * 0.29f)
                lineTo(center.x, center.y + unit * 0.78f)
                lineTo(center.x - unit * 0.55f, center.y + unit * 0.29f)
                lineTo(center.x - unit * 0.61f, center.y - unit * 0.53f)
                close()
            }
            drawPath(shield, Color(0xFF103A34))
            drawPath(shield, Mint, style = Stroke(unit * 0.075f))
            drawLine(Mint, center + Offset(-0.25f, 0f) * unit,
                center + Offset(-0.08f, 0.17f) * unit, unit * 0.09f, StrokeCap.Round)
            drawLine(Mint, center + Offset(-0.08f, 0.17f) * unit,
                center + Offset(0.24f, -0.17f) * unit, unit * 0.09f, StrokeCap.Round)
        }
    }
}
