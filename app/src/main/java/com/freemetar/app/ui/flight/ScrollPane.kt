package com.freemetar.app.ui.flight

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.freemetar.app.domain.loc
import com.freemetar.app.ui.theme.Fm
import kotlinx.coroutines.launch

/**
 * Przewijana kolumna paneli z własnym paskiem przewijania z prawej.
 * Panele kokpitu są pełne pokręteł i klawiszy, które biorą każdy ruch palca dla siebie — przesunięcie po panelu
 * kręci gałką zamiast przewijać, więc dolne panele (np. ATC pod radiem) zostawały poza ekranem.
 * Pasek pojawia się tylko, gdy treść się nie mieści: przeciągnięcie przewija, dotknięcie przeskakuje o ekran.
 */
@Composable
fun ScrollPane(
    modifier: Modifier = Modifier,
    fillWidth: Boolean = true,
    contentPadding: PaddingValues = PaddingValues(0.dp),
    horizontalAlignment: Alignment.Horizontal = Alignment.Start,
    content: @Composable ColumnScope.() -> Unit,
) {
    val state = rememberScrollState()
    var viewport by remember { mutableIntStateOf(0) }
    val overflow = state.maxValue in 1 until Int.MAX_VALUE
    val railW = 18.dp
    Box(modifier) {
        Column(
            (if (fillWidth) Modifier.fillMaxWidth() else Modifier)
                .onSizeChanged { viewport = it.height }
                .verticalScroll(state)
                .padding(contentPadding)
                .padding(end = if (overflow) railW + 2.dp else 0.dp),
            horizontalAlignment = horizontalAlignment,
            content = content,
        )
        if (overflow && viewport > 0) Box(Modifier.matchParentSize()) {
            ScrollRail(state, viewport, Modifier.align(Alignment.TopEnd).width(railW).fillMaxHeight())
        }
    }
}

@Composable
private fun ScrollRail(state: androidx.compose.foundation.ScrollState, viewport: Int, modifier: Modifier) {
    val c = Fm.c
    val scope = rememberCoroutineScope()
    val desc = loc("scroll.panel")
    Canvas(
        modifier
            .semantics { contentDescription = desc }
            .pointerInput(state, viewport) {
                awaitEachGesture {
                    val down = awaitFirstDown()
                    down.consume()
                    val total = (viewport + state.maxValue).toFloat()
                    // Przesunięcie palca po pasku = przesunięcie suwaka, więc treść jedzie szybciej o stosunek treść/okno
                    val ratio = total / size.height.coerceAtLeast(1)
                    var last = down.position.y
                    var moved = false
                    while (true) {
                        val ev = awaitPointerEvent()
                        val ch = ev.changes.firstOrNull { it.id == down.id } ?: break
                        if (!ch.pressed) break
                        val dy = ch.position.y - last
                        if (dy != 0f) {
                            if (kotlin.math.abs(ch.position.y - down.position.y) > 6f) moved = true
                            if (moved) state.dispatchRawDelta(dy * ratio)
                            last = ch.position.y
                        }
                        ch.consume()
                    }
                    if (!moved) {
                        // Dotknięcie nad suwakiem / pod nim: o ekran w górę / w dół
                        val thumbTop = state.value / total * size.height
                        val thumbH = viewport / total * size.height
                        val target = when {
                            down.position.y < thumbTop -> state.value - (viewport * 0.85f).toInt()
                            down.position.y > thumbTop + thumbH -> state.value + (viewport * 0.85f).toInt()
                            else -> null
                        }
                        target?.let { t -> scope.launch { state.animateScrollTo(t.coerceIn(0, state.maxValue)) } }
                    }
                }
            },
    ) {
        val total = (viewport + state.maxValue).toFloat()
        val trackW = 6.dp.toPx()
        val x = (size.width - trackW) / 2
        val r = CornerRadius(trackW / 2)
        drawRoundRect(c.rule, Offset(x, 0f), Size(trackW, size.height), r)
        val thumbH = (viewport / total * size.height).coerceAtLeast(28.dp.toPx())
        val thumbTop = (state.value / total * size.height).coerceIn(0f, size.height - thumbH)
        drawRoundRect(c.ink2, Offset(x, thumbTop), Size(trackW, thumbH), r)
    }
}
