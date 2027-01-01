package dev.accoverlay.mobile

import org.json.JSONArray
import org.json.JSONObject
import java.util.UUID
import kotlin.math.abs

private fun newId() = UUID.randomUUID().toString()

/** Guides are calibrated against the game window. Only their isolated previews have a car view. */
internal fun previewProfile(assets: JSONObject, profile: JSONObject, entry: JSONObject): JSONObject {
    val preview = assets.getJSONObject("profile").copyJson()
        .put("locale", profile.getString("locale"))
        .put("units", profile.getJSONObject("units"))
    val layout = preview.layout().put("theme", profile.layout().optString("theme", "classic"))
        .put("extras", JSONArray())
    val key = entry.getString("key")
    val template = entry.getJSONObject("template").copyJson()
    when (key) {
        "markers", "grid", "gates" -> {
            val view = if (key == "markers") template else
                JSONObject().put("presets", JSONObject().put(key, template))
            val car = JSONObject().put("active", "demo").put("views", JSONObject().put("demo", view))
            preview.put("cars", JSONObject().put("", car))
            layout.put("guideMode", key)
        }
        "assist" -> {
            layout.put("assistEnabled", true)
            layout.getJSONArray("widgets").getJSONObject(0).getJSONObject("at").put("y", .5)
        }
        else -> {
            if (!key.startsWith("dash-") && key != "understeer") template.put("scale", 2)
            layout.getJSONArray("extras").put(template)
        }
    }
    return preview
}

/** One isolated editing transaction. All coordinates remain relative to the HUD viewport. */
internal class LayoutDraft(source: JSONObject) {
    var profile = source.copyJson()
        private set
    val layouts: JSONObject get() = profile.getJSONObject("layouts")
    val layout: JSONObject get() = profile.layout()
    private val assists: JSONArray get() = layout.getJSONArray("widgets")
    private val extras: JSONArray get() = layout.optJSONArray("extras") ?: JSONArray().also { layout.put("extras", it) }
    val widgets: List<JSONObject> get() =
        (if (layout.optBoolean("assistEnabled", true)) assists.objects() else emptyList()) + extras.objects()
    var selected: JSONObject? = null

    /** A gesture is one edit. Bound both history depth and memory for profiles with many layouts. */
    private data class Snapshot(val json: String, val selection: String?)
    private val past = ArrayDeque<Snapshot>()
    private val future = ArrayDeque<Snapshot>()
    private var lastControl: Pair<JSONObject, String>? = null
    private var lastChange = 0L
    val canUndo get() = past.isNotEmpty()
    val canRedo get() = future.isNotEmpty()

    private fun remember(stack: ArrayDeque<Snapshot>) {
        stack.addLast(Snapshot(profile.toString(), selected?.getString("id")))
        var chars = stack.sumOf { it.json.length }
        while (stack.size > 1 && (stack.size > 32 || chars > 2 * 1024 * 1024)) {
            chars -= stack.removeFirst().json.length
        }
    }

    fun checkpoint(control: Pair<JSONObject, String>? = null) {
        val now = System.nanoTime()
        // A slider can emit many successive changes to the same field.
        if (control == null || lastControl != control || now - lastChange > 500_000_000L) {
            remember(past)
            future.clear()
        }
        lastControl = control
        lastChange = now
    }

    fun undo() = restore(past, future)
    fun redo() = restore(future, past)

    private fun restore(from: ArrayDeque<Snapshot>, to: ArrayDeque<Snapshot>) {
        val saved = from.removeLastOrNull() ?: return
        remember(to)
        profile = JSONObject(saved.json)
        selected = widgets.find { it.getString("id") == saved.selection }
        lastControl = null
    }

    /** A preview never changes the active layout, the selected widget or its real position. */
    fun scene(focus: JSONObject? = null): JSONObject {
        val active = profile.getString("activeLayoutId")
        val visible = if (focus == null) layout else {
            val item = focus.copyJson().put("at", JSONObject().put("x", .5).put("y", .5))
            val lamp = item.has("lamps")
            JSONObject().put("theme", layout.optString("theme", "classic")).put("guideMode", "off")
                .put("assistEnabled", lamp)
                .put("widgets", if (lamp) JSONArray().put(item) else JSONArray())
                .put("extras", if (lamp) JSONArray() else JSONArray().put(item))
        }
        return JSONObject().put("version", 1).put("locale", profile.getString("locale"))
            .put("units", profile.getJSONObject("units")).put("activeLayoutId", active)
            .put("layouts", JSONObject().put(active, visible))
    }

    fun activate(id: String) {
        if (profile.getString("activeLayoutId") == id) return
        checkpoint()
        selectLayout(id)
    }

    private fun selectLayout(id: String) {
        profile.put("activeLayoutId", id)
        selected = null
    }

    fun create(name: String, template: JSONObject) {
        checkpoint()
        val id = newId()
        layouts.put(id, template.copyJson().put("name", name))
        selectLayout(id)
    }

    fun deleteActive() {
        if (layouts.length() <= 1) return
        checkpoint()
        layouts.remove(profile.getString("activeLayoutId"))
        selectLayout(layouts.keys().next())
    }

    fun addWidget(template: JSONObject) {
        if (template.getString("type") == "assist") {
            if (!layout.optBoolean("assistEnabled", true)) checkpoint()
            layout.put("assistEnabled", true)
            selected = assists.getJSONObject(0)
            return
        }
        if (extras.length() >= 64) return
        checkpoint()
        val widget = template.copyJson().put("id", newId())
        val occupied = widgets.map { it.getJSONObject("at") }
        val slots = listOf(.5, .2, .8).flatMap { y -> listOf(.5, .2, .8).map { x -> x to y } }
        val slot = slots.firstOrNull { (x, y) ->
            occupied.none { abs(it.getDouble("x") - x) < .13 && abs(it.getDouble("y") - y) < .13 }
        } ?: slots.first()
        widget.put("at", JSONObject().put("x", slot.first).put("y", slot.second))
        extras.put(widget)
        selected = widget
    }

    fun duplicate(item: JSONObject) {
        if (item.has("lamps") || extras.length() >= 64) return
        addWidget(item)
        selected?.remove("locked")
    }

    fun reorder(item: JSONObject, step: Int) {
        val index = extras.objects().indexOf(item)
        val other = index + step
        if (item.optBoolean("locked") || index < 0 || other !in 0 until extras.length()) return
        checkpoint()
        extras.put(index, extras.getJSONObject(other)).put(other, item)
    }

    fun invalidThresholds(catalog: Map<String, JSONObject>): String? {
        fun invalid(options: JSONObject, field: String): Boolean {
            val spec = catalog.getValue(field)
            val limits = spec.optJSONArray("panelSettings") ?: spec.getJSONArray("settings")
            return limits.objects().filter { it.has("panelDefault") }.chunked(2).any { pair ->
                val (low, high) = pair.map { options.optDouble(it.getString("key"), it.getDouble("panelDefault")) }
                low > 0 && high > 0 && low >= high
            }
        }
        val ranges = listOf("pressure", "tyre-temp", "brake-temp")
        for (id in layouts.keys()) {
            val layout = layouts.getJSONObject(id)
            for (widget in layout.optJSONArray("extras")?.objects().orEmpty()) {
                val cockpit = catalog.getValue(widget.getString("key")).has("cockpit")
                if (cockpit && ranges.any { invalid(widget.getJSONObject("options"), it) }) return layout.getString("name")
                for (cell in widget.optJSONObject("dashboard")?.optJSONArray("cells")?.objects().orEmpty()) {
                    val key = cell.getString("key")
                    if (key in ranges && invalid(cell.getJSONObject("options"), key)) return layout.getString("name")
                }
            }
        }
        return null
    }

    fun remove(widget: JSONObject) {
        if (widget.optBoolean("locked")) return
        checkpoint()
        if (widget.has("lamps")) layout.put("assistEnabled", false)
        else extras.remove(extras.objects().indexOf(widget))
        selected = null
    }

    fun splitOrJoin() {
        checkpoint()
        val positions = layout.optJSONObject("assistPositions") ?: JSONObject()
        val widgets = assists.objects()
        val joined = widgets.size == 1
        val lamps = widgets.flatMap { it.getJSONArray("lamps").objects() }
        val tc = lamps.first { it.getString("signal") == "tcActive" }
        val abs = lamps.first { it.getString("signal") == "absActive" }
        fun widget(lamp: JSONObject) = widgets.first { lamp in it.getJSONArray("lamps").objects() }
        fun assist(at: JSONObject, lights: JSONArray) = JSONObject().put("type", "assist")
            .put("id", newId()).put("at", at.copyJson()).put("lamps", lights)
        val next = JSONArray()
        if (joined) {
            val center = widgets.first().getJSONObject("at")
            positions.put("combined", center)
            val a = positions.optJSONObject("tc") ?: center
            val x = a.getDouble("x")
            val b = positions.optJSONObject("abs") ?: a.copyJson().put("x", x + if (x > .83) -.12 else .12)
            next.put(assist(a, JSONArray().put(tc))).put(assist(b, JSONArray().put(abs)))
        } else {
            val a = widget(tc).getJSONObject("at")
            positions.put("tc", a).put("abs", widget(abs).getJSONObject("at"))
            next.put(assist(positions.optJSONObject("combined") ?: a, JSONArray().put(tc).put(abs)))
        }
        layout.put("assistPositions", positions).put("widgets", next)
        selected = next.getJSONObject(0)
    }
}

/** Cells use one-based coordinates, just like the desktop editor. */
internal class DashboardGrid(private val dashboard: JSONObject, private val beforeChange: () -> Unit = {}) {
    val columns get() = dashboard.getInt("columns")
    private val array get() = dashboard.getJSONArray("cells")
    val cells get() = array.objects()

    fun columns(count: Int): Boolean {
        if (count !in 1..4 || cells.any { it.getInt("column") + it.getInt("width") - 1 > count }) return false
        if (count == columns) return true
        beforeChange()
        dashboard.put("columns", count)
        return true
    }

    fun place(cell: JSONObject, x: Int, y: Int, width: Int, height: Int): Boolean {
        if (x < 1 || y < 1 || width < 1 || height < 1 || x + width > columns + 1 || y + height > 7) return false
        if (cells.any { other ->
            val left = other.getInt("column")
            val top = other.getInt("row")
            other !== cell && left < x + width && top < y + height &&
                left + other.getInt("width") > x && top + other.getInt("height") > y
        }) return false
        beforeChange()
        cell.put("column", x).put("row", y).put("width", width).put("height", height)
        return true
    }

    fun add(key: String, options: JSONObject): Boolean {
        val cell = JSONObject().put("id", newId()).put("key", key).put("options", options.copyJson())
        for (row in 1..6) for (column in 1..columns) {
            if (place(cell, column, row, 1, 1)) {
                array.put(cell)
                return true
            }
        }
        return false
    }

    fun remove(index: Int) { beforeChange(); array.remove(index) }
}
