package app.cove

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.widget.RemoteViews
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

/** Music and volume of the PC on the cover screen (and the home screen): works with the phone closed. */
class PcWidget : AppWidgetProvider() {
    override fun onUpdate(c: Context, m: AppWidgetManager, ids: IntArray) = work(c, null)
    override fun onReceive(c: Context, i: Intent) { if (i.action == PRESS) work(c, i.getStringExtra("what")) else super.onReceive(c, i) }

    private fun work(c: Context, what: String?) {
        val done = goAsync()
        val cove = (c.applicationContext as CoveApp).state
        cove.scope.launch {
            try {
                withTimeoutOrNull(8500) {
                    val pc = cove.pc
                    if (pc == null) { draw(c, "Cove", "Tap to connect your PC"); return@withTimeoutOrNull }
                    try {
                        if (what != null) { pc.send(what); delay(350) }
                        val s = pc.state()
                        draw(c, s.playing.ifEmpty { s.song.ifEmpty { "Your PC" } },
                            listOf(if (s.playing.isNotEmpty()) s.song else s.artist, if (s.muted) "Muted" else if (s.volume >= 0) "Volume ${s.volume}%" else "").filter { it.isNotEmpty() }.joinToString("  •  "))
                    } catch (e: WrongPin) { draw(c, "Cove", "The PIN changed. Tap to connect again.") }
                    catch (e: Exception) { draw(c, "Your PC", "Not reachable right now") }
                }
            } finally { done.finish() }
        }
    }
    companion object {
        private const val PRESS = "app.cove.PRESS"
        fun refresh(c: Context) {
            val ids = AppWidgetManager.getInstance(c).getAppWidgetIds(ComponentName(c, PcWidget::class.java))
            if (ids.isNotEmpty()) c.sendBroadcast(Intent(c, PcWidget::class.java).setAction(AppWidgetManager.ACTION_APPWIDGET_UPDATE).putExtra(AppWidgetManager.EXTRA_APPWIDGET_IDS, ids))
        }
        private fun draw(c: Context, title: String, sub: String) {
            val v = RemoteViews(c.packageName, R.layout.pc_widget)
            v.setTextViewText(R.id.title, title); v.setTextViewText(R.id.sub, sub)
            v.setOnClickPendingIntent(R.id.head, PendingIntent.getActivity(c, 0, Intent(c, MainActivity::class.java).putExtra("tab", "Pc"), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT))
            listOf(R.id.prev to "music/prev", R.id.play to "music/toggle", R.id.next to "music/next", R.id.down to "volume/down", R.id.mute to "volume/mute", R.id.up to "volume/up").forEach { (id, what) ->
                v.setOnClickPendingIntent(id, PendingIntent.getBroadcast(c, id, Intent(c, PcWidget::class.java).setAction(PRESS).putExtra("what", what), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT))
            }
            AppWidgetManager.getInstance(c).updateAppWidget(ComponentName(c, PcWidget::class.java), v)
        }
    }
}
