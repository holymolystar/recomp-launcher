package app.cove

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import org.json.JSONObject
import java.net.Inet4Address
import java.net.InetSocketAddress
import java.net.NetworkInterface
import java.net.Socket
import java.util.concurrent.TimeUnit

data class PcGame(val id: String, val name: String, val from: String)
data class PcState(
    val games: List<PcGame>, val volume: Int, val muted: Boolean, val music: Boolean, val song: String, val artist: String,
    val paused: Boolean, val playing: String, val playingId: String, val minutes: Int,
)
class WrongPin : Exception("That PIN isn't right.")

/** Cove's phone remote on the PC (rust/src/remote.rs), port 8770. */
class Pc(val host: String, val pin: String) {
    private fun url(path: String): HttpUrl = "http://$host:$PORT".toHttpUrlOrNull()!!.newBuilder().addPathSegments(path).addQueryParameter("pin", pin).build()
    fun art(id: String) = "http://$host:$PORT".toHttpUrlOrNull()!!.newBuilder().addPathSegment("art").addPathSegment(id).addQueryParameter("pin", pin).build().toString()

    private suspend fun ask(u: HttpUrl, post: Boolean): String = withContext(Dispatchers.IO) {
        val q = Request.Builder().url(u).apply { if (post) post(ByteArray(0).toRequestBody()) }.build()
        lan.newCall(q).execute().use { r ->
            when (r.code) {
                401 -> throw WrongPin()
                429 -> error("Too many wrong PINs. Wait a minute.")
                200 -> r.body.string()
                else -> error("The PC answered ${r.code}.")
            }
        }
    }
    suspend fun state(): PcState = parse(ask(url("api/state"), false))
    /** "volume/up", "music/toggle", "power/sleep", "close": the PC's answer, to show */
    suspend fun send(what: String) = ask(url("api/$what"), true)
    suspend fun start(id: String) = ask(url("api/start").newBuilder().addPathSegment(id).build(), true)

    companion object {
        const val PORT = 8770
        private val lan = Net.http.newBuilder().connectTimeout(3, TimeUnit.SECONDS).readTimeout(8, TimeUnit.SECONDS).build()

        fun parse(t: String): PcState = JSONObject(t).let { o ->
            PcState(o.optJSONArray("games")?.objects().orEmpty().map { PcGame(it.str("id"), it.str("name"), it.str("from")) },
                o.optInt("volume", -1), o.optBoolean("muted"), o.optBoolean("music"), o.str("song"), o.str("artist"),
                o.optBoolean("paused"), o.str("playing"), o.str("playingId"), o.optInt("minutes"))
        }
        /** An address as typed or pasted, also the whole link from the PC's QR code: (host, PIN or ""); null when it's none */
        fun address(s: String): Pair<String, String>? {
            val t = s.trim().ifEmpty { return null }
            val u = (if ("://" in t) t else "http://$t").toHttpUrlOrNull() ?: return null
            if (u.scheme != "http") return null
            return u.host to (u.queryParameter("pin") ?: "")
        }
        /** Looks for Cove on this Wi-Fi: every address next to the phone's own */
        suspend fun find(): List<String> = coroutineScope {
            val mine = withContext(Dispatchers.IO) {
                NetworkInterface.getNetworkInterfaces().asSequence().filter { it.isUp && !it.isLoopback }
                    .flatMap { it.inetAddresses.asSequence() }.filterIsInstance<Inet4Address>().filter { it.isSiteLocalAddress }.mapNotNull { it.hostAddress }.toList()
            }
            val gate = Semaphore(48)
            mine.flatMap { me -> val net = me.substringBeforeLast('.'); (1..254).map { "$net.$it" }.filter { it != me } }.distinct().map { ip ->
                async(Dispatchers.IO) { gate.withPermit { ip.takeIf { isCove(it) } } }
            }.awaitAll().filterNotNull()
        }
        private fun isCove(ip: String): Boolean = try {
            Socket().use { it.connect(InetSocketAddress(ip, PORT), 500) }
            lan.newCall(Request.Builder().url("http://$ip:$PORT/").build()).execute().use { "<title>Cove</title>" in it.body.string() }
        } catch (_: Exception) { false }
    }
}

data class Friend(val id: String, val code: String, val name: String, val online: Boolean, val playing: String, val seen: Long)
data class Friends(val friends: List<Friend>, val incoming: List<Friend>, val outgoing: List<Friend>)

/** The friends server (server/friends/worker.js). This phone is its own player there, with its own code. */
class FriendsClient(private val server: String, private val store: Store) {
    val ready get() = server.startsWith("https://")
    val code get() = store["friendCode"]
    private suspend fun post(path: String, body: JSONObject, auth: Boolean = true): JSONObject = withContext(Dispatchers.IO) {
        val q = Request.Builder().url(server + path).post(body.toString().toRequestBody("application/json".toMediaType()))
        if (auth) q.header("Authorization", "Bearer ${store["friendId"]}:${store["friendSecret"]}")
        val t = Net.http.newCall(q.build()).execute().use { it.body.string() }
        val o = runCatching { JSONObject(t) }.getOrElse { error("The friends server didn't answer.") }
        o.str("error").let { if (it.isNotEmpty()) error(it) }
        o
    }
    suspend fun register(name: String) {
        val o = post("/register", JSONObject().put("name", name).put("look", ""), false)
        store["friendId"] = o.getString("id"); store["friendSecret"] = o.getString("secret"); store["friendCode"] = o.getString("code"); store["name"] = name
    }
    suspend fun here(playing: String?) {
        val share = store["share"] != "off"
        post("/me", JSONObject().put("name", store["name"]).put("look", "").put("playing", playing.takeIf { share } ?: JSONObject.NULL).put("share", share))
    }
    suspend fun list(): Friends = post("/list", JSONObject()).let { o ->
        fun l(k: String) = o.optJSONArray(k)?.objects().orEmpty().map { Friend(it.str("id"), it.str("code"), it.str("name"), it.optBoolean("online"), it.str("playing"), it.optLong("seen")) }
        Friends(l("friends").sortedByDescending { it.online }, l("incoming"), l("outgoing"))
    }
    suspend fun add(code: String) = post("/add", JSONObject().put("code", code))
    suspend fun accept(id: String) = post("/accept", JSONObject().put("id", id))
    suspend fun remove(id: String) = post("/remove", JSONObject().put("id", id))
    suspend fun forget() { post("/forget", JSONObject()); listOf("friendId", "friendSecret", "friendCode").forEach { store[it] = "" } }
}
