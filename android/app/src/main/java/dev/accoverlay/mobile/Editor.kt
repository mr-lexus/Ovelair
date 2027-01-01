package dev.accoverlay.mobile

import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.HorizontalScrollView
import org.json.JSONObject

/** The HUD and the touch plane have the same size, including while rotating the device. */
internal class Editor(
    private val ui: Ui,
    private val hud: HudView,
    val draft: LayoutDraft,
    private val applyInsets: (JSONObject) -> Unit,
    private val cancel: () -> Unit,
    private val save: () -> Unit
) {
    private val overlay = EditorCanvas(ui, hud, draft, ::highlight, ::refresh)
    private val settingsButton = ui.button("") { selectedSettings() }
    private val undo = ui.button("↶") { draft.undo(); refresh() }
    private val redo = ui.button("↷") { draft.redo(); refresh() }
    private var sampleAc: Boolean? = null

    private fun name(item: JSONObject): String = item.optJSONArray("lamps")?.objects()
        ?.joinToString(" + ") { if (it.getString("signal") == "tcActive") "TC" else "ABS" }
        ?: ui.title(item.getString("key"))

    private fun highlight() {
        val selected = draft.selected
        val label = selected?.let { name(it) + "  ▾" } ?: ui.tr("Объекты", "Objects")
        if (settingsButton.text != label) settingsButton.text = label
        settingsButton.visibility = if (selected == null) View.GONE else View.VISIBLE
        undo.isEnabled = draft.canUndo
        redo.isEnabled = draft.canRedo
        undo.alpha = if (undo.isEnabled) 1f else .35f
        redo.alpha = if (redo.isEnabled) 1f else .35f
        overlay.postInvalidateOnAnimation()
    }

    fun refresh() {
        ui.english = draft.profile.optString("locale") == "en"
        applyInsets(draft.layout)
        hud.setProfile(draft.scene(), true)
        if (sampleAc != ui.ac) {
            hud.setTelemetry(ui.assets.getJSONObject(if (ui.ac) "acDemo" else "demo"))
            sampleAc = ui.ac
        }
        highlight()
    }

    fun attach(root: FrameLayout) = with(ui) {
        root.addView(overlay, MATCH_PARENT, MATCH_PARENT)
        val bar = HorizontalScrollView(host).apply {
            isHorizontalScrollBarEnabled = true
            setBackgroundColor(0xe60b0e13.toInt())
        }
        val controls = row().apply {
            setPadding(dp(6), dp(4), dp(6), dp(4))
            add(button(tr("Сохранить", "Save"), true, save))
            add(settingsButton.apply {
                maxWidth = dp(196)
                maxLines = 1
                ellipsize = android.text.TextUtils.TruncateAt.END
            })
            add(button(tr("+ Виджет", "+ Widget")) { catalogDialog() })
            add(undo.apply { contentDescription = tr("Отменить действие", "Undo") })
            add(redo.apply { contentDescription = tr("Повторить действие", "Redo") })
            add(button(tr("Все объекты", "All objects")) { objectsDialog() })
            add(button(tr("Экран", "Screen")) { screenDialog() })
            add(button(tr("Раскладки", "Layouts")) { layoutsDialog() })
            add(button(tr("Единицы", "Units")) { unitsDialog() })
            val simulator = button(if (ac) "AC → ACC" else "ACC → AC") {}
            simulator.setOnClickListener {
                ac = !ac
                refresh()
                simulator.text = if (ac) "AC → ACC" else "ACC → AC"
            }
            add(simulator)
            add(button(tr("Отмена", "Cancel"), click = cancel))
        }
        bar.addView(controls)
        fun dock(edge: Int) {
            bar.layoutParams = FrameLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT, edge)
        }
        root.addView(bar)
        dock(Gravity.BOTTOM)
        // Moving the controls exposes either edge of the canvas without changing its aspect ratio.
        val dockButton = button("⇅") {
            dock(if ((bar.layoutParams as FrameLayout.LayoutParams).gravity == Gravity.BOTTOM) Gravity.TOP else Gravity.BOTTOM)
        }
        dockButton.contentDescription = tr("Переместить меню", "Move toolbar")
        controls.addView(dockButton, 0)
        refresh()
    }

    private fun selectedSettings() {
        if (draft.selected == null) objectsDialog()
        else WidgetInspector(ui, draft, hud, overlay, ::name, ::refresh).show()
    }

    private fun objectsDialog() = with(ui) {
        val widgets = draft.widgets
        if (widgets.isEmpty()) return@with catalogDialog()
        choose(tr("Объекты", "Objects"), widgets.mapIndexed { i, w ->
            "${i + 1}   ·   ${name(w)}" +
                (if (!w.optBoolean("enabled", true)) tr("  (скрыт)", "  (hidden)") else "") +
                (if (w.optBoolean("locked")) tr("  (закреплён)", "  (locked)") else "")
        }, widgets.indexOfFirst { it === draft.selected }) {
            draft.selected = widgets[it]
            highlight()
            selectedSettings()
        }
    }

    private fun catalogDialog() = WidgetCatalog(ui, draft, ::refresh).show()

    private fun screenDialog() = with(ui) {
        val layout = draft.layout
        val safety = toggle(tr("Обходить вырез камеры", "Avoid camera cutout"), layout.optBoolean("protectCutout", true)) {
            draft.checkpoint()
            layout.put("protectCutout", it)
            refresh()
        }
        safety.isEnabled = layout.optBoolean("edgeToEdge")
        val content = column(16)
        content.add(toggle(tr("До краёв", "Edge to edge"), safety.isEnabled) {
            draft.checkpoint()
            layout.put("edgeToEdge", it)
            safety.isEnabled = it
            refresh()
        })
        content.add(safety)
        content.add(label(tr("Вырез камеры может скрыть показания, если отключить защиту.",
            "The camera cutout can hide readings when protection is off."), 14, MUTED))
        content.add(toggle(tr("Привязка к краям, центру и соседям", "Snap to edges, centers and neighbors"),
            overlay.snapping) { overlay.snapping = it })
        panel(tr("Экран", "Screen"), content)
    }

    private fun layoutsDialog() = with(ui) {
        val content = column(16)
        val dialog = panel(tr("Раскладки", "Layouts"), content)
        fun done() { dialog.dismiss(); refresh() }
        val layout = draft.layout
        val current = layout.getString("name")
        draft.layouts.keys().forEach { id ->
            val item = draft.layouts.getJSONObject(id)
            content.add(button(item.getString("name"), item === layout) { draft.activate(id); done() })
        }
        content.add(heading(tr("Тема", "Theme")))
        val themes = listOf("gt90", "classic")
        content.add(select(current, listOf("GT 90", tr("Классика", "Classic")),
            themes.indexOf(layout.optString("theme", "classic"))) {
            draft.checkpoint()
            layout.put("theme", themes[it]); refresh()
        })
        fun named(label: String, initial: String, template: JSONObject?) {
            prompt(label, initial) { name ->
                if (template == null) {
                    draft.checkpoint()
                    layout.put("name", name)
                } else draft.create(name, template)
                done()
                true
            }
        }
        if (draft.layouts.length() < 32) {
            val create = tr("Новая раскладка", "New layout")
            content.add(button(create) {
                val presets = assets.getJSONArray("presets").objects()
                val labels = presets.map { tr(it.getString("name")) } + tr("Пустая раскладка", "Empty layout")
                choose(create, labels) { index ->
                    val preset = presets.getOrNull(index)
                    val base = if (preset == null) "" else labels[index]
                    var name = base
                    var suffix = 2
                    val names = draft.layouts.keys().asSequence().map { draft.layouts.getJSONObject(it).getString("name") }.toSet()
                    while (name in names) name = "$base (${suffix++})"
                    named(create, name, preset ?: assets.getJSONObject("emptyLayout"))
                }
            })
            val duplicate = tr("Создать копию", "Duplicate")
            content.add(button(duplicate) { named(duplicate, current.take(56) + tr(" · копия", " · copy"), layout) })
        } else content.add(label(tr("Можно сохранить до 32 мобильных раскладок.", "Up to 32 mobile layouts.")))
        val rename = tr("Переименовать", "Rename")
        content.add(button(rename) { named(rename, current, null) })
        if (draft.layouts.length() > 1) content.add(button(tr("Удалить", "Delete")) {
            confirm(tr("Удалить раскладку?", "Delete layout?"), current, tr("Удалить", "Delete")) {
                draft.deleteActive(); done()
            }
        })
    }

    private fun unitsDialog() = with(ui) {
        val units = draft.profile.getJSONObject("units")
        val content = column(16)
        fun unit(label: String, key: String, values: List<String>, names: List<String>) {
            content.add(select(label, names, values.indexOf(units.getString(key))) {
                draft.checkpoint()
                units.put(key, values[it]); refresh()
            })
        }
        unit(tr("Скорость"), "speed", listOf("kmh", "mph"), listOf(tr("км/ч"), "mph"))
        unit(tr("Давление"), "pressure", listOf("psi", "kpa"), listOf("psi", "kPa"))
        unit(tr("Температура", "Temperature"), "temperature", listOf("c", "f"), listOf("°C", "°F"))
        panel(tr("Настройки HUD", "HUD settings"), content)
    }
}
