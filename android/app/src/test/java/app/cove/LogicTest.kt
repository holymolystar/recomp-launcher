package app.cove

import org.junit.Assert.*
import org.junit.Test

class LogicTest {
    private val phone = listOf("arm64-v8a")
    private fun rel(tag: String, pre: Boolean, vararg names: String) = Release(tag, "", "", pre, names.map { Asset(it, "https://x/$it", 1, "") })

    @Test fun picksTheArm64Build() {
        val l = listOf("luanti-5.18.1-x86_64.apk", "luanti-5.18.1-x86.apk", "luanti-5.18.1-armeabi-v7a.apk", "luanti-5.18.1-arm64-v8a.apk")
        assertEquals("luanti-5.18.1-arm64-v8a.apk", Releases.pick(listOf(rel("1", false, *l.toTypedArray())), phone)!!.asset.name)
        assertEquals("cdda-android-x64-1.apk", Releases.pick(listOf(rel("1", true, "cdda-android-x32-1.apk", "cdda-android-x64-1.apk")), phone)!!.asset.name)
        assertEquals("BattleShip-android.apk", Releases.pick(listOf(rel("1", false, "BattleShip-android-armeabi-v7a.apk", "BattleShip-android.apk")), phone)!!.asset.name)
        assertEquals("app-release.apk", Releases.pick(listOf(rel("c", true, "app-debug.apk", "app-release.apk")), phone)!!.asset.name)
        assertEquals("ShatteredPD-v4.0.4-Android.apk", Releases.pick(listOf(rel("1", false, "ShatteredPD-v4.0.4-GPlay.apk", "ShatteredPD-v4.0.4-Android.apk")), phone)!!.asset.name)
    }
    @Test fun picksTheNormalBuildAmongVariants() {
        fun of(vararg n: String) = Releases.pick(listOf(rel("1", false, *n)), phone)!!.asset.name
        assertEquals("mhriseport-v1.apk", of("mhriseport-v1-antutu.apk", "mhriseport-v1-ludashi.apk", "mhriseport-v1.apk"))
        assertEquals("odyssey-0.6.apk", of("odyssey-0.6-armv8.0.apk", "odyssey-0.6.apk"))
        assertEquals("DOOM-arm64.apk", of("DOOM-arm64-android10.apk", "DOOM-arm64.apk"))
        assertEquals("tsukihime_recomp_from_phone.apk", of("tsukihime_recomp_from_phone.apk", "tsukihime_recomp_with_pc.apk"))
    }
    @Test fun leavesOutWhatDoesNotFit() {
        assertNull(Releases.pick(listOf(rel("1", false, "a-x86_64.apk", "game-windows.zip")), phone))
        assertNull(Releases.pick(emptyList(), phone))
    }
    @Test fun normalReleaseBeforeTestAndNightly() {
        val l = listOf(rel("test-1182", true, "LAS-test-android.apk"), rel("nightly", true, "LAS-nightly-android.apk"), rel("v0.6.4", false, "LAS-0.6.4-android.apk"))
        assertEquals("v0.6.4", Releases.pick(l, phone)!!.version)
        assertEquals("nightly", Releases.pick(l.take(2), phone)!!.version)
        // a Windows-only release on top doesn't hide the Android one under it
        assertEquals("android-v0.6.1", Releases.pick(listOf(rel("v0.7", false, "x-win.zip"), rel("android-v0.6.1", false, "RACiT-0.6.1-arm64.apk")), phone)!!.version)
    }
    @Test fun readsPcAddresses() {
        assertEquals("192.168.1.5" to "123456", Pc.address("http://192.168.1.5:8770/?pin=123456"))
        assertEquals("192.168.1.5" to "", Pc.address(" 192.168.1.5 "))
        assertEquals("192.168.1.5" to "", Pc.address("192.168.1.5:8770"))
        assertNull(Pc.address("")); assertNull(Pc.address("https://example.com")); assertNull(Pc.address("not an address"))
    }
    @Test fun readsPcState() {
        val s = Pc.parse("""{"games":[{"id":"oot","name":"Ocarina of Time","from":"Recomp"}],"volume":40,"muted":false}""")
        assertEquals(1, s.games.size); assertEquals("", s.playing); assertFalse(s.music); assertEquals(40, s.volume)
    }
    @Test fun layouts() {
        assertEquals(Shape.Tall, shapeOf(411f, 960f)); assertEquals(Shape.Cover, shapeOf(361f, 399f)); assertEquals(Shape.Wide, shapeOf(960f, 411f)); assertEquals(Shape.Cover, shapeOf(399f, 361f))
    }
    @Test fun phoneGamesAreComplete() {
        fun read(f: String) = java.io.File(f).readText().removePrefix("\uFEFF")
        val l = org.json.JSONArray(read("src/main/assets/phone-games.json")).objects()
        val known = org.json.JSONObject(read("../../games.json")).getJSONArray("Games").objects().map { it.str("Id") }.toSet()
        assertEquals("an id is used twice", l.size, l.map { it.str("Id") }.toSet().size)
        l.forEach { g ->
            val own = g.str("Id") !in known
            (listOf("Needs") + if (own) listOf("Name", "Short", "Platform") else emptyList()).forEach { assertTrue("${g.str("Id")} $it", g.str(it).isNotEmpty()) }
            assertTrue(Regex("[\\w.-]+/[\\w.-]+").matches(g.str("Repo")))
            if (own) listOf("Accent", "Accent2").forEach { assertTrue(Regex("#[0-9A-F]{6}").matches(g.str(it))) }
            assertTrue(g.getJSONArray("Setup").strings().let { s -> s.size >= 3 && s.all { it.isNotBlank() } })
        }
    }
    @Test fun plainNotes() = assertEquals("Hello\nnew\n• one two", plain("# Hello\r\n<b>new</b>\n- one [two](http://x)"))
}
