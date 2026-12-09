package com.freemetar.app.data

import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.doubleOrNull
import kotlinx.serialization.json.jsonObject
import java.time.LocalDateTime
import java.time.ZoneOffset
import java.util.Locale
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.asin
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlin.math.sqrt

/** Wartość z tablicy albo NaN, gdy jej brak (zmienna nieobecna w odpowiedzi). */
fun FloatArray.at(i: Int): Float = if (i in indices) this[i] else Float.NaN

/** Pogoda na jednym poziomie ciśnienia w jednej kolumnie trasy, dla kolejnych godzin. */
class WxLevel(
    val pressureHpa: Int,
    /** Wysokość geopotencjalna poziomu w stopach, dla kolejnych godzin. */
    val heightFt: FloatArray,
    val cloudPct: FloatArray,
    val windDir: FloatArray,
    val windKt: FloatArray,
    val tempC: FloatArray,
)

/** Kolumna pogody w punkcie trasy ([distNm] od startu). */
class WxColumn(
    val distNm: Double,
    val lat: Double,
    val lon: Double,
    /** Poziomy od najniższego (największe ciśnienie). */
    val levels: List<WxLevel>,
    val freezingFt: FloatArray,
    val precipMm: FloatArray,
)

/** Pionowy przekrój trasy: teren co kilka mil i pogoda w kolumnach dla kolejnych godzin (UTC). */
class RouteProfile(
    val from: Airport,
    val to: Airport,
    val distanceNm: Double,
    val courseDeg: Double,
    /** Odległość od startu (NM) i wysokość terenu (ft) dla próbek terenu. */
    val terrainDist: DoubleArray,
    val terrainFt: FloatArray,
    val columns: List<WxColumn>,
    /** Początek kolejnych godzin prognozy, epoch ms UTC. */
    val hours: LongArray,
) {
    fun terrainAt(d: Double): Float {
        if (terrainDist.isEmpty()) return 0f
        val i = terrainDist.indexOfFirst { it >= d }
        if (i <= 0) return terrainFt[if (i == 0) 0 else terrainFt.lastIndex]
        val t = ((d - terrainDist[i - 1]) / (terrainDist[i] - terrainDist[i - 1])).toFloat()
        return terrainFt[i - 1] + (terrainFt[i] - terrainFt[i - 1]) * t
    }

    /** Indeks godziny (z ułamkiem) dla chwili [ms]. */
    fun hourPos(ms: Long): Float {
        if (hours.size < 2) return 0f
        return ((ms - hours[0]).toFloat() / 3_600_000f).coerceIn(0f, (hours.size - 1).toFloat())
    }

    /** Najbliższa kolumna pogody dla odległości [d]. */
    fun columnAt(d: Double): WxColumn = columns.minBy { abs(it.distNm - d) }

    /** Wiatr (kierunek skąd wieje, kt) i temperatura na wysokości [altFt] w kolumnie [col] o godzinie [h]. */
    fun windAt(col: WxColumn, altFt: Double, h: Float): Triple<Double, Double, Double>? {
        val hi = h.toInt().coerceIn(0, hours.lastIndex)
        val lv = col.levels.filter { !it.heightFt.at(hi).isNaN() && !it.windKt.at(hi).isNaN() && !it.windDir.at(hi).isNaN() }
        if (lv.isEmpty()) return null
        val upper = lv.indexOfFirst { it.heightFt.at(hi) >= altFt }
        fun comps(l: WxLevel): Triple<Double, Double, Double> {
            // Wiatr jako wektor, żeby interpolacja kierunku 350° ↔ 10° nie przechodziła przez 180°
            val r = Math.toRadians(l.windDir[hi].toDouble())
            return Triple(l.windKt[hi] * sin(r), l.windKt[hi] * cos(r), l.tempC.at(hi).toDouble())
        }
        val (u, v, t) = when {
            upper == 0 -> comps(lv[0])
            upper < 0 -> comps(lv.last())
            else -> {
                val a = lv[upper - 1]; val b = lv[upper]
                val f = ((altFt - a.heightFt[hi]) / (b.heightFt[hi] - a.heightFt[hi])).coerceIn(0.0, 1.0)
                val ca = comps(a); val cb = comps(b)
                Triple(ca.first + (cb.first - ca.first) * f, ca.second + (cb.second - ca.second) * f, ca.third + (cb.third - ca.third) * f)
            }
        }
        val spd = sqrt(u * u + v * v)
        val dir = (Math.toDegrees(atan2(u, v)) + 360) % 360
        return Triple(dir, spd, t)
    }

    /** Składowa wiatru wzdłuż trasy (+ w plecy, − w twarz) na kursie [course]. */
    fun tailwind(dir: Double, spd: Double, course: Double): Double = -spd * cos(Math.toRadians(dir - course))

    /** Kurs w punkcie trasy (ortodroma zmienia kurs po drodze). */
    fun courseAt(d: Double): Double {
        val f = (d / distanceNm).coerceIn(0.0, 0.999)
        val a = RouteProfiles.interpolate(from.lat, from.lon, to.lat, to.lon, f)
        val b = RouteProfiles.interpolate(from.lat, from.lon, to.lat, to.lon, (f + 0.001).coerceAtMost(1.0))
        return com.freemetar.app.domain.Geo.bearing(a.first, a.second, b.first, b.second)
    }
}

/** Wynik symulacji lotu po profilu: wysokość i czas w kolejnych punktach, czas całkowity i średni wiatr. */
class FlightSim(
    val dist: DoubleArray,
    val altFt: DoubleArray,
    /** Czas od startu w minutach. */
    val minutes: DoubleArray,
    val totalMin: Double,
    val noWindMin: Double,
    /** Średnia składowa wiatru na przelocie (kt, + w plecy). */
    val avgTailKt: Double,
    val cruiseFt: Double,
    val tocNm: Double,
    val todNm: Double,
) {
    fun minutesAt(d: Double): Double {
        val i = dist.indexOfFirst { it >= d }
        if (i <= 0) return if (i == 0) 0.0 else totalMin
        val t = (d - dist[i - 1]) / (dist[i] - dist[i - 1])
        return minutes[i - 1] + (minutes[i] - minutes[i - 1]) * t
    }

    fun altAt(d: Double): Double {
        val i = dist.indexOfFirst { it >= d }
        if (i <= 0) return altFt[if (i == 0) 0 else altFt.lastIndex]
        val t = (d - dist[i - 1]) / (dist[i] - dist[i - 1])
        return altFt[i - 1] + (altFt[i] - altFt[i - 1]) * t
    }
}

object RouteProfiles {
    /** Poziomy ciśnienia od ok. 300 ft do FL340. */
    val LEVELS = listOf(1000, 925, 850, 700, 600, 500, 400, 300, 250)
    const val FORECAST_HOURS = 48
    private val json = Json { ignoreUnknownKeys = true }

    /** Punkt na ortodromie w ułamku [f] drogi. */
    fun interpolate(lat1: Double, lon1: Double, lat2: Double, lon2: Double, f: Double): Pair<Double, Double> {
        val p1 = lat1 * PI / 180; val l1 = lon1 * PI / 180
        val p2 = lat2 * PI / 180; val l2 = lon2 * PI / 180
        val d = 2 * asin(sqrt(sin((p2 - p1) / 2).let { it * it } + cos(p1) * cos(p2) * sin((l2 - l1) / 2).let { it * it }))
        if (d < 1e-9) return lat1 to lon1
        val a = sin((1 - f) * d) / sin(d)
        val b = sin(f * d) / sin(d)
        val x = a * cos(p1) * cos(l1) + b * cos(p2) * cos(l2)
        val y = a * cos(p1) * sin(l1) + b * cos(p2) * sin(l2)
        val z = a * sin(p1) + b * sin(p2)
        return atan2(z, sqrt(x * x + y * y)) * 180 / PI to atan2(y, x) * 180 / PI
    }

    private fun coords(pts: List<Pair<Double, Double>>): Pair<String, String> =
        pts.joinToString(",") { String.format(Locale.US, "%.4f", it.first) } to
            pts.joinToString(",") { String.format(Locale.US, "%.4f", it.second) }

    /** Wysokości terenu (ft) z Open-Meteo, po 100 punktów na zapytanie. */
    private suspend fun elevations(pts: List<Pair<Double, Double>>): FloatArray = coroutineScope {
        pts.chunked(100).map { chunk ->
            async {
                val (la, lo) = coords(chunk)
                val body = Http.get("https://api.open-meteo.com/v1/elevation?latitude=$la&longitude=$lo")
                val arr = json.parseToJsonElement(body).jsonObject["elevation"] as? JsonArray
                chunk.indices.map { i -> ((arr?.getOrNull(i) as? JsonPrimitive)?.doubleOrNull ?: 0.0).let { (it.coerceAtLeast(0.0) / 0.3048).toFloat() } }
            }
        }.awaitAll().flatten().toFloatArray()
    }

    fun forecastUrl(pts: List<Pair<Double, Double>>): String {
        val vars = buildList {
            add("freezing_level_height"); add("precipitation")
            LEVELS.forEach { p ->
                add("cloud_cover_${p}hPa"); add("wind_speed_${p}hPa"); add("wind_direction_${p}hPa")
                add("temperature_${p}hPa"); add("geopotential_height_${p}hPa")
            }
        }.joinToString(",")
        val (la, lo) = coords(pts)
        return "https://api.open-meteo.com/v1/forecast?latitude=$la&longitude=$lo&hourly=$vars" +
            "&wind_speed_unit=kn&forecast_hours=$FORECAST_HOURS&timezone=GMT"
    }

    /** Pobiera teren i pogodę dla trasy z [from] do [to]. */
    suspend fun load(from: Airport, to: Airport): RouteProfile = coroutineScope {
        val dist = com.freemetar.app.domain.Geo.distanceNm(from.lat, from.lon, to.lat, to.lon)
        val course = com.freemetar.app.domain.Geo.bearing(from.lat, from.lon, to.lat, to.lon)
        // Teren: próbka co ok. 1,5 NM (40–300 punktów), pogoda: kolumna co ok. 15 NM (5–24 kolumn)
        val nT = (dist / 1.5).roundToInt().coerceIn(40, 300)
        val nW = (dist / 15).roundToInt().coerceIn(5, 24)
        val tPts = (0..nT).map { interpolate(from.lat, from.lon, to.lat, to.lon, it / nT.toDouble()) }
        val wF = (0 until nW).map { it / (nW - 1).toDouble() }
        val wPts = wF.map { interpolate(from.lat, from.lon, to.lat, to.lon, it) }
        val terrain = async { runCatching { elevations(tPts) }.getOrNull() }
        val body = Http.get(forecastUrl(wPts))
        val root = json.parseToJsonElement(body)
        val objs: List<JsonObject> = when (root) {
            is JsonArray -> root.map { it.jsonObject }
            is JsonObject -> listOf(root)
            else -> emptyList()
        }
        var hours = LongArray(0)
        val columns = objs.mapIndexedNotNull { i, o ->
            val h = o["hourly"]?.jsonObject ?: return@mapIndexedNotNull null
            if (hours.isEmpty()) hours = (h["time"] as? JsonArray)?.mapNotNull { t ->
                (t as? JsonPrimitive)?.contentOrNull?.let { runCatching { LocalDateTime.parse(it).toInstant(ZoneOffset.UTC).toEpochMilli() }.getOrNull() }
            }?.toLongArray() ?: LongArray(0)
            fun arr(k: String): FloatArray = (h[k] as? JsonArray)?.map { e: JsonElement -> (e as? JsonPrimitive)?.doubleOrNull?.toFloat() ?: Float.NaN }?.toFloatArray()
                ?: FloatArray(0)
            val levels = LEVELS.mapNotNull { p ->
                val gph = arr("geopotential_height_${p}hPa").takeIf { it.isNotEmpty() } ?: return@mapNotNull null
                WxLevel(
                    p, FloatArray(gph.size) { gph[it] / 0.3048f }, arr("cloud_cover_${p}hPa"),
                    arr("wind_direction_${p}hPa"), arr("wind_speed_${p}hPa"), arr("temperature_${p}hPa"),
                )
            }
            WxColumn(
                wF.getOrElse(i) { 0.0 } * dist, wPts.getOrElse(i) { from.lat to from.lon }.first, wPts.getOrElse(i) { from.lat to from.lon }.second,
                levels, arr("freezing_level_height").let { a -> FloatArray(a.size) { a[it] / 0.3048f } }, arr("precipitation"),
            )
        }
        if (columns.isEmpty() || hours.isEmpty()) throw java.io.IOException("Brak prognozy dla trasy")
        val tFt = terrain.await() ?: FloatArray(tPts.size)
        // Lotniska na swojej wysokości z bazy (próbka terenu bywa przesunięta o kilkaset metrów)
        from.elevationFt?.let { tFt[0] = it.toFloat() }
        to.elevationFt?.let { tFt[tFt.lastIndex] = it.toFloat() }
        RouteProfile(from, to, dist, course, DoubleArray(tPts.size) { it * dist / nT }, tFt, columns, hours)
    }

    /**
     * Lot po profilu: wznoszenie [climbFpm] do [cruiseFt], przelot, zniżanie [descentFpm] do lotniska docelowego.
     * Prędkość względem ziemi = TAS + składowa wiatru na bieżącej wysokości, w miejscu i godzinie przelotu.
     */
    fun simulate(p: RouteProfile, tasKt: Double, cruiseFt: Double, departMs: Long, climbFpm: Double = 500.0, descentFpm: Double = 500.0, wind: Boolean = true, compare: Boolean = true): FlightSim {
        val step = (p.distanceNm / 400).coerceIn(0.2, 2.0)
        val depElev = p.terrainFt.first().toDouble()
        val arrElev = p.terrainFt.last().toDouble()
        val cruise = cruiseFt.coerceAtLeast(maxOf(depElev, arrElev) + 1000)
        val ds = ArrayList<Double>(); val alts = ArrayList<Double>(); val mins = ArrayList<Double>()
        var d = 0.0; var alt = depElev; var t = 0.0
        var tailSum = 0.0; var tailN = 0
        var toc = Double.NaN; var tod = Double.NaN
        ds += d; alts += alt; mins += t
        while (d < p.distanceNm) {
            val h = p.hourPos(departMs + (t * 60_000).toLong())
            val col = p.columnAt(d)
            val tail = if (wind) p.windAt(col, alt, h)?.let { (dir, spd, _) -> p.tailwind(dir, spd, p.courseAt(d)) } ?: 0.0 else 0.0
            val gs = (tasKt + tail).coerceAtLeast(tasKt * 0.3)
            val seg = minOf(step, p.distanceNm - d)
            val dtMin = seg / gs * 60
            val remaining = p.distanceNm - d
            // Zniżanie zaczyna się, gdy do celu zostaje tyle, ile potrzeba przy obecnej prędkości
            val needDescent = (alt - arrElev) / descentFpm * gs / 60
            alt = when {
                !tod.isNaN() || remaining <= needDescent + seg -> { if (tod.isNaN()) tod = d; (alt - descentFpm * dtMin).coerceAtLeast(arrElev) }
                alt < cruise -> (alt + climbFpm * dtMin).coerceAtMost(cruise).also { if (it >= cruise && toc.isNaN()) toc = d + seg }
                else -> alt
            }
            d += seg; t += dtMin
            tailSum += tail; tailN++
            ds += d; alts += alt; mins += t
        }
        if (toc.isNaN()) toc = p.distanceNm / 2
        if (tod.isNaN()) tod = p.distanceNm / 2
        val noWind = if (wind && compare) simulate(p, tasKt, cruiseFt, departMs, climbFpm, descentFpm, wind = false).totalMin else t
        return FlightSim(ds.toDoubleArray(), alts.toDoubleArray(), mins.toDoubleArray(), t, noWind,
            if (tailN > 0) tailSum / tailN else 0.0, cruise, toc, tod)
    }
}
