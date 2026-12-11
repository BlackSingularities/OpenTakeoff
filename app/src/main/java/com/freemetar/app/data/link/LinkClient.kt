package com.freemetar.app.data.link

import com.freemetar.app.domain.loc

import android.content.Context
import android.net.wifi.WifiManager
import android.os.Build
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.InetSocketAddress
import java.net.SocketTimeoutException
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.TimeoutCancellationException
import kotlinx.coroutines.withTimeout
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import java.util.concurrent.atomic.AtomicLong

sealed interface LinkStatus {
    data object Idle : LinkStatus
    data class Connecting(val ip: String) : LinkStatus
    /** Serwer wymaga kodu parowania (pierwsze połączenie albo token unieważniony). */
    data class NeedsCode(val ip: String, val port: Int, val error: String? = null) : LinkStatus
    data class Connected(val ip: String, val server: String, val source: String?, val message: String?) : LinkStatus
    data class Lost(val ip: String, val reason: String) : LinkStatus
}

/** Zapis tokenu parowania (DataStore) — klient nie zna szczegółów przechowywania. */
interface LinkTokenStore {
    suspend fun token(ip: String): String?
    suspend fun saveToken(ip: String, token: String)
    suspend fun clearToken(ip: String)
}

/**
 * Klient OpenTakeoff Link: odkrywanie po UDP, parowanie, strumień `state`, komendy.
 * Po zerwaniu połączenia sam próbuje wrócić (co 3 s), dopóki użytkownik nie rozłączy.
 */
class LinkClient(private val context: Context, private val tokens: LinkTokenStore, private val deviceName: String = Build.MODEL ?: "Android") {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val http = OkHttpClient.Builder().pingInterval(0, TimeUnit.SECONDS).readTimeout(0, TimeUnit.SECONDS).build()

    private val _servers = MutableStateFlow<List<LinkServer>>(emptyList())
    val servers = _servers.asStateFlow()
    private val _status = MutableStateFlow<LinkStatus>(LinkStatus.Idle)
    val status = _status.asStateFlow()
    private val _state = MutableStateFlow<FlightState?>(null)
    val state = _state.asStateFlow()
    private val _checklists = MutableStateFlow<LinkChecklists?>(null)
    /** Checklista z komputera; null – brak połączenia albo zestawu dla samolotu. */
    val checklists = _checklists.asStateFlow()
    private val _lastError = MutableStateFlow<String?>(null)
    val lastError = _lastError.asStateFlow()
    // Każdy błąd z osobna (także powtórzony) — np. odmowa rozglądania, gdy okno MSFS nie jest aktywne
    private val _errors = MutableSharedFlow<String>(extraBufferCapacity = 8)
    val errors = _errors.asSharedFlow()
    var limits = Limits()
        private set
    /** Funkcje połączonego serwera z `hello_ok` (puste dla starego OpenTakeoff Link). */
    @Volatile var features: List<String> = emptyList()
        private set
    val device: String get() = deviceName

    /** Adres, port i token bieżącego serwera – do synchronizacji dziennika przez HTTP. */
    suspend fun syncTarget(): Triple<String, Int, String>? {
        val (ip, port) = target ?: return null
        val token = tokens.token(ip) ?: return null
        return Triple(ip, port, token)
    }

    private var socket: WebSocket? = null
    private var discoveryJob: Job? = null
    private var pingJob: Job? = null
    private var reconnectJob: Job? = null
    private var wantConnected = false
    private var target: Pair<String, Int>? = null
    private val ids = AtomicLong(1)
    private var lastStateAt = 0L
    @Volatile private var lastMessageAt = 0L

    // ---------- odkrywanie ----------

    fun startDiscovery() {
        if (discoveryJob?.isActive == true) return
        discoveryJob = scope.launch {
            val wifi = context.applicationContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager
            // Bez blokady multicastu wiele telefonów odrzuca pakiety broadcast przy wyłączonym ekranie Wi-Fi
            val lock = wifi?.createMulticastLock("openairbook-link")?.apply { setReferenceCounted(false); acquire() }
            try {
                DatagramSocket(null).use { sock ->
                    sock.reuseAddress = true
                    sock.broadcast = true
                    sock.soTimeout = 2500
                    sock.bind(InetSocketAddress(47811))
                    val buf = ByteArray(4096)
                    while (isActive) {
                        try {
                            val p = DatagramPacket(buf, buf.size)
                            sock.receive(p)
                            val a = runCatching { LinkJson.decodeFromString(Announce.serializer(), String(p.data, 0, p.length, Charsets.UTF_8)) }.getOrNull()
                            // Port 0 wysyła Link, gdy jego port był zajęty — taki serwer i tak nie przyjmie połączenia
                            if (a != null && a.type == "announce" && a.v == 1 && a.port in 1..65535) {
                                val ip = p.address?.hostAddress ?: a.ips.firstOrNull() ?: continue
                                val s = LinkServer(a.name, a.host ?: ip, ip, a.port, a.source, a.version, System.currentTimeMillis())
                                _servers.update { list -> (list.filterNot { it.ip == ip } + s).sortedBy { it.host } }
                            }
                        } catch (_: SocketTimeoutException) {
                        }
                        // Serwer, który nie ogłaszał się od 10 s, znika z listy
                        val now = System.currentTimeMillis()
                        _servers.update { list -> list.filter { now - it.lastSeen < 10_000 } }
                    }
                }
            } catch (e: Exception) {
                _lastError.value = loc("link_client.cannot_listen_on_the_network_udp", e.message)
            } finally {
                lock?.release()
            }
        }
    }

    fun stopDiscovery() { discoveryJob?.cancel(); discoveryJob = null }

    // ---------- połączenie ----------

    /** Łączy z serwerem; z kodem przy pierwszym parowaniu, bez kodu używa zapisanego tokenu. */
    fun connect(ip: String, port: Int = 47810, code: String? = null) {
        wantConnected = true
        target = ip to port
        reconnectJob?.cancel()
        open(ip, port, code)
    }

    fun disconnect() {
        wantConnected = false
        reconnectJob?.cancel()
        pingJob?.cancel()
        socket?.close(1000, loc("link_client.disconnected"))
        socket = null
        _status.value = LinkStatus.Idle
        _state.value = null
        _checklists.value = null
    }

    /**
     * [retry] = ponowna próba po zerwaniu: status zostaje [LinkStatus.Lost], bo „Connecting” oznacza dla aplikacji
     * nowe połączenie — zapis lotu by się zakończył, a usługa w tle (blokada Wi-Fi) zatrzymała.
     */
    private fun open(ip: String, port: Int, code: String?, retry: Boolean = false) {
        socket?.cancel()
        if (!retry) _status.value = LinkStatus.Connecting(ip)
        scope.launch {
            val token = if (code == null) tokens.token(ip) else null
            if (code == null && token == null) {
                _status.value = LinkStatus.NeedsCode(ip, port)
                return@launch
            }
            // Zły adres (port 0, śmieci w IP) nie może wywalić aplikacji — wyjątek w tym wątku to awaria
            val req = try {
                Request.Builder().url("ws://$ip:$port/").build()
            } catch (e: IllegalArgumentException) {
                wantConnected = false
                target = null
                _status.value = LinkStatus.Lost(ip, loc("link_client.connection_error"))
                _lastError.value = e.message
                return@launch
            }
            socket = http.newWebSocket(req, Listener(ip, port, code, token))
        }
    }

    private inner class Listener(val ip: String, val port: Int, val code: String?, val token: String?) : WebSocketListener() {
        override fun onOpen(webSocket: WebSocket, response: Response) {
            val hello = Hello(code = code, token = token, client = ClientInfo(deviceName), rateHz = 10)
            webSocket.send(LinkJson.encodeToString(Hello.serializer(), hello))
        }

        override fun onMessage(webSocket: WebSocket, text: String) {
            lastMessageAt = System.currentTimeMillis()
            // Odpowiedzi na zapytania o dane nawigacyjne trafiają do oczekującego wywołania po id
            val obj = runCatching { LinkJson.parseToJsonElement(text).jsonObject }.getOrNull() ?: return
            val type = obj["type"]?.jsonPrimitive?.contentOrNull
            val id = obj["id"]?.jsonPrimitive?.contentOrNull
            if (id != null && pending.containsKey(id) && (type == "navdata" || type == "error")) {
                val waiter = pending.remove(id) ?: return
                if (type == "navdata") waiter.complete(obj["data"] ?: JsonNull)
                else waiter.completeExceptionally(LinkException(obj["code"]?.jsonPrimitive?.contentOrNull ?: "error", obj["message"]?.jsonPrimitive?.contentOrNull))
                return
            }
            if (type == "checklist") {
                val c = obj["checklist"]
                _checklists.value = if (c == null || c is JsonNull) null
                else runCatching { LinkJson.decodeFromJsonElement(LinkChecklists.serializer(), c) }.getOrNull()
                return
            }
            val m = runCatching { LinkJson.decodeFromJsonElement(Incoming.serializer(), obj) }.getOrNull() ?: return
            when (m.type) {
                "hello_ok" -> {
                    m.token?.let { t -> scope.launch { tokens.saveToken(ip, t) } }
                    m.limits?.let { limits = it }
                    features = m.features.orEmpty()
                    _status.value = LinkStatus.Connected(ip, m.server ?: "OpenTakeoff Link", m.source, null)
                    startPing(webSocket)
                }
                "status" -> _status.update { s -> if (s is LinkStatus.Connected) s.copy(source = m.source, message = m.message) else s }
                "state" -> m.data?.let { _state.value = it; lastStateAt = System.currentTimeMillis() }
                "error" -> when (m.code) {
                    "pairing_failed" -> {
                        scope.launch { tokens.clearToken(ip) }
                        _status.value = LinkStatus.NeedsCode(ip, port, if (code != null) loc("link_client.wrong_pairing_code") else loc("link_client.pairing_expired_enter_a_new_code"))
                        wantConnected = false
                        webSocket.close(1000, null)
                    }
                    "rate_limited" -> _lastError.value = loc("link_client.too_many_attempts_wait_a_minute")
                    else -> (errorText(m.code) ?: m.message ?: m.code)?.let { _lastError.value = it; _errors.tryEmit(it) }
                }
            }
        }

        override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) = lost(webSocket, t.message ?: loc("link_client.connection_error"))
        override fun onClosed(webSocket: WebSocket, code: Int, reason: String) = lost(webSocket, reason.ifBlank { loc("link_client.connection_closed") })

        private fun lost(ws: WebSocket, reason: String) {
            if (ws != socket) return
            pingJob?.cancel()
            _state.value = null
            _checklists.value = null
            if (_status.value is LinkStatus.NeedsCode) return
            if (wantConnected) {
                _status.value = LinkStatus.Lost(ip, reason)
                reconnectJob?.cancel()
                // Komputer po restarcie może nasłuchiwać na innym (zapasowym) porcie — bierz ten z ogłoszenia
                reconnectJob = scope.launch {
                    delay(3000)
                    if (!wantConnected) return@launch
                    val p = _servers.value.firstOrNull { it.ip == ip }?.port ?: port
                    target = ip to p
                    open(ip, p, null, retry = true)
                }
            } else {
                _status.value = LinkStatus.Idle
            }
        }
    }

    /** Komunikaty serwera są po polsku — znane błędy pokazujemy w języku aplikacji. */
    private fun errorText(code: String?): String? = when (code) {
        "sim_unavailable" -> loc("link_client.not_connected_to_the_simulator")
        "not_allowed" -> loc("link_client.this_command_is_not_available_right")
        "invalid_value" -> loc("link_client.invalid_value")
        "sim_error" -> loc("link_client.the_simulator_did_not_carry_out")
        else -> null
    }

    private fun startPing(ws: WebSocket) {
        pingJob?.cancel()
        lastMessageAt = System.currentTimeMillis()
        pingJob = scope.launch {
            var tick = 0
            while (isActive) {
                delay(1000)
                val now = System.currentTimeMillis()
                // Brak stanów (MSFS zamknięty, Link bez źródła): nie pokazuj ostatniego lotu jako bieżącego
                if (_state.value != null && now - lastStateAt > 5_000) _state.value = null
                // Martwe połączenie (komputer uśpiony, Wi-Fi zerwane bez zamknięcia gniazda): zerwij i połącz od nowa
                if (now - lastMessageAt > 20_000) { ws.cancel(); return@launch }
                if (++tick % 5 == 0) ws.send(LinkJson.encodeToString(Ping.serializer(), Ping(id = "p${ids.getAndIncrement()}", t = now)))
            }
        }
    }

    // ---------- dane nawigacyjne ----------

    private val pending = ConcurrentHashMap<String, CompletableDeferred<JsonElement>>()

    /**
     * Zapytanie `navdata_request` (kind: airport / procedures / procedure_legs / fix).
     * Zwraca pole `data` odpowiedzi; rzuca [LinkException] przy błędzie albo braku połączenia.
     */
    suspend fun navdata(kind: String, params: Map<String, Any?>): JsonElement {
        val ws = socket
        if (ws == null || _status.value !is LinkStatus.Connected) throw LinkException("not_connected", loc("link_client.not_connected_to_opentakeoff_link"))
        val id = "n${ids.getAndIncrement()}"
        val msg = buildJsonObject {
            put("v", 1); put("type", "navdata_request"); put("id", id); put("kind", kind)
            params.forEach { (k, v) ->
                when (v) {
                    null -> {}
                    is Number -> put(k, v)
                    is Boolean -> put(k, v)
                    else -> put(k, v.toString())
                }
            }
        }
        val waiter = CompletableDeferred<JsonElement>()
        pending[id] = waiter
        if (!ws.send(msg.toString())) { pending.remove(id); throw LinkException("send_failed", loc("link_client.request_not_sent")) }
        return try {
            withTimeout(10_000) { waiter.await() }
        } catch (e: TimeoutCancellationException) {
            pending.remove(id)
            throw LinkException("timeout", loc("link_client.opentakeoff_link_did_not_respond_within"))
        }
    }

    // ---------- komendy ----------

    fun command(name: String, value: Double? = null): Boolean {
        val ws = socket ?: return false
        if (_status.value !is LinkStatus.Connected) return false
        return ws.send(LinkJson.encodeToString(Command.serializer(), Command(id = "c${ids.getAndIncrement()}", name = name, value = value)))
    }

    /** Wspólna checklista: odhaczenie pozycji, wybór listy albo wszystko od nowa. */
    fun checklistToggle(list: Int, item: Int, done: Boolean) = checklist("toggle") { put("list", list); put("item", item); put("done", done) }
    fun checklistSelect(list: Int) = checklist("list") { put("list", list) }
    fun checklistReset() = checklist("reset") {}

    private fun checklist(op: String, extra: kotlinx.serialization.json.JsonObjectBuilder.() -> Unit): Boolean {
        val ws = socket ?: return false
        val set = _checklists.value?.id ?: return false
        val msg = buildJsonObject {
            put("v", 1); put("type", "checklist"); put("op", op); put("set", set)
            extra()
        }
        return ws.send(msg.toString())
    }

    fun axis(aileron: Double, elevator: Double, rudder: Double = 0.0): Boolean {
        val ws = socket ?: return false
        return ws.send(LinkJson.encodeToString(AxisMessage.serializer(), AxisMessage(aileron = aileron, elevator = elevator, rudder = rudder)))
    }

    /**
     * Osie hamulców 0…1: [speedbrake] zostaje w ustawionej pozycji, [brake] (koła, tylko na ziemi)
     * trzeba przysyłać, dopóki jest wciśnięty — Link puszcza go sam po 0,5 s ciszy. null = bez zmian.
     */
    fun brakes(speedbrake: Double? = null, brake: Double? = null): Boolean {
        val ws = socket ?: return false
        if (speedbrake == null && brake == null) return false
        return ws.send(LinkJson.encodeToString(AxisMessage.serializer(), AxisMessage(speedbrake = speedbrake, brake = brake)))
    }

    fun releaseAxes() {
        socket?.send(LinkJson.encodeToString(AxisMessage.serializer(), AxisMessage(release = true)))
    }

    /** Ile ms minęło od ostatniego `state` — do wykrywania zamrożonego strumienia. */
    fun stateAgeMs() = if (lastStateAt == 0L) Long.MAX_VALUE else System.currentTimeMillis() - lastStateAt
}

/** Błąd zwrócony przez OpenTakeoff Link (kod z protokołu) albo brak połączenia. */
class LinkException(val code: String, message: String?) : Exception(message ?: code)
