package com.freemetar.app

import com.freemetar.app.domain.flightCount
import com.freemetar.app.domain.loc

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.freemetar.app.data.Airport
import com.freemetar.app.data.AirportDb
import com.freemetar.app.data.Frequency
import com.freemetar.app.data.Metar
import com.freemetar.app.data.Navaid
import com.freemetar.app.data.Prefs
import com.freemetar.app.data.Runway
import com.freemetar.app.data.Settings
import com.freemetar.app.data.UpdateInfo
import com.freemetar.app.data.Updater
import java.io.File
import com.freemetar.app.data.WeatherApi
import com.freemetar.app.data.WeatherBundle
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.distinctUntilChanged
import com.freemetar.app.data.Locator
import com.freemetar.app.data.nav.AirportNav
import com.freemetar.app.data.nav.NavDataStore
import com.freemetar.app.data.nav.NavRepository
import com.freemetar.app.data.link.FlightLog
import com.freemetar.app.data.link.FlightLogStore
import com.freemetar.app.data.link.FlightRecorder
import com.freemetar.app.data.link.LinkClient
import com.freemetar.app.data.link.LinkStatus
import com.freemetar.app.data.link.TrackPoint
import android.net.Uri
import com.freemetar.app.data.LatLon
import com.freemetar.app.data.OpenMeteo
import com.freemetar.app.data.Pirep
import com.freemetar.app.data.Sigmet
import com.freemetar.app.data.WindsAloft
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch

sealed interface DbState {
    data object Idle : DbState
    data class Loading(val message: String) : DbState
    data class Ready(val count: Int, val updated: Long?) : DbState
    data class Error(val message: String) : DbState
}

data class AirportDetail(
    val ident: String,
    val airport: Airport? = null,
    val runways: List<Runway> = emptyList(),
    val frequencies: List<Frequency> = emptyList(),
    val nearby: List<Pair<Airport, Double>> = emptyList(),
    val navaids: List<Pair<Navaid, Double>> = emptyList(),
    val weather: WeatherBundle? = null,
    val nearbyMetars: Map<String, Metar> = emptyMap(),
    /** SIGMET obejmujące lotnisko lub do 50 NM od niego, z odległością (0 = nad lotniskiem). */
    val sigmets: List<Pair<Sigmet, Double>> = emptyList(),
    val pireps: List<Pirep> = emptyList(),
    val aloft: WindsAloft? = null,
    /** Dane z bazy MSFS (pasy z ILS, częstotliwości, procedury) — z pamięci telefonu lub z Link. */
    val nav: AirportNav? = null,
    val navLoading: Boolean = false,
    val loading: Boolean = true,
    val error: String? = null,
)

sealed interface UpdateState {
    data object Idle : UpdateState
    data object Checking : UpdateState
    data object UpToDate : UpdateState
    data class Available(val info: UpdateInfo) : UpdateState
    data class Downloading(val info: UpdateInfo, val progress: Float) : UpdateState
    data class Ready(val info: UpdateInfo, val file: File) : UpdateState
    data class Error(val message: String) : UpdateState
}

sealed interface NearMe {
    data object Idle : NearMe
    data object Locating : NearMe
    /** [aircraft] = lista wokół samolotu z symulatora (zamiast lokalizacji telefonu). */
    data class Found(val airports: List<Pair<Airport, Double>>, val metars: Map<String, Metar>, val aircraft: Boolean = false, val loaded: Boolean = true) : NearMe
    data class Failed(val message: String) : NearMe
}

class MainViewModel(app: Application) : AndroidViewModel(app) {
    private val db = AirportDb(app)
    private val prefs = Prefs(app)

    val settings: StateFlow<Settings> = prefs.settings.stateIn(viewModelScope, SharingStarted.Eagerly, Settings())
    /** Ustawienia wczytane z dysku — do tego czasu [settings] ma wartości domyślne (np. welcomeShown = false). */
    val settingsLoaded: StateFlow<Boolean> = prefs.settings.map { true }.stateIn(viewModelScope, SharingStarted.Eagerly, false)

    /** Aktywacja kodem z maila; utrata dostępu kończy zapis lotu (trafia do dziennika) i rozłącza symulator. */
    val access = com.freemetar.app.data.Access(app, viewModelScope) { onAccessLost() }

    private fun onAccessLost() {
        if (recorder.recording) stopRecording()
        linkDisconnect()
    }

    private val flightLogStore = FlightLogStore(app)

    private val _db = MutableStateFlow<DbState>(DbState.Idle)
    val dbState = _db.asStateFlow()

    private val _favMetars = MutableStateFlow<Map<String, Metar>>(emptyMap())
    val favMetars = _favMetars.asStateFlow()
    private val _favLoading = MutableStateFlow(false)
    val favLoading = _favLoading.asStateFlow()

    private val _search = MutableStateFlow<List<Airport>>(emptyList())
    val search = _search.asStateFlow()

    private val _detail = MutableStateFlow<AirportDetail?>(null)
    val detail = _detail.asStateFlow()

    private var refreshJob: Job? = null

    private val _update = MutableStateFlow<UpdateState>(UpdateState.Idle)
    val update = _update.asStateFlow()

    // Zapowiedzi głosowe: ustawienia w Prefs, zasilane stanem z symulatora (startLinkWatchers)
    private val callouts = com.freemetar.app.data.Callouts(app)
    val calloutsEnabled = settings.map { it.calloutsEnabled }.stateIn(viewModelScope, SharingStarted.Eagerly, false)
    val enabledCallouts = settings.map { it.enabledCallouts }.stateIn(viewModelScope, SharingStarted.Eagerly, Settings().enabledCallouts)
    val calloutsSpeechRate = settings.map { it.calloutsSpeechRate }.stateIn(viewModelScope, SharingStarted.Eagerly, 1.0f)

    // Checklists
    private val checklistsManager = com.freemetar.app.data.ChecklistsManager(app)
    private val _currentChecklists = MutableStateFlow<com.freemetar.app.data.AircraftChecklists?>(null)
    val currentChecklists = _currentChecklists.asStateFlow()

    /** Dialog o nowej wersji pokazujemy raz na uruchomienie. */
    private val _updatePromptDismissed = MutableStateFlow(false)
    val updatePromptDismissed = _updatePromptDismissed.asStateFlow()

    /** Krótki komunikat dla użytkownika (ocena lądowania, błędy) — pokazywany jako pasek u dołu ekranu Lot. */
    private val _flightMessage = MutableStateFlow<String?>(null)
    val flightMessage = _flightMessage.asStateFlow()

    fun consumeFlightMessage() { _flightMessage.value = null }

    // ---------- OpenTakeoff Link (MSFS) ----------

    val link = LinkClient(app, prefs.linkTokens)
    val linkStatus = link.status
    val linkServers = link.servers
    val flightState = link.state
    val nav = NavRepository(link, NavDataStore(app))
    private val recorder = FlightRecorder(
        nearestAirport = { lat, lon -> db.nearby(lat, lon, radiusNm = 5.0, limit = 1).firstOrNull()?.first?.ident },
        // Progi pasów lotnisk do 5 NM od przyziemienia (OurAirports: współrzędne progów i kursy rzeczywiste)
        runwaysNear = { lat, lon ->
            db.nearby(lat, lon, radiusNm = 5.0, limit = 3).flatMap { (a, _) ->
                db.runways(a.ident).flatMap { rw ->
                    listOf(rw.le, rw.he).mapNotNull { e ->
                        val tLat = e.lat ?: return@mapNotNull null
                        val tLon = e.lon ?: return@mapNotNull null
                        val hdg = com.freemetar.app.domain.Wind.headingOf(e.ident, e.headingTrue) ?: return@mapNotNull null
                        com.freemetar.app.domain.RunwayGeom("${a.ident} ${e.ident}", tLat, tLon, hdg, rw.lengthFt?.toDouble())
                    }
                }
            }
        },
    )
    private var announcedLanding: com.freemetar.app.domain.LandingReport? = null
    private val _flightLogs = MutableStateFlow<List<FlightLog>>(emptyList())
    val flightLogs = _flightLogs.asStateFlow()
    private val _track = MutableStateFlow<List<TrackPoint>>(emptyList())
    /** Tor bieżącego lotu (do rysowania na mapie). */
    val track = _track.asStateFlow()
    private var userDisconnected = false

    /** Odkrywanie działa, gdy ekran Lot lub Mapa jest widoczny; znany komputer łączy się sam. */
    fun startLinkDiscovery() {
        link.startDiscovery()
    }

    fun stopLinkDiscovery() = link.stopDiscovery()

    fun linkConnect(ip: String, port: Int = 47810, code: String? = null) {
        userDisconnected = false
        link.connect(ip, port, code)
    }

    fun linkDisconnect() {
        userDisconnected = true
        link.disconnect()
    }

    /** Tor lotu jako GPX 1.1 (do Google Earth, Garmin, Strava i innych). */
    fun exportFlightGpx(ctx: android.content.Context, f: FlightLog, uri: Uri) = viewModelScope.launch {
        runCatching {
            kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) {
                ctx.contentResolver.openOutputStream(uri, "wt")!!.bufferedWriter().use { w -> w.write(com.freemetar.app.data.link.FlightExport.gpx(f)) }
            }
        }.onSuccess { _flightMessage.value = loc("main_view_model.flight_track_saved_as_gpx") }
            .onFailure { _flightMessage.value = loc("main_view_model.file_not_saved", it.message) }
    }

    /** Cały dziennik jako GPX: jeden ślad na lot, do otwarcia w innych programach. */
    fun exportAllGpx(ctx: android.content.Context, uri: Uri) = viewModelScope.launch {
        val flights = _flightLogs.value
        runCatching {
            kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) {
                ctx.contentResolver.openOutputStream(uri, "wt")!!.bufferedWriter().use { com.freemetar.app.data.link.FlightExport.gpx(flights, it) }
            }
        }.onSuccess { _flightMessage.value = loc("main_view_model.exported", flightCount(flights.size), flights.size) }
            .onFailure { _flightMessage.value = loc("main_view_model.file_not_saved", it.message) }
    }

    /** Wszystkie loty w jednym pliku .oab (gzip) — kopia zapasowa albo przeniesienie na inny telefon. */
    fun exportFlightArchive(ctx: android.content.Context, uri: Uri) = viewModelScope.launch {
        runCatching {
            kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) {
                ctx.contentResolver.openOutputStream(uri, "wt")!!.use { com.freemetar.app.data.link.FlightArchive.encodeTo(it, _flightLogs.value) }
            }
        }.onSuccess { _flightMessage.value = loc("main_view_model.exported", flightCount(_flightLogs.value.size), _flightLogs.value.size) }
            .onFailure { _flightMessage.value = loc("main_view_model.file_not_saved", it.message) }
    }

    /**
     * Import archiwum .oab, starego flights.json albo dziennika z innego programu (Volanta, SimToolkitPro:
     * CSV, JSON, GPX, ZIP); loty o tym samym id nie są dublowane.
     */
    fun importFlightArchive(ctx: android.content.Context, uri: Uri) = viewModelScope.launch {
        runCatching {
            kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) {
                val bytes = ctx.contentResolver.openInputStream(uri)!!.use { it.readBytes() }
                runCatching { com.freemetar.app.data.link.FlightArchive.decode(bytes).also { require(it.isNotEmpty()) } to "" }.getOrElse {
                    com.freemetar.app.data.LogbookImporter(
                        find = { code -> db.airport(code)?.let { a -> com.freemetar.app.data.LogbookImporter.Place(a.ident, a.lat, a.lon) } },
                        near = { lat, lon -> db.nearby(lat, lon, radiusNm = 10.0, limit = 1).firstOrNull()?.first?.ident },
                    ).decode(bytes).let { r ->
                        r.flights to when {
                            r.noAirport > 0 && !db.isLoaded -> " " + loc("main_view_model.import_no_airport_db")
                            r.noDate + r.noAirport > 0 -> " " + loc("main_view_model.import_unusable", r.noDate, r.noAirport)
                            else -> ""
                        }
                    }
                }
            }
        }.onSuccess { (incoming, note) ->
            val before = _flightLogs.value.size
            _flightLogs.value = com.freemetar.app.data.link.FlightArchive.merge(_flightLogs.value, incoming)
            flightLogStore.save(_flightLogs.value)
            val added = _flightLogs.value.size - before
            _flightMessage.value = loc("main_view_model.imported_already_saved_skipped", flightCount(added), incoming.size - added, added) + note
        }.onFailure { _flightMessage.value = loc("main_view_model.this_isn_t_an_opentakeoff_flight") }
    }

    /** Stan zapisu lotu do kokpitu: nagrywa (od kiedy) albo wstrzymany po ręcznym zakończeniu. */
    data class RecordingInfo(val recording: Boolean = false, val startedAt: Long? = null, val held: Boolean = false, val startFuelKg: Double? = null)
    private val _recordingInfo = MutableStateFlow(RecordingInfo())
    val recordingInfo = _recordingInfo.asStateFlow()
    private fun publishRecording() {
        _recordingInfo.value = RecordingInfo(recorder.recording, recorder.startedAt, recorder.holdUntilGround, recorder.startFuelKg)
        recorder.startedAt?.let(::adoptMapTools)
        // Powiadomienie usługi pokazuje, czy tor jest właśnie zapisywany
        if (link.status.value.let { it is LinkStatus.Connected || it is LinkStatus.Lost }) com.freemetar.app.data.link.FlightLinkService.update(getApplication(), recorder.recording)
    }

    /** Ręczne zakończenie zapisu bieżącego lotu — trafia do dziennika (jeśli trwał co najmniej 2 min). */
    fun stopRecording() {
        val log = recorder.stopByUser()
        if (log != null) saveFlight(log)
        else { _flightMessage.value = loc("main_view_model.recording_stopped_flights_under_2_min"); viewModelScope.launch { flightLogStore.clearDraft() } }
        _track.value = emptyList()
        publishRecording()
    }

    fun resumeRecording() { recorder.resume(); publishRecording() }

    private val _nearbyNav = MutableStateFlow<List<com.freemetar.app.data.nav.FixResult>>(emptyList())
    /** Lotniska, VOR, NDB i punkty trasy z bazy MSFS wokół samolotu — do mapy ND. */
    val nearbyNav = _nearbyNav.asStateFlow()

    private val _mapFlight = MutableStateFlow<String?>(null)
    /** Zapisany lot pokazywany na mapie (zamiast toru bieżącego lotu); null = brak. */
    val mapFlight = _mapFlight.asStateFlow()
    fun showFlightOnMap(id: String?) { _mapFlight.value = id }

    /**
     * Ustawienia mapy (warstwy, róża, radiale, kadr) — trzymane tu, a nie w ekranie, żeby po powrocie na mapę
     * działały dalej. [flight] = początek nagrania lotu, w którym je ustawiono; nowy lot zaczyna od domyślnych.
     */
    data class MapTools(
        val follow: Boolean = true,
        val showSigmets: Boolean = true,
        val showMetars: Boolean = true,
        val showRoute: Boolean = true,
        val showNav: Boolean = true,
        val showRose: Boolean = false,
        val radialMode: Boolean = false,
        val ref: com.freemetar.app.ui.screens.RefPoint? = null,
        val selRadial: Int? = null,
        val inbound: Boolean = true,
        val camera: org.maplibre.android.camera.CameraPosition? = null,
        val flight: Long? = null,
        /** Mapa lotniska (drogi kołowania, stanowiska) po przybliżeniu. */
        val showLayout: Boolean = true,
        /** Tryb kołowania: na ziemi poniżej ok. 40 kt mapa sama przybliża się do lotniska. */
        val taxiMode: Boolean = true,
        /** Pierścienie 5, 10 i 20 NM wokół samolotu. */
        val showRings: Boolean = false,
        /** Ruch i kontrolerzy VATSIM/IVAO; domyślnie wyłączone, bo dane obu sieci to kilka MB na minutę. */
        val showTraffic: Boolean = false,
        /** Karta trasy kołowania. */
        val taxiOpen: Boolean = false,
        val taxiText: String = "",
        val taxiRoute: com.freemetar.app.domain.TaxiRoute? = null,
        val taxiError: String? = null,
    )
    private val _mapTools = MutableStateFlow(MapTools())
    val mapTools = _mapTools.asStateFlow()
    fun updateMapTools(f: (MapTools) -> MapTools) = _mapTools.update { t ->
        f(t).let { n -> if (n == t) t else n.copy(flight = recorder.startedAt) }
    }
    /** Nowe nagranie: ustawienia z poprzedniego lotu wracają do domyślnych, ustawione przed startem przechodzą na ten lot. */
    private fun adoptMapTools(startedAt: Long) = _mapTools.update { t ->
        when (t.flight) {
            startedAt -> t
            null -> t.copy(flight = startedAt)
            else -> MapTools(camera = t.camera, flight = startedAt)
        }
    }
    /** Kadr nie zmienia lotu, do którego należą ustawienia. */
    fun saveMapCamera(cp: org.maplibre.android.camera.CameraPosition) = _mapTools.update { it.copy(camera = cp) }

    /** Rozmiar archiwum lotów na dysku (do pokazania w ustawieniach). */
    fun flightArchiveBytes(): Long = flightLogStore.sizeBytes()

    fun deleteFlightLog(id: String) = viewModelScope.launch {
        _flightLogs.value = _flightLogs.value.filterNot { it.id == id }
        flightLogStore.save(_flightLogs.value)
        flightLogStore.addDeleted(listOf(id))
    }

    private val _syncing = MutableStateFlow(false)
    /** Trwa synchronizacja dziennika z komputerem. */
    val syncing = _syncing.asStateFlow()
    private var syncedThisConnection = false
    private var legacyHintShown = false

    /** Czy połączony komputer obsługuje synchronizację dziennika (OpenTakeoff na Windows). */
    fun canSyncLogbook(): Boolean = link.status.value is LinkStatus.Connected && "logbook_sync" in link.features

    /** Wymiana lotów z programem OpenTakeoff na komputerze (w obie strony, bez dubli). */
    fun syncLogbook(manual: Boolean = true) = viewModelScope.launch {
        if (_syncing.value) return@launch
        if (!canSyncLogbook()) {
            if (manual) _flightMessage.value = loc("logbook_sync.needs_windows_app")
            return@launch
        }
        val target = link.syncTarget() ?: return@launch
        _syncing.value = true
        val before = _flightLogs.value
        runCatching {
            com.freemetar.app.data.link.LogbookSync.run(target.first, target.second, target.third, link.device, before, flightLogStore.deletedIds())
        }.onSuccess { r ->
            if (r.sent + r.received + r.removed > 0 || manual) {
                // Lot zapisany w trakcie synchronizacji nie może przepaść
                val addedMeanwhile = _flightLogs.value.filter { n -> before.none { it.id == n.id } }
                _flightLogs.value = com.freemetar.app.data.link.FlightArchive.merge(r.flights, addedMeanwhile)
                flightLogStore.save(_flightLogs.value)
                _flightMessage.value = loc("logbook_sync.done", r.sent, r.received) + (if (r.removed > 0) " " + loc("logbook_sync.removed", r.removed) else "")
            }
        }.onFailure { if (manual) _flightMessage.value = loc("logbook_sync.failed", it.message) }
        _syncing.value = false
    }

    /** Ręczny znacznik w trwającym nagraniu (przycisk w kokpicie) — z czasem od startu w opisie. */
    fun markLive() {
        val started = recorder.startedAt
        val label = loc("common.marker") + (started?.let { " " + "%d:%02d".format((System.currentTimeMillis() - it) / 60_000, (System.currentTimeMillis() - it) / 1000 % 60) } ?: "")
        _flightMessage.value = if (recorder.mark(label)) loc("main_view_model.marker_added_edit_its_note_in")
        else loc("main_view_model.markers_can_be_added_while_a")
    }

    private fun updateFlight(id: String, change: (FlightLog) -> FlightLog) = viewModelScope.launch {
        _flightLogs.value = _flightLogs.value.map { if (it.id == id) change(it) else it }
        flightLogStore.save(_flightLogs.value)
    }

    /** Znacznik w zapisanym locie (z odtwarzania); ten sam czas zastępuje poprzedni opis. */
    fun setFlightMarker(id: String, t: Long, label: String) = updateFlight(id) { f ->
        f.copy(markers = (f.markers.filterNot { it.t == t } + com.freemetar.app.data.link.FlightMarker(t, label)).sortedBy { it.t })
    }

    fun deleteFlightMarker(id: String, t: Long) = updateFlight(id) { f -> f.copy(markers = f.markers.filterNot { it.t == t }) }

    fun setFlightScenario(id: String, scenario: String?) = updateFlight(id) { it.copy(scenario = scenario) }

    private fun saveFlight(log: FlightLog?) {
        log ?: return
        viewModelScope.launch {
            // Ten sam id co szkic — wpis końcowy zastępuje szkic, nie dubluje go
            _flightLogs.value = listOf(log) + _flightLogs.value.filterNot { it.id == log.id }
            // Szkic znika dopiero po udanym zapisie, inaczej przerwany zapis gubiłby lot
            flightLogStore.save(_flightLogs.value)
            flightLogStore.clearDraft()
            val route = "${log.from ?: "?"} → ${log.to ?: "?"}"
            _flightMessage.value = loc("main_view_model.flight_saved_min", route, log.durationMin)
        }
    }

    private fun startLinkWatchers() {
        viewModelScope.launch {
            val logs = flightLogStore.load()
            // Lot przerwany zamknięciem aplikacji: szkic trafia do dziennika
            val draft = flightLogStore.takeDraft()
            _flightLogs.value = if (draft != null && logs.none { it.id == draft.id }) listOf(draft) + logs else logs
            if (draft != null) { flightLogStore.save(_flightLogs.value); flightLogStore.clearDraft() }
        }
        // Szkic trwającego lotu co 30 s; po 60 s bez danych z symulatora lot jest zamykany i zapisywany
        viewModelScope.launch {
            var noDataSince: Long? = null
            while (true) {
                kotlinx.coroutines.delay(30_000)
                if (recorder.recording) {
                    recorder.snapshot()?.let { flightLogStore.saveDraft(it) }
                    if (link.state.value == null) {
                        val since = noDataSince ?: System.currentTimeMillis().also { noDataSince = it }
                        // Zerwane Wi-Fi (np. po zablokowaniu telefonu) z trwającym ponownym łączeniem: dłużej czekamy na powrót
                        val limitMs = if (link.status.value is LinkStatus.Lost) 10 * 60_000 else 60_000
                        if (System.currentTimeMillis() - since >= limitMs) { saveFlight(recorder.finish()); noDataSince = null }
                    } else noDataSince = null
                } else noDataSince = null
            }
        }
        viewModelScope.launch { settings.collect { recorder.intervalMs = it.recordIntervalMs.toLong().coerceIn(250, 10_000) } }
        // Lotniska i pomoce nawigacyjne z MSFS wokół samolotu (do ND): po ~10 NM lotu albo co 3 min
        viewModelScope.launch {
            var lastLat = Double.NaN; var lastLon = Double.NaN; var lastAt = 0L
            while (true) {
                val st = link.state.value
                val lat = st?.position?.lat; val lon = st?.position?.lon
                if (lat != null && lon != null && nav.connected) {
                    val moved = lastLat.isNaN() || com.freemetar.app.domain.Geo.distanceNm(lastLat, lastLon, lat, lon) > 10
                    if (moved || System.currentTimeMillis() - lastAt > 180_000) {
                        findNearAircraft(lat, lon)
                        val found = nav.nearby(lat, lon, 80)
                        if (found.isNotEmpty() || moved) _nearbyNav.value = found
                        lastLat = lat; lastLon = lon; lastAt = System.currentTimeMillis()
                    }
                } else if (st == null) {
                    lastLat = Double.NaN
                    // Bez symulatora wracamy do lokalizacji telefonu
                    if ((_nearMe.value as? NearMe.Found)?.aircraft == true) _nearMe.value = NearMe.Idle
                } else if (lat != null && lon != null && (_nearMe.value as? NearMe.Found)?.aircraft != true) {
                    // Połączony bez MSFS-owych danych nawigacyjnych (np. symulacja) — lista lotnisk i tak wokół samolotu
                    findNearAircraft(lat, lon); lastLat = lat; lastLon = lon; lastAt = System.currentTimeMillis()
                }
                kotlinx.coroutines.delay(15_000)
            }
        }
        viewModelScope.launch {
            settings.map { listOf(it.calloutsEnabled, it.enabledCallouts, it.calloutsSpeechRate) }.distinctUntilChanged().collect {
                val st = settings.value
                callouts.configure(st.calloutsEnabled, st.enabledCallouts, st.calloutsSpeechRate)
            }
        }
        viewModelScope.launch {
            link.state.collect { st ->
                if (st != null) {
                    callouts.update(st)
                    saveFlight(recorder.onState(st))
                    if (recorder.recording != _recordingInfo.value.recording || recorder.holdUntilGround != _recordingInfo.value.held) publishRecording()
                    // Kopia toru tylko po dojściu nowego punktu, nie przy każdym stanie z Link
                    if (recorder.recording && recorder.pointCount != _track.value.size) _track.value = recorder.currentTrack
                    // Ocena zaraz po przyziemieniu — nie trzeba czekać na koniec lotu
                    recorder.lastLanding?.takeIf { it !== announcedLanding }?.let { l ->
                        announcedLanding = l
                        _flightMessage.value = loc("main_view_model.landing_100_ft_min", l.score, l.gradeText.lowercase(), l.vsFpm) + (l.runway?.let { ", $it" } ?: "")
                    }
                }
            }
        }
        viewModelScope.launch {
            link.status.collect { s ->
                if (s !is LinkStatus.Connected && s !is LinkStatus.Lost) {
                    saveFlight(recorder.finish())
                    com.freemetar.app.data.link.FlightLinkService.stop(getApplication())
                } else com.freemetar.app.data.link.FlightLinkService.update(getApplication(), recorder.recording)
            }
        }
        // Po połączeniu z komputerem: synchronizacja dziennika (OpenTakeoff na Windows) albo podpowiedź o nowym programie
        viewModelScope.launch {
            link.status.collect { s ->
                if (s is LinkStatus.Connected) {
                    if ("logbook_sync" in link.features) {
                        if (!syncedThisConnection) { syncedThisConnection = true; syncLogbook(manual = false) }
                    } else if (!legacyHintShown) {
                        legacyHintShown = true
                        _flightMessage.value = loc("logbook_sync.legacy_link")
                    }
                } else if (s is LinkStatus.Idle) syncedThisConnection = false
            }
        }
        // Po połączeniu z MSFS: dane nawigacyjne lotnisk trasy, ulubionych i otwartego briefingu
        viewModelScope.launch {
            link.status.collect { s ->
                if (s is LinkStatus.Connected && s.source == "msfs" || s is LinkStatus.Connected && s.source == "simulation") {
                    val ids = buildList {
                        _detail.value?.ident?.let(::add)
                        addAll(settings.value.favorites.take(6))
                    }.distinct()
                    ids.forEach { id -> runCatching { nav.airport(id) } }
                    _detail.value?.ident?.let { id ->
                        val cached = nav.cached(id)
                        _detail.update { d -> if (d?.ident == id) d.copy(nav = cached) else d }
                    }
                }
            }
        }
        // Automatyczne połączenie z komputerem, z którym telefon już się sparował
        viewModelScope.launch {
            link.servers.collect { list ->
                val last = prefs.lastLinkIp() ?: return@collect
                if (!userDisconnected && link.status.value is LinkStatus.Idle) {
                    list.firstOrNull { it.ip == last }?.let { link.connect(it.ip, it.port) }
                }
            }
        }
    }

    override fun onCleared() {
        callouts.shutdown()
        saveFlight(recorder.finish())
        link.disconnect()
        link.stopDiscovery()
        com.freemetar.app.data.link.FlightLinkService.stop(getApplication())
        super.onCleared()
    }

    private val _nearMe = MutableStateFlow<NearMe>(NearMe.Idle)
    val nearMe = _nearMe.asStateFlow()

    init {
        access.start()
        loadDb(force = false)
        startLinkWatchers()
        startAutoRefresh()
        checkForUpdate(silent = true)
        // Lista ulubionych zmieniona (dodanie, usunięcie) → pobierz brakujące METAR-y
        viewModelScope.launch {
            prefs.settings.map { it.favorites.toSet() }.distinctUntilChanged().collect { refreshFavorites() }
        }
    }

    /** Najbliższe lotniska z kodem ICAO (lądowiska typu „PL-0250” nie mają pogody ani odpowiednika w symulatorze). */
    private fun nearIcao(lat: Double, lon: Double) =
        db.nearby(lat, lon, radiusNm = 120.0, limit = 30).filter { (a, _) -> a.ident.length == 4 && a.ident.all { it.isLetter() } }.take(8)

    /** Lotniska najbliżej samolotu w symulatorze — zastępują listę „w pobliżu Ciebie”, dopóki jest połączenie. */
    private fun findNearAircraft(lat: Double, lon: Double) = viewModelScope.launch {
        if (!db.isLoaded) return@launch
        val list = nearIcao(lat, lon)
        val old = (_nearMe.value as? NearMe.Found)?.takeIf { it.aircraft }?.metars.orEmpty()
        _nearMe.value = NearMe.Found(list, old, aircraft = true, loaded = old.isNotEmpty())
        _nearMe.value = NearMe.Found(list, metarsFor(list.map { it.first.ident }), aircraft = true)
    }

    /** Lotniska najbliżej użytkownika (wymaga zgody na przybliżoną lokalizację). */
    fun findNearMe() = viewModelScope.launch {
        _nearMe.value = NearMe.Locating
        val pos = runCatching { Locator.locate(getApplication()) }.getOrNull()
        if (pos == null) {
            _nearMe.value = NearMe.Failed(loc("main_view_model.could_not_determine_your_position_turn"))
            return@launch
        }
        if (!db.isLoaded) {
            _nearMe.value = NearMe.Failed(loc("main_view_model.the_airport_database_is_still_loading"))
            return@launch
        }
        val list = nearIcao(pos.latitude, pos.longitude)
        _nearMe.value = NearMe.Found(list, emptyMap(), loaded = false)
        val metars = metarsFor(list.map { it.first.ident })
        _nearMe.value = NearMe.Found(list, metars)
    }

    fun checkForUpdate(silent: Boolean = false) = viewModelScope.launch {
        if (_update.value is UpdateState.Downloading) return@launch
        _update.value = UpdateState.Checking
        _update.value = try {
            Updater.check()?.let { UpdateState.Available(it) } ?: UpdateState.UpToDate
        } catch (e: Exception) {
            // Przy starcie brak sieci nie jest powodem do komunikatu
            if (silent) UpdateState.Idle else UpdateState.Error(e.message ?: loc("main_view_model.could_not_check_for_updates"))
        }
    }

    fun downloadUpdate(info: UpdateInfo) = viewModelScope.launch {
        _update.value = UpdateState.Downloading(info, 0f)
        _update.value = try {
            val file = Updater.download(getApplication(), info) { p ->
                _update.value = UpdateState.Downloading(info, p)
            }
            UpdateState.Ready(info, file)
        } catch (e: Exception) {
            UpdateState.Error(loc("main_view_model.download_failed", e.message))
        }
    }

    fun dismissUpdatePrompt() { _updatePromptDismissed.value = true }

    fun loadDb(force: Boolean) = viewModelScope.launch {
        try {
            _db.value = DbState.Loading(loc("main_view_model.preparing_the_airport_database"))
            db.ensureDownloaded(force) { _db.value = DbState.Loading(it) }
            _db.value = DbState.Loading(loc("main_view_model.indexing"))
            db.load()
            _db.value = DbState.Ready(db.airportCount, db.lastUpdated())
            _detail.value?.let { open(it.ident) }
        } catch (e: Exception) {
            _db.value = DbState.Error(e.message ?: loc("main_view_model.could_not_download_the_airport_database"))
        }
    }

    fun airportName(ident: String): String? = db.airport(ident)?.name
    fun airport(ident: String): Airport? = db.airport(ident)

    suspend fun metarsFor(ids: List<String>): Map<String, Metar> =
        runCatching { WeatherApi.metars(ids) }.getOrDefault(emptyList()).associateBy { it.station }

    fun refreshFavorites() = viewModelScope.launch {
        _favLoading.value = true
        try {
            val favs = prefs.settings.first().favorites
            _favMetars.value = WeatherApi.metars(favs).associateBy { it.station }
        } catch (_: Exception) {
        } finally {
            _favLoading.value = false
        }
    }

    private fun startAutoRefresh() {
        refreshJob?.cancel()
        refreshJob = viewModelScope.launch {
            while (isActive) {
                delay(5 * 60 * 1000L)
                if (settings.value.autoRefresh) {
                    refreshFavorites()
                    _detail.value?.let { refreshWeather(it.ident) }
                }
            }
        }
    }

    fun onQuery(q: String) {
        _search.value = if (db.isLoaded) db.search(q) else emptyList()
    }

    fun open(identRaw: String) {
        val ident = identRaw.uppercase().trim()
        val a = db.airport(ident)
        val key = a?.ident ?: ident
        _detail.value = AirportDetail(
            ident = key,
            airport = a,
            runways = db.runways(key),
            frequencies = db.frequencies(key),
            nearby = a?.let { db.nearby(it.lat, it.lon, exclude = key) }.orEmpty(),
            navaids = a?.let { db.navaidsNear(it.lat, it.lon) }.orEmpty(),
            weather = _detail.value?.takeIf { it.ident == key }?.weather,
        )
        viewModelScope.launch { prefs.addRecent(key) }
        refreshWeather(key)
        loadNav(key, refresh = false)
    }

    /** Dane nawigacyjne MSFS dla briefingu: najpierw kopia lokalna, potem (po połączeniu) pobranie brakujących. */
    fun loadNav(icao: String, refresh: Boolean) = viewModelScope.launch {
        val cached = nav.cached(icao)
        _detail.update { if (it?.ident == icao) it.copy(nav = cached, navLoading = nav.connected) else it }
        val fresh = runCatching { nav.airport(icao, refresh) }.getOrNull()
        _detail.update { if (it?.ident == icao) it.copy(nav = fresh ?: it.nav, navLoading = false) else it }
    }

    fun refreshWeather(ident: String) = viewModelScope.launch {
        _detail.update { it?.copy(loading = true, error = null) }
        try {
            // Osobny zakres: błąd w async uruchomionym wprost w launch zamyka aplikację mimo catch poniżej
            val bundle = coroutineScope {
                val hist = async { WeatherApi.metars(listOf(ident), hours = 12) }
                val taf = async { runCatching { WeatherApi.taf(ident) }.getOrNull() }
                val history = hist.await().sortedByDescending { it.obsTimeEpoch }
                WeatherBundle(history.firstOrNull(), history, taf.await(), System.currentTimeMillis())
            }
            _detail.update { if (it?.ident == ident) it.copy(weather = bundle, loading = false) else it }
            // Pogoda na lotniskach w pobliżu — jedna paczka
            val near = _detail.value?.nearby?.map { it.first.ident }.orEmpty()
            if (near.isNotEmpty()) {
                val m = runCatching { WeatherApi.metars(near) }.getOrDefault(emptyList()).associateBy { it.station }
                _detail.update { if (it?.ident == ident) it.copy(nearbyMetars = m) else it }
            }
            loadHazardsAndAloft(ident)
        } catch (e: Exception) {
            _detail.update { if (it?.ident == ident) it.copy(loading = false, error = e.message ?: loc("main_view_model.network_error")) else it }
        }
    }

    /** Zagrożenia (SIGMET, PIREP) i wiatr na wysokościach — dodatki do briefingu, ich brak nie jest błędem. */
    private suspend fun loadHazardsAndAloft(ident: String) = coroutineScope {
        val a = _detail.value?.airport
        val p = a?.let { LatLon(it.lat, it.lon) }
            ?: _detail.value?.weather?.metar?.let { m -> m.lat?.let { la -> m.lon?.let { lo -> LatLon(la, lo) } } }
            ?: return@coroutineScope
        val sig = async { runCatching { WeatherApi.sigmets() }.getOrDefault(emptyList()) }
        val pir = async { runCatching { WeatherApi.pireps(ident) }.getOrDefault(emptyList()) }
        val alo = async { runCatching { OpenMeteo.fetch(p.lat, p.lon) }.getOrNull() }
        val near = sig.await().map { it to it.distanceNm(p) }.filter { it.second <= 50 }.sortedBy { it.second }
        val reports = pir.await().sortedByDescending { it.obsTime }.take(15)
        val aloft = alo.await()
        _detail.update { if (it?.ident == ident) it.copy(sigmets = near, pireps = reports, aloft = aloft) else it }
    }

    // ---------- mapa ----------

    private val _mapMetars = MutableStateFlow<List<Metar>>(emptyList())
    val mapMetars = _mapMetars.asStateFlow()
    private val _mapSigmets = MutableStateFlow<List<Sigmet>>(emptyList())
    val mapSigmets = _mapSigmets.asStateFlow()
    private var mapJob: Job? = null

    /** Pogoda dla widocznego obszaru mapy; wywoływane po zatrzymaniu kamery. Pomija zbyt duże obszary (limit 400 stacji). */
    fun loadMapArea(south: Double, west: Double, north: Double, east: Double) {
        mapJob?.cancel()
        mapJob = viewModelScope.launch {
            delay(350) // odbicie: szybkie przesuwanie mapy nie robi serii zapytań
            if (north - south > 25 || east - west > 40) return@launch
            runCatching { WeatherApi.metarsInBox(south, west, north, east) }.onSuccess { _mapMetars.value = it }
            if (_mapSigmets.value.isEmpty()) runCatching { WeatherApi.sigmets() }.onSuccess { _mapSigmets.value = it }
        }
    }

    private val _traffic = MutableStateFlow(com.freemetar.app.data.NetTraffic())
    val traffic = _traffic.asStateFlow()

    /** Lotniska z obsadzoną kontrolą albo ATIS: (lotnisko, stanowiska od ATIS do zbliżania). */
    fun staffedAirports(t: com.freemetar.app.data.NetTraffic): List<Pair<Airport, List<com.freemetar.app.data.NetStation>>> =
        t.stations.groupBy { it.airport!! }.mapNotNull { (id, list) -> db.airport(id)?.let { a -> a to list.sortedBy { it.order } } }

    /** Odświeża ruch co minutę, dopóki trwa wywołujący (mapa widoczna, warstwa włączona). Dane starsze niż 5 minut znikają. */
    suspend fun pollTraffic() {
        var loadedAt = 0L
        while (true) {
            try {
                _traffic.value = com.freemetar.app.data.OnlineTraffic.fetch()
                loadedAt = System.currentTimeMillis()
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (_: Exception) {
                if (System.currentTimeMillis() - loadedAt > 5 * 60_000) _traffic.value = com.freemetar.app.data.NetTraffic()
            }
            delay(60_000)
        }
    }

    // ---------- mapy lotnisk i kołowanie ----------

    /** Mapy lotnisk z OpenStreetMap wczytane do pamięci (ident → mapa). */
    val airportLayouts = com.freemetar.app.data.AirportLayouts.layouts
    private val layoutDir by lazy { File(getApplication<Application>().filesDir, "airport-layouts") }

    /** Mapa jest blisko ziemi: wczytaj mapy lotnisk w pobliżu punktu (najwyżej trzech). */
    fun requestLayouts(lat: Double, lon: Double, zoom: Double) {
        if (zoom < 12.5 || !_mapTools.value.showLayout) return
        val radius = if (zoom >= 14) 3.0 else 6.0
        db.nearby(lat, lon, radius, 3).forEach { (a, _) ->
            val rw = db.runways(a.ident)
            if (rw.isNotEmpty()) com.freemetar.app.data.AirportLayouts.ensure(viewModelScope, layoutDir, a, rw)
        }
    }

    /** Mapa lotniska, na którym leży punkt (do 6 km od środka danych). */
    fun layoutAt(lat: Double, lon: Double): com.freemetar.app.domain.AirportLayout? =
        airportLayouts.value.values
            .mapNotNull { l -> l.center?.let { c -> l to com.freemetar.app.domain.Geo.distanceNm(lat, lon, c.lat, c.lon) } }
            .filter { it.second < 3.3 && !it.first.isEmpty }
            .minByOrNull { it.second }?.first

    /** Liczy trasę kołowania od samolotu (bez niego — od [fromLat]/[fromLon], np. środka mapy). */
    fun planTaxi(text: String, fromLat: Double, fromLon: Double) {
        val pos = flightState.value?.position
        val la = pos?.lat ?: fromLat; val lo = pos?.lon ?: fromLon
        val layout = layoutAt(la, lo)
        if (layout == null) {
            updateMapTools { it.copy(taxiText = text, taxiRoute = null, taxiError = loc("taxi.no_layout")) }
            return
        }
        viewModelScope.launch {
            val r = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.Default) { layout.route(la, lo, text) }
            updateMapTools {
                when (r) {
                    is com.freemetar.app.domain.RouteResult.Ok -> it.copy(taxiText = text, taxiRoute = r.route, taxiError = null)
                    is com.freemetar.app.domain.RouteResult.Error -> it.copy(taxiText = text, taxiRoute = null, taxiError = r.message)
                }
            }
        }
    }

    fun clearTaxi() = updateMapTools { it.copy(taxiText = "", taxiRoute = null, taxiError = null) }

    /** Punkt startowy mapy: ostatnio otwarte lotnisko albo pierwsze ulubione. */
    fun mapHome(): LatLon? {
        val id = _detail.value?.ident ?: settings.value.favorites.firstOrNull() ?: return null
        return db.airport(id)?.let { LatLon(it.lat, it.lon) }
    }

    fun toggleFavorite(ident: String) = viewModelScope.launch {
        prefs.toggleFavorite(ident)
        refreshFavorites()
    }

    fun moveFavorite(ident: String, delta: Int) = viewModelScope.launch { prefs.moveFavorite(ident, delta) }
    fun clearRecent() = viewModelScope.launch { prefs.clearRecent() }
    fun setPressure(u: com.freemetar.app.data.PressureUnit) = viewModelScope.launch { prefs.setPressure(u) }
    fun setAlt(u: com.freemetar.app.data.AltUnit) = viewModelScope.launch { prefs.setAlt(u) }
    fun setLanguage(v: String) = viewModelScope.launch { prefs.setLanguage(v) }
    fun setAircraftProfile(p: com.freemetar.app.domain.AircraftProfile?) = viewModelScope.launch { prefs.setAircraftProfile(p?.name) }
    fun setControlMode(m: String) = viewModelScope.launch { prefs.setControlMode(m) }
    fun setFloatingControl(v: Boolean) = viewModelScope.launch { prefs.setFloatingControl(v) }
    fun setPinJumpBar(v: Boolean) = viewModelScope.launch { prefs.setPinJumpBar(v) }
    fun setHideStatusBar(v: Boolean) = viewModelScope.launch { prefs.setHideStatusBar(v) }
    fun setLeversLeft(v: Boolean) = viewModelScope.launch { prefs.setLeversLeft(v) }
    fun setTrackProfile(v: Boolean) = viewModelScope.launch { prefs.setTrackProfile(v) }
    fun setFloatingStyle(v: String) = viewModelScope.launch { prefs.setFloatingStyle(v) }
    fun setRecordInterval(ms: Int) = viewModelScope.launch { prefs.setRecordInterval(ms) }
    fun setTheme(m: com.freemetar.app.data.ThemeMode) = viewModelScope.launch { prefs.setTheme(m) }
    fun setAutoRefresh(v: Boolean) = viewModelScope.launch { prefs.setAutoRefresh(v) }
    fun setWelcomeShown() = viewModelScope.launch { prefs.setWelcomeShown(true) }

    // Callouts functions
    fun setCalloutsEnabled(enabled: Boolean) = viewModelScope.launch { prefs.setCalloutsEnabled(enabled) }
    fun toggleCallout(id: String, enabled: Boolean) = viewModelScope.launch { prefs.setCallout(id, enabled) }
    fun setCalloutsSpeechRate(rate: Float) = viewModelScope.launch { prefs.setCalloutsSpeechRate(rate) }

    // Checklists functions
    val checklistAircraft: List<Pair<String, String>> get() = checklistsManager.available

    /** Samolot z symulatora; bez połączenia zostaje ostatni wybrany ręcznie. */
    fun loadChecklistsForAircraft(aircraftTitle: String?) = viewModelScope.launch {
        if (aircraftTitle == null && _currentChecklists.value != null) return@launch
        _currentChecklists.value = checklistsManager.getChecklists(aircraftTitle)
    }

    fun pickChecklists(filename: String) = viewModelScope.launch {
        _currentChecklists.value = checklistsManager.load(filename)
    }
}
