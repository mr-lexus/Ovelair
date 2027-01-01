package dev.accoverlay.mobile

import org.json.JSONObject
import kotlin.math.abs
import kotlin.math.min

/** All measurements use the renderer's logical viewport. */
internal data class WidgetBox(val x: Double, val y: Double, val w: Double, val h: Double) {
    constructor(region: JSONObject) : this(region.getDouble("x"), region.getDouble("y"),
        region.getDouble("width"), region.getDouble("height"))
}

internal data class Handle(val x: Int, val y: Int)

internal class WidgetGeometry(
    val width: Double, val height: Double, region: JSONObject, private val item: JSONObject
) {
    val initial = WidgetBox(region)
    private val lamp = item.optJSONArray("lamps")?.objects()?.let { lights ->
        lights.find { it.optString("signal") == "tcActive" } ?: lights.firstOrNull()
    }
    private val baseW = region.optDouble("baseWidth", initial.w / item.optDouble("scale", 1.0))
    private val baseH = region.optDouble("baseHeight", initial.h / item.optDouble("scale", 1.0))
    // The renderer's lamp box includes padding beyond the configured lamp size.
    private val lampSize = lamp?.optDouble("size", 36.0) ?: 36.0
    private val minScale = if (lamp == null) .05 else 16 / lampSize
    private val maxScale = if (lamp == null) 64.0 else 96 / lampSize
    val free get() = item.has("frame")

    fun fit(box: WidgetBox): WidgetBox = box.copy(
        x = box.x.coerceIn(0.0, (width - box.w).coerceAtLeast(0.0)),
        y = box.y.coerceIn(0.0, (height - box.h).coerceAtLeast(0.0))
    )

    fun scaled(box: WidgetBox, scale: Double): WidgetBox {
        val fitted = min(scale.coerceIn(minScale, maxScale), min(width / baseW, height / baseH))
        return fit(box.copy(w = fitted * baseW, h = fitted * baseH))
    }

    fun anchored(box: WidgetBox): WidgetBox {
        val at = item.getJSONObject("at")
        return box.copy(x = (width - box.w) * at.getDouble("x"), y = (height - box.h) * at.getDouble("y"))
    }

    /** A dragged edge stops at the viewport; its opposite edge does not slide. */
    fun drag(handle: Handle, dx: Double, dy: Double, horizontal: Boolean): WidgetBox {
        val b = initial
        val maxW = if (handle.x < 0) b.x + b.w else width - b.x
        val maxH = if (handle.y < 0) b.y + b.h else height - b.y
        val w = min(maxW, b.w + dx * handle.x)
        val h = min(maxH, b.h + dy * handle.y)
        if (free) return resize(b, w, h, handle)
        val factor = min(if (horizontal) w / b.w else h / b.h, min(maxW / b.w, maxH / b.h))
        return resize(b, b.w * factor, b.h * factor, handle)
    }

    /** Exact input and dragging both keep the opposite corner (or the pinch center) fixed. */
    fun resize(box: WidgetBox, w: Double, h: Double, handle: Handle = Handle(1, 1),
               proportional: Boolean = !free): WidgetBox {
        val resized = if (proportional) {
            val factor = if (abs(w / box.w - 1) >= abs(h / box.h - 1)) w / box.w else h / box.h
            if (free) {
                val k = factor.coerceAtLeast(1 / min(box.w, box.h)).coerceAtMost(min(width / box.w, height / box.h))
                box.copy(w = box.w * k, h = box.h * k)
            } else scaled(box, factor * box.w / baseW)
        } else box.copy(w = w.coerceIn(1.0, width), h = h.coerceIn(1.0, height))
        return fit(resized.copy(
            x = box.x + (box.w - resized.w) * (1 - handle.x) / 2,
            y = box.y + (box.h - resized.h) * (1 - handle.y) / 2
        ))
    }

    fun place(box: WidgetBox, resize: Boolean = false, stretch: Boolean = free) {
        if (item.optBoolean("locked")) return
        val b = fit(box)
        if (resize) {
            when {
                lamp != null -> lamp.put("size", (b.w / baseW * lampSize).coerceIn(16.0, 96.0))
                stretch -> item.put("frame", JSONObject().put("width", (b.w / width).coerceIn(1 / width, 1.0))
                    .put("height", (b.h / height).coerceIn(1 / height, 1.0)))
                else -> {
                    item.remove("frame")
                    item.put("scale", (b.w / baseW).coerceIn(minScale, maxScale))
                }
            }
        }
        val at = item.getJSONObject("at")
        fun anchor(key: String, edge: Double, span: Double, size: Double) {
            // A full-width widget keeps its anchor for later shrinking and rotation.
            val value = when {
                lamp != null -> (edge + span / 2) / size
                size - span > .0001 -> edge / (size - span)
                else -> return
            }
            at.put(key, value.coerceIn(0.0, 1.0))
        }
        anchor("x", b.x, b.w, width)
        anchor("y", b.y, b.h, height)
    }

    fun lockAspect(box: WidgetBox) = anchored(scaled(box, min(box.w / baseW, box.h / baseH)))
}

/** The same snap targets as the desktop editor, with a physical finger tolerance. */
internal class SnapAxis(size: Double, neighbors: List<Pair<Double, Double>>, private val tolerance: Double) {
    private val lines = listOf(0.0, size / 2, size) +
        neighbors.flatMap { (start, span) -> listOf(start, start + span / 2, start + span) }
    var guide: Double? = null
        private set

    fun align(start: Double, span: Double): Double {
        var offset = 0.0
        var distance = tolerance
        guide = null
        fun check(value: Double) {
            for (target in lines) if (abs(target - value) < distance) {
                offset = target - value
                distance = abs(offset)
                guide = target
            }
        }
        check(start)
        if (span > 0) {
            check(start + span / 2)
            check(start + span)
        }
        return start + offset
    }

    fun aligned(start: Double, size: Double) = guide?.takeIf {
        abs(it - start) < .001 || abs(it - start - size / 2) < .001 || abs(it - start - size) < .001
    }
}
