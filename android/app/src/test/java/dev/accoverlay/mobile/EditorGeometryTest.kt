package dev.accoverlay.mobile

import java.io.File
import java.nio.ByteBuffer
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class EditorGeometryTest {
    private val assets = JSONObject(File("src/main/assets/mobile.json").readText())
    private val draft = LayoutDraft(assets.getJSONObject("profile"))
    private val weather = assets.getJSONArray("catalog").objects().first { it.getString("key") == "conditions" }
        .getJSONObject("template")
    private val region = JSONObject("""{"x":100,"y":50,"width":194,"height":90,"baseWidth":194,"baseHeight":90}""")

    @Test fun changingPreviewModePreservesWidgetAndNeighbors() {
        draft.addWidget(weather)
        val item = draft.selected!!
        item.put("accent", "#47edb0")
        val other = draft.widgets.first().toString()
        val at = item.getJSONObject("at").put("x", .8).toString()
        val close = draft.scene(item).layout().getJSONArray("extras")
        assertEquals(1, close.length())
        assertEquals("#47edb0", close.getJSONObject(0).getString("accent"))
        assertEquals(.5, close.getJSONObject(0).getJSONObject("at").getDouble("x"), .0001)
        item.getJSONObject("options").put("showTitle", false)
        val all = draft.scene().layout().getJSONArray("extras")
        assertEquals(4, all.length())
        assertFalse(all.getJSONObject(3).getJSONObject("options").getBoolean("showTitle"))
        assertEquals("#47edb0", all.getJSONObject(3).getString("accent"))
        assertEquals(at, item.getJSONObject("at").toString())
        assertEquals(other, draft.widgets.first().toString())
        assertSame(item, draft.selected)
    }

    @Test fun scalePinchCornerAndSideShareTheSameCoordinates() {
        val widget = weather.copyJson()
        val model = WidgetGeometry(960.0, 432.0, region, widget)
        val box = model.initial
        val twice = model.resize(box, 388.0, box.h)
        assertEquals(WidgetBox(100.0, 50.0, 388.0, 180.0), twice)
        assertEquals(twice, model.resize(box, box.w, 180.0))
        val pinch = model.resize(box, 388.0, 180.0, Handle(0, 0), proportional = true)
        assertEquals(WidgetBox(3.0, 5.0, 388.0, 180.0), pinch)
        val corner = model.resize(box, 97.0, 45.0, Handle(-1, -1), proportional = true)
        assertEquals(WidgetBox(197.0, 95.0, 97.0, 45.0), corner)
        model.place(twice, true)
        assertEquals(2.0, widget.getDouble("scale"), .00001)
        assertEquals(100.0 / (960 - 388), widget.getJSONObject("at").getDouble("x"), .00001)
        model.place(twice, true, stretch = true)
        val extended = model.resize(twice, 485.0, twice.h, Handle(-1, 0))
        assertEquals(WidgetBox(3.0, 50.0, 485.0, 180.0), extended)
        model.place(extended, true)
        assertEquals(485.0 / 960, widget.getJSONObject("frame").getDouble("width"), .00001)
        model.place(model.lockAspect(extended), true, stretch = false)
        assertFalse(widget.has("frame"))
        assertEquals(2.0, widget.getDouble("scale"), .00001)
    }

    @Test fun fullWidthAndProportionalSizingRoundTripThroughTheNativeRenderer() {
        draft.addWidget(weather)
        val widget = draft.selected!!
        val view = Native.create(FloatArray(32) { .55f })
        val output = ByteBuffer.allocateDirect(1024 * 1024)
        fun render(w: Float, h: Float): JSONObject {
            val saved = JSONObject(draft.profile.toString())
            assertTrue(Native.configure(view, saved.toString(), true, 0))
            assertTrue(Native.frame(view, 0, w, h, output) in 1..output.capacity())
            return JSONArray(Native.regions(view)).objects().first { it.getString("id") == widget.getString("id") }
        }
        try {
            Native.preview(view, assets.getJSONObject("demo").toString())
            val model = WidgetGeometry(960.0, 432.0, render(960f, 432f), widget)
            val full = WidgetBox(0.0, 162.0, 960.0, 108.0)
            model.place(full, true, stretch = true)
            assertEquals(full, WidgetBox(render(960f, 432f)))
            assertEquals(WidgetBox(0.0, 360.0, 432.0, 240.0), WidgetBox(render(432f, 960f)))
            val large = model.scaled(model.initial, 4.0)
            model.place(large, true, stretch = false)
            assertFalse(widget.has("frame"))
            assertEquals(large.w, render(960f, 432f).getDouble("width"), .001)
            assertEquals(large.h, render(960f, 432f).getDouble("height"), .001)
            assertEquals(432.0, render(432f, 960f).getDouble("width"), .001)
            assertEquals(4.0, widget.getDouble("scale"), .001)
        } finally { Native.destroy(view) }
    }

    @Test fun snapUsesScreenAndNeighborEdgesAndCenters() {
        val axis = SnapAxis(960.0, listOf(120.0 to 160.0), 5.0)
        assertEquals(0.0, axis.align(2.0, 100.0), .00001)
        assertEquals(430.0, axis.align(427.0, 100.0), .00001)
        assertEquals(150.0, axis.align(151.0, 100.0), .00001)
        assertEquals(280.0, axis.align(283.0, 100.0), .00001)
        assertEquals(20.0, axis.align(18.0, 100.0), .00001)
        assertEquals(300.0, axis.align(300.0, 100.0), .00001)
        assertNull(axis.guide)
        assertEquals(480.0, axis.align(483.0, 0.0), .00001)
        assertEquals(480.0, axis.aligned(100.0, 380.0)!!, .00001)
        assertNull(axis.aligned(100.0, 370.0))
    }

    @Test fun draggingACornerToTheBoundaryKeepsTheOppositeCornerFixed() {
        val item = weather.copyJson()
        val model = WidgetGeometry(960.0, 432.0, region, item)
        val larger = model.drag(Handle(1, 1), 900.0, 0.0, horizontal = true)
        assertEquals(100.0, larger.x, .0001)
        assertEquals(50.0, larger.y, .0001)
        assertEquals(382.0, larger.h, .0001)
        assertEquals(194.0 / 90, larger.w / larger.h, .0001)
        model.place(model.initial, true, stretch = true)
        val wider = model.drag(Handle(-1, 0), -200.0, -50.0, horizontal = true)
        assertEquals(WidgetBox(0.0, 50.0, 294.0, 90.0), wider)
    }

    @Test fun assistUsesItsCenterAndKeepsTheRendererPadding() {
        val item = draft.layout.getJSONArray("widgets").getJSONObject(0)
        val box = JSONObject("""{"x":100,"y":50,"width":63,"height":63,"baseWidth":63,"baseHeight":63}""")
        val model = WidgetGeometry(960.0, 432.0, box, item)
        val double = model.resize(model.initial, 126.0, 126.0)
        model.place(double, true)
        assertEquals(72.0, item.getJSONArray("lamps").getJSONObject(0).getDouble("size"), .001)
        assertEquals(163.0 / 960, item.getJSONObject("at").getDouble("x"), .0001)
        assertFalse(item.has("frame"))
        assertFalse(item.has("scale"))
    }

    @Test fun historyKeepsSelectionAndUndoesOneDragAtATime() {
        draft.addWidget(weather)
        val item = draft.selected!!
        val id = item.getString("id")
        val before = item.toString()
        draft.checkpoint()
        val model = WidgetGeometry(960.0, 432.0, region, item)
        for (i in 1..50) model.place(model.initial.copy(x = i.toDouble()))
        val after = item.toString()
        draft.undo()
        assertEquals(before, draft.selected!!.toString())
        draft.redo()
        assertEquals(after, draft.selected!!.toString())
        draft.duplicate(draft.selected!!)
        val copy = draft.selected!!
        assertNotEquals(id, copy.getString("id"))
        copy.getJSONObject("options").put("showTitle", false)
        assertNotSame(copy.getJSONObject("options"), draft.widgets.first { it.getString("id") == id }.getJSONObject("options"))
        draft.reorder(copy, -1)
        assertSame(copy, draft.widgets[draft.widgets.size - 2])
        draft.undo()
        assertSame(draft.selected, draft.widgets.last())
        draft.undo()
        assertEquals(id, draft.selected!!.getString("id"))
        draft.remove(draft.selected!!)
        assertFalse(draft.canRedo)
        draft.undo()
        assertEquals(id, draft.selected!!.getString("id"))
    }

    @Test fun lockedWidgetCannotMoveResizeOrBeDeleted() {
        draft.addWidget(weather)
        val item = draft.selected!!.put("locked", true)
        val before = draft.profile.toString()
        val model = WidgetGeometry(960.0, 432.0, region, item)
        model.place(model.initial.copy(x = 0.0))
        model.place(model.scaled(model.initial, 3.0), true)
        draft.reorder(item, -1)
        draft.remove(item)
        assertEquals(before, draft.profile.toString())
        draft.duplicate(item)
        assertFalse(draft.selected!!.optBoolean("locked"))
    }

    @Test fun switchingLayoutsAndEditingDashboardCellsAreUndoable() {
        draft.addWidget(weather)
        val originalId = draft.selected!!.getString("id")
        draft.create("Second", assets.getJSONObject("emptyLayout"))
        val custom = assets.getJSONArray("catalog").objects().first { it.getString("key") == "dash-custom" }
        draft.addWidget(custom.getJSONObject("template"))
        val dashboard = draft.selected!!.getJSONObject("dashboard")
        val cells = dashboard.getJSONArray("cells")
        val grid = DashboardGrid(dashboard) { draft.checkpoint() }
        val count = cells.length()
        if (count > 0) grid.remove(0) else assertTrue(grid.add("speed", JSONObject()))
        assertNotEquals(count, cells.length())
        draft.undo()
        assertEquals(count, draft.selected!!.getJSONObject("dashboard").getJSONArray("cells").length())
        draft.undo()
        assertNull(draft.selected)
        draft.undo()
        assertEquals(originalId, draft.selected!!.getString("id"))
        assertEquals(1, draft.layouts.length())
        draft.redo()
        assertEquals("Second", draft.layout.getString("name"))
    }
}
