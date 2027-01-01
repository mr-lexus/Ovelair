package dev.accoverlay.mobile

import android.widget.LinearLayout
import org.json.JSONArray
import org.json.JSONObject

/** All choices, numeric limits and dashboard templates come from the desktop catalog. */
internal class Inspector(private val ui: Ui, private val draft: LayoutDraft, private val changed: () -> Unit) {
    private val appearance = ui.assets.getJSONObject("appearance")

    private fun update(target: JSONObject, key: String, value: Any) {
        if (target.opt(key) == value) return
        draft.checkpoint(if (value is Number) target to key else null)
        target.put(key, value)
        changed()
    }

    fun widget(content: LinearLayout, item: JSONObject, rebuild: () -> Unit) = with(ui) {
        val lamps = item.optJSONArray("lamps")
        if (lamps != null) {
            val combined = lamps.length() == 2
            content.add(button(if (combined) tr("Раздельные индикаторы") else tr("Одна ячейка TC / ABS")) {
                draft.splitOrJoin()
                changed()
                rebuild()
            })
            for (lamp in lamps.objects()) {
                val tc = lamp.getString("signal") == "tcActive"
                content.add(heading(if (tc) "TC" else "ABS"))
                fun set(key: String, value: Any) = update(lamp, key, value)
                content.add(color(tr("Цвет", "Color"), lamp.getString("color")) { set("color", it) })
                if (!combined || tc) content.add(slider(tr("Размер ячейки", "Lamp size"),
                    lamp.getDouble("size"), 16.0, 96.0, 1.0) { set("size", it) })
                content.add(toggle(tr("Приглушать в покое"), lamp.getBoolean("idle")) { set("idle", it) })
                setting(content, lamp, "backgroundOpacity", fallback = 1.0)
                setting(content, lamp, "labelScale")
                setting(content, lamp, "showBorder")
                content.add(button(tr("Сбросить оформление")) {
                    draft.checkpoint()
                    listOf("backgroundOpacity", "labelScale", "showBorder").forEach { lamp.remove(it) }
                    lamp.put("color", if (tc) "#c7f464" else "#ffb761")
                    changed()
                    rebuild()
                })
            }
        } else {
            content.add(toggle(tr("Показывать виджет"), item.optBoolean("enabled", true)) {
                update(item, "enabled", it)
            })
            if (item.has("dashboard")) content.add(button(tr("Конструктор панели"), true) { grid(item) })
            options(content, item, null, rebuild)
        }
    }

    private fun setting(
        content: LinearLayout, target: JSONObject, key: String,
        spec: JSONObject = appearance.getJSONObject(key), fallback: Any? = null
    ) = with(ui) {
        val label = tr(spec.getString("label"))
        val value = target.opt(key) ?: fallback ?: spec.get("default")
        val choices = spec.optJSONArray("choices")?.objects()
        fun set(v: Any) = update(target, key, v)
        content.add(when {
            choices != null -> select(label, choices.map { tr(it.getString("label")) },
                choices.indexOfFirst { it.get("value") == value }) { set(choices[it].get("value")) }
            value is Boolean -> toggle(label, value) { set(it) }
            value is Number -> slider(label, value.toDouble(), spec.getDouble("min"), spec.getDouble("max"),
                spec.getDouble("step"), spec.optBoolean("percent")) { set(it) }
            else -> color(label, value.toString()) { set(it) }
        })
    }

    private fun options(
        content: LinearLayout, item: JSONObject, parent: JSONObject?, done: () -> Unit
    ) = with(ui) {
        val key = item.getString("key")
        val entry = entry(key)
        val options = item.getJSONObject("options")
        val cockpit = entry.has("cockpit")
        val cell = parent != null
        val radar = key == "radar"
        val features = entry.optJSONArray("appearance") ?: JSONArray()
        val keys = List(features.length()) { features.getString(it) }
        if (key in listOf("pit-entry", "corner-notes", "speed-trap")) {
            fun field(name: String, label: String, length: Int) {
                val control = button(label + " · " + options.optString(name, "—")) {}
                control.setOnClickListener {
                    prompt(label, options.optString(name), length) {
                        update(options, name, it)
                        control.text = "$label · $it"
                        true
                    }
                }
                content.add(control)
            }
            field("circuit", tr("Трасса и конфигурация", "Track and layout"), 128)
            if (key == "corner-notes") {
                field("corner", tr("Поворот", "Corner"), 20)
                field("note", tr("Заметка", "Note"), 42)
            }
        }
        val panel = item.has("dashboard")
        if (panel) {
            val styles = assets.getJSONArray("panelStyles").objects()
            content.add(select(tr("Оформление панели"), styles.map { tr(it.getString("label")) },
                styles.indexOfFirst { it.getString("value") == options.optString("panelStyle", "theme") }) {
                update(options, "panelStyle", styles[it].getString("value"))
            })
        }
        if (cockpit) {
            val pages = assets.getJSONArray("pages").objects()
            content.add(select(tr("Стартовая страница"), pages.map { tr(it.getString("label")) },
                pages.indexOfFirst { it.getInt("id") == options.optInt("page", 4) }) {
                update(options, "page", pages[it].getInt("id"))
            })
            setting(content, item, "accent", fallback = entry.getString("cockpit"))
            content.add(slider(tr("Сигнал переключения") + " %", options.optDouble("shiftAt", 96.0),
                70.0, 100.0, 1.0) { update(options, "shiftAt", it) })
        }
        if (cockpit || panel) {
            for (signal in listOf("tc", "abs")) {
                val border = signal + "Border"
                content.add(toggle(tr("Подсветка рамки при " + signal.uppercase()), options.optBoolean(border)) {
                    update(options, border, it)
                })
                setting(content, options, border + "Color")
            }
            setting(content, options, "assistBorderWidth")
        }
        if (!cockpit && key != "understeer") {
            val showTitle = options.optBoolean("showTitle", !radar && options.optBoolean("labels", true))
            setting(content, options, "showTitle", fallback = showTitle)
            if ("labels" in keys) {
                content.add(toggle(if (radar) tr("Показывать дистанцию") else tr("Показывать подписи"),
                    options.optBoolean("labels", !radar)) {
                    draft.checkpoint()
                    if (!options.has("showTitle")) options.put("showTitle", showTitle)
                    options.put("labels", it)
                    changed()
                })
            }
        }
        val style = (parent ?: item).getJSONObject("options").optString("panelStyle", "theme")
        val gt = style == "gt" || (style == "theme" && draft.layout.optString("theme") == "gt90")
        val accent = (parent ?: item).optString("accent", when (style) {
            "sport" -> "#41e4eb"
            "lcd" -> "#d7f589"
            "stealth" -> "#f6f8fc"
            "gt" -> "#ffb042"
            else -> if (gt) "#e9ac5e" else "#b4f779"
        })
        if (!cockpit && key != "understeer") setting(content, if (cell) options else item, "accent", fallback = accent)
        if (!cell) content.add(slider(tr("Непрозрачность виджета"), item.optDouble("opacity", 1.0), .15, 1.0, .05, true) {
            update(item, "opacity", it)
        })
        val ranges = listOf("pressure", "tyre-temp", "brake-temp")
        if (cockpit || (cell && key in ranges)) {
            for (field in if (cockpit) ranges else listOf(key)) {
                content.add(heading(title(field)))
                val spec = entry(field)
                val limits = spec.optJSONArray("panelSettings") ?: spec.getJSONArray("settings")
                limits.objects().filter { it.has("panelDefault") }.forEach {
                    setting(content, options, it.getString("key"), it, it.get("panelDefault"))
                }
            }
        } else {
            entry.getJSONArray("settings").objects().forEach { spec ->
                val field = spec.getString("key")
                if (!cell || field != "span") setting(content, options, field, spec)
            }
        }
        if (key == "understeer") return@with
        if (!cockpit) {
            val stealth = style == "stealth"
            val gear = key == "gear"
            val background = when {
                stealth -> "#0b0e13"
                gear -> options.optString("accent", accent)
                style == "sport" -> if (cell) "#101f2a" else "#060c14"
                style == "gt" -> if (cell) "#1d1b19" else "#100f0e"
                cell -> "#151b23"
                gt -> "#0b0e13"
                else -> "#0d1521"
            }
            content.add(heading(tr("Фон")))
            setting(content, options, "showBackground", fallback = !radar && (!stealth || cell))
            setting(content, options, "backgroundColor", fallback = background)
            setting(content, options, "backgroundOpacity", fallback = when {
                stealth && cell -> .38
                cell || gear -> 1.0
                else -> .96
            })
            if ("inner" in keys || "showInner" in keys) setting(content, options, "showInner")
            if ("inner" in keys) {
                setting(content, options, "innerColor", fallback = when {
                    radar -> "#151b23"
                    key.endsWith("-dial") -> "#0b0e13"
                    key == "inputs" -> "#070b10"
                    else -> "#212933"
                })
                setting(content, options, "innerOpacity", fallback = if (radar) .25 else 1.0)
            }
            content.add(heading(tr("Рамка")))
            setting(content, options, "showBorder", fallback = !cell && !gear && !stealth && !radar)
            setting(content, options, "borderColor")
            setting(content, options, "cornerRadius", fallback = when {
                style == "sport" || style == "lcd" -> 1
                cell -> 4
                gt -> 6
                else -> 10
            })
            content.add(heading(tr("Цвета и текст")))
            if ("values" in keys) {
                setting(content, options, "valueColor", fallback = if (gear) "#0b0e13" else "#f6f8fc")
                setting(content, options, "valueScale")
            }
            setting(content, options, "labelColor", fallback = if (panel) "#f6f8fc" else if (gear) "#0b0e13" else "#abb9cb")
            setting(content, options, "labelScale")
            val others = keys.filter { it !in listOf("labels", "showInner") && appearance.has(it) }
            if (others.isNotEmpty()) content.add(heading(tr("Элементы")))
            for (feature in others) {
                setting(content, options, feature, fallback = if (key == "map" && feature == "lineWidth") 3 else null)
            }
        }
        content.add(button(tr("Сбросить оформление")) {
            draft.checkpoint()
            appearance.keys().forEach { options.remove(it) }
            item.remove("accent")
            if (parent != null) {
                val template = catalog.getValue(parent.getString("key")).getJSONObject("template")
                val cellDefault = template.getJSONObject("dashboard").getJSONArray("cells").objects()
                    .firstOrNull { it.getString("key") == key }?.getJSONObject("options")
                if (cellDefault?.has("showTitle") == true) options.put("showTitle", cellDefault.getBoolean("showTitle"))
            }
            changed()
            done()
        })
    }

    private fun grid(panelWidget: JSONObject) = with(ui) {
        val grid = DashboardGrid(panelWidget.getJSONObject("dashboard")) { draft.checkpoint() }
        val content = column(16)
        panel(tr("Конструктор панели"), content)
        val fields = assets.getJSONArray("fields")
        fun redraw() {
            content.removeAllViews()
            content.add(select(tr("Колонки"), listOf("1", "2", "3", "4"), grid.columns - 1) {
                if (!grid.columns(it + 1)) toast(tr("Сначала переместите поля в свободные колонки"))
                redraw()
            })
            content.add(button(tr("Добавить поле"), true) {
                choose(tr("Поле для добавления"), List(fields.length()) { title(fields.getString(it)) }) {
                    val key = fields.getString(it)
                    if (!grid.add(key, catalog.getValue(key).getJSONObject("panelOptions"))) toast(tr("Свободных ячеек нет"))
                    redraw()
                }
            })
            grid.cells.forEachIndexed { index, cell ->
                val name = title(cell.getString("key"))
                val position = "${cell.getInt("column")},${cell.getInt("row")}"
                val span = "${cell.getInt("width")}×${cell.getInt("height")}"
                content.add(button("$position    $name    $span") {
                    val controls = column(16)
                    val dialog = panel(name, controls)
                    val sizes = column()
                    controls.add(sizes)
                    fun place() {
                        sizes.removeAllViews()
                        val keys = listOf("column", "row", "width", "height")
                        val labels = listOf(tr("Колонка", "Column"), tr("Строка", "Row"), tr("Ширина", "Width"), tr("Высота", "Height"))
                        keys.forEachIndexed { i, key ->
                            val count = if (i % 2 == 0) grid.columns else 6
                            sizes.add(select(labels[i], List(count) { (it + 1).toString() }, cell.getInt(key) - 1) { pick ->
                                val values = keys.map { if (it == key) pick + 1 else cell.getInt(it) }
                                if (!grid.place(cell, values[0], values[1], values[2], values[3]))
                                    toast(tr("Ячейка занята или выходит за пределы панели"))
                                place()
                                redraw()
                            })
                        }
                    }
                    place()
                    controls.add(button(tr("Удалить поле", "Remove field")) {
                        grid.remove(index)
                        dialog.dismiss()
                        redraw()
                    })
                    options(controls, cell, panelWidget) { dialog.dismiss() }
                })
            }
            changed()
        }
        redraw()
    }
}
