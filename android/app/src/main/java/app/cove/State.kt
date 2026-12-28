package app.cove

import android.app.Application
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.graphics.Bitmap
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.graphics.drawable.toBitmap
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

class CoveApp : Application() {
    lateinit var state: Cove
    override fun onCreate() { super.onCreate(); state = Cove(this) }
}

/** A game of the phone itself (from the Play Store and such). */
class PhoneGame(val pkg: String, val name: String, val icon: Bitmap)
enum class Tab(val title: String) { Home("Home"), Games("All games"), Pc("PC"), Friends("Friends"), Settings("Settings") }

class Cove(private val app: Application) {
    val scope: CoroutineScope = MainScope()
    val store = Store(app)
    val games = loadGames(app)
    private val byId = games.associateBy { it.id }
    fun game(id: String) = byId[id]

    var theme by mutableStateOf(THEMES.find { it.id == store["theme"] } ?: THEMES[0]); private set
    fun pickTheme(t: Theme) { theme = t; store["theme"] = t.id }
    var tab by mutableStateOf(Tab.Home)
    var page by mutableStateOf<Game?>(null)
    /** the picked tile: a game's id, a phone game's package, or "pc:" and an id */
    var picked by mutableStateOf<String?>(null)
    var message by mutableStateOf<String?>(null)
    private var clear: Job? = null
    fun say(s: String) { message = s; clear?.cancel(); clear = scope.launch { delay(5000); message = null } }

    // ---- games on the phone
    /** id -> "package\nbuild key\nversion" of what Cove installed */
    val here = mutableStateMapOf<String, String>()
    val downloads = mutableStateMapOf<String, Float>()
    val installing = mutableStateMapOf<String, Boolean>()
    val updates = mutableStateMapOf<String, Boolean>()
    val stars = mutableStateListOf<String>().apply { addAll(store["stars"].split(',').filter { it.isNotEmpty() }) }
    var last by mutableStateOf(store.map("last")); private set
    var phoneGames by mutableStateOf<List<PhoneGame>>(emptyList()); private set
    private val watching = mutableMapOf<String, Job>()

    init {
        here.putAll(store.map("installed"))
        store.map("downloads").forEach { (id, v) -> watch(id, v) }
    }
    /** the games that come in the same app (Pokémon and Fire Emblem in 3comp, both Pikmins), this one included */
    fun together(id: String): List<String> = game(id)?.let { g -> games.filter { it.android && it.repo == g.repo }.map { it.id } }?.ifEmpty { null } ?: listOf(id)
    private fun entry(id: String) = here[id] ?: together(id).firstNotNullOfOrNull { here[it] }
    fun update(id: String) = together(id).any { updates[it] == true }
    fun pkg(id: String) = entry(id)?.substringBefore('\n')
    fun version(id: String) = entry(id)?.split('\n')?.getOrNull(2).orEmpty()
    private fun present(pkg: String) = runCatching { app.packageManager.getPackageInfo(pkg, 0) }.isSuccess

    /** when Cove comes to the front: what's still installed, the phone's games, updates */
    fun refresh() {
        here.entries.filter { !present(it.value.substringBefore('\n')) }.map { it.key }.forEach { here.remove(it); updates.remove(it) }
        store.put("installed", here)
        installing.clear()
        scope.launch {
            val ours = here.values.map { it.substringBefore('\n') }.toSet()
            phoneGames = withContext(Dispatchers.Default) {
                val pm = app.packageManager
                pm.queryIntentActivities(Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER), 0).map { it.activityInfo.applicationInfo }
                    .distinctBy { it.packageName }.filter { it.category == ApplicationInfo.CATEGORY_GAME && it.packageName !in ours && it.packageName != app.packageName }
                    .map { PhoneGame(it.packageName, it.loadLabel(pm).toString(), it.loadIcon(pm).toBitmap(192, 192)) }.sortedBy { it.name.lowercase() }
            }
        }
        checkUpdates(false)
    }
    fun checkUpdates(asked: Boolean) = scope.launch {
        var failed: String? = null
        for (id in here.keys.toList()) {
            val g = game(id) ?: continue
            try { build(g, asked)?.let { updates[id] = it.key != here[id]?.split('\n')?.getOrNull(1) } } catch (e: Exception) { failed = e.message }
        }
        val n = updates.count { it.value }
        if (asked) say(failed ?: if (n == 0) "Everything is up to date." else "$n ${if (n == 1) "update" else "updates"} ready.")
    }
    suspend fun build(g: Game, force: Boolean = false): app.cove.Build? =
        withContext(Dispatchers.IO) { Releases.pick(Releases.load(app, g.repo, force), Build.SUPPORTED_ABIS.toList()) }

    fun install(g: Game) {
        if (g.id in downloads || g.id in installing) return
        together(g.id).find { it in downloads || it in installing }?.let { return say("${g.name} comes in the same app as ${game(it)?.name}, which is being installed now.") }
        if (!app.packageManager.canRequestPackageInstalls()) {
            say("Allow Cove to install games, then come back and press Install again.")
            open(Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${app.packageName}")))
            return
        }
        downloads[g.id] = 0f
        scope.launch {
            try {
                val b = build(g) ?: error("There's no Android version for this phone at the moment.")
                val dl = withContext(Dispatchers.IO) { Installer.download(app, g, b.asset) }
                val v = listOf(dl, b.asset.sha256, b.key, b.version).joinToString("\n")
                store.put("downloads", store.map("downloads") + (g.id to v))
                watch(g.id, v)
            } catch (e: Exception) { stopped(g.id, e.message) }
        }
    }
    private fun watch(id: String, v: String) {
        val (dl, sha) = v.split('\n')
        downloads[id] = 0f
        watching[id] = scope.launch {
            while (true) {
                val p = withContext(Dispatchers.IO) { Installer.progress(app, dl.toLong()) }
                if (p == null) { stopped(id, "The download stopped. Try again."); return@launch }
                downloads[id] = p
                if (p >= 1f) break
                delay(400)
            }
            installing[id] = true
            downloads.remove(id)
            try { withContext(Dispatchers.IO) { Installer.install(app, id, sha) } } catch (e: Exception) { stopped(id, e.message) }
        }
    }
    fun cancel(id: String) {
        watching.remove(id)?.cancel()
        store.map("downloads")[id]?.let { Installer.cancel(app, it.substringBefore('\n').toLong()) }
        stopped(id, null)
    }
    fun installed(id: String, pkg: String) {
        val v = store.map("downloads")[id]?.split('\n')
        val e = listOf(pkg, v?.getOrNull(2).orEmpty(), v?.getOrNull(3).orEmpty()).joinToString("\n")
        (together(id).filter { it in here } + id).forEach { here[it] = e; updates.remove(it) }
        store.put("installed", here)
        stopped(id, "${game(id)?.name} is ready to play.")
    }
    fun removed(id: String) { together(id).forEach { here.remove(it); updates.remove(it) }; store.put("installed", here); say("${game(id)?.name} is uninstalled.") }
    fun stopped(id: String, why: String?) {
        downloads.remove(id); installing.remove(id); watching.remove(id)
        store.put("downloads", store.map("downloads") - id)
        Installer.file(app, id).delete()
        why?.let { say(it) }
    }
    fun uninstall(id: String) { pkg(id)?.let { Installer.uninstall(app, id, it) } }

    fun play(id: String, pkg: String, name: String) {
        val i = app.packageManager.getLaunchIntentForPackage(pkg) ?: return say("$name can't be started. Is it still installed?")
        // the first start of a game whose app came with another one: it belongs on Home now
        if (id !in here && game(id) != null) entry(id)?.let { here[id] = it; store.put("installed", here) }
        last = last + (id to System.currentTimeMillis().toString())
        store.put("last", last)
        open(i)
        if (friends.ready && friends.code.isNotEmpty()) scope.launch { runCatching { friends.here(name) } }
    }
    fun open(i: Intent) { try { app.startActivity(i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) } catch (_: Exception) { say("Nothing on this phone can open that.") } }
    fun star(id: String) { if (!stars.remove(id)) stars.add(id); store["stars"] = stars.joinToString(",") }

    // ---- the PC
    var pc by mutableStateOf(store["pcHost"].takeIf { it.isNotEmpty() }?.let { Pc(it, store["pcPin"]) }); private set
    var pcState by mutableStateOf<PcState?>(null); private set
    var pcError by mutableStateOf<String?>(null); private set
    var pcBusy by mutableStateOf(false); private set
    var found by mutableStateOf<List<String>?>(null); private set

    fun findPc() { if (pcBusy) return; pcBusy = true; found = null; scope.launch { found = runCatching { Pc.find() }.getOrDefault(emptyList()); pcBusy = false } }
    fun connect(host: String, pin: String) {
        if (pcBusy) return
        pcBusy = true; pcError = null
        scope.launch {
            try {
                val p = Pc(host, pin); pcState = p.state(); pc = p
                store["pcHost"] = host; store["pcPin"] = pin
                PcWidget.refresh(app)
            } catch (e: Exception) { pcError = why(e) }
            pcBusy = false
        }
    }
    fun forgetPc() { pc = null; pcState = null; pcError = null; found = null; store["pcHost"] = ""; store["pcPin"] = ""; PcWidget.refresh(app) }
    private fun why(e: Exception) = if (e is WrongPin || e is IllegalStateException) e.message else "Can't reach the PC. Is Cove open there, with Phone remote on, and is this phone on the same Wi-Fi?"
    suspend fun pollPc() { val p = pc ?: return; try { pcState = p.state(); pcError = null } catch (e: java.io.IOException) { pcState = null; pcError = why(e) } catch (e: WrongPin) { pcState = null; pcError = e.message } catch (e: IllegalStateException) { pcError = e.message } }
    fun tell(quiet: Boolean = false, what: suspend Pc.() -> String) {
        val p = pc ?: return
        scope.launch {
            try { val r = p.what(); if (!quiet) say(r); delay(500); pollPc() } catch (e: Exception) { why(e)?.let { say(it) } }
        }
    }

    // ---- friends
    val friends = FriendsClient(runCatching { app.assets.open("friends-server.txt").use { it.readBytes().decodeToString().removePrefix("\uFEFF").trim().trimEnd('/') } }.getOrDefault(""), store)
    var myCode by mutableStateOf(friends.code); private set
    var friendList by mutableStateOf<Friends?>(null); private set
    var friendError by mutableStateOf<String?>(null); private set
    var friendBusy by mutableStateOf(false); private set
    suspend fun pollFriends() {
        if (myCode.isEmpty()) return
        try { friends.here(null); friendList = friends.list(); friendError = null } catch (e: Exception) { friendError = if (e is IllegalStateException) e.message else "Couldn't reach the friends server." }
    }
    fun withFriends(done: String?, what: suspend FriendsClient.() -> Unit) {
        if (friendBusy) return
        friendBusy = true
        scope.launch {
            try { friends.what(); myCode = friends.code; if (myCode.isEmpty()) friendList = null; done?.let { say(it) }; pollFriends() }
            catch (e: Exception) { say(if (e is IllegalStateException) e.message!! else "Couldn't reach the friends server.") }
            friendBusy = false
        }
    }
}
