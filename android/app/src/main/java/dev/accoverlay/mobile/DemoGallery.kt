package dev.accoverlay.mobile

import org.json.JSONObject

/** All objects passed to the renderer belong to the preview, never to the draft. */
internal class DemoGallery(private val assets: JSONObject) {
    val items = assets.getJSONArray("catalog").objects().sortedBy {
        when {
            it.has("cockpit") -> 0
            it.getString("key").startsWith("dash-") -> 1
            it.optBoolean("analysis") -> 2
            else -> 3
        }
    }
    var index = 0
        private set
    val current get() = items[index]
    val key get() = current.getString("key")
    fun move(step: Int) { index = Math.floorMod(index + step, items.size) }
    fun preview(base: JSONObject): JSONObject {
        val profile = previewProfile(assets, base, current)
        if (key == "assist") return profile
        val widget = profile.layout().getJSONArray("extras").getJSONObject(0)
        if (key == "dash-custom") {
            val grid = items.first { it.getString("key") == "dash-compact" }
                .getJSONObject("template").getJSONObject("dashboard").copyJson()
            widget.put("dashboard", grid)
        }
        widget.remove("scale")
        widget.put("frame", JSONObject().put("width", .94).put("height", .72))
        if (key.startsWith("dash-")) widget.getJSONObject("options")
            .put("tcBorder", true).put("absBorder", true).put("assistBorderWidth", 5)
        return profile
    }
}
