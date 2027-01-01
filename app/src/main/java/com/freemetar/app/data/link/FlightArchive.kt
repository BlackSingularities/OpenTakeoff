package com.freemetar.app.data.link

import android.content.Context
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.KSerializer
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.serializer
import kotlinx.serialization.descriptors.SerialDescriptor
import kotlinx.serialization.encoding.Decoder
import kotlinx.serialization.encoding.Encoder
import kotlinx.serialization.json.decodeFromStream
import kotlinx.serialization.json.encodeToStream
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.FilterInputStream
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.util.zip.GZIPInputStream
import java.util.zip.GZIPOutputStream
import kotlin.math.roundToInt
import kotlin.math.roundToLong

/**
 * Tor lotu w kolumnach: czas, pozycja i wysokość jako różnice względem poprzedniego punktu
 * (pozycja w 1e-5° ≈ 1 m), reszta wprost. Kolejne liczby są małe i powtarzalne,
 * więc gzip ściska je kilkanaście razy lepiej niż tablicę obiektów JSON.
 */
@Serializable
data class TrackColumns(
    val t0: Long = 0,
    val dt: List<Long> = emptyList(),
    val dLat: List<Long> = emptyList(),
    val dLon: List<Long> = emptyList(),
    val dAlt: List<Int> = emptyList(),
    val gs: List<Int> = emptyList(),
    val vs: List<Int?> = emptyList(),
    val ias: List<Int?> = emptyList(),
    val hdg: List<Int?> = emptyList(),
    /** Przechylenie i pochylenie w dziesiątych stopnia, przeciążenie w setnych g, na ziemi 1/0. */
    val bank: List<Int?> = emptyList(),
    val pitch: List<Int?> = emptyList(),
    val agl: List<Int?> = emptyList(),
    val g: List<Int?> = emptyList(),
    val gnd: List<Int?> = emptyList(),
    /** Dźwignia klap i podwozie (1 wypuszczone). */
    val flaps: List<Int?> = emptyList(),
    val gear: List<Int?> = emptyList(),
)

@Serializable
private data class StoredFlight(val meta: FlightLog, val cols: TrackColumns)

/**
 * Zamienia lot na kolumny dopiero w chwili zapisu (i z powrotem od razu po odczycie), więc w pamięci
 * są kolumny najwyżej jednego lotu, a nie całego dziennika.
 */
private object StoredFlightSerializer : KSerializer<FlightLog> {
    private val stored = StoredFlight.serializer()
    override val descriptor: SerialDescriptor = stored.descriptor
    override fun serialize(encoder: Encoder, value: FlightLog) =
        encoder.encodeSerializableValue(stored, StoredFlight(value.copy(track = emptyList()), FlightArchive.columns(value.track)))
    override fun deserialize(decoder: Decoder): FlightLog =
        decoder.decodeSerializableValue(stored).let { it.meta.copy(track = FlightArchive.track(it.cols)) }
}

@Serializable
private data class ArchiveFile(val app: String = "OpenTakeoff", val format: String = "flights", val version: Int = 2, val flights: List<@Serializable(with = StoredFlightSerializer::class) FlightLog>)

/** Wcześniejszy zapis (flights.json, wersja 1): tor jako lista obiektów. */
@Serializable
private data class LegacyFile(val flights: List<FlightLog> = emptyList())

/** Kodowanie archiwum lotów — bez Androida, więc testowalne na JVM. */
object FlightArchive {
    private const val SCALE = 100_000.0

    /** Najwięcej rozpakowanych danych z obcego pliku (tyle samo przyjmuje wersja na Windows). */
    internal const val MAX_DECODED = 128 * 1024 * 1024

    fun columns(track: List<TrackPoint>): TrackColumns {
        if (track.isEmpty()) return TrackColumns()
        val dt = ArrayList<Long>(track.size); val dLat = ArrayList<Long>(track.size); val dLon = ArrayList<Long>(track.size)
        val dAlt = ArrayList<Int>(track.size)
        var pt = track.first().t; var pLat = 0L; var pLon = 0L; var pAlt = 0
        track.forEach { p ->
            val la = (p.lat * SCALE).roundToLong(); val lo = (p.lon * SCALE).roundToLong()
            dt += p.t - pt; dLat += la - pLat; dLon += lo - pLon; dAlt += p.altFt - pAlt
            pt = p.t; pLat = la; pLon = lo; pAlt = p.altFt
        }
        // Kolumny analizy tylko, gdy lot je ma — starsze wpisy nie rosną o listy pełne null
        fun <T> opt(f: (TrackPoint) -> T?): List<T?> = if (track.any { f(it) != null }) track.map(f) else emptyList()
        return TrackColumns(
            track.first().t, dt, dLat, dLon, dAlt, track.map { it.gsKt }, track.map { it.vsFpm }, track.map { it.iasKt }, track.map { it.hdg },
            bank = opt { p -> p.bankDeg?.let { (it * 10).roundToInt() } }, pitch = opt { p -> p.pitchDeg?.let { (it * 10).roundToInt() } },
            agl = opt { it.aglFt }, g = opt { p -> p.gLoad?.let { (it * 100).roundToInt() } }, gnd = opt { p -> p.onGround?.let { if (it) 1 else 0 } },
            flaps = opt { it.flaps }, gear = opt { p -> p.gear?.let { if (it) 1 else 0 } },
        )
    }

    fun track(c: TrackColumns): List<TrackPoint> {
        var t = c.t0; var la = 0L; var lo = 0L; var alt = 0
        return c.dt.indices.map { i ->
            t += c.dt[i]; la += c.dLat[i]; lo += c.dLon[i]; alt += c.dAlt[i]
            TrackPoint(
                t, la / SCALE, lo / SCALE, alt, c.gs.getOrElse(i) { 0 }, c.vs.getOrNull(i), c.ias.getOrNull(i), c.hdg.getOrNull(i),
                c.bank.getOrNull(i)?.let { it / 10f }, c.pitch.getOrNull(i)?.let { it / 10f }, c.agl.getOrNull(i),
                c.g.getOrNull(i)?.let { it / 100f }, c.gnd.getOrNull(i)?.let { it == 1 },
                c.flaps.getOrNull(i), c.gear.getOrNull(i)?.let { it == 1 },
            )
        }
    }

    fun encode(flights: List<FlightLog>): ByteArray = ByteArrayOutputStream().also { encodeTo(it, flights) }.toByteArray()

    /** Zapis strumieniem: cały dziennik jako jeden napis JSON nie mieścił się w pamięci. Zamyka [out]. */
    @OptIn(ExperimentalSerializationApi::class)
    fun encodeTo(out: OutputStream, flights: List<FlightLog>) {
        GZIPOutputStream(out).buffered().use { LinkJson.encodeToStream(ArchiveFile.serializer(), ArchiveFile(flights = flights), it) }
    }

    /** Przerywa czytanie po [left] bajtach. */
    private class Limited(input: InputStream, private var left: Long) : FilterInputStream(input) {
        private fun count(n: Int) { left -= n; if (left < 0) throw IOException("Archiwum lotów po rozpakowaniu jest za duże") }
        override fun read(): Int = super.read().also { if (it >= 0) count(1) }
        override fun read(b: ByteArray, off: Int, len: Int): Int = super.read(b, off, len).also { if (it > 0) count(it) }
    }

    /** Czy w danych jest pole "cols", czyli nowy format (wersja 2). */
    private fun hasColumns(input: InputStream): Boolean {
        val key = "\"cols\"".toByteArray()
        val buf = ByteArray(64 * 1024)
        var matched = 0
        while (true) {
            val n = input.read(buf)
            if (n < 0) return false
            for (i in 0 until n) {
                matched = if (buf[i] == key[matched]) matched + 1 else if (buf[i] == key[0]) 1 else 0
                if (matched == key.size) return true
            }
        }
    }

    /** Czyta archiwum (gzip) albo zwykły JSON — nowy lub stary format. Zły plik → wyjątek. */
    fun decode(bytes: ByteArray): List<FlightLog> = decode(MAX_DECODED.toLong()) { ByteArrayInputStream(bytes) }

    /** Własny plik aplikacji — bez limitu rozmiaru, żeby duży dziennik zawsze dał się wczytać. */
    fun decode(file: File): List<FlightLog> = decode(Long.MAX_VALUE) { file.inputStream() }

    @OptIn(ExperimentalSerializationApi::class)
    private fun decode(limit: Long, source: () -> InputStream): List<FlightLog> {
        val gz = source().use { it.read() == 0x1f && it.read() == 0x8b }
        fun <T> read(block: (InputStream) -> T): T = source().use { raw ->
            block(Limited(if (gz) GZIPInputStream(raw, 64 * 1024) else raw, limit))
        }
        return if (read(::hasColumns)) {
            read { LinkJson.decodeFromStream(ArchiveFile.serializer(), it) }.flights
        } else {
            read { LinkJson.decodeFromStream(LegacyFile.serializer(), it) }.flights
        }
    }

    /**
     * Łączy listy po id (import nie dubluje lotów); najnowsze na górze. Lot nagrany drugi raz na innym
     * urządzeniu (czas pokrywa się w ponad połowie krótszego lotu, ten sam samolot) też nie jest dodawany.
     */
    fun merge(current: List<FlightLog>, incoming: List<FlightLog>): List<FlightLog> =
        (current + incoming.filter { n -> current.none { it.id == n.id || sameFlight(it, n) } }).sortedByDescending { it.start }

    fun sameFlight(a: FlightLog, b: FlightLog): Boolean {
        val overlap = minOf(a.end, b.end) - maxOf(a.start, b.start)
        val shorter = minOf(a.end - a.start, b.end - b.start).coerceAtLeast(1)
        val aircraftOk = a.aircraft == null || b.aircraft == null || a.aircraft.equals(b.aircraft, ignoreCase = true)
        // Lot z innego programu: samolot bywa nazwany inaczej, ale trasa i czas się zgadzają
        val sameRoute = a.from != null && a.to != null && a.from == b.from && a.to == b.to
        return overlap > 0 && overlap * 2 > shorter && (aircraftOk || sameRoute)
    }

    /** Przybliżona liczba punktów na sekundę dla odstępu w ms — do opisu w ustawieniach. */
    fun rateLabel(ms: Int): String = if (ms < 1000) "${(1000.0 / ms).roundToInt()}/s" else "1/${ms / 1000}s"
}

/** Historia lotów w pliku flights.oab (gzip, dane aplikacji — przetrwa aktualizację). */
class FlightLogStore(private val context: Context) {
    private val file = File(context.filesDir, "flights.oab")
    private val legacy = File(context.filesDir, "flights.json")

    suspend fun load(): List<FlightLog> = withContext(Dispatchers.IO) {
        val src = if (file.exists()) file else legacy
        if (!src.exists()) emptyList() else readOrSetAside(src)
            .also { com.freemetar.app.widget.MetarWidget.rememberFlights(context, it) }
    }

    /**
     * Nieczytelny dziennik trafia obok jako `*.corrupt-<czas>`, żeby następny zapis go nie nadpisał
     * i dało się odzyskać loty.
     */
    private fun readOrSetAside(src: File): List<FlightLog> {
        return runCatching { FlightArchive.decode(src) }.getOrElse {
            // Brak pamięci to nie uszkodzony plik: dziennik musi zostać na miejscu
            if (it is OutOfMemoryError) throw it
            val aside = File(src.parentFile, "${src.name}.corrupt-${System.currentTimeMillis()}")
            if (!src.renameTo(aside)) runCatching { src.copyTo(aside, overwrite = true) }
            emptyList()
        }
    }

    /** Zapisy po kolei: dwa naraz pisałyby do tego samego pliku tymczasowego. */
    private val writing = Mutex()

    private fun write(target: File, list: List<FlightLog>) {
        val tmp = File(target.parentFile, target.name + ".tmp")
        FlightArchive.encodeTo(tmp.outputStream(), list)
        if (!tmp.renameTo(target)) { target.delete(); tmp.renameTo(target) }
    }

    suspend fun save(list: List<FlightLog>) = writing.withLock { withContext(Dispatchers.IO) {
        write(file, list)
        // Po pierwszym zapisie w nowym formacie stary plik nie jest już potrzebny
        if (legacy.exists()) legacy.delete()
        com.freemetar.app.widget.MetarWidget.rememberFlights(context, list)
    } }

    private val draft = File(context.filesDir, "flight-in-progress.oab")

    /** Szkic trwającego lotu (nadpisywany co kilkadziesiąt sekund). */
    suspend fun saveDraft(f: FlightLog) = writing.withLock { withContext(Dispatchers.IO) { write(draft, listOf(f)) } }

    /** Szkic po poprzednim uruchomieniu (aplikacja zamknięta w trakcie lotu) albo null. */
    suspend fun takeDraft(): FlightLog? = withContext(Dispatchers.IO) {
        if (!draft.exists()) null else runCatching { FlightArchive.decode(draft).firstOrNull() }.getOrNull()
    }

    suspend fun clearDraft() = withContext(Dispatchers.IO) { draft.delete(); Unit }

    private val deletedFile = File(context.filesDir, "flights-deleted.json")

    /** Loty usunięte w telefonie – synchronizacja z komputerem ich nie przywraca i usuwa je tam. */
    suspend fun deletedIds(): Set<String> = withContext(Dispatchers.IO) {
        if (!deletedFile.exists()) emptySet() else runCatching {
            LinkJson.decodeFromString(kotlinx.serialization.builtins.ListSerializer(String.serializer()), deletedFile.readText()).toSet()
        }.getOrDefault(emptySet())
    }

    suspend fun addDeleted(ids: Collection<String>) = withContext(Dispatchers.IO) {
        val all = (deletedIds() + ids).toList().takeLast(5000)
        deletedFile.writeText(LinkJson.encodeToString(kotlinx.serialization.builtins.ListSerializer(String.serializer()), all))
    }

    /** Rozmiar archiwum na dysku (bajty). */
    fun sizeBytes(): Long = if (file.exists()) file.length() else if (legacy.exists()) legacy.length() else 0
}
