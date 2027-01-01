package dev.accoverlay.mobile

import org.json.JSONArray
import org.json.JSONObject
import kotlin.math.max
import kotlin.math.roundToInt

/** One logical pixel grid for the phone, its editor and the desktop preview. */
internal data class Viewport(val width: Int, val height: Int, val safe: List<Int>, val fps: Int = 60) {
    val insetSpan get() = max(width - safe[0] - safe[2], height - safe[1] - safe[3]).coerceAtLeast(1).toFloat()

    fun applyTo(message: JSONObject): JSONObject = message.put("width", width).put("height", height)
        .put("safe", JSONArray(safe)).put("fps", fps).put("analytics", true)

    companion object {
        val noCutout = listOf(0, 0, 0, 0)
        fun of(width: Int, height: Int, cutout: List<Int>): Viewport {
            val scale = 960f / max(1, max(width, height))
            val w = max(1, (width * scale).roundToInt())
            val h = max(1, (height * scale).roundToInt())
            val safe = cutout.map { (it * scale).roundToInt().coerceAtLeast(0) }
            return Viewport(w, h, if (safe[0] + safe[2] < w && safe[1] + safe[3] < h) safe else noCutout)
        }
    }
}

internal fun pageTarget(layout: JSONObject, catalog: Map<String, JSONObject>, regions: JSONArray,
                        x: Float, y: Float): String? {
    val panels = layout.optJSONArray("extras")?.objects().orEmpty().filter {
        it.optBoolean("enabled", true) && catalog[it.optString("key")]?.has("cockpit") == true
    }.map { it.getString("id") }
    if (panels.size <= 1) return panels.singleOrNull()
    // The highest visible panel receives a swipe when panels overlap.
    for (i in regions.length() - 1 downTo 0) {
        val r = regions.getJSONObject(i)
        val id = r.optString("id")
        if (id !in panels) continue
        val dx = x - r.getDouble("x")
        val dy = y - r.getDouble("y")
        if (dx in 0.0..r.getDouble("width") && dy in 0.0..r.getDouble("height")) return id
    }
    return null
}
