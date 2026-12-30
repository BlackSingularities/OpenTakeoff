package com.freemetar.app.data

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.withContext
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json

/** Samolot z sieci VATSIM albo IVAO. */
data class NetPilot(
    val network: String, val callsign: String, val lat: Double, val lon: Double,
    val altFt: Int, val gsKt: Int, val hdg: Double, val aircraft: String, val dep: String, val arr: String,
) {
    val key get() = "$network/$callsign"
    val levelText get() = if (altFt >= 10_000) "FL%03d".format((altFt + 50) / 100) else "${Math.floorDiv(altFt + 50, 100) * 100} ft"
}

/** Stanowisko kontroli albo ATIS przy lotnisku. */
data class NetStation(val network: String, val callsign: String, val freqMhz: Double, val atisCode: String, val atis: String) {
    private val place = callsign.substringBefore('_')
    val position: String = callsign.substringAfterLast('_')

    /** „EPWA_TWR” → EPWA, w USA „LAX_TWR” → KLAX; sektory (CTR, FSS) obejmują obszary, nie lotniska. */
    val airport: String? = if (position !in ORDER) null else when (place.length) { 4 -> place; 3 -> "K$place"; else -> null }
    val order get() = ORDER.indexOf(position)

    private companion object { val ORDER = listOf("ATIS", "DEL", "GND", "TWR", "DEP", "APP") }
}

data class NetTraffic(val pilots: List<NetPilot> = emptyList(), val stations: List<NetStation> = emptyList()) {
    operator fun plus(o: NetTraffic) = NetTraffic(pilots + o.pilots, stations + o.stations)
}

/**
 * Ruch w sieciach VATSIM i IVAO z ich publicznych danych (bez klucza i konta).
 * Nazwisk i numerów użytkowników nie czytamy.
 */
object OnlineTraffic {
    private const val VATSIM = "https://data.vatsim.net/v3/vatsim-data.json"
    private const val IVAO = "https://api.ivao.aero/v2/tracker/whazzup"
    private val json = Json { ignoreUnknownKeys = true; coerceInputValues = true; explicitNulls = false }

    /** Obie sieci naraz; awaria jednej nie ukrywa drugiej. Wyjątek, gdy nie odpowiada żadna. */
    suspend fun fetch(): NetTraffic = coroutineScope {
        val v = async { attempt { parseVatsim(Http.get(VATSIM, 30_000)) } }
        val i = async { attempt { parseIvao(Http.get(IVAO, 30_000)) } }
        val results = listOf(v.await(), i.await())
        if (results.all { it.isFailure }) results.first().getOrThrow()
        else results.mapNotNull { it.getOrNull() }.fold(NetTraffic()) { a, b -> a + b }
    }

    private suspend fun attempt(f: suspend () -> NetTraffic): Result<NetTraffic> = withContext(Dispatchers.Default) {
        try { Result.success(f()) } catch (e: CancellationException) { throw e } catch (e: Exception) { Result.failure(e) }
    }

    internal fun parseVatsim(text: String): NetTraffic {
        val f = json.decodeFromString(VFile.serializer(), text)
        fun st(s: VStation, atis: Boolean) = station("VATSIM", s.callsign, s.frequency?.trim()?.toDoubleOrNull() ?: 0.0,
            // Opis kontrolera to jego wizytówka, nie ATIS — czytamy tylko z listy „atis”
            if (atis) s.atisCode.orEmpty() else "", if (atis) s.textAtis.orEmpty() else emptyList())
        return NetTraffic(
            f.pilots.filter { valid(it.latitude, it.longitude) }.map { p ->
                NetPilot("VATSIM", p.callsign, p.latitude, p.longitude, p.altitude.toInt(), p.groundspeed.toInt(), p.heading,
                    p.plan?.aircraft.orEmpty(), p.plan?.departure.orEmpty(), p.plan?.arrival.orEmpty())
            },
            f.controllers.filter { it.facility != 0 }.mapNotNull { st(it, false) } + f.atis.mapNotNull { st(it, true) },
        )
    }

    internal fun parseIvao(text: String): NetTraffic {
        val c = json.decodeFromString(IFile.serializer(), text).clients
        return NetTraffic(
            c.pilots.mapNotNull { p ->
                val t = p.lastTrack?.takeIf { valid(it.latitude, it.longitude) } ?: return@mapNotNull null
                NetPilot("IVAO", p.callsign, t.latitude, t.longitude, t.altitude.toInt(), t.groundSpeed.toInt(), t.heading,
                    p.flightPlan?.aircraftId.orEmpty(), p.flightPlan?.departureId.orEmpty(), p.flightPlan?.arrivalId.orEmpty())
            },
            c.atcs.mapNotNull { station("IVAO", it.callsign, it.atcSession?.frequency ?: 0.0, it.atis?.revision.orEmpty(), it.atis?.lines.orEmpty()) },
        )
    }

    private fun valid(lat: Double, lon: Double) = lat in -90.0..90.0 && lon in -180.0..180.0 && (lat != 0.0 || lon != 0.0)

    /** Stanowiska przy lotniskach; 199.998 to w VATSIM częstotliwość zastępcza (nikt nie obsługuje). */
    private fun station(network: String, callsign: String, freq: Double, code: String, atis: List<String>): NetStation? =
        NetStation(network, callsign.trim().uppercase(), freq, code, atis.joinToString(" ").trim())
            .takeIf { '_' in it.callsign && it.airport != null && freq >= 100 && freq < 199.9975 }

    @Serializable
    private class VFile(val pilots: List<VPilot>, val controllers: List<VStation> = emptyList(), val atis: List<VStation> = emptyList())
    @Serializable
    private class VPilot(
        val callsign: String = "", val latitude: Double = 0.0, val longitude: Double = 0.0, val altitude: Double = 0.0,
        val groundspeed: Double = 0.0, val heading: Double = 0.0, @SerialName("flight_plan") val plan: VPlan? = null,
    )
    @Serializable
    private class VPlan(@SerialName("aircraft_short") val aircraft: String? = null, val departure: String? = null, val arrival: String? = null)
    @Serializable
    private class VStation(
        val callsign: String = "", val frequency: String? = null, val facility: Int? = null,
        @SerialName("atis_code") val atisCode: String? = null, @SerialName("text_atis") val textAtis: List<String>? = null,
    )

    @Serializable
    private class IFile(val clients: IClients)
    @Serializable
    private class IClients(val pilots: List<IPilot>, val atcs: List<IAtc> = emptyList())
    @Serializable
    private class IPilot(val callsign: String = "", val flightPlan: IPlan? = null, val lastTrack: ITrack? = null)
    @Serializable
    private class IPlan(val aircraftId: String? = null, val departureId: String? = null, val arrivalId: String? = null)
    @Serializable
    private class ITrack(
        val latitude: Double = 0.0, val longitude: Double = 0.0, val altitude: Double = 0.0,
        val groundSpeed: Double = 0.0, val heading: Double = 0.0,
    )
    @Serializable
    private class IAtc(val callsign: String = "", val atcSession: ISession? = null, val atis: IAtis? = null)
    @Serializable
    private class ISession(val frequency: Double? = null)
    @Serializable
    private class IAtis(val lines: List<String>? = null, val revision: String? = null)
}
