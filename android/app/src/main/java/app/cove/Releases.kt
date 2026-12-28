package app.cove

import android.content.Context
import okhttp3.Request
import org.json.JSONArray
import java.io.File

data class Asset(val name: String, val url: String, val size: Long, val sha256: String)
data class Release(val tag: String, val notes: String, val date: String, val pre: Boolean, val assets: List<Asset>)
/** The Android build a release has. `key` changes when the file does, also for a project that reuses one tag ("nightly"). */
data class Build(val release: Release, val asset: Asset) {
    val key get() = release.tag + "|" + asset.sha256.ifEmpty { asset.name + asset.size }
    val version get() = release.tag
}

object Releases {
    private const val FRESH = 3 * 3600_000L

    fun parse(json: String): List<Release> = JSONArray(json).objects().filter { !it.optBoolean("draft") }.map { r ->
        Release(r.str("tag_name"), r.str("body"), r.str("published_at").take(10), r.optBoolean("prerelease"),
            r.optJSONArray("assets")?.objects().orEmpty().map {
                Asset(it.str("name"), it.str("browser_download_url"), it.optLong("size"), it.str("digest").removePrefix("sha256:"))
            })
    }

    /** How well an .apk fits this phone (higher is better), or null when it doesn't. `abis`: the phone's, best first. */
    fun fit(name: String, abis: List<String>): Int? {
        val n = name.lowercase()
        // left out: other stores' and older phones' builds, ones that pose as a benchmark app, ones that need a PC or an earlier install
        if (!n.endsWith(".apk") || listOf("debug", "gplay", "android10", "shell", "antutu", "ludashi", "armv8.0", "with_pc", "patch").any { it in n }) return null
        val abi = when {
            Regex("x86[_-]64").containsMatchIn(n) -> "x86_64"
            "x86" in n -> "x86"
            "armeabi" in n || "armv7" in n || "v7a" in n || "arm32" in n || "x32" in n -> "armeabi-v7a"
            "arm64" in n || "aarch64" in n || "x64" in n -> "arm64-v8a"
            else -> return 50
        }
        val i = abis.indexOf(abi)
        return if (i < 0) null else 100 - i
    }

    /** The newest release with a build for this phone: a normal release before a pre-release, never a "test-" build. */
    fun pick(all: List<Release>, abis: List<String>): Build? =
        all.filter { !it.tag.startsWith("test", true) }.sortedBy { it.pre }.firstNotNullOfOrNull { r ->
            r.assets.mapNotNull { a -> fit(a.name, abis)?.let { a to it } }.maxByOrNull { it.second }?.let { Build(r, it.first) }
        }

    /** Asks GitHub (remembered for three hours: it allows 60 questions an hour). Call off the main thread. */
    fun load(c: Context, repo: String, force: Boolean = false): List<Release> {
        val f = File(File(c.cacheDir, "releases").apply { mkdirs() }, repo.replace('/', '~') + ".json")
        if (f.isFile && System.currentTimeMillis() - f.lastModified() < (if (force) 60_000L else FRESH)) {
            runCatching { return parse(f.readText()) }
        }
        try {
            val q = Request.Builder().url("https://api.github.com/repos/$repo/releases?per_page=30")
                .header("Accept", "application/vnd.github+json").header("User-Agent", "Cove-Android").build()
            Net.http.newCall(q).execute().use { r ->
                if (r.code == 403 || r.code == 429) error("GitHub wants a pause. Try again in an hour.")
                if (!r.isSuccessful) error("GitHub answered ${r.code}.")
                val t = r.body.string()
                return parse(t).also { f.writeText(t) }
            }
        } catch (e: Exception) {
            if (f.isFile) runCatching { return parse(f.readText()) }
            throw if (e is IllegalStateException) e else IllegalStateException("Couldn't reach GitHub. Check your connection.")
        }
    }
}
