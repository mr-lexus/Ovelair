package dev.accoverlay.mobile

import java.io.File
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class MobileEditorTest {
    private val data = JSONObject(File("src/main/assets/mobile.json").readText())
    private val initial = data.getJSONObject("profile")
    private val catalog = data.getJSONArray("catalog").objects().associateBy { it.getString("key") }

    @Test fun startingPresetsAreLocalizedEditableAndIndependent() {
        val presets = data.getJSONArray("presets").objects()
        val english = data.getJSONObject("english")
        val titles = presets.map { english.getString(it.getString("name")) }
        assertEquals(listOf("Instruments", "Timing", "Conditions", "Strategy"), titles)
        val draft = LayoutDraft(initial)
        draft.layout.put("name", "My custom layout")
        presets.forEachIndexed { index, preset ->
            val original = preset.toString()
            draft.create(titles[index], preset)
            assertTrue(draft.widgets.isNotEmpty())
            assertNull(draft.invalidThresholds(catalog))
            draft.widgets.first().getJSONObject("at").put("x", .123)
            assertEquals(original, preset.toString())
            draft.undo()
            assertEquals(1, draft.layouts.length())
            assertEquals("My custom layout", draft.layout.getString("name"))
        }
    }

    @Test fun guidePreviewsNeverAddCalibrationToMobileLayouts() {
        val guides = data.getJSONArray("guides").objects()
        assertEquals(147, guides.size + catalog.size)
        for (item in guides) {
            val key = item.getString("key")
            val profile = previewProfile(data, initial, item)
            val view = profile.getJSONObject("cars").getJSONObject("").getJSONObject("views").getJSONObject("demo")
            val guide = if (key == "markers") view else view.getJSONObject("presets").getJSONObject(key)
            assertEquals(key, profile.layout().getString("guideMode"))
            assertEquals(2, guide.getJSONArray("widgets").length())
        }
        assertFalse(initial.has("cars"))
        assertEquals("off", initial.layout().getString("guideMode"))
    }

    @Test fun allMobileTemplatesCanBeEditedWithoutChangingTheCatalog() {
        assertEquals(144, catalog.size)
        assertFalse(catalog.keys.any { it in setOf("markers", "grid", "gates") })
        catalog.forEach { (key, entry) ->
            val template = entry.getJSONObject("template")
            val original = template.toString()
            val draft = LayoutDraft(initial)
            draft.addWidget(template)
            val added = draft.selected!!
            assertTrue(draft.widgets.contains(added))
            if (key != "assist") {
                assertNotEquals(template.getString("id"), added.getString("id"))
                added.getJSONObject("at").put("x", .123)
                added.getJSONObject("options").put("showTitle", false)
                assertEquals(key, added.getString("key"))
            }
            assertNull(draft.invalidThresholds(catalog))
            draft.remove(added)
            assertFalse(draft.widgets.contains(added))
            assertEquals(original, template.toString())
        }
        assertEquals(3, initial.layout().getJSONArray("extras").length())
    }

    @Test fun splitLightsPreserveTheirPositionsAcrossJoin() {
        val draft = LayoutDraft(initial)
        draft.addWidget(catalog.getValue("assist").getJSONObject("template"))
        draft.splitOrJoin()
        draft.layout.getJSONArray("widgets").getJSONObject(1).getJSONObject("at").put("x", .82)
        draft.splitOrJoin()
        assertEquals(1, draft.layout.getJSONArray("widgets").length())
        draft.splitOrJoin()
        val widgets = draft.layout.getJSONArray("widgets")
        assertEquals(.82, widgets.getJSONObject(1).getJSONObject("at").getDouble("x"), .0001)
        assertTrue(widgets.getJSONObject(0).getString("id") != widgets.getJSONObject(1).getString("id"))
    }

    @Test fun copyingAndDeletingLayoutsKeepsAtLeastOneIndependentLayout() {
        val draft = LayoutDraft(initial)
        val before = draft.layout.toString()
        draft.create("Custom", draft.layout)
        draft.layout.getJSONArray("extras").remove(0)
        draft.deleteActive()
        draft.deleteActive()
        assertEquals(before, draft.layout.toString())
        assertEquals(before, initial.layout().toString())
    }

    @Test fun gridChecksBoundsIntersectionsAndFullRows() {
        val grid = DashboardGrid(JSONObject("""{"columns":2,"cells":[]}"""))
        assertTrue(grid.add("rpm", JSONObject()))
        val rpm = grid.cells.first()
        assertTrue(grid.place(rpm, 1, 1, 2, 5))
        assertFalse(grid.columns(1))
        assertTrue(grid.add("gear", JSONObject()))
        assertEquals(6, grid.cells.last().getInt("row"))
        assertFalse(grid.place(grid.cells.last(), 1, 1, 1, 1))
        assertFalse(grid.place(grid.cells.last(), 1, 6, 1, 2))
        assertTrue(grid.add("fuel", JSONObject()))
        assertFalse(grid.add("speed", JSONObject()))
        grid.remove(0)
        assertTrue(grid.add("speed", JSONObject()))
    }

    @Test fun invalidWarningThresholdsAreCaughtBeforeSaving() {
        val draft = LayoutDraft(initial)
        draft.addWidget(catalog.getValue("dash-apex").getJSONObject("template"))
        val options = draft.selected!!.getJSONObject("options")
        options.put("lowPsi", 32).put("highPsi", 30)
        assertEquals(initial.layout().getString("name"), draft.invalidThresholds(catalog))
        options.put("lowPsi", 0)
        assertNull(draft.invalidThresholds(catalog))
    }

    @Test fun competingDesktopSavePreservesDraftAndRequiresNewRevision() {
        val state = ProfileSync(initial)
        state.receive(initial, 3, true)
        val local = initial.copyJson().put("locale", "en")
        state.edit(local)
        assertEquals(3L, state.request(3)!!.getLong("revision"))
        assertNull(state.request(3))
        val desktop = initial.copyJson().apply { layout().put("name", "Desktop") }
        state.receive(desktop, 4, false)
        assertSame(local, state.pending)
        assertNull(state.request(3))
        assertEquals(4L, state.request(4)!!.getLong("revision"))
        state.receive(local.copyJson(), 5, false)
        assertNull(state.pending)
        state.receive(desktop, 4, false)
        assertEquals("en", state.current.getString("locale"))
    }

    @Test fun reconnectNeverUploadsOfflineEditsAutomatically() {
        val local = initial.copyJson().put("locale", "en")
        val state = ProfileSync(initial, local)
        assertNull(state.request(-1))
        state.receive(initial, 12, true)
        assertSame(local, state.pending)
        assertFalse(state.sending)
        state.request(12)
        state.disconnect()
        state.receive(initial, 1, true)
        assertFalse(state.sending)
        assertSame(local, state.pending)
        state.discard()
        assertSame(initial, state.current)
    }

    @Test fun savingACopyRetainsDesktopLayoutsAndSettingsUntilAcknowledged() {
        val pc = LayoutDraft(initial)
        pc.create("PC", pc.layout)
        val local = LayoutDraft(initial)
        local.create("Local only", local.layout)
        local.create("Phone", local.layout)
        local.profile.put("locale", "en")
        local.layout.put("theme", "classic")
        val state = ProfileSync(initial, local.profile)
        state.receive(pc.profile, 6, true)
        assertNull(state.request(5, "Copy"))
        val request = state.request(6, "Copy")!!
        assertEquals(6, request.getInt("revision"))
        val merged = request.getJSONObject("profile")
        assertEquals(3, merged.getJSONObject("layouts").length())
        assertEquals("ru", merged.getString("locale"))
        assertEquals("classic", merged.layout().getString("theme"))
        assertEquals("Copy", merged.layout().getString("name"))
        assertEquals("PC", merged.getJSONObject("layouts").getJSONObject(pc.profile.getString("activeLayoutId")).getString("name"))
        assertEquals(2, pc.layouts.length())
        assertSame(local.profile, state.pending)
        state.failed()
        state.receive(pc.profile, 7, false)
        assertSame(local.profile, state.pending)
        assertNull(state.request(6, "Copy"))
        val accepted = state.request(7, "Copy")!!.getJSONObject("profile")
        state.receive(accepted.copyJson(), 8, false)
        assertNull(state.pending)
        assertEquals(3, state.saved.getJSONObject("layouts").length())
    }

    @Test fun aFullDesktopProfileNeverLosesLayoutsToMakeSpaceForACopy() {
        val pc = LayoutDraft(initial)
        repeat(31) { pc.create("PC $it", pc.layout) }
        val state = ProfileSync(initial, initial)
        state.receive(pc.profile, 1, true)
        assertNull(state.request(1, "Copy"))
        assertFalse(state.sending)
        assertSame(initial, state.pending)
        assertEquals(32, pc.layouts.length())
    }
}
