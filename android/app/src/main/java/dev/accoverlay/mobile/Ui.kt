package dev.accoverlay.mobile

import android.app.Activity
import android.app.AlertDialog
import android.content.res.ColorStateList
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.text.InputFilter
import android.text.InputType
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.Button
import android.widget.CheckBox
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.SeekBar
import android.widget.TextView
import android.widget.Toast
import org.json.JSONArray
import org.json.JSONObject
import kotlin.math.roundToInt

internal const val BG = 0xff0b0e13.toInt()
internal const val PANEL = 0xff171d25.toInt()
internal const val CONTROL = 0xff252e39.toInt()
internal const val INK = 0xfff6f8fc.toInt()
internal const val MUTED = 0xffabb9cb.toInt()
internal const val LIME = 0xffc7f464.toInt()
internal const val WARNING = 0xffffb761.toInt()

internal fun JSONArray.objects() = List(length()) { getJSONObject(it) }
internal fun JSONObject.copyJson() = JSONObject(toString())
internal fun JSONObject.layout() = getJSONObject("layouts").getJSONObject(getString("activeLayoutId"))

/** Shared native controls. Editor strings use Ovelair's existing translation dictionary. */
internal class Ui(val host: Activity, val assets: JSONObject) {
    var english = false
    var ac = false
    val catalog = assets.getJSONArray("catalog").objects().associateBy { it.getString("key") }

    fun tr(ru: String, en: String = ru): String =
        if (english) assets.getJSONObject("english").optString(ru, en) else ru

    fun entry(key: String) = catalog.getValue(key).let { if (ac) it.optJSONObject("ac") ?: it else it }
    fun title(key: String) = tr(entry(key).getString("title"))
    fun dp(n: Int) = (n * host.resources.displayMetrics.density).roundToInt()
    fun toast(message: String) = Toast.makeText(host, message, Toast.LENGTH_SHORT).show()

    fun shape(color: Int, radius: Int = 12) = GradientDrawable().apply {
        setColor(color)
        cornerRadius = dp(radius).toFloat()
    }

    fun column(pad: Int = 0) = LinearLayout(host).apply {
        orientation = LinearLayout.VERTICAL
        setPadding(dp(pad), dp(pad), dp(pad), dp(pad))
    }

    fun row() = LinearLayout(host).apply { gravity = Gravity.CENTER_VERTICAL }

    fun label(value: String, size: Int = 15, color: Int = INK, bold: Boolean = false) =
        TextView(host).apply {
            text = value
            textSize = size.toFloat()
            setTextColor(color)
            if (bold) setTypeface(typeface, Typeface.BOLD)
            setPadding(0, dp(5), 0, dp(5))
        }

    fun heading(value: String) = label(value, 14, LIME, true).apply {
        setPadding(0, dp(16), 0, dp(4))
    }

    fun button(value: String, primary: Boolean = false, click: () -> Unit) = Button(host).apply {
        isAllCaps = false
        text = value
        textSize = 15f
        setTextColor(if (primary) BG else INK)
        minHeight = dp(48)
        minWidth = dp(48)
        setPadding(dp(12), dp(6), dp(12), dp(6))
        backgroundTintList = null
        stateListAnimator = null
        background = RippleDrawable(ColorStateList.valueOf(0x33ffffff),
            shape(if (primary) LIME else CONTROL), null)
        setOnClickListener { click() }
    }

    fun LinearLayout.add(item: View, weight: Float = 0f, gap: Int = 6) {
        val horizontal = orientation == LinearLayout.HORIZONTAL
        val w = if (!horizontal) MATCH_PARENT else if (weight > 0) 0 else WRAP_CONTENT
        val h = if (!horizontal && weight > 0) 0 else WRAP_CONTENT
        val params = LinearLayout.LayoutParams(w, h, weight)
        if (childCount > 0) {
            if (horizontal) params.marginStart = dp(gap) else params.topMargin = dp(gap)
        }
        addView(item, params)
    }

    fun scroll(content: View) = ScrollView(host).apply {
        isFillViewport = true
        addView(content, MATCH_PARENT, WRAP_CONTENT)
    }

    fun panel(title: String, content: View, close: String = tr("Готово", "Done")): AlertDialog =
        AlertDialog.Builder(host)
            .setTitle(title).setView(scroll(content)).setPositiveButton(close, null).show()

    fun choose(title: String, labels: List<String>, selected: Int = -1, pick: (Int) -> Unit) {
        AlertDialog.Builder(host)
            .setTitle(title)
            .setSingleChoiceItems(labels.toTypedArray(), selected) { dialog, index ->
                dialog.dismiss()
                pick(index)
            }
            .setNegativeButton(tr("Отмена", "Cancel"), null)
            .show()
    }

    fun confirm(title: String, message: String, action: String, onConfirm: () -> Unit) {
        AlertDialog.Builder(host)
            .setTitle(title).setMessage(message)
            .setPositiveButton(action) { _, _ -> onConfirm() }
            .setNegativeButton(tr("Отмена", "Cancel"), null).show()
    }

    fun prompt(
        title: String, initial: String, max: Int = 64,
        type: Int = InputType.TYPE_CLASS_TEXT, accept: (String) -> Boolean
    ) {
        val input = EditText(host).apply {
            inputType = type
            filters = arrayOf(InputFilter.LengthFilter(max))
            setSingleLine(true)
            setTextColor(INK)
            setText(initial)
            selectAll()
        }
        val dialog = AlertDialog.Builder(host)
            .setTitle(title)
            .setView(column(18).apply { add(input) })
            .setPositiveButton("OK", null)
            .setNegativeButton(tr("Отмена", "Cancel"), null).show()
        dialog.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener {
            val value = input.text.toString().trim()
            if (value.isNotEmpty() && accept(value)) dialog.dismiss()
            else input.error = tr("Проверьте значение", "Check the value")
        }
    }

    fun toggle(name: String, checked: Boolean, change: (Boolean) -> Unit) =
        CheckBox(host).apply {
            text = name
            setTextColor(INK)
            textSize = 15f
            minHeight = dp(44)
            isChecked = checked
            buttonTintList = ColorStateList.valueOf(LIME)
            setOnCheckedChangeListener { _, on -> change(on) }
        }

    fun select(name: String, labels: List<String>, index: Int, change: (Int) -> Unit): Button {
        fun caption(i: Int) = "$name   ·   ${labels[i]}  ▾"
        var current = index.coerceIn(labels.indices)
        val button = button(caption(current)) {}
        button.setOnClickListener {
            choose(name, labels, current) {
                current = it
                button.text = caption(it)
                change(it)
            }
        }
        return button
    }

    fun color(name: String, initial: String, change: (String) -> Unit): Button {
        var current = initial
        val btn = button(name) {}
        fun display() {
            btn.text = "$name   $current"
            val swatch = shape(Color.parseColor(current), 6).apply {
                setBounds(0, 0, dp(28), dp(28))
                setStroke(dp(1), MUTED)
            }
            btn.setCompoundDrawablesRelative(swatch, null, null, null)
        }
        display()
        btn.setOnClickListener {
            val content = column(16)
            val dialog = panel(name, content)
            fun applyColor(hex: String) {
                current = hex
                display()
                change(hex)
                dialog.dismiss()
            }
            val palette = listOf(
                "#c7f464", "#47edb0", "#62baff", "#bf99ff", "#ff6273", "#ffbf4b",
                "#f6f8fc", "#abb9cb", "#343e4c", "#151b23", "#0b0e13", "#000000"
            )
            for (colors in palette.chunked(4)) {
                content.add(row().apply {
                    for (hex in colors) add(button("") { applyColor(hex) }.apply {
                        contentDescription = hex
                        background = shape(Color.parseColor(hex), 8).apply { setStroke(dp(1), MUTED) }
                    }, 1f)
                })
            }
            content.add(button(tr("Другой цвет", "Custom color") + "  ·  " + current) {
                prompt("$name  ·  #RRGGBB", current, 7) { raw ->
                    val hex = "#" + raw.removePrefix("#")
                    if (!Regex("#[0-9a-fA-F]{6}").matches(hex)) false
                    else {
                        applyColor(hex)
                        true
                    }
                }
            })
        }
        return btn
    }

    // Tapping the value allows exact input even on a short slider.
    fun slider(
        name: String, value: Double, min: Double, max: Double, step: Double,
        percent: Boolean = false, change: (Number) -> Unit
    ) = column().apply {
        val title = label("", 15, INK)
        fun number(i: Int): Number {
            val n = min + step * i
            return if (step % 1 == 0.0 && min % 1 == 0.0) n.roundToInt()
            else (n * 10000).roundToInt() / 10000.0
        }
        fun display(i: Int) {
            val n = number(i)
            val shown = if (percent) "${(n.toDouble() * 100).roundToInt()}%" else n.toString()
            title.text = "$name   ·   $shown"
        }
        val slider = SeekBar(host)
        slider.max = ((max - min) / step).roundToInt()
        slider.progress = ((value - min) / step).roundToInt()
        slider.contentDescription = name
        slider.thumbTintList = ColorStateList.valueOf(LIME)
        slider.progressTintList = ColorStateList.valueOf(LIME)
        slider.minimumHeight = dp(40)
        display(slider.progress)
        slider.setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
            override fun onProgressChanged(view: SeekBar, progress: Int, fromUser: Boolean) {
                display(progress)
                change(number(progress))
            }
            override fun onStartTrackingTouch(view: SeekBar) {}
            override fun onStopTrackingTouch(view: SeekBar) {}
        })
        title.setOnClickListener {
            val factor = if (percent) 100 else 1
            prompt("$name  ·  ${min * factor}–${max * factor}",
                (number(slider.progress).toDouble() * factor).toString(), 14,
                InputType.TYPE_CLASS_NUMBER or InputType.TYPE_NUMBER_FLAG_DECIMAL or InputType.TYPE_NUMBER_FLAG_SIGNED
            ) { raw ->
                val v = raw.replace(',', '.').toDoubleOrNull()?.div(factor)
                if (v == null || v !in min..max) false
                else {
                    slider.progress = ((v - min) / step).roundToInt()
                    true
                }
            }
        }
        add(title)
        add(slider, gap = 0)
    }
}
