package dev.accoverlay.mobile

import android.app.Dialog
import android.content.res.Configuration
import android.graphics.Canvas
import android.graphics.Paint
import android.text.InputType
import android.text.TextUtils
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.widget.FrameLayout
import android.widget.LinearLayout
import java.util.Locale
import kotlin.math.min
import kotlin.math.roundToInt
import org.json.JSONObject

/** The preview stays visible above (portrait) or beside (landscape) all property controls. */
internal class WidgetInspector(
    private val ui: Ui, private val draft: LayoutDraft, private val hud: HudView,
    private val plane: EditorCanvas, private val name: (JSONObject) -> String, private val refresh: () -> Unit
) {
    private lateinit var dialog: Dialog
    private val preview = Preview(ui, hud, draft)
    private val caption = ui.label("", 16, INK, true).apply {
        maxLines = 1
        ellipsize = TextUtils.TruncateAt.END
    }
    private val undo = ui.button("↶") { draft.undo(); restore() }
    private val redo = ui.button("↷") { draft.redo(); restore() }
    private val tabs = ui.row()
    private val modes = ui.row()
    private val fields = ui.column(10)
    private val scroll = ui.scroll(fields)
    private val inspector = Inspector(ui, draft, ::changed)
    private var tab = 0

    private fun restore() {
        changed()
        rebuild()
    }

    private fun changed() {
        refresh()
        preview.update()
        if (tab == 1) plane.afterHudDraw {
            // Undo can change the native base size, and a cutout may displace a small widget.
            if (dialog.isShowing && tab == 1) {
                val y = scroll.scrollY
                rebuild()
                scroll.scrollTo(0, y)
            }
        }
        undo.isEnabled = draft.canUndo
        redo.isEnabled = draft.canRedo
        undo.alpha = if (undo.isEnabled) 1f else .35f
        redo.alpha = if (redo.isEnabled) 1f else .35f
    }

    fun show() = with(ui) {
        undo.contentDescription = tr("Отменить действие", "Undo")
        redo.contentDescription = tr("Повторить действие", "Redo")
        val content = column(8)
        content.add(row().apply {
            add(caption, 1f)
            add(undo)
            add(redo)
            add(button(tr("Готово", "Done"), true) { dialog.dismiss() })
        })
        val wide = host.resources.configuration.orientation == Configuration.ORIENTATION_LANDSCAPE
        val body = if (wide) row() else column()
        fun pane(view: View, weight: Float) {
            val p = if (wide) LinearLayout.LayoutParams(0, MATCH_PARENT, weight)
                else LinearLayout.LayoutParams(MATCH_PARENT, 0, weight)
            if (wide) p.marginEnd = dp(4) else p.bottomMargin = dp(4)
            body.addView(view, p)
        }
        pane(column().apply { add(modes); add(preview, 1f) }, if (wide) 1f else .7f)
        pane(column().apply { add(tabs); add(scroll, 1f) }, 1f)
        content.add(body, 1f)
        dialog = editorDialog(content)
        setMode(false)
        changed()
        rebuild()
    }

    private fun setMode(zoom: Boolean): Unit = with(ui) {
        modes.removeAllViews()
        modes.add(button(tr("Вся раскладка", "Full layout"), !zoom) { setMode(false) }, 1.5f)
        modes.add(button(tr("Крупно", "Close-up"), zoom) { setMode(true) }, 1f)
        preview.mode(zoom)
    }

    private fun rebuild(): Unit = with(ui) {
        val item = draft.selected
        if (item == null) { dialog.dismiss(); return@with }
        caption.text = name(item)
        tabs.removeAllViews()
        val labels = listOf(tr("Вид", "Style"), tr("Размер", "Size"), tr("Слой", "Layer"))
        labels.forEachIndexed { index, label ->
            tabs.add(button(label, tab == index) { tab = index; rebuild() }, 1f)
        }
        fields.removeAllViews()
        scroll.scrollTo(0, 0)
        when (tab) {
            0 -> inspector.widget(fields, item, ::rebuild)
            1 -> sizes(item)
            else -> layer(item)
        }
    }

    private fun layer(item: JSONObject) = with(ui) {
        val locked = item.optBoolean("locked")
        if (!item.has("lamps")) {
            fields.add(toggle(tr("Закрепить на экране", "Lock in place"), locked) {
                draft.checkpoint()
                item.put("locked", it)
                restore()
            })
            val extras = draft.layout.getJSONArray("extras")
            val index = extras.objects().indexOf(item)
            fields.add(label(tr("Слой", "Layer") + "  ${index + 1} / ${extras.length()}", color = MUTED))
            if (!locked) fields.add(row().apply {
                fun move(step: Int, text: String) {
                    add(button(text) { draft.reorder(item, step); restore() }.apply {
                        isEnabled = index + step in 0 until extras.length()
                        alpha = if (isEnabled) 1f else .35f
                    }, 1f)
                }
                move(-1, tr("Назад", "Backward"))
                move(1, tr("Вперёд", "Forward"))
            })
            fields.add(button(tr("Дублировать", "Duplicate")) {
                if (extras.length() >= 64) toast(tr("В раскладке уже 64 виджета", "Layout already contains 64 widgets"))
                else {
                    draft.duplicate(item)
                    restore()
                }
            })
        }
        if (!locked) fields.add(button(tr("Удалить виджет", "Remove widget")) {
            draft.remove(item)
            changed()
            dialog.dismiss()
        })
    }

    private fun sizes(item: JSONObject) = with(ui) {
        if (item.optBoolean("locked")) {
            fields.add(label(tr("Виджет закреплён. Снимите блокировку на вкладке «Слой».",
                "This widget is locked. Unlock it in Layer."), color = WARNING))
            return@with
        }
        val model = plane.geometry(item) ?: return@with
        var box = model.initial
        val lamp = item.has("lamps")
        val numbers = column()
        val commands = column()
        fun number(n: Double) = String.format(Locale.US, "%.2f", n).trimEnd('0').trimEnd('.')
        fun redraw() {
            numbers.removeAllViews()
            fun apply(next: WidgetBox, resize: Boolean, free: Boolean = model.free) {
                draft.checkpoint()
                box = next
                model.place(next, resize, free)
                changed()
                redraw()
            }
            fun field(row: LinearLayout, label: String, value: Double, low: Double, high: Double, edit: (Double) -> Unit) {
                row.add(button("$label   " + number(value)) {
                    prompt("$label  ·  ${number(low)}–${number(high)}", number(value), 14,
                        InputType.TYPE_CLASS_NUMBER or InputType.TYPE_NUMBER_FLAG_DECIMAL) { input ->
                        val n = input.replace(',', '.').toDoubleOrNull()
                        if (n == null || !n.isFinite() || n < low - .005 || n > high + .005) false
                        else { edit(n.coerceIn(low, high)); true }
                    }
                }, 1f)
            }
            numbers.add(row().apply {
                field(this, "X", box.x, 0.0, (model.width - box.w).coerceAtLeast(0.0)) {
                    apply(model.fit(box.copy(x = it)), false)
                }
                field(this, "Y", box.y, 0.0, (model.height - box.h).coerceAtLeast(0.0)) {
                    apply(model.fit(box.copy(y = it)), false)
                }
            })
            val min = model.scaled(box, .05)
            val max = model.scaled(box, 64.0)
            numbers.add(row().apply {
                field(this, "W", box.w, if (model.free) 1.0 else min.w, if (model.free) model.width else max.w) {
                    apply(model.resize(box, it, box.h), true)
                }
                field(this, "H", box.h, if (model.free) 1.0 else min.h, if (model.free) model.height else max.h) {
                    apply(model.resize(box, box.w, it), true)
                }
            })
            if (!lamp) {
                numbers.add(toggle(tr("Сохранять пропорции", "Keep aspect ratio"), !model.free) { on ->
                    apply(if (on) model.lockAspect(box) else box, true, !on)
                })
                if (!model.free) field(numbers, tr("Масштаб, %", "Scale, %"), item.optDouble("scale", 1.0) * 100,
                    5.0, 6400.0) {
                    draft.checkpoint()
                    box = model.anchored(model.scaled(box, it / 100))
                    // Retain the requested scale even when temporarily fitted to a narrow screen.
                    item.put("scale", it / 100)
                    changed()
                    redraw()
                }
            }
        }
        redraw()
        fields.add(numbers)
        fields.add(label(tr("Рабочая область", "Viewport") + "  ${number(model.width)} × ${number(model.height)}",
            13, MUTED))
        if (!lamp) {
            fun stretch(text: String, width: Boolean, height: Boolean) {
                commands.add(button(text) {
                    draft.checkpoint()
                    box = model.fit(box.copy(w = if (width) model.width else box.w, h = if (height) model.height else box.h))
                    model.place(box, true, stretch = true)
                    changed()
                    redraw()
                })
            }
            stretch(tr("Во всю ширину", "Full width"), true, false)
            stretch(tr("Во всю высоту", "Full height"), false, true)
            stretch(tr("На весь экран", "Full screen"), true, true)
            fields.add(commands)
        }
        fields.add(label(tr("X и Y задают левый верхний угол. W и H задают ширину и высоту.",
            "X and Y locate the top-left corner. W and H set width and height."), 13, MUTED))
    }
}

/** Only the local preview is centered and enlarged. The shared draft keeps its position and scale. */
private class Preview(ui: Ui, private val hud: HudView, private val draft: LayoutDraft) : FrameLayout(ui.host) {
    private val demo = ui.assets.getJSONObject(if (ui.ac) "acDemo" else "demo")
    private val cutout = CutoutOutline(hud, draft)
    private val outline = Paint().apply {
        style = Paint.Style.STROKE
        strokeWidth = ui.dp(1).toFloat()
        color = LIME
    }
    private lateinit var display: HudView
    private var zoom = false

    init { setBackgroundColor(PANEL) }

    fun mode(closeUp: Boolean) {
        zoom = closeUp
        removeAllViews()
        display = HudView(context, tile = zoom)
        display.setBackgroundColor(BG)
        display.setTelemetry(demo)
        addView(display, LayoutParams(MATCH_PARENT, MATCH_PARENT, Gravity.CENTER))
        update()
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) = update()

    fun update() {
        if (!::display.isInitialized || width < 1 || height < 1 || hud.width < 1 || hud.height < 1) return
        val scale = min(width.toDouble() / hud.width, height.toDouble() / hud.height)
        val w = if (zoom) width else (hud.width * scale).roundToInt().coerceAtLeast(1)
        val h = if (zoom) height else (hud.height * scale).roundToInt().coerceAtLeast(1)
        if (display.layoutParams.width != w || display.layoutParams.height != h)
            display.layoutParams = LayoutParams(w, h, Gravity.CENTER)
        val selected = draft.selected ?: return
        val scene = draft.scene(if (zoom) selected else null)
        if (zoom) {
            // Frame fractions refer to the real HUD, not to this differently shaped preview.
            val frame = scene.layout().getJSONArray("extras").optJSONObject(0)?.optJSONObject("frame")
            if (frame != null) {
                val ratio = frame.getDouble("width") * hud.width / (frame.getDouble("height") * hud.height)
                frame.put("width", min(1.0, ratio * h / w)).put("height", min(1.0, w / (ratio * h)))
            }
        }
        if (!zoom) display.setViewport(hud.span, hud.safe)
        display.setProfile(scene, true)
        invalidate()
    }

    override fun dispatchDraw(canvas: Canvas) {
        super.dispatchDraw(canvas)
        if (zoom || !::display.isInitialized || display.sceneWidth <= 0f) return
        val save = canvas.save()
        canvas.translate(display.left.toFloat(), display.top.toFloat())
        cutout.draw(canvas, display)
        canvas.restoreToCount(save)
        val id = draft.selected?.optString("id") ?: return
        val region = display.regions().objects().find { it.optString("id") == id } ?: return
        val box = WidgetBox(region)
        val unit = display.width / display.sceneWidth
        val x = display.left + box.x.toFloat() * unit
        val y = display.top + box.y.toFloat() * unit
        canvas.drawRect(x, y, x + box.w.toFloat() * unit, y + box.h.toFloat() * unit, outline)
    }
}
