package com.freemetar.app.data

import android.content.Context
import android.os.Build
import com.freemetar.app.BuildConfig
import com.freemetar.app.domain.loc
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.put
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import java.io.IOException
import java.util.concurrent.TimeUnit

/** Serwer odmówił: [code] to kod przyczyny, [serverText] jego własny opis (po angielsku). */
class AccessDenied(val code: String, val serverText: String) : IOException(serverText)

/** Zapytania o dostęp do redzikowski.com — ten sam serwer i protokół co w aplikacjach na Windows. */
object AccessApi {
    private const val BASE = "https://redzikowski.com/api/msfs-app"
    const val APP = "opentakeoff"
    private val json = Json { ignoreUnknownKeys = true }

    /** Odczyt odpowiedzi bez sieci (testowalny): błąd bez pola „error” nie pochodzi od naszego serwera. */
    internal fun parse(status: Int, body: String): JsonObject {
        val o = runCatching { json.parseToJsonElement(body) as JsonObject }.getOrNull()
        if (status in 200..299) return o ?: throw IOException("empty")
        val error = (o?.get("error") as? JsonPrimitive)?.contentOrNull
        if (status !in 400..499 || error == null) throw IOException("HTTP $status")
        val code = (o["code"] as? JsonPrimitive)?.contentOrNull ?: when (status) { 401 -> "auth"; 429 -> "limit"; else -> "" }
        throw AccessDenied(code, error)
    }

    private suspend fun call(path: String, body: JsonObject? = null, token: String? = null): JsonObject = withContext(Dispatchers.IO) {
        val req = Request.Builder().url("$BASE/$path").header("User-Agent", "OpenTakeoff-Android/${BuildConfig.VERSION_NAME}")
            .header("X-App", APP).header("X-App-Version", "Android ${BuildConfig.VERSION_NAME}")
        token?.let { req.header("Authorization", "Bearer $it") }
        body?.let { req.post(it.toString().toRequestBody("application/json".toMediaType())) }
        Http.client.newCall(req.build()).apply { timeout().timeout(25, TimeUnit.SECONDS) }.execute().use { parse(it.code, it.body?.string().orEmpty()) }
    }

    /** Czy aplikacja wymaga dostępu (wyłącznik w panelu na stronie). */
    suspend fun required(): Boolean = (call("policy?app=$APP")["donationware"] as? JsonPrimitive)?.booleanOrNull ?: throw IOException("policy")

    suspend fun sendCode(email: String) { call("login", buildJsonObject { put("email", email); put("app", APP) }) }

    /** Zamienia kod z maila na token. */
    suspend fun verify(email: String, code: String): String {
        val r = call("verify", buildJsonObject {
            put("email", email); put("code", code); put("app", APP)
            put("device", "${Build.MANUFACTURER} ${Build.MODEL}".take(60)); put("appVersion", "Android ${BuildConfig.VERSION_NAME}")
        })
        return (r["token"] as? JsonPrimitive)?.contentOrNull?.takeIf { it.isNotEmpty() } ?: throw IOException("token")
    }

    /** Adres zalogowanego; [AccessDenied] z kodem „auth” albo „access-ended”, gdy dostęp się skończył. */
    suspend fun check(token: String): String {
        val user = call("me", token = token)["user"] as? JsonObject ?: throw IOException("me")
        return (user["email"] as? JsonPrimitive)?.contentOrNull ?: throw IOException("me")
    }

    suspend fun logout(token: String) { call("logout", buildJsonObject { }, token) }
}

/**
 * Token dostępu na tym telefonie. Osobny plik, wyłączony z kopii zapasowej (res/xml/backup_rules.xml,
 * data_extraction_rules.xml), żeby nie wędrował na inne urządzenia.
 */
class AccessStore(context: Context) {
    private val prefs = context.applicationContext.getSharedPreferences("access", Context.MODE_PRIVATE)
    val email: String get() = prefs.getString("email", null).orEmpty()
    val token: String? get() = prefs.getString("token", null)
    private val checkedAt: Long get() = prefs.getLong("checked_at", 0)
    private val free: Boolean get() = prefs.getBoolean("free", false)

    fun save(email: String, token: String) =
        prefs.edit().putString("email", email).putString("token", token).putLong("checked_at", System.currentTimeMillis()).remove("free").apply()

    /** Serwer podał, że aplikacja nie wymaga dostępu. */
    fun saveFree() = prefs.edit().putBoolean("free", true).putLong("checked_at", System.currentTimeMillis()).apply()

    /** Adres zostaje, żeby nie wpisywać go od nowa. */
    fun forget() = prefs.edit().remove("token").remove("checked_at").remove("free").apply()

    /** Dostęp potwierdzony niedawno — aplikacja działa bez pytania serwera (także bez internetu). */
    fun isOpen(): Boolean = (token != null || free) && isFresh(checkedAt, System.currentTimeMillis())

    companion object {
        private const val DAY = 24 * 3_600_000L
        /** Bez internetu aplikacja działa tyle od ostatniego potwierdzenia (jak na Windows). */
        const val OFFLINE_MS = 30 * DAY

        internal fun isFresh(checkedAt: Long, now: Long) = checkedAt > 0 && checkedAt <= now + DAY && now - checkedAt < OFFLINE_MS
    }
}

enum class AccessStep { OPEN, CHECKING, EMAIL, CODE }

data class AccessState(
    val step: AccessStep,
    /** Adres zalogowanego; pusty, gdy aplikacja działa bez dostępu. */
    val user: String = "",
    val busy: Boolean = false,
    val error: String? = null,
) { val open get() = step == AccessStep.OPEN }

/** Aktywacja aplikacji (donationware): kod z maila, sprawdzanie dostępu w tle i wylogowanie. */
class Access(context: Context, private val scope: CoroutineScope, private val onLocked: () -> Unit) {
    private val store = AccessStore(context)
    private val _state = MutableStateFlow(if (store.isOpen()) AccessState(AccessStep.OPEN, user()) else AccessState(AccessStep.CHECKING))
    val state = _state.asStateFlow()
    val lastEmail: String get() = store.email
    private var job: Job? = null

    private fun user() = if (store.token != null) store.email else ""

    /** Sprawdzanie na starcie i co 6 godzin; na ekranie aktywacji bez sieci co 30 s. */
    fun start() = scope.launch {
        while (true) {
            val reached = refresh()
            delay(if (reached || _state.value.open) 6 * 3_600_000L else 30_000L)
        }
    }

    /** false = nie udało się połączyć z serwerem. */
    private suspend fun refresh(): Boolean {
        val token = store.token
        try {
            if (token != null) {
                val email = AccessApi.check(token)
                // Wylogowanie albo nowy kod, zanim przyszła odpowiedź
                if (store.token == token) { store.save(email, token); open() }
            } else if (!AccessApi.required()) {
                if (store.token == null) { store.saveFree(); open() }
            } else if (store.token == null) {
                store.forget()
                if (_state.value.open) lock(null)
                else if (_state.value.step == AccessStep.CHECKING) _state.value = AccessState(AccessStep.EMAIL)
            }
            return true
        } catch (e: AccessDenied) {
            if (token == null || e.code !in setOf("auth", "access-ended")) return offline()
            if (store.token == token) {
                store.forget()
                lock(message(e))
                // Aplikacja mogła w międzyczasie przestać wymagać dostępu
                return refresh()
            }
            return true
        } catch (e: IOException) {
            return offline()
        }
    }

    private fun offline(): Boolean {
        if (!store.isOpen() && (_state.value.open || _state.value.step == AccessStep.CHECKING)) lock(loc("access.offline"))
        return false
    }

    private fun open() { _state.value = AccessState(AccessStep.OPEN, user()) }

    private fun lock(error: String?) {
        val was = _state.value.open
        _state.value = AccessState(AccessStep.EMAIL, error = error)
        if (was) onLocked()
    }

    fun message(e: Throwable): String = when ((e as? AccessDenied)?.code) {
        null -> loc("access.offline")
        "not-supporter" -> loc("access.not_supporter")
        "access-ended" -> loc("access.ended")
        "expired" -> loc("access.code_expired")
        "wrong" -> loc("access.code_wrong")
        "auth" -> loc("access.signed_out")
        "limit" -> loc("access.too_many")
        else -> e.message ?: loc("access.offline")
    }

    private fun run(block: suspend () -> Unit) {
        if (job?.isActive == true) return
        job = scope.launch {
            _state.update { it.copy(busy = true, error = null) }
            try {
                block()
            } catch (e: IOException) {
                _state.update { it.copy(error = message(e)) }
            }
            _state.update { it.copy(busy = false) }
        }
    }

    fun sendCode(email: String) {
        val address = email.trim().lowercase()
        if (!isEmail(address)) { _state.update { it.copy(error = loc("access.enter_email")) }; return }
        run {
            AccessApi.sendCode(address)
            if (!_state.value.open) _state.update { it.copy(step = AccessStep.CODE) }
        }
    }

    /** Kod z maila o przyznaniu dostępu — bez wysyłania nowego. */
    fun haveCode(email: String) = _state.update {
        if (isEmail(email.trim())) it.copy(step = AccessStep.CODE, error = null) else it.copy(error = loc("access.enter_email"))
    }

    fun changeEmail() = _state.update { it.copy(step = AccessStep.EMAIL, error = null) }

    fun verify(email: String, code: String) {
        val address = email.trim().lowercase()
        val digits = code.filter { it in '0'..'9' }
        if (digits.length != 6) { _state.update { it.copy(error = loc("access.six_digits")) }; return }
        run {
            store.save(address, AccessApi.verify(address, digits))
            open()
        }
    }

    fun signOut() {
        val token = store.token ?: return
        store.forget()
        lock(null)
        scope.launch { runCatching { AccessApi.logout(token) } }
    }

    companion object {
        internal fun isEmail(s: String) = Regex("[^\\s@]+@[^\\s@]+\\.[^\\s@.]+").matches(s)
    }
}
