package com.freemetar.app.data

import com.freemetar.app.data.link.FlightLog
import com.freemetar.app.data.link.LinkJson
import com.freemetar.app.data.link.TrackPoint
import com.freemetar.app.domain.Geo
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import java.io.ByteArrayInputStream
import java.security.MessageDigest
import java.time.Instant
import java.time.LocalDate
import java.time.OffsetDateTime
import java.time.ZoneOffset
import java.util.zip.ZipInputStream
import kotlin.math.roundToInt

/**
 * Import dzienników z innych programów (Volanta, SimToolkitPro i podobne): CSV, JSON, GPX oraz ZIP z takimi
 * plikami. Programy nazywają kolumny różnie i zmieniają je między wersjami, więc importer szuka pól po wielu
 * nazwach (wielkość liter, spacje i podkreślenia bez znaczenia). Ten sam lot dostaje zawsze ten sam
 * identyfikator — także w programie na Windows (`logbook/foreign.rs`) — więc ponowny import niczego nie dubluje.
 *
 * Bez zależności od Androida, więc testowalny.
 */
class LogbookImporter(
    /** Kod lotniska → położenie (kod ICAO, szerokość, długość); null — nieznane. */
    private val find: (String) -> Place?,
    /** Lotnisko przy punkcie — do śladów GPX. */
    private val near: (Double, Double) -> String?,
) {
    data class Place(val ident: String, val lat: Double, val lon: Double)

    /** Wpisy, których nie dało się użyć: [noDate] — bez czytelnej daty, [noAirport] — z datą, ale bez znanego lotniska. */
    data class Result(val flights: List<FlightLog>, val noDate: Int, val noAirport: Int)

    class NotALogbook : Exception()

    private val flights = LinkedHashMap<String, FlightLog>()
    private var noDate = 0
    private var noAirport = 0

    /** Czyta plik z innego programu; [NotALogbook], gdy nie ma w nim lotów. */
    fun decode(bytes: ByteArray): Result {
        flights.clear()
        noDate = 0
        noAirport = 0
        if (bytes.size > 3 && bytes[0] == 'P'.code.toByte() && bytes[1] == 'K'.code.toByte()) {
            ZipInputStream(ByteArrayInputStream(bytes)).use { zip ->
                while (true) {
                    val e = zip.nextEntry ?: break
                    val name = e.name.lowercase()
                    if (e.isDirectory || listOf(".json", ".csv", ".gpx").none { name.endsWith(it) }) continue
                    val content = zip.readBytes().decodeToString()
                    // Pliki poboczne (ustawienia, opisy) nie są błędem
                    runCatching { read(content) }
                }
            }
        } else {
            runCatching { read(bytes.decodeToString()) }
        }
        if (flights.isEmpty() && noDate + noAirport == 0) throw NotALogbook()
        return Result(flights.values.toList(), noDate, noAirport)
    }

    private fun read(raw: String) {
        val t = raw.trimStart('\uFEFF').trim()
        when (t.firstOrNull()) {
            '{', '[' -> json(t)
            '<' -> gpx(t)
            null -> Unit
            else -> csv(t)
        }
    }

    // ---------- formaty ----------

    private fun gpx(text: String) {
        val pts = ArrayList<TrackPoint>()
        text.split("<trkpt").drop(1).forEach { chunk ->
            fun attr(n: String) = chunk.substringAfter("$n=\"", "").substringBefore('"').toDoubleOrNull()
            fun tag(n: String) = chunk.substringAfter("<$n>", "").substringBefore("</").trim().ifEmpty { null }
            val lat = attr("lat") ?: return@forEach
            val lon = attr("lon") ?: return@forEach
            val alt = ((tag("ele")?.toDoubleOrNull() ?: 0.0) / 0.3048).roundToInt()
            val time = tag("time")?.let { moment(it)?.at } ?: pts.lastOrNull()?.let { it.t + 1000 } ?: 0L
            pts += TrackPoint(time, lat, lon, alt, 0)
        }
        if (pts.size < 2) return
        val track = pts.mapIndexed { i, p ->
            if (i == 0) p else {
                val a = pts[i - 1]
                val hours = (p.t - a.t).coerceAtLeast(1) / 3_600_000.0
                p.copy(
                    gsKt = (Geo.distanceNm(a.lat, a.lon, p.lat, p.lon) / hours).coerceIn(0.0, 5000.0).roundToInt(),
                    vsFpm = ((p.altFt - a.altFt) / (hours * 60)).coerceIn(-30_000.0, 30_000.0).roundToInt(),
                )
            }
        }
        val from = near(pts.first().lat, pts.first().lon)
        val to = near(pts.last().lat, pts.last().lon)
        val start = pts.first().t
        add(FlightLog(
            id = stableId(start, from.orEmpty(), to.orEmpty()), start = start, end = pts.last().t, aircraft = null, from = from, to = to,
            maxAltFt = track.maxOf { it.altFt }, distanceNm = length(track).toInt(), track = track,
        ))
    }

    private fun csv(text: String) {
        val head = text.lineSequence().first()
        val sep = listOf(',', ';', '\t').maxBy { c -> head.count { it == c } }
        val rows = csvRows(text, sep)
        val header = rows.firstOrNull()?.map(::norm) ?: return
        if (header.none { it in FROM || it in TO }) return
        rows.drop(1).forEach { cells ->
            val row = HashMap<String, String>()
            header.forEachIndexed { i, h -> cells.getOrNull(i)?.let { row.putIfAbsent(h, it.trim()) } }
            push(row, emptyList())
        }
    }

    private fun json(text: String) {
        list(LinkJson.parseToJsonElement(text), 0).filterIsInstance<JsonObject>().forEach { o ->
            val row = HashMap<String, String>()
            flatten("", o, row, 0)
            val points = (o.entries.firstOrNull { norm(it.key) in TRACKS }?.value as? JsonArray)?.mapNotNull(::point).orEmpty()
            push(row, points)
        }
    }

    /** Lista lotów w pliku JSON: sama tablica, tablica pod znaną nazwą albo pojedynczy lot. */
    private fun list(v: JsonElement, depth: Int): List<JsonElement> {
        if (v is JsonArray) return v
        if (v !is JsonObject) return emptyList()
        if (depth < 3) {
            v.entries.firstOrNull { (k, x) -> norm(k) in LISTS && (x is JsonArray || x is JsonObject) }?.let { return list(it.value, depth + 1) }
        }
        return listOf(v)
    }

    private fun flatten(prefix: String, v: JsonElement, row: MutableMap<String, String>, depth: Int) {
        when {
            v is JsonObject && depth < 4 -> v.forEach { (k, x) -> flatten(prefix + norm(k), x, row, depth + 1) }
            v is JsonPrimitive && v !is JsonNull -> row.putIfAbsent(prefix, v.content.trim())
        }
    }

    private fun point(v: JsonElement): TrackPoint? {
        val o = v as? JsonObject ?: return null
        fun get(vararg names: String) = (o.entries.firstOrNull { norm(it.key) in names }?.value as? JsonPrimitive)?.takeIf { it !is JsonNull }?.content
        val lat = get("lat", "latitude")?.toDoubleOrNull()?.takeIf { it in -90.0..90.0 } ?: return null
        val lon = get("lon", "lng", "long", "longitude")?.toDoubleOrNull()?.takeIf { it in -180.0..180.0 } ?: return null
        val t = get("t", "time", "timestamp", "date", "datetime")?.let { moment(it)?.at } ?: 0L
        val alt = get("alt", "altitude", "altft", "altitudeft", "altmsl", "elevation")?.toDoubleOrNull() ?: 0.0
        val gs = get("gs", "gskt", "groundspeed", "speed")?.toDoubleOrNull() ?: 0.0
        return TrackPoint(t, lat, lon, alt.roundToInt(), gs.roundToInt())
    }

    // ---------- lot ----------

    private fun add(f: FlightLog) { flights.putIfAbsent(f.id, f) }

    private fun push(row: Map<String, String>, track: List<TrackPoint>) {
        val f = flight(row, track)
        when {
            f != null -> add(f)
            // Wiersz bez lotniska i bez daty to nie lot (podsumowanie, pusty wiersz)
            first(row, FROM) == null && first(row, TO) == null -> Unit
            whenIs(row, START, DATE, null) == null -> noDate++
            else -> noAirport++
        }
    }

    private fun flight(row: Map<String, String>, points: List<TrackPoint>): FlightLog? {
        val start = whenIs(row, START, DATE, null) ?: return null
        val dur = duration(row)?.takeIf { it > 0 && it < 2 * DAY_MS }
        val landed = whenIs(row, END, END_DATE, start)?.let { if (it < start) it + DAY_MS else it }?.takeIf { it > start && it - start < 2 * DAY_MS }
        val end = (landed ?: dur?.let { start + it } ?: 0L).coerceAtLeast(start + 60_000)

        val fromRaw = first(row, FROM); val toRaw = first(row, TO)
        val fromAt = fromRaw?.let(::airport); val toAt = toRaw?.let(::airport)
        var distance = first(row, DISTANCE)?.let(::number) ?: 0.0
        val track: List<TrackPoint>
        if (points.size >= 2) {
            // Punkty bez czasu: równomiernie między startem a lądowaniem
            val timed = points.all { it.t > 0 } && points.zipWithNext().all { (a, b) -> a.t <= b.t }
            track = if (timed) points else points.mapIndexed { i, p -> p.copy(t = start + (end - start) * i / (points.size - 1)) }
            if (distance <= 0) distance = length(track)
        } else {
            // Bez toru: prosta między lotniskami
            val a = fromAt ?: toAt ?: return null
            val b = toAt ?: a
            if (distance <= 0) distance = Geo.distanceNm(a.lat, a.lon, b.lat, b.lon)
            val gs = (distance / ((end - start) / 3_600_000.0)).coerceIn(0.0, 2000.0).roundToInt()
            track = listOf(
                TrackPoint(start, a.lat, a.lon, 0, gs, onGround = true),
                TrackPoint(end, b.lat, b.lon, 0, gs, onGround = true),
            )
        }
        val from = fromAt?.ident ?: fromRaw?.uppercase()
        val to = toAt?.ident ?: toRaw?.uppercase()
        val maxAlt = (first(row, ALTITUDE)?.let(::number) ?: 0.0).let { if (it < 600) it * 100 else it }.toInt()
        return FlightLog(
            id = stableId(start, from.orEmpty(), to.orEmpty()), start = start, end = end, aircraft = first(row, AIRCRAFT), from = from, to = to,
            maxAltFt = maxOf(maxAlt, track.maxOf { it.altFt }), distanceNm = distance.roundToInt(), track = track,
        )
    }

    /** Kod lotniska z pola, w którym bywa też nazwa („EPWA - Warsaw Chopin”, „Warsaw (EPWA)”). */
    private fun airport(s: String): Place? = find(s.trim())
        ?: s.split(Regex("[^A-Za-z0-9]+")).filter { w -> w.length in 3..4 && w.none { it in 'a'..'z' } }.firstNotNullOfOrNull(find)

    /** Czas z pierwszego pasującego pola. Godzina bez daty bierze datę z pól [dates] albo z [base]. */
    private fun whenIs(row: Map<String, String>, names: List<String>, dates: List<String>, base: Long?): Long? {
        var day: Long? = null
        for (n in names) {
            val m = first(row, listOf(n))?.let(::moment) ?: continue
            when {
                m.timeOfDay != null -> {
                    val d = dates.firstNotNullOfOrNull { first(row, listOf(it))?.let(::moment)?.at } ?: base
                    if (d != null) return d - Math.floorMod(d, DAY_MS) + m.timeOfDay
                }
                m.dateOnly -> day = day ?: m.at
                else -> return m.at
            }
        }
        return day
    }

    private fun length(track: List<TrackPoint>) = track.zipWithNext().sumOf { (a, b) -> Geo.distanceNm(a.lat, a.lon, b.lat, b.lon) }

    /** Chwila: z godziną, sama data albo sama godzina (ms od północy). */
    internal class Moment(val at: Long?, val dateOnly: Boolean = false, val timeOfDay: Long? = null)

    internal companion object {
        const val DAY_MS = 86_400_000L
        val START = ("start starttime departuretime actualdeparturetime departuredatetime offblocktime offblock blockoff blockofftime outtime takeofftime " +
            "takeoff departedat startedat departureat starttimeutc departuretimeutc timedeparture deptime deptimehhmm deptimeutc actualdep datetime flightdate departuredate " +
            "depdate depdateddmmyy startdate date dateutc createdat").split(' ')
        val DATE = "date dateutc flightdate departuredate depdate depdateddmmyy startdate day".split(' ')
        /** Data do godziny lądowania: własna, a gdy jej nie ma — data lotu. */
        val END_DATE = "arrdate arrdateddmmyy arrivaldate enddate landingdate".split(' ') + DATE
        val END = ("end endtime arrivaltime actualarrivaltime arrivaldatetime onblocktime onblock blockon blockontime intime landingtime arrivedat endedat " +
            "arrivalat endtimeutc arrivaltimeutc timearrival arrtime arrtimehhmm arrtimeutc actualarr").split(' ')
        val FROM = ("from fromicao origin originicao originicaocode originident departure departureicao departureicaocode departureairport departureairporticao " +
            "departureident originairport originairporticao dep depicao depairport adep orig origicao").split(' ')
        val TO = ("to toicao destination destinationicao destinationicaocode destinationident arrival arrivalicao arrivalicaocode arrivalairport arrivalairporticao " +
            "arrivalident destinationairport destinationairporticao arr arricao arrairport ades dest desticao").split(' ')
        val AIRCRAFT = ("aircraft aircraftname aircrafttitle aircrafttype aircraftmodel aircrafttypename aircrafticao aircrafticaocode aircrafttypeicao aircraftcode " +
            "plane airplane airframe airframename airframeicao actype model type registration aircraftregistration aircraftreg").split(' ')
        val MINUTES = "durationmin durationminutes duration flighttime blocktime totaltime airtime flightduration flighttimeminutes elapsed".split(' ')
        val SECONDS = "durations durationsec durationseconds flighttimeseconds".split(' ')
        val DISTANCE = "distancenm distance dist distancenauticalmiles distanceflown flightdistance".split(' ')
        val ALTITUDE = "maxaltft maxaltitude maxalt altitude cruisealtitude cruisingaltitude cruisealt".split(' ')
        val LISTS = "flights logbook data items records entries results pireps".split(' ')
        val TRACKS = "track path positions trackpoints trail points flightpath".split(' ')

        /** Nazwa pola bez wielkości liter, spacji i znaków („Departure ICAO” → „departureicao”). */
        fun norm(s: String) = s.filter { it in 'a'..'z' || it in 'A'..'Z' || it in '0'..'9' }.lowercase()

        fun first(row: Map<String, String>, names: List<String>): String? =
            names.firstNotNullOfOrNull { n -> row[n]?.takeIf { it.isNotEmpty() && !it.equals("null", ignoreCase = true) } }

        fun number(s: String): Double? = s.trim().replace(',', '.').takeWhile { it.isDigit() || it == '.' || it == '-' }.toDoubleOrNull()

        /** Czas trwania (ms): „1:35”, „1h 35m”, minuty albo ułamek godziny („1.6”). */
        fun duration(row: Map<String, String>): Long? {
            first(row, SECONDS)?.let(::number)?.let { return (it * 1000).toLong() }
            val s = first(row, MINUTES)?.lowercase() ?: return null
            if (':' in s) {
                val p = s.split(':').map { it.trim().toLongOrNull() ?: return null }
                return (p[0] * 3600 + p.getOrElse(1) { 0 } * 60 + p.getOrElse(2) { 0 }) * 1000
            }
            if ('h' in s) {
                val h = number(s.substringBefore('h')) ?: return null
                return ((h * 60 + (number(s.substringAfter('h')) ?: 0.0)) * 60_000).toLong()
            }
            val n = number(s) ?: return null
            val hours = ('.' in s || ',' in s) && n < 24
            return (n * if (hours) 3_600_000 else 60_000).toLong()
        }

        fun timeOfDay(s: String): Long? {
            val up = s.trim().uppercase().removeSuffix("UTC").removeSuffix("GMT").trimEnd('Z').trim()
            val pm = up.endsWith("PM"); val am = up.endsWith("AM")
            val p = up.removeSuffix("PM").removeSuffix("AM").trim().split(':')
            if (p.size !in 2..3) return null
            var h = p[0].toLongOrNull() ?: return null
            val m = p[1].toLongOrNull() ?: return null
            val sec = if (p.size == 3) (p[2].toDoubleOrNull() ?: return null) else 0.0
            if (pm && h < 12) h += 12
            if (am && h == 12L) h = 0
            if (h !in 0..23 || m !in 0..59 || sec < 0 || sec >= 61) return null
            return h * 3_600_000 + m * 60_000 + sec.toLong() * 1000
        }

        /** Godzina bez dwukropka: „1200”, „0935”, „935” (SimToolkitPro). */
        fun hhmm(s: String): Long? {
            if (s.length !in 3..4 || s.any { it !in '0'..'9' }) return null
            val n = s.toLong()
            return if (n / 100 < 24 && n % 100 < 60) n / 100 * 3_600_000 + n % 100 * 60_000 else null
        }

        private val MONTHS = "january february march april may june july august september october november december".split(' ')

        /** Data z angielską nazwą miesiąca („3 May 2024 10:15”, „May 3, 2024”): dzień (ms) i reszta z godziną. */
        private fun namedMonth(s: String): Pair<Long, String>? {
            val words = s.split(' ', ',', '-', '/', '.').filter { it.isNotEmpty() }
            val month = words.firstNotNullOfOrNull { w ->
                if (w.length < 3) null else MONTHS.indexOfFirst { it.startsWith(w.lowercase()) }.takeIf { it >= 0 }
            } ?: return null
            val timeAt = words.indexOfFirst { ':' in it }.let { if (it < 0) words.size else it }
            val nums = words.take(timeAt).mapNotNull { it.toIntOrNull() }
            if (nums.size != 2) return null
            val (y, d) = if (nums[0] > 31) nums[0] to nums[1] else nums[1] to nums[0]
            val day = date("$d/${month + 1}/${if (y < 100) y + 2000 else y}") ?: return null
            return day to words.drop(timeAt).joinToString(" ")
        }

        fun date(s: String): Long? {
            val p = s.split('-', '/', '.').map { it.toIntOrNull() ?: return null }
            if (p.size != 3) return null
            val (y, m, d) = when {
                p[0] > 31 -> Triple(p[0], p[1], p[2])
                // miesiąc/dzień/rok (zapis amerykański rozpoznajemy po dniu > 12)
                p[1] > 12 -> Triple(p[2], p[0], p[1])
                else -> Triple(p[2], p[1], p[0])
            }
            val year = if (y < 100) y + 2000 else y
            if (year !in 1990..2100) return null
            return runCatching { LocalDate.of(year, m, d).atStartOfDay(ZoneOffset.UTC).toInstant().toEpochMilli() }.getOrNull()
        }

        fun moment(raw: String): Moment? {
            val s = raw.trim()
            if (s.isEmpty()) return null
            if (s.all { it in '0'..'9' || it == '.' } && s.count { it == '.' } <= 1) {
                val n = s.toDoubleOrNull()?.toLong() ?: return null
                return when {
                    n >= 100_000_000_000 -> Moment(n)
                    n >= 600_000_000 -> Moment(n * 1000)
                    else -> hhmm(s)?.let { Moment(null, timeOfDay = it) }
                }
            }
            runCatching { Instant.parse(s) }.getOrNull()?.let { return Moment(it.toEpochMilli()) }
            runCatching { OffsetDateTime.parse(s) }.getOrNull()?.let { return Moment(it.toInstant().toEpochMilli()) }
            timeOfDay(s)?.let { return Moment(null, timeOfDay = it) }
            val i = s.indexOfAny(charArrayOf('T', ' '))
            // Przecinek po dacie: „03/05/2024, 10:15”
            val (day, rest) = namedMonth(s)
                ?: ((date((if (i < 0) s else s.substring(0, i)).trimEnd(',')) ?: return null) to (if (i < 0) "" else s.substring(i + 1).trim()))
            val time = timeOfDay(rest) ?: hhmm(rest)
            return if (time != null) Moment(day + time) else Moment(day, dateOnly = true)
        }

        /** Identyfikator zależny tylko od lotu (kształt UUID): ten sam wpis zawsze dostaje ten sam. */
        fun stableId(start: Long, from: String, to: String): String {
            val h = MessageDigest.getInstance("SHA-1").digest("${start / 60_000}|$from|$to".toByteArray()).take(16).joinToString("") { "%02x".format(it) }
            return "${h.substring(0, 8)}-${h.substring(8, 12)}-${h.substring(12, 16)}-${h.substring(16, 20)}-${h.substring(20, 32)}"
        }

        /** Wiersze CSV z cudzysłowami (także z separatorem i nowym wierszem w polu). */
        fun csvRows(text: String, sep: Char): List<List<String>> {
            val rows = ArrayList<List<String>>()
            var row = ArrayList<String>()
            val cell = StringBuilder()
            var quoted = false
            var i = 0
            fun endRow() {
                row.add(cell.toString()); cell.clear()
                if (row.any { it.isNotBlank() }) rows += row
                row = ArrayList()
            }
            while (i < text.length) {
                val c = text[i]
                when {
                    quoted && c == '"' && text.getOrNull(i + 1) == '"' -> { cell.append('"'); i++ }
                    c == '"' -> quoted = !quoted
                    quoted -> cell.append(c)
                    c == sep -> { row.add(cell.toString()); cell.clear() }
                    c == '\n' -> endRow()
                    c != '\r' -> cell.append(c)
                }
                i++
            }
            endRow()
            return rows
        }
    }
}
