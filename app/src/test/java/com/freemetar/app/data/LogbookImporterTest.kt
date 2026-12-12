package com.freemetar.app.data

import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.ByteArrayOutputStream
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream

class LogbookImporterTest {
    private val importer = LogbookImporter(
        find = {
            when (it) {
                "EPWA" -> LogbookImporter.Place("EPWA", 52.1657, 20.9671)
                "EPGD" -> LogbookImporter.Place("EPGD", 54.3776, 18.4662)
                else -> null
            }
        },
        near = { _, _ -> "EPWA" },
    )

    private fun run(text: String) = importer.decode(text.toByteArray())

    @Test
    fun `csv with dates and minutes`() {
        val r = run("Date,Origin ICAO,Destination ICAO,Aircraft,Duration,Distance\n2024-05-03 10:15,EPWA,EPGD,\"A320, Fenix\",55,170\n2024-05-04 10:00,ZZZZ,YYYY,A320,50,100\n")
        assertEquals(1, r.flights.size)
        assertEquals(listOf(0, 1), listOf(r.noDate, r.noAirport))
        val f = r.flights[0]
        assertEquals(listOf("EPWA", "EPGD", "A320, Fenix"), listOf(f.from, f.to, f.aircraft))
        assertEquals(1_714_731_300_000, f.start)
        assertEquals(55, f.durationMin)
        assertEquals(170, f.distanceNm)
        assertEquals(2, f.track.size)
    }

    @Test
    fun `csv with separate hours over midnight`() {
        val f = run("date;departure;arrival;departure_time;arrival_time\n03.05.2024;EPWA - Warsaw;EPGD;23:30;00:25\n").flights[0]
        assertEquals(1_714_779_000_000, f.start)
        assertEquals(55, f.durationMin)
        assertEquals("EPWA", f.from)
        assertTrue(f.distanceNm in 140..170)
    }

    /** Nagłówek i zapis dat z prawdziwego eksportu SimToolkitPro („My Logbook” → „Export CSV”). */
    @Test
    fun `SimToolkitPro csv`() {
        val r = run(
            "DepartureICAO,ArrivalICAO,AircraftReg,AirframeICAO,Callsign,FlightNo,Network,DepDate (DD/MM/YY),DepTime (HHMM),ArrDate (DD/MM/YY),ArrTime (HHMM)\n" +
                "EPWA,EPGD,SP-ABC,A320,LOT1,LO1,,03/05/2024,1015,03/05/2024,1110\n" +
                "EPGD,EPWA,SP-ABC,A320,LOT2,LO2,VATSIM,03/05/24,2330,04/05/24,0025\n" +
                "EPGD,EPWA,SP-ABC,A320,LOT3,LO3,,,,,\n",
        )
        assertEquals(listOf(2, 1, 0), listOf(r.flights.size, r.noDate, r.noAirport))
        val (a, b) = r.flights
        assertEquals(1_714_731_300_000, a.start)
        assertEquals(listOf("EPWA", "EPGD", "A320"), listOf(a.from, a.to, a.aircraft))
        assertEquals(55, a.durationMin)
        assertEquals(1_714_779_000_000, b.start)
        assertEquals(55, b.durationMin)
    }

    @Test
    fun `date formats`() {
        listOf("2024-05-03T10:15:00Z", "03/05/2024, 10:15", "03/05/2024 1015", "3 May 2024 10:15", "May 3, 2024 10:15 AM", "03-May-24 10:15 UTC", "2024-05-03 10:15:00 UTC").forEach {
            assertEquals(it, 1_714_731_300_000, LogbookImporter.moment(it)?.at)
        }
        assertEquals(null, LogbookImporter.moment("2561"))
        assertEquals(34_500_000L, LogbookImporter.moment("0935")?.timeOfDay)
    }

    @Test
    fun `nested json with a track`() {
        val f = run(
            """{"data":{"flights":[{"origin":{"icao":"EPWA"},"destination":{"icao":"EPGD"},"aircraft":{"name":"A320"},"departureTime":"2024-05-03T10:15:00Z","arrivalTime":1714734600,
            "track":[{"lat":52.1,"lon":20.9,"alt":300},{"lat":53.0,"lon":19.5,"alt":24000},{"lat":54.3,"lon":18.4,"alt":500}]}]}}""",
        ).flights[0]
        assertEquals(55, f.durationMin)
        assertEquals(24_000, f.maxAltFt)
        assertEquals(3, f.track.size)
        assertTrue(f.track[1].t in (f.start + 1) until f.end)
        assertEquals("A320", f.aircraft)
    }

    @Test
    fun `same flight gets the same id as on Windows`() {
        val r = run("date,from,to,duration\n2024-05-03 10:15,EPWA,EPGD,1:10\n2024-05-03 10:15,EPWA,EPGD,1:10\n")
        assertEquals(1, r.flights.size)
        assertEquals("e186aca9-39da-3afa-7ec2-c37488cbbaef", r.flights[0].id)
        assertEquals(70, r.flights[0].durationMin)
    }

    @Test
    fun `reads every file in a zip`() {
        val bytes = ByteArrayOutputStream()
        ZipOutputStream(bytes).use { z ->
            fun put(name: String, text: String) { z.putNextEntry(ZipEntry(name)); z.write(text.toByteArray()); z.closeEntry() }
            put("a.json", """{"departure":"EPWA","arrival":"EPGD","departureTime":"2024-05-03T10:15:00Z","duration":60}""")
            put("b.json", """{"departure":"EPGD","arrival":"EPWA","departureTime":"2024-05-04T10:15:00Z","duration":60}""")
            put("settings.json", """{"theme":"dark"}""")
        }
        assertEquals(2, importer.decode(bytes.toByteArray()).flights.size)
    }

    @Test
    fun `gpx track`() {
        val f = run(
            """<?xml version="1.0"?><gpx><trk><trkseg><trkpt lat="52.0" lon="21.0"><ele>304.8</ele><time>2024-05-03T10:00:00Z</time></trkpt>
            <trkpt lat="52.1" lon="21.0"><ele>609.6</ele><time>2024-05-03T10:03:00Z</time></trkpt></trkseg></trk></gpx>""",
        ).flights[0]
        assertEquals(2000, f.maxAltFt)
        assertEquals(3, f.durationMin)
        assertEquals("EPWA", f.from)
    }

    @Test
    fun `other files are refused`() {
        listOf("", "ala,ma,kota\n1,2,3\n", "{\"a\":1}").forEach { text ->
            assertThrows(LogbookImporter.NotALogbook::class.java) { run(text) }
        }
    }
}
