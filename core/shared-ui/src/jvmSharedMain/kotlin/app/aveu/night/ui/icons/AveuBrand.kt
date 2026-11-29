package app.aveu.night.ui.icons

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.graphics.vector.group
import androidx.compose.ui.unit.dp

object AveuBrand {
    val Mark: ImageVector by lazy {
        val ink = SolidColor(Color.Black)
        val tiles = listOf(
            244f to 420f, 244f to 532f,
            360f to 308f, 360f to 420f, 360f to 532f, 360f to 644f,
            476f to 364f, 476f to 476f, 476f to 588f,
            592f to 252f, 592f to 364f, 592f to 476f, 592f to 588f, 592f to 700f,
            708f to 420f, 708f to 532f,
        )

        ImageVector.Builder(
            name = "aveu_mark",
            defaultWidth = 24.dp,
            defaultHeight = 24.dp,
            viewportWidth = 1024f,
            viewportHeight = 1024f,
        ).apply {
            tiles.forEach { (x, y) ->
                val centerX = x + 36f
                val centerY = y + 36f
                val roundedSquare = PathParser().parsePathString(
                    "M${x + 12f} $y H${x + 60f} Q${x + 72f} $y ${x + 72f} ${y + 12f} " +
                        "V${y + 60f} Q${x + 72f} ${y + 72f} ${x + 60f} ${y + 72f} " +
                        "H${x + 12f} Q$x ${y + 72f} $x ${y + 60f} V${y + 12f} " +
                        "Q$x $y ${x + 12f} $y Z",
                ).toNodes()
                group(rotate = 45f, pivotX = centerX, pivotY = centerY) {
                    addPath(pathData = roundedSquare, fill = ink, pathFillType = PathFillType.NonZero)
                }
            }
        }.build()
    }
}
