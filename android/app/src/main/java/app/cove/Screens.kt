package app.cove

import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.*
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.*
import coil3.compose.AsyncImage
import android.os.BatteryManager
import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.ui.draw.scale
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import kotlinx.coroutines.delay

/** Something on the phone you can start: a game Cove installed, or one of the phone's own. */
class Entry(val key: String, val name: String, val pkg: String, val game: Game?, val own: PhoneGame?)

fun entries(c: Cove): List<Entry> =
    c.here.keys.mapNotNull { id -> c.game(id)?.let { Entry(id, it.name, c.pkg(id)!!, it, null) } } + c.phoneGames.map { Entry(it.pkg, it.name, it.pkg, null, it) }
/** favourites first, then the last played */
fun recent(c: Cove): List<Entry> = entries(c).sortedWith(compareByDescending<Entry> { it.key in c.stars }.thenByDescending { c.last[it.key]?.toLongOrNull() ?: 0L }.thenBy { it.name })

@Composable
private fun EntryFace(e: Entry, size: Dp) {
    if (e.game != null) Face(e.game, size)
    else Image(e.own!!.icon.asImageBitmap(), null, Modifier.size(size).clip(RoundedCornerShape(size * 0.14f)), contentScale = ContentScale.Crop)
}
@Composable
private fun Badge(s: String, bg: Color, ink: Color = Color.White, m: Modifier = Modifier) =
    Box(m.padding(5.dp).clip(CircleShape).background(bg).padding(horizontal = 7.dp, vertical = 2.dp)) { Words(s, 10.sp, ink, FontWeight.Bold, lines = 1) }

/** A square card. Tap to pick it (it shows on the upper screen), tap again to open it; the small screen opens it at once. */
@Composable
private fun Tile(key: String, name: String, star: Boolean, badge: @Composable BoxScope.() -> Unit, open: () -> Unit, face: @Composable (Dp) -> Unit) {
    val ui = LocalUi.current; val t = ui.t; val c = ui.cove
    val on = ui.shape != Shape.Cover && c.picked == key
    Column(Modifier.onFocusChanged { if (it.isFocused) c.picked = key }, horizontalAlignment = Alignment.CenterHorizontally) {
        val k by animateFloatAsState(if (on) 1.05f else 1f, label = "pick")
        BoxWithConstraints(Modifier.fillMaxWidth().aspectRatio(1f).scale(k)) {
            val side = maxWidth; val r = side * 0.14f
            Box(Modifier.fillMaxSize().press(RoundedCornerShape(r), name) { if (ui.shape == Shape.Cover || on) open() else c.picked = key }) { face(side); badge() }
            if (star) Box(Modifier.align(Alignment.TopEnd).padding(5.dp).size(18.dp).clip(CircleShape).background(Color(0xFFF2C230)), Alignment.Center) { Icon(Ic.star, 11.dp, Color(0xFF1B1608), true) }
            if (on) Box(Modifier.matchParentSize().border(3.5.dp, Brush.linearGradient(t.frame), RoundedCornerShape(r)))
        }
        if (ui.shape == Shape.Cover) Words(name, 12.sp, t.ink, FontWeight.Medium, Modifier.padding(top = 4.dp).height(34.dp), 2, TextAlign.Center)
    }
}
/** the console, in the card's corner, as iiSU marks them */
@Composable
private fun Corner(s: String, bg: Color) = Box(Modifier.clip(RoundedCornerShape(topStart = 12.dp, bottomEnd = 10.dp)).background(bg).padding(start = 7.dp, end = 6.dp, top = 2.dp, bottom = 2.dp)) { Words(s, 9.sp, Color.White, FontWeight.Black, lines = 1) }

@Composable
private fun GameTile(g: Game) {
    val c = LocalUi.current.cove; val t = c.theme
    Tile(g.id, g.name, g.id in c.stars, {
        val p = c.downloads[g.id]
        when {
            p != null -> Badge("${(p * 100).toInt()}%", t.accent, t.onAccent)
            g.id in c.installing -> Badge("INSTALLING", t.accent, t.onAccent)
            c.update(g.id) -> Badge("UPDATE", Color(0xFF4FA8FF), Color(0xFF07111E))
            else -> Corner(shortConsole(g.platform), consoleColour(g.platform))
        }
    }, { c.page = g }) { Face(g, it) }
}
private fun cells(s: Shape) = if (s == Shape.Cover) GridCells.Fixed(3) else GridCells.Fixed(4)
private fun LazyGridScope.wide(key: String, content: @Composable () -> Unit) = item(key, { GridItemSpan(maxLineSpan) }) { content() }

/** What the upper screen shows. */
private class Show(val title: String, val sub: String, val game: Game? = null, val own: PhoneGame? = null, val art: String? = null, val tab: Tab? = null,
    val main: Pair<String, () -> Unit>? = null, val more: Pair<String, () -> Unit>? = null)

private fun showing(c: Cove): Show {
    fun game(g: Game): Show {
        val pkg = c.pkg(g.id)
        return Show(g.name, listOf(g.platform, c.version(g.id)).filter { it.isNotEmpty() }.joinToString("  •  "), g,
            main = if (pkg != null) "Start" to { c.play(g.id, pkg, g.name) } else null, more = if (c.page == null) "Details" to { c.page = g } else null)
    }
    c.page?.let { return game(it) }
    val k = c.picked; val s = c.pcState
    if (k != null && k.startsWith("pc:")) s?.games?.find { "pc:" + it.id == k }?.let { g -> return Show(g.name, "On your PC", art = c.pc?.art(g.id), main = "Start on the PC" to { c.tell { start(g.id) } }) }
    c.phoneGames.find { it.pkg == k }?.let { g -> return Show(g.name, "On this phone", own = g, main = "Start" to { c.play(g.pkg, g.pkg, g.name) }) }
    k?.let { c.game(it) }?.let { return game(it) }
    return when (c.tab) {
        Tab.Home -> recent(c).firstOrNull()?.let { e -> if (e.game != null) game(e.game) else Show(e.name, "On this phone", own = e.own, main = "Start" to { c.play(e.key, e.pkg, e.name) }) } ?: Show("Cove", "${c.games.count { it.android }} games for this phone", tab = Tab.Home)
        Tab.Games -> Show("All games", "Tap a game to see it here", tab = Tab.Games)
        Tab.Pc -> if (s == null) Show("Your PC", if (c.pc == null) "Not connected yet" else c.pcError ?: "Connecting...", tab = Tab.Pc)
            else if (s.playing.isNotEmpty()) Show(s.playing, "Playing for ${s.minutes} min", art = c.pc?.art(s.playingId)) else Show(s.song.ifEmpty { "Your PC" }, if (s.song.isEmpty()) "${s.games.size} games ready" else s.artist, tab = Tab.Pc)
        Tab.Friends -> Show("Friends", c.friendList?.let { l -> "${l.friends.count { it.online }} online" } ?: "Play together", tab = Tab.Friends)
        Tab.Settings -> Show("Settings", c.theme.name, tab = Tab.Settings)
    }
}

/** The upper screen: soft artwork of what's picked, with bars growing out of the edges. */
@Composable
fun Stage(c: Cove) {
    val t = c.theme; val s = showing(c)
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val h = maxHeight; val wd = maxWidth; val big = min(h * 0.46f, wd * 0.42f)
        Crossfade(s.title, Modifier.fillMaxSize(), tween(260), "stage") { shown ->
            // the one that fades out keeps its own picture
            val x = remember(shown) { s }
            val a = x.game?.c1 ?: t.accent; val b = x.game?.c2 ?: t.accent2
            // a soft oval of the game's colours, fading into the background
            Canvas(Modifier.fillMaxSize()) {
                val o = Offset(size.width / 2, size.height * 0.47f)
                withTransform({ scale(1f, size.height / size.width * 1.05f, o) }) {
                    drawCircle(Brush.radialGradient(0f to lerp(a, Color.White, 0.18f), 0.45f to a, 0.72f to b.copy(alpha = 0.85f), 1f to Color.Transparent, center = o, radius = size.width * 0.52f), size.width * 0.52f, o)
                }
            }
            x.game?.let { g -> listOf(-0.33f to -0.10f, 0.33f to -0.16f, -0.40f to 0.12f, 0.40f to 0.10f).forEachIndexed { i, (dx, dy) ->
                Mark(g, big * (if (i % 2 == 0) 0.42f else 0.3f), 0.16f, Modifier.align(Alignment.Center).offset(wd * dx, h * dy))
            } }
            Column(Modifier.fillMaxSize().padding(top = 26.dp, bottom = 40.dp, start = 24.dp, end = 24.dp), Arrangement.Center, Alignment.CenterHorizontally) {
                when {
                    x.game != null -> Mark(x.game, big)
                    x.own != null -> Image(x.own.icon.asImageBitmap(), null, Modifier.size(big * 0.8f).clip(RoundedCornerShape(big * 0.12f)))
                    x.art != null -> AsyncImage(x.art, null, Modifier.size(big * 0.8f).clip(RoundedCornerShape(big * 0.12f)))
                    x.tab != null -> Chunky(x.tab, big * 0.72f)
                }
                Text(x.title, Modifier.padding(top = 4.dp).semantics { heading() }, Color.White, fontSize = if (h < 260.dp) 19.sp else 23.sp, fontWeight = FontWeight.Black, textAlign = TextAlign.Center, maxLines = 2, lineHeight = 27.sp,
                    style = androidx.compose.ui.text.TextStyle(shadow = Shadow(Color.Black.copy(alpha = 0.55f), Offset(0f, 3f), 10f)))
            }
        }
        val online = c.friendList?.friends?.count { it.online }
        EdgeBar(true, Modifier.align(Alignment.TopStart).padding(top = 6.dp).heightIn(min = 34.dp)) { Words(if (online != null) "$online online" else "Cove", 13.sp, weight = FontWeight.Bold, modifier = Modifier.padding(start = 16.dp, end = 18.dp)) }
        EdgeBar(false, Modifier.align(Alignment.TopEnd).padding(top = 6.dp).heightIn(min = 34.dp)) { Clock() }
        EdgeBar(false, Modifier.align(Alignment.BottomEnd), true) {
            Muted(s.sub, Modifier.widthIn(max = if (s.main == null && s.more == null) wd * 0.85f else wd * 0.36f).padding(start = 16.dp, end = 10.dp, top = 8.dp, bottom = 8.dp), lines = 1)
            s.main?.let { (n, go) -> Hint("A", n, go) }
            s.more?.let { (n, go) -> Hint("–", n, go) }
            Spacer(Modifier.width(6.dp))
        }
    }
}
@Composable
private fun Hint(key: String, text: String, onClick: () -> Unit) {
    val t = LocalUi.current.t
    Row(Modifier.heightIn(min = 46.dp).press(RoundedCornerShape(12.dp), onClick = onClick).padding(horizontal = 8.dp), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
        Box(Modifier.size(20.dp).border(1.8.dp, t.ink, CircleShape), Alignment.Center) { Text(key, color = t.ink, fontSize = 11.sp, fontWeight = FontWeight.Black, lineHeight = 11.sp) }
        Words(text, 15.sp, weight = FontWeight.Bold, lines = 1)
    }
}
@Composable
private fun RowScope.Clock() {
    val ctx = LocalContext.current; val t = LocalUi.current.t
    var now by remember { mutableStateOf(java.util.Date()) }; var pct by remember { mutableIntStateOf(-1) }
    LaunchedEffect(Unit) { while (true) { now = java.util.Date(); pct = ctx.getSystemService(BatteryManager::class.java).getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY); delay(10_000) } }
    Words(android.text.format.DateFormat.getTimeFormat(ctx).format(now), 13.sp, weight = FontWeight.Bold, modifier = Modifier.padding(start = 18.dp))
    Muted("  |  " + java.text.SimpleDateFormat("dd/MM", java.util.Locale.ROOT).format(now) + if (pct in 0..100) "  |  $pct%" else "", Modifier.padding(end = 6.dp))
    if (pct in 0..100) Canvas(Modifier.size(20.dp, 11.dp)) {
        val w = size.width - 3.dp.toPx(); val r = CornerRadius(3.dp.toPx())
        drawRoundRect(t.ink, size = Size(w, size.height), cornerRadius = r, style = Stroke(1.5.dp.toPx())); drawRoundRect(t.ink, Offset(w + 1.dp.toPx(), size.height * 0.3f), Size(2.dp.toPx(), size.height * 0.4f))
        val i = 2.5.dp.toPx(); drawRoundRect(if (pct <= 15) Color(0xFFE8453C) else Color(0xFF4CD07D), Offset(i, i), Size((w - 2 * i) * pct / 100f, size.height - 2 * i), CornerRadius(1.dp.toPx()))
    }
    Spacer(Modifier.width(14.dp))
}

/** The wide card: the game you played last. */
@Composable
private fun JumpBack(e: Entry) {
    val c = LocalUi.current.cove; val t = c.theme; val sh = RoundedCornerShape(14.dp)
    val a = e.game?.c1 ?: t.accent; val b = e.game?.c2 ?: t.accent2
    val go = { c.play(e.key, e.pkg, e.name) }
    Box(Modifier.fillMaxWidth().aspectRatio(2.09f).press(sh, "Jump back in: ${e.name}", onClick = go).background(Brush.linearGradient(listOf(lerp(a, Color.Black, 0.35f), lerp(b, Color.Black, 0.55f)))).border(2.dp, t.rim, sh)) {
        e.game?.let { Mark(it, 130.dp, 0.14f, Modifier.align(Alignment.CenterEnd).offset(x = 26.dp)) }
        Box(Modifier.align(Alignment.BottomStart).padding(8.dp)) { EntryFace(e, 46.dp) }
        Row(Modifier.align(Alignment.BottomEnd).padding(8.dp).clip(CircleShape).background(Color(0xE6202230)).border(1.dp, Color.White.copy(alpha = 0.6f), CircleShape).padding(horizontal = 9.dp, vertical = 5.dp)) { Words("Jump back in!", 11.sp, Color.White, FontWeight.Bold, lines = 1) }
    }
}

@Composable
fun HomeScreen() {
    val ui = LocalUi.current; val c = ui.cove; val t = ui.t
    val list = recent(c); val pcGames = c.pcState?.games.orEmpty()
    val back = list.filter { it.key in c.last }.maxByOrNull { c.last[it.key]?.toLongOrNull() ?: 0L } ?: list.firstOrNull()
    val busy = (c.downloads.keys + c.installing.keys).filter { it !in c.here }.mapNotNull { c.game(it) }
    val cols = if (ui.shape == Shape.Cover) 3 else 4
    LazyVerticalGrid(cells(ui.shape), Modifier.fillMaxSize(), contentPadding = PaddingValues(ui.pad), horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        if (back != null) item("back", { GridItemSpan(2) }) { JumpBack(back) }
        else if (busy.isEmpty()) wide("none") {
            Column {
                Words("No games on this phone yet", 18.sp, weight = FontWeight.Black)
                Muted(if (c.pc == null) "Install one, or connect your PC and start its games from here." else "Install one, or start a game on your PC.", Modifier.padding(top = 4.dp, bottom = 12.dp), 14.sp)
                FlowRow(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Btn("Pick a game", main = true) { c.tab = Tab.Games }
                    if (c.pc == null) Btn("Connect my PC") { c.tab = Tab.Pc }
                }
            }
        }
        items(list, { it.key }) { e ->
            if (e.game != null) GameTile(e.game) else Tile(e.key, e.name, e.key in c.stars, {}, { c.play(e.key, e.pkg, e.name) }) { EntryFace(e, it) }
        }
        items(busy, { "busy-" + it.id }) { GameTile(it) }
        items(pcGames.take(12), { "pc-" + it.id }) { PcTile(it) }
        // the empty places, as dots
        val used = (if (back != null) 2 else 0) + list.size + busy.size + pcGames.size.coerceAtMost(12)
        items((cols * 5 - used).coerceAtLeast(0) + (if (used > cols * 5) (cols - used % cols) % cols else 0)) {
            Box(Modifier.fillMaxWidth().aspectRatio(1f), Alignment.Center) { Box(Modifier.size(7.dp).clip(CircleShape).background(t.rim)) }
        }
    }
}

@Composable
fun GamesScreen() {
    val ui = LocalUi.current; val c = ui.cove
    var q by rememberSaveable { mutableStateOf("") }
    var con by rememberSaveable { mutableStateOf("") }
    var all by rememberSaveable { mutableStateOf(false) }
    val base = c.games.filter { all || it.android }
    val cons = remember(all) { base.groupingBy { it.platform }.eachCount().entries.sortedByDescending { it.value }.map { it.key } }
    val show = base.filter { (con.isEmpty() || it.platform == con) && (q.isBlank() || it.name.contains(q.trim(), true) || it.short.equals(q.trim(), true)) }
    LazyVerticalGrid(cells(ui.shape), Modifier.fillMaxSize(), contentPadding = PaddingValues(ui.pad), horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        wide("q") { Field(q, "Search ${base.size} games") { q = it } }
        wide("w") { Row(Modifier.horizontalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) {
            Chip("For Android", !all) { all = false; con = "" }; Chip("Every game", all) { all = true; con = "" }
        } }
        wide("c") { LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) { items(cons) { p -> Chip(p, con == p) { con = if (con == p) "" else p } } } }
        items(show, { it.id }) { GameTile(it) }
        if (show.isEmpty()) wide("e") { Muted("No game matches that.", Modifier.padding(24.dp), align = TextAlign.Center) }
    }
}

@Composable
fun GamePage(g: Game) {
    val ui = LocalUi.current; val c = ui.cove; val t = ui.t
    var build by remember(g.id) { mutableStateOf<Build?>(null) }
    var err by remember(g.id) { mutableStateOf<String?>(null) }
    var asked by remember(g.id) { mutableStateOf(!g.android) }
    var remove by remember(g.id) { mutableStateOf(false) }
    LaunchedEffect(g.id) { if (g.android) { try { build = c.build(g) } catch (e: IllegalStateException) { err = e.message }; asked = true } }
    val pkg = c.pkg(g.id); val p = c.downloads[g.id]; val onPc = c.pcState?.games?.any { it.id == g.id } == true
    val head: @Composable () -> Unit = {
        Row(verticalAlignment = Alignment.CenterVertically) {
            RoundBtn(Ic.back, "Back") { c.page = null }
            Spacer(Modifier.weight(1f))
            val on = g.id in c.stars
            RoundBtn(Ic.star, if (on) "Remove from favourites" else "Add to favourites", tint = if (on) Color(0xFFF2C230) else null, fill = on) { c.star(g.id) }
        }
    }
    val actions: @Composable () -> Unit = {
        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            when {
                p != null -> {
                    Words("Downloading  ${(p * 100).toInt()}%", 14.sp, weight = FontWeight.SemiBold)
                    LinearProgressIndicator({ p }, Modifier.fillMaxWidth().height(8.dp).clip(CircleShape), color = t.accent, trackColor = t.raised)
                    Btn("Cancel", Modifier.fillMaxWidth()) { c.cancel(g.id) }
                }
                g.id in c.installing -> { Words("Installing...", 14.sp, weight = FontWeight.SemiBold); LinearProgressIndicator(Modifier.fillMaxWidth().height(8.dp).clip(CircleShape), color = t.accent, trackColor = t.raised) }
                pkg != null -> {
                    Btn("Start", Modifier.fillMaxWidth(), main = true) { c.play(g.id, pkg, g.name) }
                    if (c.update(g.id)) Btn("Update" + (build?.let { " to ${it.version}" } ?: ""), Modifier.fillMaxWidth()) { c.install(g) }
                }
                build != null -> Btn("Install  (${size(build!!.asset.size)})", Modifier.fillMaxWidth(), main = true) { c.install(g) }
                !asked -> Muted("Looking for the newest version...")
                err != null -> Muted(err!!)
                g.android -> Muted("There's no Android version for this phone at the moment.")
                !onPc -> Muted("This game has no Android version. It runs on your PC.", size = 14.sp)
            }
            if (onPc) Btn("Start on the PC", Modifier.fillMaxWidth(), main = pkg == null && build == null) { c.tell { start(g.id) } }
        }
    }
    val info: @Composable () -> Unit = {
        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            if (g.needs.isNotEmpty()) Panel {
                Words("What you need", weight = FontWeight.Bold)
                Muted(g.needs, Modifier.padding(top = 4.dp), 14.sp)
                if (g.android && g.setup.isEmpty() && !g.needs.startsWith("Nothing")) Muted("Written for the PC version: on the phone, copy your game file over first and pick it when the game asks.", Modifier.padding(top = 8.dp))
            }
            if (g.snapdragon) Panel {
                Words("Snapdragon phones only", weight = FontWeight.Bold)
                val chip = if (android.os.Build.VERSION.SDK_INT >= 31) android.os.Build.SOC_MANUFACTURER else ""
                Muted(when {
                    chip.equals("QTI", true) || chip.equals("Qualcomm", true) -> "This phone has one."
                    chip.isBlank() || chip == android.os.Build.UNKNOWN -> "The project doesn't support other chips."
                    else -> "This phone has a chip from $chip, so this game probably won't work on it."
                }, Modifier.padding(top = 4.dp), 14.sp)
            }
            if (g.setup.isNotEmpty()) Panel {
                Words("How to set it up", weight = FontWeight.Bold)
                g.setup.forEachIndexed { i, s ->
                    Row(Modifier.padding(top = 8.dp)) { Words("${i + 1}", 14.sp, t.accent, FontWeight.Bold, Modifier.width(22.dp)); Muted(s, size = 14.sp) }
                }
            }
            build?.let { b ->
                Panel {
                    Words("What's new in ${b.version}", weight = FontWeight.Bold)
                    Muted(b.release.date + if (b.release.pre) "  •  early version" else "")
                    val n = remember(b.key) { plain(b.release.notes) }
                    if (n.isNotEmpty()) Muted(n, Modifier.padding(top = 6.dp), 14.sp, 24)
                }
            }
            FlowRow(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                if (g.repo.isNotEmpty()) Btn("Project page") { c.open(Intent(Intent.ACTION_VIEW, Uri.parse(if (g.repo.startsWith("http")) g.repo else "https://github.com/${g.repo}"))) }
                if (pkg != null) Btn("Uninstall") { remove = true }
            }
        }
    }
    val name: @Composable (Dp) -> Unit = { s ->
        Row(verticalAlignment = Alignment.CenterVertically) {
            Face(g, s)
            Column(Modifier.padding(start = 16.dp)) { Title(g.name); Muted(listOf(g.platform, c.version(g.id)).filter { it.isNotEmpty() }.joinToString("  •  ")) }
        }
    }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(ui.pad), Arrangement.spacedBy(12.dp)) {
        head(); if (ui.shape == Shape.Cover) name(64.dp); actions(); info()
    }
    if (remove) AlertDialog({ remove = false }, { TextButton({ remove = false; c.uninstall(g.id) }) { Text("Uninstall") } }, dismissButton = { TextButton({ remove = false }) { Text("Keep") } },
        title = { Text("Uninstall ${g.name}?") }, text = { val o = c.together(g.id).filter { it != g.id }.mapNotNull { c.game(it)?.name }; Text("Its saves on this phone go with it." + if (o.isEmpty()) "" else " So does the rest of the same app: ${o.joinToString(", ")}.") })
}
private fun size(b: Long) = if (b >= 1_000_000_000) "%.1f GB".format(b / 1e9) else "${(b / 1_000_000).coerceAtLeast(1)} MB"
/** release notes without their markdown */
fun plain(s: String) = s.replace("\r", "").replace(Regex("<[^>]*>"), "").replace(Regex("!\\[[^]]*]\\([^)]*\\)"), "").replace(Regex("\\[([^]]*)]\\([^)]*\\)"), "$1")
    .replace(Regex("(?m)^\\s*[#>]+\\s*(\\[!\\w+])?"), "").replace(Regex("(?m)^\\s*[-*]\\s+"), "• ").replace(Regex("[*`_]{2,}|`"), "").replace(Regex("\\n{3,}"), "\n\n").trim()

@Composable
private fun PcTile(g: PcGame) {
    val c = LocalUi.current.cove; var ask by remember { mutableStateOf(false) }
    Tile("pc:" + g.id, g.name, false, { Corner("PC", Color(0xFFE58A1F)) }, { ask = true }) { s -> AsyncImage(c.pc?.art(g.id), null, Modifier.size(s).clip(RoundedCornerShape(s * 0.14f)).background(c.theme.raised).border(2.dp, c.theme.rim, RoundedCornerShape(s * 0.14f)), contentScale = ContentScale.Crop) }
    if (ask) AlertDialog({ ask = false }, { TextButton({ ask = false; c.tell { start(g.id) } }) { Text("Start on the PC") } }, dismissButton = { TextButton({ ask = false }) { Text("Cancel") } }, title = { Text(g.name) })
}

@Composable
fun PcScreen() {
    val ui = LocalUi.current; val c = ui.cove; val s = c.pcState
    if (c.pc == null) return PcConnect()
    var close by remember { mutableStateOf(false) }
    var power by remember { mutableStateOf(false) }
    LazyVerticalGrid(cells(ui.shape), Modifier.fillMaxSize(), contentPadding = PaddingValues(ui.pad), horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        if (s == null) wide("e") {
            Panel {
                Words(c.pcError ?: "Connecting...", 15.sp)
                FlowRow(Modifier.padding(top = 12.dp), Arrangement.spacedBy(10.dp), Arrangement.spacedBy(8.dp)) { Btn("Try again", main = true) { c.pc?.let { c.connect(it.host, it.pin) } }; Btn("Connect again") { c.forgetPc() } }
            }
        } else {
            if (s.playing.isNotEmpty()) wide("now") {
                Panel(pad = 12.dp) { Row(verticalAlignment = Alignment.CenterVertically) {
                    if (ui.shape == Shape.Cover) { AsyncImage(c.pc?.art(s.playingId), null, Modifier.size(60.dp).clip(RoundedCornerShape(14.dp))); Spacer(Modifier.width(12.dp)) }
                    Column(Modifier.weight(1f)) { Words(s.playing, 16.sp, weight = FontWeight.Bold, lines = 2); Muted("Playing for ${s.minutes} min") }
                    Btn("Close", danger = true) { close = true }
                } }
            }
            wide("ctl") {
                Panel(pad = 12.dp) {
                    if (s.music) {
                        Words(s.song.ifEmpty { "Music" }, weight = FontWeight.Bold, lines = 1); if (s.artist.isNotEmpty()) Muted(s.artist, lines = 1)
                        Row(Modifier.fillMaxWidth().padding(vertical = 10.dp), Arrangement.spacedBy(16.dp, Alignment.CenterHorizontally)) {
                            RoundBtn(Ic.prev, "Previous song") { c.tell(true) { send("music/prev") } }
                            RoundBtn(if (s.paused) Ic.play else Ic.pause, if (s.paused) "Play" else "Pause", on = true) { c.tell(true) { send("music/toggle") } }
                            RoundBtn(Ic.next, "Next song") { c.tell(true) { send("music/next") } }
                        }
                    }
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Column(Modifier.weight(1f)) { Words("Volume", weight = FontWeight.Bold); Muted(if (s.volume < 0) "No sound output" else if (s.muted) "Muted" else "${s.volume}%") }
                        RoundBtn(Ic.minus, "Volume down") { c.tell(true) { send("volume/down") } }
                        RoundBtn(Ic.mute, if (s.muted) "Sound on" else "Mute", on = s.muted) { c.tell(true) { send("volume/mute") } }
                        RoundBtn(Ic.plus, "Volume up") { c.tell(true) { send("volume/up") } }
                        RoundBtn(Ic.power, "Power", tint = Color(0xFFE8604C)) { power = true }
                    }
                }
            }
            wide("g") { Section("${s.games.size} games on your PC") }
            items(s.games, { it.id }) { PcTile(it) }
        }
    }
    if (close) AlertDialog({ close = false }, { TextButton({ close = false; c.tell { send("close") } }) { Text("Close game") } }, dismissButton = { TextButton({ close = false }) { Text("Cancel") } },
        title = { Text("Close ${s?.playing}?") }, text = { Text("Save in the game first.") })
    if (power) AlertDialog({ power = false }, { TextButton({ power = false }) { Text("Cancel") } }, title = { Text("Power") }, text = {
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("Restart and Shut down close a running game without saving.")
            listOf("Sleep" to "sleep", "Restart" to "restart", "Shut down" to "shutdown").forEach { (n, w) -> Btn(n, Modifier.fillMaxWidth(), danger = w == "shutdown") { power = false; c.tell { send("power/$w") } } }
        }
    })
}

@Composable
private fun PcConnect() {
    val ui = LocalUi.current; val c = ui.cove
    var addr by rememberSaveable { mutableStateOf("") }; var pin by rememberSaveable { mutableStateOf("") }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(ui.pad), Arrangement.spacedBy(12.dp)) {
        Title("Connect your PC")
        Muted("In Cove on the PC, open Settings > Phone remote and turn it on. It shows an address and a PIN. The phone has to be on the same Wi-Fi.", size = 14.sp)
        Btn(if (c.pcBusy) "Looking..." else "Find my PC", Modifier.fillMaxWidth(), main = addr.isEmpty(), enabled = !c.pcBusy) { c.findPc() }
        c.found?.let { f ->
            if (f.isEmpty()) Muted("Cove wasn't found on this Wi-Fi. Type the address the PC shows.")
            else FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) { f.forEach { Chip(it, addr == it) { addr = it } } }
            LaunchedEffect(f) { if (f.size == 1) addr = f[0] }
        }
        Field(addr, "Address", KeyboardOptions(keyboardType = KeyboardType.Uri)) { s -> addr = s; Pc.address(s)?.second?.takeIf { it.isNotEmpty() }?.let { pin = it } }
        Field(pin, "PIN", KeyboardOptions(keyboardType = KeyboardType.Number)) { pin = it.filter(Char::isDigit).take(6) }
        c.pcError?.let { Words(it, 14.sp, Color(0xFFE8604C)) }
        Btn("Connect", Modifier.fillMaxWidth(), main = addr.isNotEmpty(), enabled = pin.length == 6 && Pc.address(addr) != null && !c.pcBusy) { c.connect(Pc.address(addr)!!.first, pin) }
    }
}

@Composable
fun FriendsScreen() {
    val ui = LocalUi.current; val c = ui.cove; val t = ui.t
    var name by rememberSaveable { mutableStateOf(c.store["name"]) }; var code by rememberSaveable { mutableStateOf("") }
    var gone by remember { mutableStateOf<Friend?>(null) }
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(ui.pad), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        if (!c.friends.ready) item { Muted("This copy of Cove was built without a friends server.", size = 14.sp) }
        else if (c.myCode.isEmpty()) item {
            Panel {
                Muted("This phone gets its own friend code on Cove's friends server. Friends see your name, whether you're online, and what you play (you can turn that off in Settings).", size = 14.sp)
                Field(name, "Your name", KeyboardOptions(capitalization = KeyboardCapitalization.Words), Modifier.padding(vertical = 10.dp)) { name = it.take(40) }
                Btn("Make my friend code", Modifier.fillMaxWidth(), main = true, enabled = name.isNotBlank() && !c.friendBusy) { c.withFriends(null) { register(name.trim()) } }
            }
        } else {
            item { Panel {
                Muted("Your friend code"); Words(c.myCode, 22.sp, weight = FontWeight.Black)
                Row(Modifier.padding(top = 10.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                    Btn("Share") { c.open(Intent.createChooser(Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, "Add me on Cove: ${c.myCode}"), null)) }
                }
            } }
            item { Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Field(code, "A friend's code", KeyboardOptions(capitalization = KeyboardCapitalization.Characters), Modifier.weight(1f)) { code = it }
                Btn("Add", main = true, enabled = code.isNotBlank() && !c.friendBusy) { val x = code; code = ""; c.withFriends("Sent.") { add(x) } }
            } }
            c.friendError?.let { e -> item { Muted(e) } }
            val l = c.friendList
            if (l != null) {
                if (l.incoming.isNotEmpty()) item { Section("Want to be friends") }
                items(l.incoming, { "i" + it.id }) { f -> Person(f, "") { Btn("Accept", main = true) { c.withFriends("You and ${f.name} are friends.") { accept(f.id) } }; RoundBtn(Ic.close, "Decline") { c.withFriends(null) { remove(f.id) } } } }
                items(l.friends, { "f" + it.id }) { f -> Person(f, if (!f.online) "Offline" else if (f.playing.isNotEmpty()) "Playing ${f.playing}" else "Online") { RoundBtn(Ic.close, "Remove ${f.name}") { gone = f } } }
                items(l.outgoing, { "o" + it.id }) { f -> Person(f, "Hasn't answered yet") { RoundBtn(Ic.close, "Cancel") { c.withFriends(null) { remove(f.id) } } } }
                if (l.friends.isEmpty() && l.incoming.isEmpty() && l.outgoing.isEmpty()) item { Muted("No friends yet. Send someone your code.") }
            }
        }
    }
    gone?.let { f -> AlertDialog({ gone = null }, { TextButton({ gone = null; c.withFriends(null) { remove(f.id) } }) { Text("Remove") } }, dismissButton = { TextButton({ gone = null }) { Text("Keep") } }, title = { Text("Remove ${f.name}?") }) }
}
@Composable
private fun Person(f: Friend, line: String, buttons: @Composable RowScope.() -> Unit) = Panel(pad = 12.dp) {
    val t = LocalUi.current.t
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        Box(Modifier.size(44.dp).clip(CircleShape).background(if (f.online) Color(0xFF2BA57F) else t.raised), Alignment.Center) { Words(f.name.take(1).uppercase(), 18.sp, if (f.online) Color.White else t.ink, FontWeight.Black) }
        Column(Modifier.weight(1f)) { Words(f.name, weight = FontWeight.Bold, lines = 1); if (line.isNotEmpty()) Muted(line, lines = 1) }
        buttons()
    }
}

@Composable
fun SettingsScreen() {
    val ui = LocalUi.current; val c = ui.cove; val t = ui.t
    var share by remember { mutableStateOf(c.store["share"] != "off") }; var forget by remember { mutableStateOf(false) }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(ui.pad), Arrangement.spacedBy(12.dp)) {
        Section("Theme")
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            THEMES.forEach { x ->
                val sh = RoundedCornerShape(16.dp); val on = x.id == t.id
                Row(Modifier.press(sh) { c.pickTheme(x) }.background(x.bg).border(if (on) 2.dp else 1.dp, if (on) t.accent else t.line, sh).padding(horizontal = 12.dp, vertical = 12.dp), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
                    Box(Modifier.size(14.dp).clip(CircleShape).background(x.accent)); Box(Modifier.size(14.dp).clip(CircleShape).background(x.accent2)); Words(x.name, 13.sp, x.ink, FontWeight.SemiBold)
                }
            }
        }
        Section("Games")
        Btn("Check for updates", Modifier.fillMaxWidth()) { c.checkUpdates(true) }
        if (c.pc != null) { Section("PC"); Btn("Disconnect from ${c.pc!!.host}", Modifier.fillMaxWidth()) { c.forgetPc() } }
        if (c.myCode.isNotEmpty()) {
            Section("Friends")
            Panel(pad = 12.dp) { Row(verticalAlignment = Alignment.CenterVertically) {
                Words("Show friends what I'm playing", modifier = Modifier.weight(1f)); Switch(share, { share = it; c.store["share"] = if (it) "on" else "off"; c.withFriends(null) { here(null) } })
            } }
            Btn("Delete my friend code", Modifier.fillMaxWidth()) { forget = true }
        }
        Section("Cover screen")
        Muted("PC controls: on the phone, open Settings > Cover screen > Widgets and add Cove. For all of Cove on the cover screen, add it in Good Lock's MultiStar.", size = 14.sp)
        Muted("Cove 3.2.0 for Android", Modifier.padding(top = 8.dp))
    }
    if (forget) AlertDialog({ forget = false }, { TextButton({ forget = false; c.withFriends("Your friend code is deleted.") { forget() } }) { Text("Delete") } }, dismissButton = { TextButton({ forget = false }) { Text("Keep") } },
        title = { Text("Delete your friend code?") }, text = { Text("Your friends lose you from their list, and you can't get this code back.") })
}
