package com.freemetar.app.data

import com.freemetar.app.data.link.FlightExport
import com.freemetar.app.data.link.FlightLog
import com.freemetar.app.data.link.TrackPoint
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.IOException

class AccessTest {
    @Test
    fun serverRefusalKeepsItsReason() {
        val e = assertThrows(AccessDenied::class.java) { AccessApi.parse(403, """{"error":"No access","code":"not-supporter"}""") }
        assertEquals("not-supporter", e.code)
        assertEquals("auth", assertThrows(AccessDenied::class.java) { AccessApi.parse(401, """{"error":"Signed out"}""") }.code)
    }

    /** Strona logowania hotelowego Wi-Fi albo awaria serwera nie mogą odebrać dostępu. */
    @Test
    fun otherErrorsAreNotARefusal() {
        listOf(401 to "<html>login</html>", 500 to """{"error":"x"}""", 200 to "<html></html>").forEach { (status, body) ->
            val e = assertThrows(IOException::class.java) { AccessApi.parse(status, body) }
            assertFalse(e is AccessDenied)
        }
    }

    @Test
    fun offlineGraceIsThirtyDays() {
        val day = 24 * 3_600_000L
        val now = 1000 * day
        assertTrue(AccessStore.isFresh(now, now) && AccessStore.isFresh(now - 29 * day, now))
        assertFalse(AccessStore.isFresh(now - 30 * day, now) || AccessStore.isFresh(0, now) || AccessStore.isFresh(now + 2 * day, now))
    }

    @Test
    fun emailCheck() {
        assertTrue(Access.isEmail("a.b@example.com"))
        listOf("", "a", "a@b", "a b@c.pl", "a@b.").forEach { assertFalse(it, Access.isEmail(it)) }
    }

    @Test
    fun wholeLogbookAsOneGpx() {
        val f = FlightLog(id = "a", start = 0, end = 1000, aircraft = "A & B", from = "EPWA", to = "EPGD", maxAltFt = 1000, distanceNm = 10, track = listOf(TrackPoint(t = 0, lat = 52.0, lon = 21.0, altFt = 1000, gsKt = 100)))
        val xml = buildString { FlightExport.gpx(listOf(f, f.copy(id = "b")), this) }
        assertEquals(2, Regex("<trk>").findAll(xml).count())
        assertEquals(1, Regex("</gpx>").findAll(xml).count())
        assertTrue(xml.contains("A &amp; B"))
    }
}
