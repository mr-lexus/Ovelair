package dev.accoverlay.mobile

import android.graphics.Canvas
import android.graphics.Paint
import android.os.Build
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import org.json.JSONObject
import kotlin.math.abs
import kotlin.math.hypot
import kotlin.math.min

/** Insets describe a whole strip. Show the physical cutout bounds even if protection is disabled. */
internal class CutoutOutline(private val hud: HudView, private val draft: LayoutDraft) {
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = WARNING
        style = Paint.Style.STROKE
        strokeWidth = hud.resources.displayMetrics.density * 2
    }

    fun draw(canvas: Canvas, target: View) {
        if (Build.VERSION.SDK_INT < 28 || !draft.layout.optBoolean("edgeToEdge") || hud.width < 1 || hud.height < 1) return
        val cutout = hud.rootWindowInsets?.displayCutout ?: return
        val scaleX = target.width.toFloat() / hud.width
        val scaleY = target.height.toFloat() / hud.height
        for (rect in cutout.boundingRects) {
            canvas.drawRoundRect(rect.left * scaleX, rect.top * scaleY, rect.right * scaleX, rect.bottom * scaleY, 8f, 8f, paint)
        }
    }
}

/** Transparent touch plane sharing the HUD's viewport, after safe-area insets. */
internal class EditorCanvas(
    private val ui: Ui, private val hud: HudView, private val draft: LayoutDraft,
    private val selectionChanged: () -> Unit, private val changed: () -> Unit
) : View(ui.host) {
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val cutout = CutoutOutline(hud, draft)
    private val handles = listOf(Handle(-1,-1), Handle(1,-1), Handle(1,1), Handle(-1,1))
    private val sides = listOf(Handle(-1,0), Handle(0,-1), Handle(1,0), Handle(0,1))
    private val slop = ViewConfiguration.get(context).scaledTouchSlop
    private val factor get() = width / hud.sceneWidth.coerceAtLeast(1f).toDouble()
    var snapping = true

    private class Drag(
        val model: WidgetGeometry, val startX: Float, val startY: Float, val handle: Handle?,
        val horizontal: SnapAxis, val vertical: SnapAxis
    ) {
        var current = model.initial
        var resizing = false
        var pinchBox = current
        var span = 0.0
        var edited = false
    }
    private var drag: Drag? = null
    private var afterDraw: (() -> Unit)? = null

    fun afterHudDraw(block: () -> Unit) {
        afterDraw = block
        invalidate()
    }

    private fun Handle.left(box: WidgetBox) = (box.x + box.w * (x + 1) / 2) * factor
    private fun Handle.top(box: WidgetBox) = (box.y + box.h * (y + 1) / 2) * factor
    private fun handles(item: JSONObject) = if (item.has("frame")) handles + sides else handles

    fun geometry(item: JSONObject): WidgetGeometry? {
        val region = hud.regions().objects().find { it.optString("id") == item.getString("id") } ?: return null
        if (hud.sceneWidth < 1 || hud.sceneHeight < 1) return null
        return WidgetGeometry(hud.sceneWidth.toDouble(), hud.sceneHeight.toDouble(), region, item)
    }

    override fun onDraw(canvas: Canvas) {
        afterDraw?.let { action ->
            afterDraw = null
            post { action() }
        }
        cutout.draw(canvas, this)
        val item = draft.selected ?: return
        val box = geometry(item)?.initial ?: return
        val scale = factor
        val locked = item.optBoolean("locked")
        paint.color = if (locked) WARNING else LIME
        paint.strokeWidth = ui.dp(2).toFloat()
        paint.style = Paint.Style.STROKE
        canvas.drawRoundRect((box.x * scale).toFloat(), (box.y * scale).toFloat(),
            ((box.x + box.w) * scale).toFloat(), ((box.y + box.h) * scale).toFloat(), 7f, 7f, paint)
        if (locked) return
        paint.style = Paint.Style.FILL
        for (handle in handles(item)) {
            val x = handle.left(box).toFloat()
            val y = handle.top(box).toFloat()
            paint.color = BG
            canvas.drawCircle(x, y, ui.dp(6).toFloat(), paint)
            paint.color = LIME
            canvas.drawCircle(x, y, ui.dp(4).toFloat(), paint)
        }
        val moving = drag ?: return
        if (moving.span > 0) return
        paint.strokeWidth = ui.dp(1).toFloat()
        moving.horizontal.aligned(box.x, box.w)?.let {
            val x = (it * scale).toFloat()
            canvas.drawLine(x, 0f, x, height.toFloat(), paint)
        }
        moving.vertical.aligned(box.y, box.h)?.let {
            val y = (it * scale).toFloat()
            canvas.drawLine(0f, y, width.toFloat(), y, paint)
        }
    }

    private fun begin(x: Float, y: Float) {
        drag = null
        val regions = hud.regions().objects()
        val active = draft.selected
        val scale = factor
        if (scale <= 0) return
        val handle = active?.takeUnless { it.optBoolean("locked") }?.let { item ->
            val box = geometry(item)?.initial ?: return@let null
            val radius = min(ui.dp(18).toDouble(), min(box.w, box.h) * scale * .36)
            fun distance(h: Handle) = hypot(x - h.left(box), y - h.top(box))
            handles(item).minByOrNull(::distance)?.takeIf { distance(it) <= radius }
        }
        if (handle == null) {
            val hit = regions.lastOrNull {
                val b = WidgetBox(it)
                x / scale in b.x..b.x + b.w && y / scale in b.y..b.y + b.h
            }
            draft.selected = draft.widgets.find { it.getString("id") == hit?.optString("id") }
            selectionChanged()
        }
        val item = draft.selected ?: return
        if (item.optBoolean("locked")) return
        val model = geometry(item) ?: return
        val others = regions.filter { it.getString("id") != item.getString("id") }.map(::WidgetBox)
        val tolerance = ui.dp(6) / scale
        drag = Drag(model, x, y, handle,
            SnapAxis(model.width, others.map { it.x to it.w }, tolerance),
            SnapAxis(model.height, others.map { it.y to it.h }, tolerance))
    }

    private fun span(event: MotionEvent) = hypot(
        (event.getX(0) - event.getX(1)).toDouble(), (event.getY(0) - event.getY(1)).toDouble()
    ).coerceAtLeast(1.0)

    private fun move(event: MotionEvent) {
        val action = drag ?: return
        val source = action.model.initial
        val handle = action.handle
        val dx = (event.x - action.startX) / factor
        val dy = (event.y - action.startY) / factor
        if (!action.edited && action.span == 0.0 && hypot(dx, dy) * factor < slop) return
        val next = when {
            event.pointerCount >= 2 && action.span > 0.0 -> {
                val ratio = span(event) / action.span
                val box = action.pinchBox
                action.resizing = true
                action.model.resize(box, box.w * ratio, box.h * ratio, Handle(0, 0), proportional = true)
            }
            handle != null -> {
                action.resizing = true
                fun delta(axis: SnapAxis, sign: Int, start: Double, size: Double, delta: Double): Double {
                    if (!snapping || sign == 0) return delta
                    val edge = if (sign < 0) start else start + size
                    return axis.align(edge + delta, 0.0) - edge
                }
                action.model.drag(handle,
                    delta(action.horizontal, handle.x, source.x, source.w, dx),
                    delta(action.vertical, handle.y, source.y, source.h, dy),
                    abs(dx) >= abs(dy))
            }
            else -> {
                val x = source.x + dx
                val y = source.y + dy
                action.model.fit(source.copy(
                    x = if (snapping) action.horizontal.align(x, source.w) else x,
                    y = if (snapping) action.vertical.align(y, source.h) else y
                ))
            }
        }
        if (next == action.current) return
        if (!action.edited) draft.checkpoint()
        action.edited = true
        action.current = next
        action.model.place(next, action.resizing)
        changed()
    }

    override fun onTouchEvent(event: MotionEvent): Boolean {
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> begin(event.x, event.y)
            MotionEvent.ACTION_POINTER_DOWN -> if (event.pointerCount == 2) drag?.let {
                it.pinchBox = it.current
                it.span = span(event)
            }
            MotionEvent.ACTION_MOVE -> move(event)
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL, MotionEvent.ACTION_POINTER_UP -> {
                drag = null
                invalidate()
                if (event.actionMasked == MotionEvent.ACTION_UP) performClick()
            }
        }
        return true
    }

    override fun performClick(): Boolean {
        super.performClick()
        return true
    }
}
