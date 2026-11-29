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
        val mark = PathParser().parsePathString(
            "M512 128C592 222 728 335 728 501C728 661 627 796 512 842C397 796 296 661 296 501C296 389 357 294 444 213C436 317 487 356 521 411C555 350 562 258 512 128Z M512 722C450 689 411 630 411 566C411 501 459 440 499 402C490 469 520 507 548 538C579 498 579 461 565 420C623 477 632 542 610 597C591 651 554 697 512 722Z",
        ).toNodes()
        val ink = SolidColor(Color.Black)

        ImageVector.Builder(
            name = "aveu_mark",
            defaultWidth = 24.dp,
            defaultHeight = 24.dp,
            viewportWidth = 1024f,
            viewportHeight = 1024f,
        ).apply {
            group(translationY = 27f) {
                group(scaleX = 1.12f, scaleY = 0.96f, pivotX = 512f, pivotY = 512f) {
                    addPath(pathData = mark, fill = ink, pathFillType = PathFillType.EvenOdd)
                }
            }
        }.build()
    }
}
