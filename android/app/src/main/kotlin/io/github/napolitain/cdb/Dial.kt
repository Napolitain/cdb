package io.github.napolitain.cdb

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.snapping.rememberSnapFlingBehavior
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.abs
import kotlinx.coroutines.launch

private val STEP = 72.dp

/**
 * A metal wheel with [values] engraved on it. The one under the red mark is chosen when the
 * wheel stops, with a click for each value that passes, like on the camera. While [busy], the
 * camera has not answered yet.
 */
@Composable
fun Dial(values: List<String>, chosen: String, busy: Boolean, label: (String) -> String, onChoose: (String) -> Unit) {
    val look = LocalLook.current
    val start = values.indexOf(chosen).coerceAtLeast(0)
    val list = rememberLazyListState(start)
    val scope = rememberCoroutineScope()
    val haptics = LocalHapticFeedback.current
    val choose by rememberUpdatedState(onChoose)
    val current by rememberUpdatedState(chosen)
    var turned by remember { mutableStateOf(false) }
    val middle by remember(list) {
        derivedStateOf {
            val view = list.layoutInfo
            val center = (view.viewportStartOffset + view.viewportEndOffset) / 2
            view.visibleItemsInfo.minByOrNull { abs(it.offset + it.size / 2 - center) }?.index ?: start
        }
    }
    // Follow the camera when the value changes there, is undone or was refused.
    LaunchedEffect(chosen, busy) {
        if (!busy && !turned && middle != start) list.animateScrollToItem(start)
    }
    LaunchedEffect(middle) {
        if (list.isScrollInProgress) haptics.performHapticFeedback(HapticFeedbackType.SegmentTick)
    }
    LaunchedEffect(list, values) {
        snapshotFlow { list.isScrollInProgress }.collect { moving ->
            if (!moving && turned) {
                turned = false
                values.getOrNull(middle)?.takeIf { it != current }?.let(choose)
            }
        }
    }
    LaunchedEffect(list) {
        list.interactionSource.interactions.collect { turned = true }
    }
    val metal = Brush.horizontalGradient(0f to look.edge, .22f to look.plate, .5f to look.shine, .78f to look.plate, 1f to look.edge)
    BoxWithConstraints(Modifier.fillMaxWidth().height(92.dp).background(metal)) {
        LazyRow(
            state = list,
            contentPadding = PaddingValues(horizontal = (maxWidth - STEP) / 2),
            flingBehavior = rememberSnapFlingBehavior(list),
            modifier = Modifier.fillMaxHeight(),
        ) {
            itemsIndexed(values) { index, value ->
                val here = index == middle
                Box(
                    Modifier.width(STEP).fillMaxHeight()
                        .drawBehind {
                            val thin = 1.dp.toPx()
                            for (tick in 0 until 5) {
                                val x = size.width / 2 + (tick - 2) * size.width / 5
                                drawRect(look.soft.copy(alpha = .45f), Offset(x - thin / 2, 0f), Size(thin, 10.dp.toPx()))
                            }
                            drawRect(look.soft, Offset(size.width / 2 - thin, 0f), Size(thin * 2, 18.dp.toPx()))
                        }
                        .semantics { selected = here }
                        .clickable(remember { MutableInteractionSource() }, null) {
                            scope.launch {
                                turned = true
                                list.animateScrollToItem(index)
                            }
                        },
                    Alignment.TopCenter,
                ) {
                    Words(
                        label(value), Modifier.padding(top = 42.dp), if (here) 20.sp else 16.sp,
                        if (here) look.ink else look.soft, if (here) 700 else 500, align = TextAlign.Center, lines = 1,
                    )
                }
            }
        }
        Box(Modifier.align(Alignment.TopCenter).size(3.dp, 32.dp).background(look.red, RoundedCornerShape(bottomStart = 2.dp, bottomEnd = 2.dp)))
        Box(Modifier.align(Alignment.TopCenter).fillMaxWidth().height(1.dp).background(look.edge))
        Box(Modifier.align(Alignment.BottomCenter).fillMaxWidth().height(1.dp).background(look.edge))
    }
}
