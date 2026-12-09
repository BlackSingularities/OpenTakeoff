package com.freemetar.app.ui.screens

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.ArrowBack
import androidx.compose.material.icons.outlined.Refresh
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import com.freemetar.app.data.Airport
import com.freemetar.app.data.FlightSim
import com.freemetar.app.data.RouteProfile
import com.freemetar.app.data.RouteProfiles
import com.freemetar.app.data.at
import com.freemetar.app.domain.Lang
import com.freemetar.app.domain.loc
import com.freemetar.app.ui.theme.Fm
import com.freemetar.app.ui.theme.Mono
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.max
import kotlin.math.roundToInt

/** Wysokości przelotowe do wyboru (ft), od lotów VFR nisko po poziomy liniowców. */
private val CRUISE_OPTIONS = listOf(3000, 4500, 5500, 6500, 7500, 8500, 9500, 11500, 13500, 15500, 18000, 23000, 28000, 33000)

private fun flLabel(ft: Number) = "FL%03d".format((ft.toDouble() / 100).roundToInt())
private fun hm(min: Double): String { val m = min.roundToInt(); return if (m >= 60) "%dh%02dmin".format(m / 60, m % 60) else "${m}min" }

// Kolory przekroju — stałe jak na mapach pogody, niezależne od motywu aplikacji
private val SKY_TOP = Color(0xFF14305C)
private val SKY_BOTTOM = Color(0xFF3B6CA6)
private val GROUND = Color(0xFF6B4423)
private val GROUND_EDGE = Color(0xFF9A6A3A)
private val PROFILE = Color(0xFFE040FB)
private val FREEZING = Color(0xFFE53935)
private val ICING = Color(0xFF7FC4FF)
private val RAIN = Color(0xFFB3D4F5)
private val LABEL = Color(0xFFEAF2FF)

/**
 * Pionowy przekrój trasy na pełnym ekranie: teren, chmury, opady, izoterma 0 °C, strefy oblodzenia
 * i wiatr na poziomach ciśnienia — każda kolumna pogody z godziny, o której samolot będzie nad nią.
 * Na tym profil lotu (wznoszenie, przelot, zniżanie) z czasem przelotu z wiatrem dla wybranej wysokości.
 */
@Composable
fun RouteProfileDialog(from: Airport, to: Airport, initialTasKt: Double, onDismiss: () -> Unit) {
    Dialog(onDismiss, DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(Modifier.fillMaxSize(), color = Fm.c.paper) { RouteProfileContent(from, to, initialTasKt, onDismiss) }
    }
}

@Composable
private fun RouteProfileContent(from: Airport, to: Airport, initialTasKt: Double, onDismiss: () -> Unit) {
    val c = Fm.c
    var profile by remember { mutableStateOf<RouteProfile?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    var reload by remember { mutableIntStateOf(0) }
    var tasText by rememberSaveable { mutableStateOf(initialTasKt.roundToInt().toString()) }
    var cruise by rememberSaveable { mutableIntStateOf(7500) }
    var offsetH by rememberSaveable { mutableStateOf(0f) }
    var cursor by remember { mutableStateOf<Double?>(null) }
    val now = remember(reload) { System.currentTimeMillis() }

    LaunchedEffect(from.ident, to.ident, reload) {
        error = null; profile = null
        profile = runCatching { RouteProfiles.load(from, to) }.onFailure { error = it.message ?: it.javaClass.simpleName }.getOrNull()
    }

    val tas = tasText.replace(',', '.').toDoubleOrNull()?.takeIf { it in 30.0..600.0 } ?: 120.0
    val departMs = now + (offsetH * 3_600_000).toLong()

    BoxWithConstraints(Modifier.fillMaxSize()) {
        val landscape = maxWidth > maxHeight
        val chartH = if (landscape) (maxHeight * 0.66f) else (maxHeight * 0.46f).coerceIn(300.dp, 460.dp)
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState())) {
            // Nagłówek: trasa, odległość, kurs
            Row(Modifier.fillMaxWidth().padding(start = 4.dp, end = 4.dp, top = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                IconButton(onDismiss) { Icon(Icons.AutoMirrored.Outlined.ArrowBack, loc("common.back"), tint = c.ink) }
                Column(Modifier.weight(1f)) {
                    Text("${from.ident} → ${to.ident}", fontFamily = Mono, fontWeight = FontWeight.Bold, fontSize = 20.sp, color = c.ink)
                    Text(loc("route_profile.title"), style = MaterialTheme.typography.bodySmall, color = c.ink2)
                }
                IconButton({ reload++ }) { Icon(Icons.Outlined.Refresh, loc("briefing.refresh"), tint = c.ink) }
            }

            val p = profile
            if (p == null) {
                Column(Modifier.fillMaxWidth().height(chartH), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center) {
                    if (error == null) {
                        CircularProgressIndicator(color = c.accent)
                        Spacer(Modifier.size(10.dp))
                        Text(loc("route_profile.loading"), color = c.ink2, style = MaterialTheme.typography.bodySmall)
                    } else {
                        Text(loc("route_profile.error"), color = c.danger, style = MaterialTheme.typography.bodyMedium)
                        Text(error.orEmpty(), color = c.ink2, style = MaterialTheme.typography.bodySmall, modifier = Modifier.padding(horizontal = 24.dp))
                    }
                }
                return@Column
            }

            // Godziny prognozy od teraz: suwak kończy się tak, żeby cały lot zmieścił się w prognozie
            val sim = remember(p, tas, cruise, departMs) { RouteProfiles.simulate(p, tas, cruise.toDouble(), departMs) }
            val lastMs = p.hours.last() + 3_600_000L
            val maxOffset = max(0f, ((lastMs - now) / 3_600_000f) - (sim.totalMin / 60f).toFloat())

            // Wybór wysokości: każda z czasem przelotu z wiatrem w wybranej godzinie
            val options = remember(p, tas, departMs / 900_000) {
                val top = CRUISE_OPTIONS.filter { it >= maxOf(p.terrainFt.max().toDouble(), 0.0) + 1000 }
                top.map { it to RouteProfiles.simulate(p, tas, it.toDouble(), departMs, compare = false).totalMin }
            }
            val best = options.minByOrNull { it.second }?.first
            Row(
                Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 12.dp, vertical = 6.dp),
                horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically,
            ) {
                TasKey(tasText) { tasText = it }
                options.forEach { (ft, min) ->
                    val on = ft == cruise
                    Column(
                        Modifier.clip(RoundedCornerShape(8.dp)).background(if (on) c.terrain else c.card)
                            .border(if (on) 1.5.dp else 1.dp, if (on) c.magenta else c.rule, RoundedCornerShape(8.dp))
                            .clickable { cruise = ft }.padding(horizontal = 10.dp, vertical = 5.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                    ) {
                        Text(flLabel(ft), fontFamily = Mono, fontWeight = FontWeight.Bold, fontSize = 13.sp, color = if (on) c.ink else c.ink2)
                        Text(hm(min), fontFamily = Mono, fontSize = 11.sp, color = if (ft == best) c.green else c.ink2)
                    }
                }
            }

            ProfileChart(
                p, sim, departMs, cursor, { cursor = it },
                Modifier.fillMaxWidth().height(chartH).padding(horizontal = 6.dp).clip(RoundedCornerShape(10.dp)),
            )

            // Godzina wylotu
            Row(Modifier.fillMaxWidth().padding(horizontal = 14.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(loc("route_profile.departure", localTime(departMs, withDay = true)), fontFamily = Mono, fontSize = 13.sp, color = c.ink,
                    modifier = Modifier.width(150.dp))
                Slider(
                    value = offsetH.coerceAtMost(maxOffset), onValueChange = { offsetH = (it * 4).roundToInt() / 4f },
                    valueRange = 0f..maxOf(maxOffset, 0.25f), modifier = Modifier.weight(1f),
                    colors = SliderDefaults.colors(thumbColor = c.accent, activeTrackColor = c.accent),
                )
            }

            Readout(p, sim, departMs, cursor)
            Summary(p, sim, departMs)
            Legend()
            Text(
                loc("route_profile.source"), style = MaterialTheme.typography.labelSmall, color = c.ink2,
                modifier = Modifier.padding(horizontal = 14.dp, vertical = 10.dp),
            )
        }
    }
}

@Composable
private fun TasKey(value: String, onChange: (String) -> Unit) {
    val c = Fm.c
    androidx.compose.foundation.text.BasicTextField(
        value = value, onValueChange = { v -> onChange(v.filter { it.isDigit() }.take(3)) }, singleLine = true,
        textStyle = TextStyle(fontFamily = Mono, fontWeight = FontWeight.Bold, fontSize = 15.sp, color = c.ink),
        keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(keyboardType = androidx.compose.ui.text.input.KeyboardType.Number),
        cursorBrush = androidx.compose.ui.graphics.SolidColor(c.accent),
        decorationBox = { inner ->
            Row(
                Modifier.clip(RoundedCornerShape(8.dp)).border(1.dp, c.accent, RoundedCornerShape(8.dp)).padding(horizontal = 10.dp, vertical = 9.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text("TAS ", fontSize = 12.sp, color = c.ink2)
                Column(Modifier.width(34.dp)) { inner() }
                Text("kt", fontSize = 12.sp, color = c.ink2)
            }
        },
    )
}

private fun localTime(ms: Long, withDay: Boolean = false): String =
    DateTimeFormatter.ofPattern(if (withDay) "EEE HH:mm" else "HH:mm", Lang.locale).withZone(ZoneId.systemDefault()).format(Instant.ofEpochMilli(ms))

/** Odczyt w miejscu kursora (albo na wysokości przelotowej w połowie drogi, gdy kursora nie ma). */
@Composable
private fun Readout(p: RouteProfile, sim: FlightSim, departMs: Long, cursor: Double?) {
    val c = Fm.c
    val d = cursor ?: return Text(
        loc("route_profile.tap_hint"), style = MaterialTheme.typography.bodySmall, color = c.ink2,
        modifier = Modifier.padding(horizontal = 14.dp, vertical = 4.dp),
    )
    val alt = sim.altAt(d)
    val min = sim.minutesAt(d)
    val h = p.hourPos(departMs + (min * 60_000).toLong())
    val col = p.columnAt(d)
    val hi = h.toInt().coerceIn(0, p.hours.lastIndex)
    val w = p.windAt(col, alt, h)
    val tail = w?.let { p.tailwind(it.first, it.second, p.courseAt(d)) }
    val cloud = col.levels.minByOrNull { abs(it.heightFt.at(hi) - alt) }?.cloudPct?.at(hi)
    val parts = listOfNotNull(
        "${d.roundToInt()} NM",
        localTime(departMs + (min * 60_000).toLong()),
        "${flLabel(alt)}",
        loc("route_profile.terrain", p.terrainAt(d).roundToInt()),
        w?.let { "%03d°/%d kt".format(it.first.roundToInt(), it.second.roundToInt()) },
        tail?.let { (if (it >= 0) "+" else "−") + "${abs(it).roundToInt()} kt" },
        w?.third?.takeIf { !it.isNaN() }?.let { "%d °C".format(it.roundToInt()) },
        cloud?.takeIf { !it.isNaN() }?.let { loc("route_profile.clouds", it.roundToInt()) },
        col.freezingFt.at(hi).takeIf { !it.isNaN() }?.let { "0 °C ${flLabel(it)}" },
    )
    Text(parts.joinToString("  ·  "), fontFamily = Mono, fontSize = 12.sp, color = c.ink, modifier = Modifier.padding(horizontal = 14.dp, vertical = 4.dp))
}

@Composable
private fun Summary(p: RouteProfile, sim: FlightSim, departMs: Long) {
    val c = Fm.c
    val diff = sim.totalMin - sim.noWindMin
    Row(Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 6.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        SummaryTile(loc("route_profile.ete"), hm(sim.totalMin), loc("route_profile.arrival", localTime(departMs + (sim.totalMin * 60_000).toLong())), Modifier.weight(1f), c.magenta)
        SummaryTile(loc("route_profile.wind"), (if (sim.avgTailKt >= 0) "+" else "−") + "${abs(sim.avgTailKt).roundToInt()} kt",
            (if (diff <= 0) "−" else "+") + "${abs(diff).roundToInt()} min", Modifier.weight(1f), if (sim.avgTailKt >= 0) c.green else c.caution)
        SummaryTile(loc("common.distance"), "${p.distanceNm.roundToInt()} NM", "TOC ${sim.tocNm.roundToInt()} · TOD ${sim.todNm.roundToInt()}", Modifier.weight(1f), c.ink)
    }
}

@Composable
private fun SummaryTile(label: String, value: String, sub: String, modifier: Modifier, accent: Color) {
    val c = Fm.c
    Column(modifier.clip(RoundedCornerShape(10.dp)).background(c.card).border(1.dp, c.rule, RoundedCornerShape(10.dp)).padding(10.dp)) {
        Text(label, style = MaterialTheme.typography.labelSmall, color = c.ink2)
        Text(value, fontFamily = Mono, fontWeight = FontWeight.Bold, fontSize = 17.sp, color = accent)
        Text(sub, fontFamily = Mono, fontSize = 11.sp, color = c.ink2)
    }
}

@Composable
private fun Legend() {
    val c = Fm.c
    Row(
        Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 14.dp, vertical = 4.dp),
        horizontalArrangement = Arrangement.spacedBy(14.dp), verticalAlignment = Alignment.CenterVertically,
    ) {
        listOf(
            PROFILE to loc("route_profile.legend_profile"), FREEZING to loc("route_profile.legend_freezing"),
            ICING to loc("route_profile.legend_icing"), Color.White to loc("route_profile.legend_clouds"),
            RAIN to loc("route_profile.legend_rain"), GROUND to loc("route_profile.legend_terrain"),
        ).forEach { (col, label) ->
            Row(verticalAlignment = Alignment.CenterVertically) {
                androidx.compose.foundation.layout.Box(Modifier.size(10.dp).clip(RoundedCornerShape(50)).background(col).border(1.dp, c.rule, RoundedCornerShape(50)))
                Spacer(Modifier.width(5.dp))
                Text(label, style = MaterialTheme.typography.labelSmall, color = c.ink2)
            }
        }
    }
}

@Composable
private fun ProfileChart(p: RouteProfile, sim: FlightSim, departMs: Long, cursor: Double?, onCursor: (Double?) -> Unit, modifier: Modifier) {
    val measurer = rememberTextMeasurer()
    val left = 46f; val top = 44f; val bottom = 22f
    Canvas(
        modifier
            .pointerInput(p, cursor) {
                detectTapGestures { o ->
                    val w = size.width - left.dp.toPx()
                    val d = ((o.x - left.dp.toPx()) / w * p.distanceNm).coerceIn(0.0, p.distanceNm)
                    onCursor(if (cursor != null && abs(d - cursor) < p.distanceNm * 0.03) null else d)
                }
            }
            .pointerInput(p) {
                detectHorizontalDragGestures { ch, _ ->
                    val w = size.width - left.dp.toPx()
                    onCursor(((ch.position.x - left.dp.toPx()) / w * p.distanceNm).coerceIn(0.0, p.distanceNm))
                }
            },
    ) {
        drawProfile(p, sim, departMs, cursor, measurer, left.dp.toPx(), top.dp.toPx(), bottom.dp.toPx())
    }
}

private fun DrawScope.drawProfile(p: RouteProfile, sim: FlightSim, departMs: Long, cursor: Double?, tm: TextMeasurer, left: Float, top: Float, bottom: Float) {
    val plotW = size.width - left
    val plotH = size.height - top - bottom
    val maxTerrain = p.terrainFt.max().toDouble()
    val maxFt = maxOf(10_000.0, sim.cruiseFt + 4_000, maxTerrain + 4_000).coerceAtMost(38_000.0)
    fun x(d: Double) = left + (d / p.distanceNm * plotW).toFloat()
    fun y(ft: Double) = top + (plotH * (1 - ft / maxFt)).toFloat()
    val small = TextStyle(color = LABEL, fontSize = 10.sp, fontFamily = Mono)
    val tiny = TextStyle(color = LABEL.copy(alpha = 0.75f), fontSize = 9.sp, fontFamily = Mono)

    // Niebo
    drawRect(Brush.verticalGradient(listOf(SKY_TOP, SKY_BOTTOM), startY = 0f, endY = top + plotH), size = size)

    // Siatka poziomów
    val stepFt = if (maxFt <= 16_000) 2_500 else 5_000
    var g = stepFt
    while (g < maxFt) {
        val yy = y(g.toDouble())
        drawLine(Color.White.copy(alpha = 0.12f), Offset(left, yy), Offset(size.width, yy), 1f)
        val t = tm.measure(flLabel(g), small)
        drawText(t, topLeft = Offset(4f, yy - t.size.height / 2f))
        g += stepFt
    }

    // Godzina nad każdą kolumną = chwila przelotu nad nią
    val colHour = p.columns.map { col -> p.hourPos(departMs + (sim.minutesAt(col.distNm) * 60_000).toLong()).roundToInt().coerceIn(0, p.hours.lastIndex) }
    val colW = plotW / max(1, p.columns.size - 1)

    // Oblodzenie: chmury przy −12…0 °C
    p.columns.forEachIndexed { i, col ->
        val hi = colHour[i]
        col.levels.forEachIndexed { k, lv ->
            val cc = lv.cloudPct.at(hi); val t = lv.tempC.at(hi); val h = lv.heightFt.at(hi)
            if (cc.isNaN() || t.isNaN() || h.isNaN() || cc < 50 || t > 0.5f || t < -12f) return@forEachIndexed
            val below = col.levels.getOrNull(k - 1)?.heightFt?.at(hi)?.takeIf { !it.isNaN() } ?: (h - 1500f)
            val above = col.levels.getOrNull(k + 1)?.heightFt?.at(hi)?.takeIf { !it.isNaN() } ?: (h + 1500f)
            val y0 = y(((h + above) / 2).toDouble()); val y1 = y(((h + below) / 2).toDouble())
            drawRect(ICING.copy(alpha = 0.28f), Offset(x(col.distNm) - colW / 2, y0), Size(colW, y1 - y0))
        }
    }

    // Chmury: miękkie kłęby wzdłuż kolumny na poziomach z zachmurzeniem
    p.columns.forEachIndexed { i, col ->
        val hi = colHour[i]
        col.levels.forEachIndexed { k, lv ->
            val cc = lv.cloudPct.at(hi); val h = lv.heightFt.at(hi)
            if (cc.isNaN() || h.isNaN() || cc < 8 || h < p.terrainAt(col.distNm)) return@forEachIndexed
            val below = col.levels.getOrNull(k - 1)?.heightFt?.at(hi)?.takeIf { !it.isNaN() } ?: (h - 1500f)
            val above = col.levels.getOrNull(k + 1)?.heightFt?.at(hi)?.takeIf { !it.isNaN() } ?: (h + 1500f)
            val r = ((y(below.toDouble()) - y(above.toDouble())) / 2.6f).coerceIn(6f, 60f)
            val cx = x(col.distNm); val cy = y(h.toDouble())
            val alpha = (cc / 100f) * 0.55f
            val n = ceil(colW / (r * 0.7f)).toInt().coerceIn(1, 12)
            for (j in 0..n) {
                val px = cx - colW / 2 + colW * j / n
                // Lekkie przesunięcie pionowe, żeby kłęby nie układały się w równą belkę
                val py = cy + r * 0.25f * (((i * 7 + k * 3 + j * 5) % 5) - 2) / 2f
                val rr = r * (0.85f + ((i + j + k) % 3) * 0.12f)
                drawCircle(Brush.radialGradient(listOf(Color.White.copy(alpha = alpha), Color.White.copy(alpha = 0f)), Offset(px, py), rr), rr, Offset(px, py))
            }
        }
    }

    // Opady: smugi od podstawy chmur do ziemi
    p.columns.forEachIndexed { i, col ->
        val hi = colHour[i]
        val mm = col.precipMm.at(hi)
        if (mm.isNaN() || mm < 0.1f) return@forEachIndexed
        val base = col.levels.firstOrNull { !it.cloudPct.at(hi).isNaN() && it.cloudPct.at(hi) >= 40 && it.heightFt.at(hi) > p.terrainAt(col.distNm) }
            ?.heightFt?.at(hi)?.toDouble() ?: (p.terrainAt(col.distNm) + 3000.0)
        val cx = x(col.distNm)
        val lines = (4 + mm * 4).toInt().coerceAtMost(16)
        val a = (0.25f + mm / 4f).coerceAtMost(0.6f)
        for (j in 0 until lines) {
            val lx = cx - colW * 0.45f + colW * 0.9f * j / lines
            val ground = y(p.terrainAt(((lx - left) / plotW * p.distanceNm).toDouble().coerceIn(0.0, p.distanceNm)).toDouble())
            drawLine(RAIN.copy(alpha = a), Offset(lx, y(base)), Offset(lx - 6f, ground), 1.4f)
        }
    }

    // Izoterma 0 °C
    run {
        val path = Path(); var started = false
        p.columns.forEachIndexed { i, col ->
            val f = col.freezingFt.at(colHour[i]); if (f.isNaN()) return@forEachIndexed
            val pt = Offset(x(col.distNm), y(f.toDouble().coerceAtMost(maxFt)))
            if (!started) { path.moveTo(pt.x, pt.y); started = true } else path.lineTo(pt.x, pt.y)
        }
        if (started) {
            drawPath(path, FREEZING, style = Stroke(2.5f))
            val mid = p.columns[p.columns.size / 2]
            mid.freezingFt.at(colHour[p.columns.size / 2]).takeIf { !it.isNaN() && it < maxFt }?.let { f ->
                val t = tm.measure("0°C", TextStyle(color = FREEZING, fontSize = 10.sp, fontWeight = FontWeight.Bold))
                drawText(t, topLeft = Offset(x(mid.distNm) + 4f, y(f.toDouble()) + 3f))
            }
        }
    }

    // Teren
    run {
        val path = Path()
        path.moveTo(left, top + plotH)
        p.terrainDist.forEachIndexed { i, d -> path.lineTo(x(d), y(p.terrainFt[i].toDouble())) }
        path.lineTo(size.width, top + plotH); path.close()
        drawPath(path, Brush.verticalGradient(listOf(GROUND_EDGE, GROUND), startY = y(maxTerrain), endY = top + plotH))
        val edge = Path()
        p.terrainDist.forEachIndexed { i, d -> if (i == 0) edge.moveTo(x(d), y(p.terrainFt[i].toDouble())) else edge.lineTo(x(d), y(p.terrainFt[i].toDouble())) }
        drawPath(edge, GROUND_EDGE, style = Stroke(1.5f))
    }

    // Wiatr: prędkość i kreska w kierunku, w którym znosi wzdłuż trasy (w prawo = w plecy)
    val every = max(1, ceil(p.columns.size / (plotW / 48f)).toInt())
    p.columns.forEachIndexed { i, col ->
        if (i % every != 0) return@forEachIndexed
        val hi = colHour[i]
        col.levels.forEach { lv ->
            val h = lv.heightFt.at(hi); val spd = lv.windKt.at(hi); val dir = lv.windDir.at(hi)
            if (h.isNaN() || spd.isNaN() || dir.isNaN() || h > maxFt - 500 || h < p.terrainAt(col.distNm) + 300) return@forEach
            val tail = p.tailwind(dir.toDouble(), spd.toDouble(), p.courseAt(col.distNm))
            val cx = x(col.distNm); val cy = y(h.toDouble())
            val len = (abs(tail).toFloat() * 0.6f).coerceIn(4f, 26f) * (if (tail >= 0) 1 else -1)
            drawLine(Color.White.copy(alpha = 0.55f), Offset(cx - len / 2, cy), Offset(cx + len / 2, cy), 2f, cap = StrokeCap.Round)
            val t = tm.measure("${spd.roundToInt()}", tiny)
            drawText(t, topLeft = Offset(cx - t.size.width / 2f, cy + 3f))
        }
    }

    // Profil lotu
    run {
        val path = Path()
        sim.dist.forEachIndexed { i, d -> if (i == 0) path.moveTo(x(d), y(sim.altFt[i])) else path.lineTo(x(d), y(sim.altFt[i])) }
        drawPath(path, PROFILE, style = Stroke(3f))
        val midD = (sim.tocNm + sim.todNm) / 2
        val label = tm.measure("${flLabel(sim.cruiseFt)} · ${hm(sim.totalMin)}", TextStyle(color = PROFILE, fontSize = 12.sp, fontWeight = FontWeight.Bold, fontFamily = Mono))
        val diff = sim.totalMin - sim.noWindMin
        val sub = tm.measure(
            (if (sim.avgTailKt >= 0) "+" else "−") + "${abs(sim.avgTailKt).roundToInt()}kt, " + (if (diff <= 0) "−" else "+") + "${abs(diff).roundToInt()}m",
            TextStyle(color = if (sim.avgTailKt >= 0) Color(0xFF7CFC9A) else Color(0xFFFFC266), fontSize = 10.sp, fontFamily = Mono),
        )
        val ly = y(sim.cruiseFt) - label.size.height - sub.size.height - 2f
        val lx = (x(midD) - label.size.width / 2f).coerceIn(left, size.width - label.size.width)
        drawRect(Color(0x99102040), Offset(lx - 4f, ly - 2f), Size(max(label.size.width, sub.size.width) + 8f, (label.size.height + sub.size.height + 4).toFloat()))
        drawText(label, topLeft = Offset(lx, ly))
        drawText(sub, topLeft = Offset(lx, ly + label.size.height))
    }

    // Oś czasu na górze: godzina lokalna, odległość i czas od startu
    val ticks = (plotW / 110f).toInt().coerceIn(2, 8)
    for (k in 0..ticks) {
        val d = p.distanceNm * k / ticks
        val min = sim.minutesAt(d)
        val xx = x(d)
        drawLine(Color.White.copy(alpha = 0.18f), Offset(xx, top - 4f), Offset(xx, top + plotH), 1f,
            pathEffect = PathEffect.dashPathEffect(floatArrayOf(4f, 6f)))
        val t1 = tm.measure(localTime(departMs + (min * 60_000).toLong()) + " LT", small)
        val t2 = tm.measure("${d.roundToInt()} NM / ${hm(min)}", tiny)
        val tx = (xx - t1.size.width / 2f).coerceIn(left, size.width - t1.size.width)
        val tx2 = (xx - t2.size.width / 2f).coerceIn(left, size.width - t2.size.width)
        drawText(t1, topLeft = Offset(tx, 3f))
        drawText(t2, topLeft = Offset(tx2, 3f + t1.size.height))
    }

    // Lotniska na końcach
    listOf(0.0 to p.from.ident, p.distanceNm to p.to.ident).forEach { (d, id) ->
        val t = tm.measure(id, TextStyle(color = Color.White, fontSize = 11.sp, fontWeight = FontWeight.Bold, fontFamily = Mono))
        val xx = (x(d) - t.size.width / 2f).coerceIn(left, size.width - t.size.width)
        drawText(t, topLeft = Offset(xx, y(p.terrainAt(d).toDouble()) - t.size.height - 4f))
    }

    // Pasek opadów pod przekrojem (mm/h w chwili przelotu)
    val stripY = top + plotH
    drawRect(Color(0xFF0E1A2E), Offset(0f, stripY), Size(size.width, bottom))
    drawText(tm.measure("mm/h", tiny), topLeft = Offset(4f, stripY + 4f))
    p.columns.forEachIndexed { i, col ->
        val mm = col.precipMm.at(colHour[i]); if (mm.isNaN() || mm < 0.1f) return@forEachIndexed
        val cx = x(col.distNm)
        drawRect(Color(0xFF4CAF50).copy(alpha = (0.35f + mm / 3f).coerceAtMost(0.9f)), Offset((cx - colW / 2).coerceAtLeast(left), stripY + 3f), Size(colW, bottom - 6f))
        val t = tm.measure("%.1f".format(mm), tiny)
        if (colW > t.size.width + 4) drawText(t, topLeft = Offset(cx - t.size.width / 2f, stripY + (bottom - t.size.height) / 2f))
    }

    // Kursor
    cursor?.let { d ->
        val xx = x(d)
        drawLine(Color.White, Offset(xx, top), Offset(xx, top + plotH), 1.5f)
        drawCircle(PROFILE, 5f, Offset(xx, y(sim.altAt(d))))
    }
}
