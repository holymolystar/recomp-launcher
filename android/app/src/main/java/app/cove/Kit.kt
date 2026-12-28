package app.cove

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.*
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.scale
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.*
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.*
import kotlin.math.cos
import kotlin.math.sin

/** Icons as lines on a 24 x 24 grid. */
object Ic {
    const val home = "M4,11L12,4L20,11M6,10V20H18V10M10,20V14H14V20"
    const val pad = "M7,7H17A5,5 0 0 1 22,12L21,17A2.4,2.4 0 0 1 17,18L15,15H9L7,18A2.4,2.4 0 0 1 3,17L2,12A5,5 0 0 1 7,7ZM8,9.5V12.5M6.5,11H9.5M15.5,10V10.1M17.5,12V12.1"
    const val pc = "M3,4H21V16H3ZM12,16V20M8,20H16"
    const val people = "M9,11A3.5,3.5 0 1 0 9,4A3.5,3.5 0 0 0 9,11ZM2.5,20A6.5,6.5 0 0 1 15.5,20M16,4.6A3.3,3.3 0 0 1 16,10.6M18,14.2A6,6 0 0 1 21.5,20"
    const val gear = "M12,15A3,3 0 1 0 12,9A3,3 0 0 0 12,15ZM12,3V6M12,18V21M3,12H6M18,12H21M5.6,5.6L7.8,7.8M16.2,16.2L18.4,18.4M18.4,5.6L16.2,7.8M7.8,16.2L5.6,18.4"
    const val back = "M15,5L8,12L15,19"
    const val star = "M12,3.5L14.6,9L20.5,9.7L16.1,13.8L17.3,19.7L12,16.8L6.7,19.7L7.9,13.8L3.5,9.7L9.4,9Z"
    const val prev = "M6,5V19M19,5L9,12L19,19Z"
    const val next = "M18,5V19M5,5L15,12L5,19Z"
    const val play = "M7,4.5L19,12L7,19.5Z"
    const val pause = "M8,5V19M16,5V19"
    const val minus = "M5,12H19"
    const val plus = "M5,12H19M12,5V19"
    const val mute = "M4,9V15H8L13,19V5L8,9ZM17,9L21,15M21,9L17,15"
    const val power = "M12,3V11M7,6.5A8,8 0 1 0 17,6.5"
    const val close = "M6,6L18,18M18,6L6,18"
}
fun svg(d: String): Path = PathParser().parsePathString(d).toPath()

@Composable
fun Icon(d: String, size: Dp = 24.dp, tint: Color = LocalContentColor.current, fill: Boolean = false) {
    val p = remember(d) { svg(d) }
    Canvas(Modifier.size(size)) {
        scale(this.size.width / 24f, Offset.Zero) {
            if (fill) drawPath(p, tint)
            drawPath(p, tint, style = Stroke(2f, cap = StrokeCap.Round, join = StrokeJoin.Round))
        }
    }
}

/** Tappable, and pickable with a controller: the picked one gets the glow frame. */
@Composable
fun Modifier.press(shape: androidx.compose.ui.graphics.Shape, label: String? = null, enabled: Boolean = true, role: Role = Role.Button, onClick: () -> Unit): Modifier {
    val s = remember { MutableInteractionSource() }
    val focused by s.collectIsFocusedAsState()
    val down by s.collectIsPressedAsState()
    val k by animateFloatAsState(if (down) 0.96f else 1f, label = "press")
    val t = LocalUi.current.t
    return this.scale(k)
        .then(if (focused) Modifier.border(3.dp, Brush.linearGradient(t.frame), shape) else Modifier)
        .clip(shape).clickable(s, ripple(), enabled, role = role, onClick = onClick)
        .then(if (label != null) Modifier.semantics { contentDescription = label } else Modifier)
}

@Composable
fun Panel(modifier: Modifier = Modifier, pad: Dp = 16.dp, content: @Composable ColumnScope.() -> Unit) {
    val t = LocalUi.current.t; val s = RoundedCornerShape(20.dp)
    Column(modifier.fillMaxWidth().clip(s).background(t.panel).border(1.5.dp, t.rim, s).padding(pad), content = content)
}
@Composable
fun Words(s: String, size: TextUnit = 15.sp, color: Color = LocalUi.current.t.ink, weight: FontWeight = FontWeight.Normal, modifier: Modifier = Modifier, lines: Int = Int.MAX_VALUE, align: TextAlign? = null) =
    Text(s, modifier, color, fontSize = size, fontWeight = weight, maxLines = lines, overflow = TextOverflow.Ellipsis, textAlign = align, lineHeight = size * 1.35f)
@Composable
fun Muted(s: String, modifier: Modifier = Modifier, size: TextUnit = 13.sp, lines: Int = Int.MAX_VALUE, align: TextAlign? = null) = Words(s, size, LocalUi.current.t.muted, modifier = modifier, lines = lines, align = align)
@Composable
fun Title(s: String, modifier: Modifier = Modifier) = Words(s, if (LocalUi.current.shape == app.cove.Shape.Cover) 18.sp else 26.sp, weight = FontWeight.Black, modifier = modifier.semantics { heading() }, lines = 2)
@Composable
fun Section(s: String) = Words(s, 15.sp, weight = FontWeight.Bold, modifier = Modifier.padding(top = 10.dp, bottom = 2.dp).semantics { heading() })

@Composable
fun Btn(text: String, modifier: Modifier = Modifier, main: Boolean = false, danger: Boolean = false, enabled: Boolean = true, onClick: () -> Unit) {
    val t = LocalUi.current.t
    val bg = when { !enabled -> t.n(0.15f); danger -> Color(0xFFD9433A); main -> t.accent; else -> t.raised }
    val ink = when { !enabled -> t.muted; danger -> Color.White; main -> t.onAccent; else -> t.ink }
    Box(modifier.heightIn(min = 48.dp).press(CircleShape, enabled = enabled, onClick = onClick).background(bg).padding(horizontal = 20.dp, vertical = 11.dp), Alignment.Center) {
        Words(text, 15.sp, ink, FontWeight.Bold, lines = 1)
    }
}
@Composable
fun RoundBtn(icon: String, label: String, modifier: Modifier = Modifier, on: Boolean = false, tint: Color? = null, fill: Boolean = false, onClick: () -> Unit) {
    val t = LocalUi.current.t
    Box(modifier.size(48.dp).press(CircleShape, label, onClick = onClick).background(if (on) t.accent else t.raised), Alignment.Center) { Icon(icon, 22.dp, tint ?: if (on) t.onAccent else t.ink, fill) }
}
@Composable
fun Chip(text: String, on: Boolean, onClick: () -> Unit) {
    val t = LocalUi.current.t
    Box(Modifier.heightIn(min = 40.dp).press(CircleShape, onClick = onClick).background(if (on) t.accent else t.panel).semantics { selected = on }.padding(horizontal = 16.dp, vertical = 9.dp), Alignment.Center) {
        Words(text, 14.sp, if (on) t.onAccent else t.ink, FontWeight.SemiBold, lines = 1)
    }
}
@Composable
fun Field(value: String, label: String, keys: KeyboardOptions = KeyboardOptions.Default, modifier: Modifier = Modifier, onChange: (String) -> Unit) =
    OutlinedTextField(value, onChange, modifier.fillMaxWidth(), label = { Text(label) }, singleLine = true, shape = RoundedCornerShape(18.dp), keyboardOptions = keys)

@Composable
fun Toast(s: String, modifier: Modifier, onClick: () -> Unit) {
    val t = LocalUi.current.t; val sh = RoundedCornerShape(22.dp)
    Box(modifier.padding(horizontal = 16.dp).widthIn(max = 480.dp).shadow(12.dp, sh).press(sh, onClick = onClick).background(t.n(0.22f)).border(1.dp, t.line, sh).padding(horizontal = 18.dp, vertical = 13.dp)) { Words(s, 14.sp) }
}

/** A chunky icon: white inside, a thick coloured edge from top to bottom. */
@Composable
fun Chunky(kind: Tab, size: Dp) {
    val (d, a, b) = when (kind) {
        Tab.Home -> Triple("M12,3.2L3.6,10.4V20.2H9.4V14.6H14.6V20.2H20.4V10.4Z", 0xFFB59BFF, 0xFF6A35F0)
        Tab.Games -> Triple("M7,6.5H17A5.4,5.4 0 0 1 17,17.3Q14.8,17.3 13.6,15.6H10.4Q9.2,17.3 7,17.3A5.4,5.4 0 0 1 7,6.5Z", 0xFF4FE0F5, 0xFF1C8FE0)
        Tab.Pc -> Triple("M3.4,4H20.6V14.8H13.6V17.6H17V20.4H7V17.6H10.4V14.8H3.4Z", 0xFFFFD75E, 0xFFF08A1C)
        Tab.Friends -> Triple("M6.5,3.6H17.5A2.9,2.9 0 0 1 20.4,6.5V17.5A2.9,2.9 0 0 1 17.5,20.4H6.5A2.9,2.9 0 0 1 3.6,17.5V6.5A2.9,2.9 0 0 1 6.5,3.6Z", 0xFF6FF0C0, 0xFF1FB58A)
        Tab.Settings -> Triple("M12,3L14.2,5.6L17.6,5.2L18.4,8.5L21.4,10.2L20,13.3L21,16.6L17.8,17.6L16.2,20.6L12.9,19.6L9.7,20.8L7.7,18L4.4,17.4L4.5,14L2.7,11.1L5.3,9L5.8,5.6L9.2,5.6Z", 0xFFFF7D8C, 0xFFDC2F4E)
    }
    val marks = when (kind) {
        Tab.Games -> "M7.4,10V13.8M5.5,11.9H9.3M16.6,10.4V10.5M18,13.2V13.3"
        Tab.Pc -> "M10.4,7.2L14.2,9.4L10.4,11.6Z"
        Tab.Friends -> "M9,9V10.4M15,9V10.4M8.4,14Q12,17.4 15.6,14"
        Tab.Settings -> "M12,9.4A2.4,2.4 0 1 1 11.99,9.4Z"
        else -> null
    }
    val p = remember(kind) { svg(d) }; val m = remember(kind) { marks?.let { svg(it) } }
    Canvas(Modifier.size(size)) {
        val g = Brush.verticalGradient(listOf(Color(a), Color(b)), 2f, 22f)
        scale(this.size.width / 24f, Offset.Zero) {
            drawPath(p, g, style = Stroke(4f, join = StrokeJoin.Round)); drawPath(p, Color.White)
            m?.let { drawPath(it, g, style = Stroke(1.9f, cap = StrokeCap.Round, join = StrokeJoin.Round)) }
        }
    }
}

@Composable
fun NavBar(modifier: Modifier) {
    val ui = LocalUi.current; val t = ui.t; val c = ui.cove
    Row(modifier, Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
        val sh = RoundedCornerShape(26.dp)
        Row(Modifier.weight(1f).clip(sh).background(t.panel).border(1.5.dp, t.rim, sh).padding(horizontal = 6.dp)) {
            Tab.entries.forEach { tab ->
                val on = c.tab == tab
                val lift by animateFloatAsState(if (on) 1.14f else 0.92f, label = "tab")
                Box(Modifier.weight(1f).height(52.dp).press(RoundedCornerShape(20.dp), tab.title, role = Role.Tab) { c.page = null; c.picked = null; c.tab = tab }.semantics { selected = on }, Alignment.Center) {
                    Box(Modifier.scale(lift).then(if (on) Modifier else Modifier.alpha(0.94f))) { Chunky(tab, 28.dp) }
                    if (on) Box(Modifier.align(Alignment.BottomCenter).padding(bottom = 4.dp).size(16.dp, 3.dp).clip(CircleShape).background(Brush.horizontalGradient(t.frame)))
                }
            }
        }
        // you: your initial, or Cove's wave
        Box(Modifier.size(50.dp).press(CircleShape, "Your profile") { c.page = null; c.tab = Tab.Friends }.background(Brush.verticalGradient(listOf(Color(0xFF6FBBFF), Color(0xFF6A55E8)))).border(2.dp, if (t.light) Color.White else t.rim, CircleShape), Alignment.Center) {
            val n = c.store["name"].takeIf { c.myCode.isNotEmpty() }.orEmpty()
            if (n.isNotEmpty()) Words(n.take(1).uppercase(), 22.sp, Color.White, FontWeight.Black) else Icon("M3,15Q7,7 13,9Q18,11 15.5,14Q19,15 21,12V13A9,9 0 0 1 3.4,15Z", 28.dp, Color.White, true)
        }
    }
}

/** A bar that grows out of the screen's edge, as in iiSU. */
@Composable
fun EdgeBar(left: Boolean, modifier: Modifier = Modifier, low: Boolean = false, content: @Composable RowScope.() -> Unit) {
    val t = LocalUi.current.t; val r = 18.dp
    val sh = when { low -> RoundedCornerShape(topStart = r); left -> RoundedCornerShape(topEnd = 8.dp, bottomEnd = r); else -> RoundedCornerShape(topStart = 8.dp, bottomStart = r) }
    Row(modifier.clip(sh).background(t.panel).border(1.5.dp, t.rim, sh), verticalAlignment = Alignment.CenterVertically, content = content)
}

// ---------- drawn tiles: the launcher's own symbols (rust/src/icons.rs), on a 256 x 256 grid ----------
private sealed interface Part
private class F(val p: Path) : Part
private class L(val p: Path, val w: Float) : Part
private fun f(d: String) = F(svg(d))
private fun l(d: String, w: Float) = L(svg(d), w)
private fun oval(x: Float, y: Float, rx: Float, ry: Float = rx) = Path().apply { addOval(Rect(x - rx, y - ry, x + rx, y + ry)) }
private fun cut(a: Path, b: Path) = F(Path.combine(PathOperation.Difference, a, b))
private fun rays(x: Float, y: Float, a: Float, b: Float, n: Int) = Path().apply {
    repeat(n) { val r = 2 * Math.PI * it / n; moveTo(x + a * cos(r).toFloat(), y + a * sin(r).toFloat()); lineTo(x + b * cos(r).toFloat(), y + b * sin(r).toFloat()) }
}
private fun symbol(id: String): List<Part>? = when (id) {
    "totk" -> listOf(l("M128,58 A70,70 0 1 1 58,128", 18f), l("M128,96 A32,32 0 1 0 160,128", 14f), F(oval(128f, 128f, 9f)))
    "smo" -> listOf(cut(oval(122f, 136f, 70f), oval(152f, 110f, 60f)), f("M184,52 L192,74 L215,74 L196,88 L203,110 L184,96 L165,110 L172,88 L153,74 L176,74 Z"))
    "wwhd" -> listOf(f("M130,44 L130,160 L74,160 Z"), f("M140,70 L140,160 L188,160 Z"), f("M52,170 L204,170 L184,196 L72,196 Z"), l("M46,222 Q66,208 86,222 T126,222 T166,222 T206,222", 10f))
    "tod" -> listOf(l("M152,104 L82,174", 36f), cut(oval(166f, 90f, 46f), svg("M183.7,93.5 L162.5,72.3 L204.9,30.1 L226.1,51.3 Z")))
    "acit" -> listOf(L(oval(128f, 132f, 70f), 16f), l("M128,132 L128,90", 12f), l("M128,132 L160,152", 12f), F(oval(128f, 132f, 10f)), l("M172,77 L158,98 L174,110 L162,128", 8f))
    "mp6" -> listOf(F(oval(98f, 100f, 34f)), L(rays(98f, 100f, 46f, 62f, 8), 10f), cut(oval(166f, 162f, 50f), oval(190f, 140f, 44f)))
    "mkwii" -> listOf(L(oval(128f, 128f, 76f), 20f), F(oval(128f, 128f, 24f)), l("M52,128 L104,128 M152,128 L204,128 M128,152 L128,204", 18f))
    "sms" -> listOf(F(oval(128f, 100f, 36f)), L(rays(128f, 100f, 48f, 64f, 10), 10f), l("M44,174 Q64,160 86,174 T128,174 T170,174 T212,174", 11f), l("M64,206 Q84,192 106,206 T148,206 T190,206", 11f))
    "botw" -> listOf(f("M30,212 L96,118 L132,166 L158,134 L226,212 Z"), l("M112,62 Q156,30 200,62", 14f), l("M112,62 L156,100 L200,62", 4f), F(oval(156f, 104f, 9f)))
    "nsmbu", "nsmbw" -> listOf(f("M28,214 Q128,150 228,214 Z"), l("M150,184 L150,48", 12f), f("M156,52 L214,74 L156,98 Z"), F(oval(150f, 44f, 11f)))
    "pkla", "pokopia", "pkstadium", "pkss", "pkgen", "pmd", "pkblack", "pksnap", "pklgpe", "pkswsh" ->
        listOf(f("M128,128 C164,128 196,166 190,190 C184,212 160,204 128,204 C96,204 72,212 66,190 C60,166 92,128 128,128 Z")) +
            listOf(66f to 112f, 102f to 76f, 154f to 76f, 190f to 112f).map { (x, y) -> F(oval(x, y, 20f, 26f)) }
    "pikmin" -> listOf(l("M128,214 C124,176 136,140 128,104", 14f), f("M128,104 C92,96 72,62 84,34 C114,40 134,70 128,104 Z"))
    "pikmin2" -> listOf(l("M128,214 C124,176 136,140 128,112", 14f)) + (0..4).map { val r = Math.toRadians(it * 72.0); cut(oval(128 + 30 * sin(r).toFloat(), 84 - 30 * cos(r).toFloat(), 22f), oval(128f, 84f, 15f)) } + F(oval(128f, 84f, 9f))
    "smg" -> listOf(f("M128,36 L152,100 L220,102 L166,144 L186,210 L128,172 L70,210 L90,144 L36,102 L104,100 Z"))
    else -> null
}
private fun DrawScope.parts(l: List<Part>, c: Color) = l.forEach { when (it) { is F -> drawPath(it.p, c); is L -> drawPath(it.p, c, style = Stroke(it.w, cap = StrokeCap.Round, join = StrokeJoin.Round)) } }

/** A game's drawing (its symbol, or its short name) without the card. */
@Composable
fun Mark(g: Game, size: Dp, alpha: Float = 1f, modifier: Modifier = Modifier) {
    val parts = remember(g.id) { symbol(g.id) }
    Box(modifier.size(size), Alignment.Center) {
        if (parts != null) Canvas(Modifier.fillMaxSize()) { scale(this.size.width / 256f, Offset.Zero) { if (alpha == 1f) translate(0f, 7f) { parts(parts, Color.Black.copy(alpha = 0.25f)) }; parts(parts, Color.White.copy(alpha = alpha)) } }
        else Text(g.short, color = Color.White.copy(alpha = alpha), fontWeight = FontWeight.Black, maxLines = 1, softWrap = false, fontSize = with(LocalDensity.current) { (size * (if (g.short.length <= 3) 0.42f else 1.45f / g.short.length)).toSp() },
            style = androidx.compose.ui.text.TextStyle(shadow = if (alpha == 1f) Shadow(Color.Black.copy(alpha = 0.3f), Offset(0f, 8f), 6f) else null))
    }
}

/** A game's square, as Cove draws it. `size` is its side. */
@Composable
fun Face(g: Game, size: Dp, modifier: Modifier = Modifier) {
    val parts = remember(g.id) { symbol(g.id) }
    val sh = RoundedCornerShape(size * 0.14f)
    Box(modifier.size(size).clip(sh).background(Brush.linearGradient(listOf(g.c1, g.c2))).background(Brush.verticalGradient(listOf(Color.White.copy(alpha = 0.28f), Color.Transparent)))
        .border(size * 0.022f, Brush.linearGradient(listOf(Color.White.copy(alpha = 0.7f), Color(0xFF9C8FD0).copy(alpha = 0.7f))), sh), Alignment.Center) {
        if (parts != null) Canvas(Modifier.fillMaxSize()) {
            scale(this.size.width / 256f, Offset.Zero) { translate(0f, 6f) { parts(parts, Color.Black.copy(alpha = 0.22f)) }; parts(parts, Color.White) }
        } else {
            val k = when (g.short.length) { in 0..3 -> 0.34f; 4 -> 0.27f; 5 -> 0.22f; else -> 0.17f }
            Text(g.short, color = Color.White, fontWeight = FontWeight.Black, maxLines = 1, softWrap = false, fontSize = with(LocalDensity.current) { (size * k).toSp() },
                style = androidx.compose.ui.text.TextStyle(shadow = Shadow(Color.Black.copy(alpha = 0.25f), Offset(0f, 5f), 3f)))
        }
    }
}
