package app.cove

import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.foundation.border
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.graphics.PointMode
import androidx.compose.ui.graphics.StrokeCap
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.repeatOnLifecycle
import androidx.window.layout.FoldingFeature
import androidx.window.layout.WindowInfoTracker
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** Tall: the phone open. Cover: the small screen outside (or a small window). Wide: sideways. */
enum class Shape { Tall, Cover, Wide }
class Ui(val cove: Cove, val shape: Shape) { val t get() = cove.theme; val pad: Dp get() = if (shape == Shape.Cover) 10.dp else 14.dp }
val LocalUi = staticCompositionLocalOf<Ui> { error("no ui") }

fun shapeOf(w: Float, h: Float) = when { w > h * 1.2f && w >= 520 -> Shape.Wide; h < 560 -> Shape.Cover; else -> Shape.Tall }

class MainActivity : ComponentActivity() {
    private val cove get() = (application as CoveApp).state
    /** where the fold is while the phone stands half open, in pixels from the top; 0 when it doesn't */
    private var fold by mutableIntStateOf(0)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        // the clock and battery are in Cove's own bar; swipe down for the phone's
        WindowCompat.getInsetsController(window, window.decorView).apply {
            systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            hide(WindowInsetsCompat.Type.statusBars())
        }
        if (savedInstanceState == null) openTab(intent)
        lifecycleScope.launch {
            repeatOnLifecycle(Lifecycle.State.STARTED) {
                launch {
                    WindowInfoTracker.getOrCreate(this@MainActivity).windowLayoutInfo(this@MainActivity).collect { i ->
                        fold = i.displayFeatures.filterIsInstance<FoldingFeature>()
                            .find { it.state == FoldingFeature.State.HALF_OPENED && it.orientation == FoldingFeature.Orientation.HORIZONTAL }?.bounds?.top ?: 0
                    }
                }
                launch { while (true) { cove.pollPc(); delay(if (cove.tab == Tab.Pc) 3000 else 15000) } }
                launch { while (true) { cove.pollFriends(); delay(60_000) } }
            }
        }
        setContent { Root(cove, fold) { light ->
            val s = if (light) SystemBarStyle.light(0, 0) else SystemBarStyle.dark(0)
            enableEdgeToEdge(s, s)
        } }
    }
    override fun onNewIntent(intent: Intent) { super.onNewIntent(intent); openTab(intent) }
    override fun onResume() { super.onResume(); cove.refresh() }
    private fun openTab(i: Intent) { i.getStringExtra("tab")?.let { n -> Tab.entries.find { it.name == n }?.let { cove.page = null; cove.tab = it } } }
}

@Composable
fun Root(cove: Cove, fold: Int, bars: (Boolean) -> Unit) {
    val t = cove.theme
    LaunchedEffect(t.light) { bars(t.light) }
    val scheme = (if (t.light) lightColorScheme() else darkColorScheme()).copy(primary = t.accent, onPrimary = t.onAccent, surface = t.n(0.08f), onSurface = t.ink, background = t.bg, onBackground = t.ink, onSurfaceVariant = t.muted, outline = t.n(0.4f), surfaceContainerHigh = t.n(0.12f))
    MaterialTheme(scheme) {
        val a = t.accent; val b = t.accent2
        BoxWithConstraints(Modifier.fillMaxSize().background(t.bg).drawWithCache { onDrawBehind {
            val k = if (t.light) 0.30f else 0.42f
            drawRect(Brush.radialGradient(listOf(a.copy(alpha = k), Color.Transparent), Offset(size.width * 0.2f, 0f), size.maxDimension * 0.55f))
            drawRect(Brush.radialGradient(listOf(b.copy(alpha = k * 0.8f), Color.Transparent), Offset(size.width, size.height * 0.08f), size.maxDimension * 0.45f))
            drawRect(Brush.radialGradient(listOf(t.accent2.copy(alpha = 0.34f), Color.Transparent), Offset(size.width, size.height), size.maxDimension * 0.5f))
            // very fine dots, as on dotted paper
            val step = 11.dp.toPx(); val dot = if (t.light) Color.White.copy(alpha = 0.7f) else Color.White.copy(alpha = 0.06f)
            val pts = ArrayList<Offset>(); var y = step / 2
            while (y < size.height) { var x = step / 2; while (x < size.width) { pts.add(Offset(x, y)); x += step }; y += step }
            drawPoints(pts, PointMode.Points, dot, 2.2.dp.toPx(), StrokeCap.Round)
        } }) {
            val ui = Ui(cove, if (fold > 0) Shape.Tall else shapeOf(maxWidth.value, maxHeight.value))
            val tall = maxHeight
            val typing = WindowInsets.ime.getBottom(LocalDensity.current) > 0
            CompositionLocalProvider(LocalUi provides ui) {
                BackHandler(cove.page != null || cove.tab != Tab.Home) { if (cove.page != null) cove.page = null else { cove.tab = Tab.Home; cove.picked = null } }
                val safe = WindowInsets.safeDrawing
                when {
                    // two screens, one above the other; half folded, the edge between them is the phone's own fold
                    ui.shape == Shape.Tall -> Column(Modifier.fillMaxSize()) {
                        val top = if (fold > 0) with(LocalDensity.current) { fold.toDp() } else tall * 0.37f
                        if (typing && fold == 0) Spacer(Modifier.windowInsetsPadding(safe.only(WindowInsetsSides.Top)))
                        else Box(Modifier.fillMaxWidth().height(top).windowInsetsPadding(safe.only(WindowInsetsSides.Top))) { Stage(cove) }
                        Box(Modifier.fillMaxWidth().weight(1f).windowInsetsPadding(safe.only(WindowInsetsSides.Bottom + WindowInsetsSides.Horizontal)).padding(top = 10.dp)) { Lower(cove) }
                    }
                    ui.shape == Shape.Wide -> Row(Modifier.fillMaxSize().windowInsetsPadding(safe)) {
                        if (!typing) Box(Modifier.weight(0.9f).fillMaxHeight()) { Stage(cove) }
                        Box(Modifier.weight(1f).fillMaxHeight().padding(top = 8.dp)) { Lower(cove) }
                    }
                    else -> Box(Modifier.fillMaxSize().windowInsetsPadding(safe).padding(top = 6.dp)) { Lower(cove) }
                }
            }
        }
    }
}

/** The lower screen: the bar with the icons, and under it a panel with what's picked in it. */
@Composable
private fun Lower(cove: Cove) {
    val ui = LocalUi.current; val t = ui.t
    val side = if (ui.shape == Shape.Cover) 8.dp else 12.dp
    Box(Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxSize()) {
            NavBar(Modifier.fillMaxWidth().padding(horizontal = side))
            val sh = RoundedCornerShape(topStart = 22.dp, topEnd = 22.dp, bottomStart = 22.dp, bottomEnd = 22.dp)
            Box(Modifier.weight(1f).fillMaxWidth().padding(horizontal = side, vertical = 8.dp).clip(sh).background(t.panel.copy(alpha = if (t.light) 0.62f else 0.55f)).border(1.5.dp, t.rim, sh)) {
                val page = cove.page
                if (page != null) GamePage(page) else when (cove.tab) {
                    Tab.Home -> HomeScreen()
                    Tab.Games -> GamesScreen()
                    Tab.Pc -> PcScreen()
                    Tab.Friends -> FriendsScreen()
                    Tab.Settings -> SettingsScreen()
                }
            }
        }
        cove.message?.let { Toast(it, Modifier.align(Alignment.BottomCenter).padding(bottom = 20.dp)) { cove.message = null } }
    }
}
