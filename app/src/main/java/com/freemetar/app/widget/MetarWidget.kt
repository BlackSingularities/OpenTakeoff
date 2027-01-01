package com.freemetar.app.widget

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.widget.RemoteViews
import com.freemetar.app.MainActivity
import com.freemetar.app.R
import com.freemetar.app.data.Metar
import com.freemetar.app.data.Prefs
import com.freemetar.app.data.PressureUnit
import com.freemetar.app.data.Settings
import com.freemetar.app.data.WeatherApi
import com.freemetar.app.data.link.FlightLog
import com.freemetar.app.data.link.FlightLogStore
import com.freemetar.app.domain.Lang
import com.freemetar.app.domain.loc
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.TimeZone
import kotlin.math.roundToInt

/**
 * Widżet na ekran główny: METAR wybranego lotniska i ostatni lot z dziennika. Odświeża się co pół godziny
 * (tyle pozwala system), strzałką na widżecie i po zapisaniu lotu.
 */
class MetarWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) = inBackground(context, ids)

    override fun onReceive(context: Context, intent: Intent) {
        super.onReceive(context, intent)
        if (intent.action == ACTION_REFRESH) inBackground(context, widgetIds(context))
    }

    override fun onDeleted(context: Context, ids: IntArray) {
        val e = prefs(context).edit()
        ids.forEach { e.remove("airport_$it") }
        e.apply()
    }

    private fun inBackground(context: Context, ids: IntArray) {
        if (ids.isEmpty()) return
        val pending = goAsync()
        scope.launch {
            try {
                update(context.applicationContext, ids)
            } finally {
                // null, gdy odbiornik wywołano poza nadawaniem
                pending?.finish()
            }
        }
    }

    companion object {
        const val ACTION_REFRESH = "com.freemetar.app.widget.REFRESH"
        private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

        private fun prefs(c: Context) = c.getSharedPreferences("widget", Context.MODE_PRIVATE)

        private fun widgetIds(c: Context): IntArray =
            AppWidgetManager.getInstance(c).getAppWidgetIds(ComponentName(c, MetarWidget::class.java))

        fun airport(c: Context, id: Int): String? = prefs(c).getString("airport_$id", null)

        fun setAirport(c: Context, id: Int, icao: String) {
            prefs(c).edit().putString("airport_$id", icao).apply()
            scope.launch { update(c.applicationContext, intArrayOf(id)) }
        }

        /** Ostatni lot z dziennika do pokazania na widżecie (zapisywany osobno, bo całe archiwum bywa duże). */
        fun rememberFlights(c: Context, flights: List<FlightLog>) {
            val f = flights.maxByOrNull { it.start }
            val line = f?.let {
                val min = it.durationMin
                listOfNotNull(
                    "${it.from ?: "?"} → ${it.to ?: "?"}",
                    SimpleDateFormat("d.MM", Locale.ROOT).format(Date(it.start)),
                    "%d:%02d".format(Locale.ROOT, min / 60, min % 60),
                    it.allLandings.lastOrNull()?.let { l -> "${l.vsFpm} ft/min (${l.score})" },
                ).joinToString(" · ")
            }.orEmpty()
            if (prefs(c).getString("flight", null) == line) return
            prefs(c).edit().putString("flight", line).apply()
            val all = widgetIds(c)
            if (all.isNotEmpty()) scope.launch { update(c.applicationContext, all) }
        }

        private suspend fun update(c: Context, ids: IntArray) {
            val settings = runCatching { Prefs(c).settings.first() }.getOrDefault(Settings())
            Lang.activate(Lang.resolve(settings.language, android.content.res.Resources.getSystem().configuration.locales[0]))
            if (prefs(c).getString("flight", null) == null) {
                // load() sam zapamiętuje ostatni lot
                runCatching { FlightLogStore(c).load() }
            }
            // Bez dostępu widżet tylko zaprasza do aplikacji (dotknięcie otwiera ekran aktywacji)
            if (!com.freemetar.app.data.AccessStore(c).isOpen()) {
                ids.forEach { id ->
                    val icao = airport(c, id) ?: settings.favorites.firstOrNull() ?: "EPWA"
                    runCatching { AppWidgetManager.getInstance(c).updateAppWidget(id, views(c, id, icao, null, false, settings).apply { setTextViewText(R.id.widget_summary, loc("access.widget")) }) }
                }
                return
            }
            val airports = ids.associateWith { airport(c, it) ?: settings.favorites.firstOrNull() ?: "EPWA" }
            val manager = AppWidgetManager.getInstance(c)
            val metars = runCatching { WeatherApi.metars(airports.values.toSet(), hours = 3, timeoutMs = 8_000) }.getOrNull()
                ?.groupBy { it.station }?.mapValues { (_, l) -> l.maxBy { m -> m.obsTimeEpoch } }
            airports.forEach { (id, icao) ->
                runCatching { manager.updateAppWidget(id, views(c, id, icao, metars?.get(icao), metars == null, settings)) }
            }
        }

        private fun views(c: Context, id: Int, icao: String, m: Metar?, offline: Boolean, s: Settings): RemoteViews {
            val v = RemoteViews(c.packageName, R.layout.widget_metar)
            val name = m?.name?.substringBefore(",")?.substringBefore("/")?.trim().orEmpty()
            v.setTextViewText(R.id.widget_airport, if (name.isEmpty()) icao else "$icao  $name")
            v.setTextViewText(R.id.widget_category, m?.flightCategory ?: "—")
            v.setTextColor(
                R.id.widget_category,
                Color.parseColor(when (m?.flightCategory) { "VFR" -> "#3CCF7A"; "MVFR" -> "#5B8CFF"; "IFR" -> "#FF5A5F"; "LIFR" -> "#D55CFF"; else -> "#9AA7B5" }),
            )
            val utc = SimpleDateFormat("HH:mm'Z'", Locale.ROOT).apply { timeZone = TimeZone.getTimeZone("UTC") }
            v.setTextViewText(R.id.widget_time, if (m == null || m.obsTimeEpoch == 0L) "" else utc.format(Date(m.obsTimeEpoch * 1000)))
            v.setTextViewText(R.id.widget_summary, if (m != null) summary(m, s) else loc(if (offline) "widget.no_connection" else "widget.no_metar"))
            v.setTextViewText(R.id.widget_raw, m?.raw.orEmpty())
            val flight = prefs(c).getString("flight", null).orEmpty()
            v.setTextViewText(R.id.widget_flight, if (flight.isEmpty()) loc("widget.no_flights") else loc("widget.last_flight", flight))

            val flags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
            val open = Intent(c, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            v.setOnClickPendingIntent(R.id.widget_root, PendingIntent.getActivity(c, 0, open, flags))
            val refresh = Intent(c, MetarWidget::class.java).setAction(ACTION_REFRESH)
            v.setOnClickPendingIntent(R.id.widget_refresh, PendingIntent.getBroadcast(c, id, refresh, flags))
            return v
        }

        private fun summary(m: Metar, s: Settings): String {
            val wind = when {
                m.windKt == null -> null
                m.windKt == 0 -> loc("widget.calm")
                else -> (if (m.windDir != null) "%03d°".format(Locale.ROOT, m.windDir) else "VRB") + " ${m.windKt}" + (m.gustKt?.let { "G$it" } ?: "") + " kt"
            }
            val qnh = m.altimHpa?.let { if (s.pressureUnit == PressureUnit.INHG) "%.2f inHg".format(Locale.ROOT, it / 33.8639) else "${it.roundToInt()} hPa" }
            return listOfNotNull(wind, m.tempC?.let { "${it.roundToInt()}°C" }, qnh, m.wx).joinToString(" · ")
        }
    }
}
