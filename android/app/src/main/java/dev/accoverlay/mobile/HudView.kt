package dev.accoverlay.mobile

import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Typeface
import android.os.SystemClock
import android.view.Choreographer
import android.view.View
import java.nio.ByteBuffer
import java.nio.ByteOrder
import org.json.JSONArray
import org.json.JSONObject
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

/** All scene logic stays in hud-core. This view only schedules frames and plays Canvas primitives. */
internal class HudView(context: Context, private val tile: Boolean = false) : View(context), Choreographer.FrameCallback {
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.SUBPIXEL_TEXT_FLAG)
    private val regular = Typeface.create("sans-serif-medium", Typeface.NORMAL)
    private val bold = Typeface.create("sans-serif", Typeface.BOLD)
    // Reuse character storage and metrics by draw order, not by value. New RPM
    // readings and lap times overwrite the slot instead of growing the cache.
    private class Label {
        var chars = CharArray(24)
        var count = -1
        var bold = false
        var size = 0f
        var width = 0f
        var fitted = 0f
        var baseline = 0f
    }
    private val labels = ArrayList<Label>()
    private var labelIndex = 0
    private val advances = FloatArray(32).also { widths ->
        val sample = "0—KMHP/КМЧkmhpч."
        paint.textSize = 100f
        for (i in widths.indices) {
            paint.typeface = if (i < 16) regular else bold
            val n = i % 16
            widths[i] = paint.measureText(sample, n, n + 1) / 100f
        }
    }
    private var bytes = ByteBuffer.allocateDirect(64 * 1024).order(ByteOrder.LITTLE_ENDIAN)
    private var renderer = 0L
    private var source = 0L
    private var config: String? = null
    private var editing = false
    private var page = 0
    private var preview: String? = null
    private val pacer = FramePacer()
    private var live: MobileLink? = null
    private var start = 0L
    private var frames = 0
    private val drawTimes = LongArray(128)
    var drawP95Micros = 0L
        private set
    private var slow = 0
    private var auto30Until = 0L
    private var scheduled = false
    private var cache: JSONArray? = null
    var fpsLimit = 0
    var fps = 0
        private set
    var span = 960f
        private set
    var safe = Viewport.noCutout
        private set
    val sceneWidth get() = span * width / max(1, max(width, height))
    val sceneHeight get() = span * height / max(1, max(width, height))

    fun setViewport(span: Float, safe: List<Int>) {
        if (this.span == span && this.safe == safe) return
        this.span = span
        this.safe = safe
        config?.let {
            val json = JSONObject(it).put("safe", JSONArray(safe)).toString()
            config = json
            if (renderer != 0L) configure(json)
        }
    }

    fun startMeasurement() {
        start = SystemClock.uptimeMillis()
        frames = 0
        slow = 0
        fps = 0
        drawP95Micros = 0
        pacer.reset()
    }

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        renderer = Native.create(advances)
        config?.let { configure(it) }
        preview?.let { Native.preview(renderer, it) }
    }

    override fun onDetachedFromWindow() {
        stopFrames()
        Native.destroy(renderer)
        renderer = 0
        super.onDetachedFromWindow()
    }

    private fun configure(json: String) {
        if (!Native.configure(renderer, json, editing, page)) {
            throw IllegalArgumentException("Invalid HUD profile")
        }
        cache = null
        invalidate()
    }

    fun setProfile(profile: JSONObject, editing: Boolean = false, page: Int = 0, offsets: JSONObject? = null) {
        // Viewport and page offsets are transient. Never persist them into the profile.
        val json = JSONObject(profile, profile.keys().asSequence().toList().toTypedArray())
            .put("safe", JSONArray(safe)).put("pageOffsets", offsets).toString()
        if (config == json && this.editing == editing && this.page == page) return
        this.editing = editing
        this.page = page
        config = json
        if (renderer != 0L) configure(json)
    }

    fun regions(): JSONArray {
        if (renderer == 0L) return JSONArray()
        return cache ?: JSONArray(Native.regions(renderer)).also { cache = it }
    }

    fun setTelemetry(data: JSONObject, link: MobileLink? = null) {
        source = data.optLong("nativeFrame", 0)
        live = if (source != 0L && data.optString("phase") == "live") link else null
        if (source == 0L) {
            preview = data.toString()
            if (renderer != 0L) Native.preview(renderer, preview!!)
        } else preview = null
        if (live != null) scheduleFrame() else {
            stopFrames()
            invalidate()
        }
    }

    fun interpolate(fraction: Float) {
        if (renderer != 0L && live == null) {
            Native.interpolate(renderer, fraction)
            invalidate()
        }
    }

    fun scheduleFrame() {
        if (!scheduled && live != null && isShown && renderer != 0L) {
            scheduled = true
            Choreographer.getInstance().postFrameCallback(this)
        }
    }

    private fun stopFrames() {
        if (scheduled) Choreographer.getInstance().removeFrameCallback(this)
        scheduled = false
        pacer.reset()
    }

    override fun onVisibilityAggregated(isVisible: Boolean) {
        super.onVisibilityAggregated(isVisible)
        if (isVisible) scheduleFrame() else stopFrames()
    }

    fun limit(now: Long) = requestedRate(
        if (fpsLimit == 0 && now < auto30Until) 30 else fpsLimit, display?.refreshRate ?: 60f)

    override fun doFrame(frameTimeNanos: Long) {
        scheduled = false
        val link = live ?: return
        if (!isShown || !link.connected) return
        // Stay idle between samples. Request another vsync only if a sample
        // remains queued or we waited for the selected FPS limit.
        val samples = link.samples
        val age = SystemClock.elapsedRealtime() - link.lastPacket
        if (pacer.due(frameTimeNanos, limit(SystemClock.uptimeMillis()), samples, age)) invalidate()
        if (pacer.selected != samples) scheduleFrame()
    }

    override fun onDraw(canvas: Canvas) {
        if (renderer == 0L || config == null || width < 1 || height < 1) return
        val begin = System.nanoTime()
        val now = SystemClock.uptimeMillis()
        val w = sceneWidth
        val h = sceneHeight
        bytes.clear()
        var size = Native.frame(renderer, source, w, h, bytes, pacer.selected)
        if (size > bytes.capacity() && size <= 16 * 1024 * 1024) {
            bytes = ByteBuffer.allocateDirect(min(16 * 1024 * 1024, size * 2)).order(ByteOrder.LITTLE_ENDIAN)
            size = Native.frame(renderer, source, w, h, bytes, pacer.selected)
        }
        if (size !in 0..bytes.capacity()) return
        bytes.limit(size)
        cache = null
        val save = canvas.save()
        canvas.scale(width / w, height / h)
        if (tile) {
            val bounds = regions()
            if (bounds.length() == 1) {
                val region = bounds.getJSONObject(0)
                val zoom = .90f * min(w / region.getDouble("width").toFloat(), h / region.getDouble("height").toFloat())
                canvas.scale(zoom, zoom, w / 2, h / 2)
            }
        }
        drawCommands(canvas, bytes)
        canvas.restoreToCount(save)
        // A static catalog or editor preview must not replace the last driving measurement.
        if (editing || tile) return
        val micros = (System.nanoTime() - begin) / 1000
        if (micros > 850_000 / limit(now)) slow++
        drawTimes[frames % drawTimes.size] = micros
        frames++
        if (now - start >= 1000) {
            fps = (frames * 1000.0 / (now - start)).roundToInt()
            val count = min(frames, drawTimes.size)
            drawTimes.sort(0, count)
            drawP95Micros = drawTimes[(count * 95 - 1) / 100]
            if (fpsLimit == 0 && limit(now) > 30 && frames > 10 && slow * 10 > frames) {
                auto30Until = now + 15_000
            }
            start = now
            frames = 0
            slow = 0
        }
    }

    // Little-endian layout matches canvas.rs. No text String or per-widget View per frame.
    private fun drawCommands(c: Canvas, b: ByteBuffer) {
        labelIndex = 0
        var color = paint.color
        var stroke = false
        paint.style = Paint.Style.FILL
        while (b.hasRemaining()) {
            val kind = b.get().toInt()
            if (kind == 9) {
                c.restore()
                continue
            }
            val argb = b.int
            if (argb != color) {
                color = argb
                paint.color = color
            }
            val outline = kind == 3 || kind == 4 || kind == 6
            if (outline != stroke) {
                stroke = outline
                paint.style = if (stroke) Paint.Style.STROKE else Paint.Style.FILL
            }
            if (kind == 10) {
                c.save()
                c.translate(.32f * b.float, 0f)
                c.skew(-.32f, 0f)
                continue
            }
            val x = b.float
            val y = b.float
            val r = b.float
            val d = b.float
            when (kind) {
                1 -> c.drawRect(x, y, r, d, paint)
                2, 3 -> {
                    val radius = b.float
                    if (kind == 3) paint.strokeWidth = b.float
                    c.drawRoundRect(x, y, r, d, radius, radius, paint)
                }
                4 -> {
                    paint.strokeWidth = b.float
                    c.drawLine(x, y, r, d, paint)
                }
                5, 6 -> {
                    if (kind == 6) paint.strokeWidth = d
                    c.drawCircle(x, y, r, paint)
                }
                7 -> text(c, b, x, y, r, d)
                8 -> c.saveLayerAlpha(x, y, r, d, color ushr 24)
                else -> error("Unknown HUD primitive")
            }
        }
    }

    private fun text(c: Canvas, b: ByteBuffer, x: Float, y: Float, r: Float, d: Float) {
        val size = min(b.float, d - y)
        val flags = b.get().toInt()
        val n = b.short.toInt() and 0xffff
        val isBold = flags and 4 != 0
        if (labelIndex == labels.size) labels.add(Label())
        val label = labels[labelIndex++]
        if (label.chars.size < n) label.chars = CharArray(n)
        val chars = label.chars
        var changed = label.count != n || label.bold != isBold || label.size != size || label.width != r - x
        for (i in 0 until n) {
            val char = b.char
            if (chars[i] != char) {
                chars[i] = char
                changed = true
            }
        }
        paint.typeface = if (isBold) bold else regular
        if (changed) {
            label.count = n
            label.bold = isBold
            label.size = size
            label.width = r - x
            paint.textSize = size
            val width = paint.measureText(chars, 0, n)
            if (width > label.width) paint.textSize *= label.width / width
            label.fitted = paint.textSize
            label.baseline = -(paint.ascent() + paint.descent()) / 2
        } else paint.textSize = label.fitted
        val at = when (flags and 3) {
            1 -> { paint.textAlign = Paint.Align.CENTER; (x + r) / 2 }
            2 -> { paint.textAlign = Paint.Align.RIGHT; r }
            else -> { paint.textAlign = Paint.Align.LEFT; x }
        }
        c.drawText(chars, 0, n, at, (y + d) / 2 + label.baseline, paint)
    }
}
