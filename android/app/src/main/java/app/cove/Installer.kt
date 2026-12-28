package app.cove

import android.app.DownloadManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.net.Uri
import android.os.Build
import androidx.core.content.IntentCompat
import java.io.File
import java.security.MessageDigest

/** Downloads with Android's own download manager (it goes on when Cove is closed) and hands the file to the installer. */
object Installer {
    private fun dm(c: Context) = c.getSystemService(DownloadManager::class.java)
    fun file(c: Context, id: String) = File(c.getExternalFilesDir("apk"), "$id.apk")

    fun download(c: Context, g: Game, a: Asset): Long {
        require(a.url.startsWith("https://"))
        file(c, g.id).delete()
        return dm(c).enqueue(DownloadManager.Request(Uri.parse(a.url)).setTitle(g.name).setDescription("Cove")
            .setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE)
            .setDestinationInExternalFilesDir(c, "apk", "${g.id}.apk"))
    }
    /** 0..1, 1 when done, or null when it failed or was cancelled */
    fun progress(c: Context, dl: Long): Float? = dm(c).query(DownloadManager.Query().setFilterById(dl))?.use { q ->
        if (!q.moveToFirst()) return null
        fun n(k: String) = q.getLong(q.getColumnIndexOrThrow(k))
        when (n(DownloadManager.COLUMN_STATUS).toInt()) {
            DownloadManager.STATUS_SUCCESSFUL -> 1f
            DownloadManager.STATUS_FAILED -> null
            else -> (n(DownloadManager.COLUMN_BYTES_DOWNLOADED_SO_FAR).toFloat() / n(DownloadManager.COLUMN_TOTAL_SIZE_BYTES).coerceAtLeast(1)).coerceIn(0f, 0.99f)
        }
    }
    fun cancel(c: Context, dl: Long) { dm(c).remove(dl) }

    /** Checks the file and opens Android's own install question. Returns the app's package name. */
    fun install(c: Context, id: String, sha256: String): String {
        val f = file(c, id)
        check(f.isFile) { "The download is gone. Try again." }
        if (sha256.isNotEmpty()) {
            val md = MessageDigest.getInstance("SHA-256")
            f.inputStream().use { s -> val b = ByteArray(1 shl 16); while (true) { val n = s.read(b); if (n < 0) break; md.update(b, 0, n) } }
            if (!md.digest().joinToString("") { "%02x".format(it) }.equals(sha256, true)) {
                f.delete(); error("The download is damaged. Try again.")
            }
        }
        val pkg = c.packageManager.getPackageArchiveInfo(f.path, 0)?.packageName ?: error("That file isn't an app this phone can read.")
        check(pkg != c.packageName) { "That file isn't a game." }
        val pi = c.packageManager.packageInstaller
        val sid = pi.createSession(PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL).apply { setAppPackageName(pkg); setSize(f.length()) })
        pi.openSession(sid).use { s ->
            s.openWrite("base.apk", 0, f.length()).use { o -> f.inputStream().use { it.copyTo(o, 1 shl 16) }; s.fsync(o) }
            s.commit(result(c, sid, Intent(c, InstallReceiver::class.java).putExtra("id", id).putExtra("pkg", pkg)))
        }
        return pkg
    }
    fun uninstall(c: Context, id: String, pkg: String) {
        c.packageManager.packageInstaller.uninstall(pkg, result(c, pkg.hashCode(), Intent(c, InstallReceiver::class.java).putExtra("id", id).putExtra("pkg", pkg).putExtra("remove", true)))
    }
    private fun result(c: Context, code: Int, i: Intent) = PendingIntent.getBroadcast(c, code, i,
        PendingIntent.FLAG_UPDATE_CURRENT or (if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0)).intentSender
}

class InstallReceiver : BroadcastReceiver() {
    override fun onReceive(c: Context, i: Intent) {
        val vm = (c.applicationContext as CoveApp).state
        val id = i.getStringExtra("id") ?: return
        val removing = i.getBooleanExtra("remove", false)
        when (i.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)) {
            PackageInstaller.STATUS_PENDING_USER_ACTION ->
                IntentCompat.getParcelableExtra(i, Intent.EXTRA_INTENT, Intent::class.java)?.let { c.startActivity(it.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
            PackageInstaller.STATUS_SUCCESS -> if (removing) vm.removed(id) else vm.installed(id, i.getStringExtra("pkg").orEmpty())
            PackageInstaller.STATUS_FAILURE_ABORTED -> vm.stopped(id, if (removing) null else "Not installed.")
            PackageInstaller.STATUS_FAILURE_CONFLICT -> vm.stopped(id, "Another version of this game from someone else is installed. Uninstall that one first (that removes its saves).")
            PackageInstaller.STATUS_FAILURE_INCOMPATIBLE -> vm.stopped(id, "This game doesn't work on this phone.")
            PackageInstaller.STATUS_FAILURE_STORAGE -> vm.stopped(id, "There isn't enough free space.")
            PackageInstaller.STATUS_FAILURE_BLOCKED -> vm.stopped(id, "The phone blocked it. On a Samsung, turn off Auto Blocker in Settings > Security and privacy to install games from GitHub.")
            else -> vm.stopped(id, "Android couldn't ${if (removing) "uninstall" else "install"} it: ${i.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE) ?: "no reason given"}")
        }
    }
}
