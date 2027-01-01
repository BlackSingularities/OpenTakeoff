package com.freemetar.app.data.link

import java.time.Instant

/** Eksport nagranego lotu do formatów wymiany. */
object FlightExport {
    private fun esc(s: String) = s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;").replace("\"", "&quot;")

    /** GPX 1.1: jeden ślad z wysokością w metrach i czasem UTC każdego punktu. */
    fun gpx(f: FlightLog): String = buildString { gpx(listOf(f), this) }

    /** Kilka lotów w jednym pliku, pisane na bieżąco — cały dziennik nie musi mieścić się w pamięci jako tekst. */
    fun gpx(flights: List<FlightLog>, out: Appendable) {
        out.append("""<?xml version="1.0" encoding="UTF-8"?>""").append('\n')
        out.append("""<gpx version="1.1" creator="OpenTakeoff" xmlns="http://www.topografix.com/GPX/1/1">""").append('\n')
        flights.forEach { f ->
            val name = esc("${f.from ?: "?"} - ${f.to ?: "?"}" + (f.aircraft?.let { " ($it)" } ?: ""))
            out.append("  <trk><name>").append(name).append("</name><trkseg>\n")
            f.track.forEach { p ->
                out.append("""    <trkpt lat="%.6f" lon="%.6f"><ele>%.1f</ele><time>%s</time></trkpt>""".format(
                    java.util.Locale.US, p.lat, p.lon, p.altFt * 0.3048, Instant.ofEpochMilli(p.t).toString(),
                )).append('\n')
            }
            out.append("  </trkseg></trk>\n")
        }
        out.append("</gpx>\n")
    }
}
