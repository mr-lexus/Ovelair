package dev.accoverlay.mobile

import java.io.ByteArrayOutputStream
import java.io.DataOutputStream
import java.io.File
import java.io.IOException
import java.net.Socket
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.security.SecureRandom
import java.util.UUID
import java.util.concurrent.TimeUnit
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test

class NativeHudTest {
    private val catalog = JSONObject(File("src/main/assets/mobile.json").readText())
    private val output = ByteBuffer.allocateDirect(1024 * 1024).order(ByteOrder.LITTLE_ENDIAN)

    // Walk the exact buffer layout consumed by HudView, catching a truncated
    // label, an unbalanced layer or a changed primitive in either implementation.
    private fun draw(view: Long, source: Long = 0, colors: MutableSet<Int>? = null): String {
        output.clear()
        val size = Native.frame(view, source, 960f, 480f, output)
        assertTrue(size in 1..output.capacity())
        output.limit(size)
        var layers = 0
        val labels = StringBuilder()
        while (output.hasRemaining()) {
            val kind = output.get().toInt()
            if (kind == 9) {
                assertTrue(--layers >= 0)
                continue
            }
            val argb = output.int
            colors?.add(argb and 0xffffff)
            val count = when (kind) {
                1, 5, 6 -> 4
                2, 4, 7 -> 5
                3 -> 6
                8 -> { layers++; 4 }
                10 -> { layers++; 1 }
                else -> error("Invalid command $kind")
            }
            repeat(count) { assertTrue(output.float.isFinite()) }
            if (kind == 7) {
                output.get()
                repeat(output.short.toInt() and 0xffff) { labels.append(output.char) }
                labels.append(' ')
            }
        }
        assertEquals(0, layers)
        assertTrue(JSONArray(Native.regions(view)).length() > 0)
        return labels.toString()
    }

    @Test fun allDashboardsRespectAssistColorsAndClearMissingSignals() {
        val gallery = DemoGallery(catalog)
        val view = Native.create(FloatArray(32) { .55f })
        val original = catalog.toString()
        val frame = catalog.getJSONObject("demo").copyJson()
        var panels = 0
        try {
            repeat(gallery.items.size) {
                val entry = gallery.current
                val key = gallery.key
                val profile = gallery.preview(catalog.getJSONObject("profile"))
                if (key.startsWith("dash-")) {
                    panels++
                    val item = profile.layout().getJSONArray("extras").getJSONObject(0)
                    val opts = item.getJSONObject("options")
                        .put("tcBorderColor","#a212f5").put("absBorderColor","#00abc1")
                        .put("showBackground", false).put("showBorder",false)
                    repeat(if (entry.has("cockpit")) 5 else 1) { page ->
                        fun check(tc: Boolean?, abs: Boolean?, expected: Int?) {
                            assertTrue(Native.configure(view, profile.toString(), false, page))
                            Native.preview(view, frame.put("tcActive",tc).put("absActive",abs).toString())
                            val colors = mutableSetOf<Int>()
                            draw(view, colors = colors)
                            assertEquals("$key page $page TC",expected == 0xa212f5, 0xa212f5 in colors)
                            assertEquals("$key page $page ABS",expected == 0x00abc1, 0x00abc1 in colors)
                        }
                        check(false,false,null)
                        check(true,false,0xa212f5)
                        check(false,true,0x00abc1)
                        check(true,true,0xa212f5)
                        opts.put("tcBorder",false)
                        check(true,true,0x00abc1)
                        opts.put("absBorder",false)
                        check(true,true,null)
                        opts.put("tcBorder",true).put("absBorder",true)
                        check(null,null,null)
                    }
                }
                gallery.move(1)
            }
            assertEquals(38, panels)
            assertEquals(0, gallery.index)
            assertEquals(original, catalog.toString())
        } finally { Native.destroy(view) }
    }

    @Test fun allNewWidgetsHaveDemoReadingsAndFuelMarginWorksInIsolation() {
        val view = Native.create(FloatArray(32) { .55f })
        val entries = catalog.getJSONArray("catalog").objects().filter { it.optBoolean("analysis") }
        assertEquals(48, entries.size)
        try {
            val packet = catalog.getJSONObject("demo").copyJson()
            Native.preview(view,packet.toString())
            for (entry in entries) {
                val profile = previewProfile(catalog,catalog.getJSONObject("profile"),entry)
                assertTrue(Native.configure(view,profile.toString(),false,0))
                val labels = draw(view)
                assertFalse(entry.getString("key") + " " + labels,
                    labels.contains("Нет данных") || labels.contains("Проверьте метку") ||
                    labels.contains("Нужен эталонный") || labels.contains("Нужны данные"))
            }
            val fuel = entries.first { it.getString("key") == "fuel-margin" }
            val p = previewProfile(catalog,catalog.getJSONObject("profile"),fuel)
            assertTrue(Native.configure(view,p.toString(),false,0))
            val sample = packet.getJSONObject("sample").put("fuelLiters",30)
            sample.getJSONObject("race").put("fuelToFinish",27.8)
            Native.preview(view,packet.toString())
            assertTrue(draw(view).contains("+1.2"))
            sample.getJSONObject("race").remove("fuelToFinish")
            Native.preview(view,packet.toString())
            assertTrue(draw(view).contains("—"))
        } finally { Native.destroy(view) }
    }

    @Test fun allWidgetsUseRealRustAndCanvasCommands() {
        val view = Native.create(FloatArray(32) { .55f })
        val entries = catalog.getJSONArray("catalog").objects() + catalog.getJSONArray("guides").objects()
        assertEquals(147, entries.size)
        val base = catalog.getJSONObject("profile")
        try {
            for ((demo, locale) in listOf("demo" to "ru", "acDemo" to "en")) {
                Native.preview(view, catalog.getJSONObject(demo).toString())
                base.put("locale", locale)
                for (entry in entries) {
                    val p = previewProfile(catalog, base, entry)
                    if (entry.has("cockpit")) {
                        p.layout().getJSONArray("extras").getJSONObject(0).put("opacity", .8)
                    }
                    val pages = if (entry.has("cockpit")) 5 else 1
                    for (page in 0 until pages) {
                        assertTrue(Native.configure(view, p.toString(), true, page))
                        try { draw(view) } catch (e: Throwable) {
                            throw AssertionError(entry.getString("key") + " $locale page $page", e)
                        }
                    }
                }
            }
        } finally { Native.destroy(view) }
    }

    @Test fun ultrawideWeatherUsesTheWholeFrameAndPreservesNaturalDimensions() {
        val view = Native.create(FloatArray(32) { .55f })
        val entry = catalog.getJSONArray("catalog").objects().first { it.getString("key") == "conditions" }
        val p = previewProfile(catalog, catalog.getJSONObject("profile"), entry)
        p.put("locale", "ru").put("safe", JSONArray("[36,0,12,0]"))
        val widget = p.layout().getJSONArray("extras").getJSONObject(0)
        widget.put("frame", JSONObject().put("width", 1.0).put("height", .25))
        try {
            Native.preview(view, catalog.getJSONObject("demo").toString())
            assertTrue(Native.configure(view, p.toString(), true, 0))
            val labels = draw(view)
            assertTrue(labels, "Воздух" in labels && "Асфальт" in labels && "Сцепление" in labels)
            val bounds = JSONArray(Native.regions(view)).getJSONObject(0)
            assertEquals(960, bounds.getInt("width"))
            assertEquals(120, bounds.getInt("height"))
            assertEquals(194, bounds.getInt("baseWidth"))
            assertEquals(0, bounds.getInt("x"))
            widget.remove("frame")
            widget.put("scale", 4)
            assertTrue(Native.configure(view, p.toString(), true, 0))
            draw(view)
            assertEquals(776, JSONArray(Native.regions(view)).getJSONObject(0).getInt("width"))
        } finally { Native.destroy(view) }
    }

    @Test fun pageOffsetsAndSwipeTargetsArePerInstance() {
        val entries = catalog.getJSONArray("catalog").objects().associateBy { it.getString("key") }
        val p = previewProfile(catalog, catalog.getJSONObject("profile"), entries.getValue("dash-apex"))
        val extras = p.layout().getJSONArray("extras")
        val a = extras.getJSONObject(0).put("id", "left").put("scale", .8)
        a.getJSONObject("at").put("x", 0)
        val view = Native.create(FloatArray(32) { .55f })
        try {
            Native.preview(view, catalog.getJSONObject("demo").toString())
            fun labels(global: Int, offsets: JSONObject): String {
                p.put("pageOffsets", offsets)
                assertTrue(Native.configure(view, p.toString(), true, global))
                return draw(view)
            }
            val first = labels(0, JSONObject())
            val next = labels(1, JSONObject())
            assertNotEquals(first, next)
            assertEquals("left", pageTarget(p.layout(), entries, JSONArray(Native.regions(view)), 940f, 20f))
            val b = a.copyJson().put("id", "right")
            b.getJSONObject("at").put("x", 1)
            extras.put(b)
            assertEquals(first + next, labels(0, JSONObject().put("right", 1)))
            val regions = JSONArray(Native.regions(view))
            assertEquals("left", pageTarget(p.layout(), entries, regions, 120f, 240f))
            assertEquals("right", pageTarget(p.layout(), entries, regions, 710f, 240f))
            assertNull(pageTarget(p.layout(), entries, regions, 480f, 240f))
            assertEquals(next + first, labels(1, JSONObject().put("right", 0)))
        } finally { Native.destroy(view) }
    }

    @Test fun viewportUsesFullPhysicalDisplayForPcPreview() {
        val screen = Viewport.of(2400, 1080, listOf(90, 0, 30, 0))
        assertEquals(960, screen.width)
        assertEquals(432, screen.height)
        assertEquals(912f, screen.insetSpan)
        assertEquals("[36,0,12,0]", screen.applyTo(JSONObject()).getJSONArray("safe").toString())
        val rotated = Viewport.of(1080, 2400, listOf(0, 90, 0, 30))
        assertEquals(screen.insetSpan, rotated.insetSpan)
        assertEquals(listOf(0, 36, 0, 12), rotated.safe)
    }

    @Test fun disabledWidgetsRemainEditable() {
        val p = catalog.getJSONObject("profile")
        p.layout().getJSONArray("extras").getJSONObject(0).put("enabled", false)
        val view = Native.create(FloatArray(32) { .6f })
        try {
            for (edit in listOf(false, true)) {
                assertTrue(Native.configure(view, p.toString(), edit, 0))
                draw(view)
                assertEquals(p.layout().getJSONArray("extras").length() - if (edit) 0 else 1,
                    JSONArray(Native.regions(view)).length())
            }
        } finally { Native.destroy(view) }
    }

    @Test fun wireRejectsUnpairedSamplesAndOldSockets() {
        val bytes = Native.pack("""{"type":"telemetry","phase":"live","sample":{"gear":2}}""")!!
        val id = Native.begin()
        assertNull(Native.unpack(id, bytes, bytes.size, false))
        assertNotNull(Native.unpack(id, bytes, bytes.size, true))
        Native.begin()
        assertNull(Native.unpack(id, bytes, bytes.size, true))
    }

    @Test fun telemetryDoesNotInterruptProfileReassembly() {
        val profile = Native.pack("""{"type":"profile","revision":28}""")!!
        val sample = Native.pack("""{"type":"telemetry","phase":"live","sample":{"rpm":6120}}""")!!
        val buffer = ByteArrayOutputStream()
        DataOutputStream(buffer).use {
            it.writeInt(Int.MIN_VALUE or 3)
            it.write(profile, 0, 3)
            it.writeInt(sample.size)
            it.write(sample)
            it.writeInt(0xc0000000.toInt() or (profile.size - 3))
            it.write(profile, 3, profile.size - 3)
        }
        val channel = Protocol(buffer.toByteArray().inputStream(), ByteArrayOutputStream())
        assertNull(channel.read(true))
        assertEquals("live", channel.read(true)!!.getString("phase"))
        assertEquals(28, channel.read(true)!!.getInt("revision"))
    }

    @Test fun telemetryNoticesAreReusedOnlyWhileMetadataIsUnchanged() {
        val buffer = ByteArrayOutputStream()
        DataOutputStream(buffer).use { stream ->
            fun packet(json: String) {
                val data = Native.pack(json)!!
                stream.writeInt(data.size)
                stream.write(data)
            }
            packet("""{"type":"telemetry","simulator":"competizione","phase":"live","sample":{"rpm":5500}}""")
            repeat(2) { packet("""{"type":"page","offset":1}""") }
            packet("""{"type":"telemetry","simulator":"competizione","phase":"live","sample":{"rpm":6500}}""")
            packet("""{"type":"telemetry","simulator":"assettoCorsa","phase":"live"}""")
            packet("""{"type":"telemetry","simulator":"assettoCorsa","phase":"paused"}""")
        }
        val channel = Protocol(buffer.toByteArray().inputStream(), ByteArrayOutputStream())
        val live = channel.read(true)!!
        assertNotSame(channel.read(true), channel.read(true))
        assertSame(live, channel.read(true))
        val ac = channel.read(true)!!
        assertEquals("assettoCorsa", ac.getString("simulator"))
        assertEquals("paused", channel.read(true)!!.getString("phase"))
    }

    @Test fun invalidSizesAndFragmentFlagsAreRejectedBeforeReadingPayload() {
        for (header in listOf(0, 1_048_577, Int.MIN_VALUE or 4097, 0x40000001)) {
            val input = ByteBuffer.allocate(4).putInt(header).array().inputStream()
            val channel = Protocol(input, ByteArrayOutputStream())
            val failure = assertThrows(IOException::class.java) { channel.read(true) }
            assertEquals(IOException::class.java, failure.javaClass)
        }
    }

    @Test fun windowsServerRoundTrip() {
        assumeTrue(System.getProperty("ovelair.loopback") == "true")
        val proc = ProcessBuilder("cargo", "test", "--locked", "--manifest-path", "../../src-tauri/Cargo.toml",
            "-p", "acc-overlay", "--bin", "acc-overlay", "mobile::server::tests::android_loopback",
            "--", "--ignored", "--nocapture").redirectErrorStream(true).start()
        val logs = proc.inputStream.bufferedReader()
        val view = Native.create(FloatArray(32) { .55f })
        try {
            var pin: String? = null
            var port = 0
            val trace = StringBuilder()
            while (pin == null) {
                val line = logs.readLine() ?: error(trace.toString())
                trace.appendLine(line)
                if (line.startsWith("127.0.0.1:") && line.contains(" pin=")) {
                    port = line.substringAfter(':').substringBefore(' ').toInt()
                    pin = line.substringAfter("pin=")
                }
            }
            Socket("127.0.0.1", port).use { socket ->
                socket.soTimeout = 5000
                val pc = PcIdentity(pin)
                val tls = pc.secure(socket, port)
                val channel = Protocol(tls.inputStream, tls.outputStream)
                val token = ByteArray(32).apply { SecureRandom().nextBytes(this) }.hex()
                channel.write(hello(UUID.randomUUID().toString(), "Панель", token, 960, 480))
                assertEquals(pairingCode(pc.pin, token), channel.read(false)!!.getString("code"))
                val welcome = channel.read(false)!!
                assertEquals("welcome", welcome.getString("type"))
                val profile = welcome.getJSONObject("profile")
                assertTrue(Native.configure(view, profile.toString(), false, 0))
                fun next(type: String): JSONObject {
                    repeat(200) { channel.read(true)?.let { if (it.optString("type") == type) return it } }
                    error("Timed out waiting for $type")
                }
                val sample = next("telemetry")
                assertEquals("live", sample.getString("phase"))
                val source = sample.getLong("nativeFrame")
                val before = draw(view, source)
                repeat(6) { next("telemetry") }
                assertNotEquals(before, draw(view, source))
                channel.write(JSONObject("""{"type":"ping","time":42}"""))
                assertEquals(42, next("pong").getInt("time"))
                channel.write(JSONObject("""{"type":"page","step":1}"""))
                assertEquals(1, next("page").getInt("offset"))
                channel.write(JSONObject("""{"type":"page","step":-1}"""))
                assertEquals(0, next("page").getInt("offset"))
                profile.layout().put("name","Test № 1")
                val cockpit = catalog.getJSONArray("catalog").objects().first { it.getString("key") == "dash-apex" }
                    .getJSONObject("template")
                val panels = profile.layout().getJSONArray("extras")
                for (id in listOf("left", "right")) panels.put(cockpit.copyJson().put("id", id))
                // Ensure the save response crosses the profile fragment boundary.
                val layouts = profile.getJSONObject("layouts")
                repeat(12) { layouts.put("copy$it", profile.layout().copyJson().put("name", "Copy $it")) }
                val save = JSONObject().put("type","save").put("revision",welcome.getLong("revision")).put("profile",profile)
                channel.write(save)
                val reply = next("profile")
                assertEquals("Test № 1", reply.getJSONObject("profile").layout().getString("name"))
                assertEquals(13, reply.getJSONObject("profile").getJSONObject("layouts").length())
                channel.write(JSONObject("""{"type":"page","step":1,"widgetId":"right"}"""))
                var pages = next("page")
                if (!pages.getJSONObject("offsets").has("right")) pages = next("page")
                val turns = pages.getJSONObject("offsets")
                assertEquals(0, turns.getInt("left"))
                assertEquals(1, turns.getInt("right"))
                assertTrue(Native.configure(view, profile.put("pageOffsets", turns).toString(), false, 0))
                draw(view, source)
                profile.remove("pageOffsets")
                channel.write(save)
                assertTrue(next("error").getString("message").isNotEmpty())
                assertEquals(reply.getLong("revision"),next("profile").getLong("revision"))
                tls.close()
            }
            assertTrue(proc.waitFor(10, TimeUnit.SECONDS))
            assertEquals(logs.readText(),0,proc.exitValue())
        } finally {
            Native.destroy(view)
            if (proc.isAlive) proc.destroy()
        }
    }
}
