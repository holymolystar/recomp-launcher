package app.cove

import android.content.Context
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.toArgb
import okhttp3.OkHttpClient
import org.json.JSONArray
import org.json.JSONObject
import java.util.concurrent.TimeUnit

/** A game from the launcher's games.json, or from phone-games.json (for the phone; those have `setup` steps). */
data class Game(
    val id: String, val name: String, val short: String, val repo: String, val needs: String, val platform: String,
    val c1: Color, val c2: Color, val rank: Int, val android: Boolean,
    val setup: List<String> = emptyList(), val snapdragon: Boolean = false,
)

fun hex(s: String): Color = try { Color(android.graphics.Color.parseColor(s)) } catch (_: Exception) { Color(0xFF3A4A5A) }

fun JSONArray.objects(): List<JSONObject> = (0 until length()).mapNotNull { optJSONObject(it) }
fun JSONArray.strings(): List<String> = (0 until length()).map { optString(it) }
/** a text, or "" when it's missing or null (optString gives "null") */
fun JSONObject.str(k: String): String = if (isNull(k)) "" else optString(k)

fun loadGames(c: Context): List<Game> {
    fun read(n: String) = c.assets.open(n).use { it.readBytes().decodeToString().removePrefix("\uFEFF") }
    val on = JSONArray(read("android.json")).strings().toSet()
    val root = JSONObject(read("games.json"))
    val order = root.optJSONArray("Order")?.strings().orEmpty().withIndex().associate { it.value to it.index }
    fun game(it: JSONObject, android: Boolean): Game {
        val id = it.str("Id")
        return Game(id, it.str("Name"), it.str("Short"), it.str("Repo"), it.str("Needs"), it.str("Platform"),
            hex(it.str("Accent")), hex(it.str("Accent2")), order[id] ?: 9999, android, it.optJSONArray("Setup")?.strings().orEmpty(), it.optBoolean("Snapdragon"))
    }
    // a phone game with the id of one on the PC is the same game: the phone's project, needs and steps go over the PC's
    val phone = JSONArray(read("phone-games.json")).objects().associateBy { it.str("Id") }
    val pc = root.getJSONArray("Games").objects()
    val both = pc.map { g -> phone[g.str("Id")]?.let { p -> p.keys().forEach { g.put(it, p.get(it)) } }; game(g, g.str("Id") in on || g.str("Id") in phone) }
    return (both + (phone - pc.map { it.str("Id") }.toSet()).values.map { game(it, true) }).sortedWith(compareBy({ it.rank }, { it.name }))
}

/** The launcher's themes (rust/src/theme.rs). */
class Theme(val id: String, val name: String, bg: String, ink: String, a: String, b: String) {
    val bg = hex(bg); val ink = hex(ink); val accent = hex(a); val accent2 = hex(b)
    val light = this.bg.luminance() > 0.4f
    /** a neutral shade: 0 the background, 1 the ink */
    fun n(t: Float) = lerp(bg, ink, t)
    val muted get() = n(0.72f)
    val panel get() = (if (light) Color.White else n(0.17f)).copy(alpha = if (light) 0.84f else 0.80f)
    /** the light rim round bars, panels and tiles */
    val rim get() = if (light) Color(0xFFCFC8E0) else Color.White.copy(alpha = 0.30f)
    /** the frame round the picked tile: cyan into violet, unless the theme has a pair of its own */
    val frame get() = if (id.startsWith("iisu") || id == "glow-night" || id == "glow-light") listOf(Color(0xFF35D6F2), Color(0xFF6E7BFF), Color(0xFFC45BFF)) else listOf(accent2, accent)
    val raised get() = if (light) n(0.08f) else n(0.2f)
    val line get() = n(0.3f).copy(alpha = 0.65f)
    val onAccent get() = if (accent.luminance() > 0.3f) Color(0xFF0B0B18) else Color.White
}

val THEMES = listOf(
    Theme("iisu", "iiSU style", "#0D0E17", "#F4F3FB", "#8A6BFF", "#35B8F2"),
    Theme("iisu-light", "iiSU style Light", "#F1EDF8", "#2A2738", "#7B5CFF", "#2FA9EE"),
    Theme("glow-night", "Glow Night", "#0B0B18", "#F3F1FF", "#8B7BFF", "#4FA8FF"),
    Theme("glow-berry", "Glow Berry", "#130A1C", "#FFF0FA", "#FF6EC7", "#9B7BFF"),
    Theme("glow-ocean", "Glow Ocean", "#06111C", "#ECF8FF", "#3FC8FF", "#5EF2C2"),
    Theme("glow-light", "Glow Light", "#EEEFF7", "#1D1B2C", "#6D5CFF", "#2F8FFF"),
    Theme("midnight", "Midnight", "#090C0F", "#F2EFE6", "#3FB8A0", "#D9B45A"),
    Theme("neon", "Neon", "#0A0614", "#F4EEFF", "#00E5FF", "#FF3DCB"),
    Theme("aurora", "Aurora", "#03110E", "#EAFFF6", "#4DF5B0", "#B08CFF"),
    Theme("ember", "Ember", "#120806", "#FFF1E6", "#FF7A3D", "#FFC94D"),
    Theme("sakura", "Sakura", "#140A11", "#FFEFF5", "#FF8FB8", "#8FD3FF"),
    Theme("daylight", "Daylight", "#EBEBEB", "#2D2D2D", "#0AB4DC", "#F0453A"),
    Theme("graphite", "Graphite", "#2D2D2D", "#F2F2F2", "#1CC6EE", "#F0453A"),
    Theme("abyss", "Abyss", "#000000", "#F5F5F5", "#6EC1FF", "#E6E6E6"),
    Theme("ch-white", "Channel White", "#EDEFF2", "#3C4146", "#34BEED", "#7CC242"),
    Theme("ch-sky", "Channel Sky", "#E3F1FA", "#22445C", "#2E9BDA", "#F5A623"),
    Theme("ch-night", "Channel Night", "#1B1F24", "#E9EDF0", "#34BEED", "#7CC242"),
    Theme("cin-dark", "Cinema Dark", "#0B0B0E", "#F5F5F7", "#F5F5F7", "#0A84FF"),
    Theme("cin-blue", "Cinema Blue", "#07111E", "#EAF4FF", "#64D2FF", "#BF5AF2"),
    Theme("cin-light", "Cinema Light", "#F2F2F7", "#1C1C1E", "#0A84FF", "#FF375F"),
)

fun shortConsole(p: String) = when (p) {
    "Switch 2" -> "S2"; "Switch" -> "NS"; "Wii U" -> "WiiU"; "GameCube" -> "GC"; "NDS" -> "DS"; "Game Boy" -> "GB"
    "Xbox Series" -> "XS"; "Xbox 360" -> "360"; "Xbox" -> "XB"; "Genesis" -> "MD"; "Arcade" -> "ARC"; else -> p
}
fun consoleColour(p: String) = hex(when (p) {
    "Switch 2" -> "#e8453c"; "Switch" -> "#e60012"; "Wii U" -> "#1aa0d8"; "Wii" -> "#6f869c"; "GameCube" -> "#5a4fa0"
    "N64" -> "#2f8f4e"; "SNES" -> "#6b5fb0"; "NES" -> "#b23a3a"; "3DS", "NDS" -> "#4a5a6a"; "GBA" -> "#4b3fa8"; "GBC" -> "#a87510"
    "Game Boy" -> "#69732c"; "PS4", "PS3", "PS2", "PS1", "PSP" -> "#1f3f8f"; "Xbox Series", "Xbox 360", "Xbox" -> "#2a7a2a"
    else -> "#3a4a5a"
})

/** What the app remembers; private to the app, and not in backups. */
class Store(c: Context) {
    private val p = c.getSharedPreferences("cove", Context.MODE_PRIVATE)
    operator fun get(k: String): String = p.getString(k, "") ?: ""
    operator fun set(k: String, v: String) { p.edit().putString(k, v).apply() }
    fun map(k: String): Map<String, String> = runCatching {
        val o = JSONObject(get(k)); o.keys().asSequence().associateWith { o.getString(it) }
    }.getOrDefault(emptyMap())
    fun put(k: String, m: Map<String, String>) { set(k, JSONObject(m).toString()) }
}

object Net {
    val http: OkHttpClient = OkHttpClient.Builder()
        .connectTimeout(8, TimeUnit.SECONDS).readTimeout(20, TimeUnit.SECONDS).build()
}
@Suppress("unused") fun Color.argb() = toArgb()
