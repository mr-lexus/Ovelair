package dev.accoverlay.mobile

import android.app.AlertDialog
import android.app.Dialog
import android.graphics.Bitmap
import android.graphics.Canvas
import android.os.Build
import android.text.Editable
import android.text.TextUtils
import android.text.TextWatcher
import android.util.LruCache
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.WindowInsets
import android.view.WindowManager
import android.widget.BaseAdapter
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.GridView
import android.widget.ImageView
import android.widget.LinearLayout
import org.json.JSONObject

/** Full-size editor windows keep system gestures, keyboard and cutouts outside their controls. */
internal fun Ui.editorDialog(content: View): Dialog = Dialog(host, R.style.Ovelair).apply {
    window?.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_HIDDEN)
    val frame = FrameLayout(host).apply { setBackgroundColor(BG) }
    frame.addView(content, MATCH_PARENT, MATCH_PARENT)
    if (Build.VERSION.SDK_INT >= 30) frame.setOnApplyWindowInsetsListener { view, insets ->
        val safe = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout() or WindowInsets.Type.ime())
        view.setPadding(safe.left, safe.top, safe.right, safe.bottom)
        insets
    }
    setContentView(frame)
    show()
    window?.setLayout(MATCH_PARENT, MATCH_PARENT)
}

/** Recycled cells contain only a bitmap. One attached renderer paints visible misses, one per frame. */
internal class WidgetCatalog(private val ui: Ui, private val draft: LayoutDraft, private val changed: () -> Unit) {
    private val prefs = ui.host.getSharedPreferences("widget-catalog", 0)
    private val favorites = prefs.getStringSet("favorites", emptySet()).orEmpty().toMutableSet()
    private val entries = ui.catalog + ui.assets.getJSONArray("guides").objects().associateBy { it.getString("key") }
    private val grid = GridView(ui.host)
    private val sample = HudView(ui.host, tile = true)
    private val cache = object : LruCache<String, Bitmap>(3 * 1024 * 1024) {
        override fun sizeOf(key: String, value: Bitmap) = value.byteCount
    }
    private lateinit var dialog: Dialog
    private var results = emptyList<String>()
    private var category: String? = null
    private var starred = false
    private var scheduled = false

    private fun displayOf(key: String): JSONObject = if (key in ui.catalog) ui.entry(key) else entries.getValue(key)
    private fun titleOf(key: String) = ui.tr(displayOf(key).getString("title"))

    private inner class Tile : LinearLayout(ui.host) {
        val image = ImageView(ui.host)
        val caption = ui.label("", 14, INK, true).apply {
            maxLines = 2
            ellipsize = TextUtils.TruncateAt.END
        }
        val star = ui.button("☆") {}.apply {
            minimumWidth = ui.dp(48)
            minWidth = ui.dp(48)
        }
        var key = ""
        init {
            orientation = VERTICAL
            background = ui.shape(PANEL)
            setPadding(ui.dp(8), ui.dp(6), ui.dp(8), ui.dp(6))
            addView(image, MATCH_PARENT, ui.dp(82))
            val footer = ui.row()
            with(ui) { footer.add(caption, 1f); footer.add(star) }
            addView(footer, MATCH_PARENT, ui.dp(52))
            setOnClickListener { details(key) }
            star.setOnClickListener {
                if (!favorites.add(key)) favorites.remove(key)
                prefs.edit().putStringSet("favorites", favorites.toSet()).apply()
                if (starred) {
                    results = results.filter { it in favorites }
                    adapter.notifyDataSetChanged()
                } else mark()
            }
        }

        fun mark() {
            val on = key in favorites
            star.text = if (on) "★" else "☆"
            star.setTextColor(if (on) LIME else MUTED)
            star.contentDescription = if (on) ui.tr("Убрать из избранного", "Remove favorite")
                else ui.tr("В избранное", "Add favorite")
        }
    }

    private fun thumbnail(key: String): Bitmap = cache.get(key) ?: run {
        sample.setProfile(previewProfile(ui.assets, draft.profile, entries.getValue(key)), true)
        Bitmap.createBitmap(sample.width, sample.height, Bitmap.Config.ARGB_8888).also {
            sample.draw(Canvas(it))
            cache.put(key, it)
        }
    }

    private val paintNext = object : Runnable {
        override fun run() {
            scheduled = false
            if (!grid.isAttachedToWindow || sample.width < 1) return
            for (i in 0 until grid.childCount) {
                val tile = grid.getChildAt(i) as Tile
                if (tile.image.drawable != null) continue
                tile.image.setImageBitmap(thumbnail(tile.key))
                schedule()
                break
            }
        }
    }

    private fun schedule() {
        if (scheduled) return
        scheduled = true
        grid.postOnAnimation(paintNext)
    }

    private val adapter: BaseAdapter = object : BaseAdapter() {
        override fun getCount() = results.size
        override fun getItem(position: Int) = results[position]
        override fun getItemId(position: Int) = position.toLong()
        override fun getView(position: Int, recycled: View?, parent: ViewGroup): View {
            val tile = recycled as? Tile ?: Tile()
            if (tile.key != getItem(position)) {
                tile.key = getItem(position)
                tile.caption.text = titleOf(tile.key)
                // setImageBitmap(null) leaves an empty BitmapDrawable on Android 8,
                // which makes the thumbnail queue treat the tile as already drawn.
                val bitmap = cache.get(tile.key)
                if (bitmap == null) tile.image.setImageDrawable(null) else tile.image.setImageBitmap(bitmap)
            }
            tile.mark()
            if (tile.image.drawable == null) schedule()
            return tile
        }
    }

    private fun details(key: String) = with(ui) {
        val card = column(16)
        card.addView(ImageView(host).apply { setImageBitmap(thumbnail(key)) }, MATCH_PARENT, dp(114))
        card.add(label(tr(displayOf(key).getString("description")), color = MUTED))
        val builder = AlertDialog.Builder(host).setTitle(titleOf(key)).setView(scroll(card))
            .setNegativeButton(tr("Закрыть", "Close"), null)
        if (key !in catalog) {
            card.add(label(tr("Только предпросмотр. Эти ориентиры настраивают поверх окна игры на ПК.",
                "Preview only. Calibrate these guides over the game window on the PC."), color = WARNING))
        } else builder.setPositiveButton(tr("Добавить", "Add")) { _, _ ->
            if (key != "assist" && draft.layout.optJSONArray("extras")?.length() == 64) {
                toast(tr("В мобильную раскладку можно добавить до 64 виджетов.", "Up to 64 widgets per layout."))
            } else {
                draft.addWidget(entries.getValue(key).getJSONObject("template"))
                dialog.dismiss()
                changed()
            }
        }
        builder.show()
    }

    fun show() = with(ui) {
        val content = column(10)
        val search = EditText(host).apply {
            setTextColor(INK)
            setHintTextColor(MUTED)
            hint = tr("Поиск виджетов", "Search widgets")
            setSingleLine(true)
        }
        val all = tr("Все", "All")
        val categories = entries.keys.map { displayOf(it).getString("category") }.distinct()
        val categoryButton = button(all + " ▾") {}
        val star = button("☆") {}
        fun filter() {
            val query = search.text.toString().trim()
            results = entries.keys.filter { key ->
                (!starred || key in favorites) &&
                    (category == null || displayOf(key).getString("category") == category) &&
                    (titleOf(key).contains(query, true) || key.contains(query, true))
            }
            adapter.notifyDataSetChanged()
            grid.setSelection(0)
        }
        categoryButton.setOnClickListener {
            choose(tr("Категория", "Category"), listOf(all) + categories.map { tr(it) },
                category?.let { selected -> categories.indexOf(selected) + 1 } ?: 0) {
                category = categories.getOrNull(it - 1)
                categoryButton.text = (category?.let { name -> tr(name) } ?: all) + " ▾"
                filter()
            }
        }
        star.contentDescription = tr("Избранное", "Favorites")
        star.setOnClickListener {
            starred = !starred
            star.text = if (starred) "★" else "☆"
            star.setTextColor(if (starred) LIME else INK)
            filter()
        }
        search.addTextChangedListener(object : TextWatcher {
            override fun afterTextChanged(value: Editable?) = filter()
            override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) {}
            override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) {}
        })
        val filters = row().apply {
            add(categoryButton, 1f)
            add(star)
            add(button("×") { dialog.dismiss() }.apply { contentDescription = tr("Закрыть", "Close") })
        }
        if (host.resources.configuration.screenWidthDp >= 560) {
            content.add(row().apply { add(search, 1f); add(filters, 1.2f) })
        } else { content.add(search); content.add(filters) }
        val empty = label(tr("Ничего не найдено", "No results"), color = MUTED).apply { gravity = Gravity.CENTER }
        val size = dp(180).coerceAtMost(400)
        val body = FrameLayout(host)
        sample.visibility = View.INVISIBLE
        sample.setTelemetry(assets.getJSONObject(if (ac) "acDemo" else "demo"))
        body.addView(sample, size, size / 2)
        body.addView(grid, MATCH_PARENT, MATCH_PARENT)
        body.addView(empty, MATCH_PARENT, MATCH_PARENT)
        grid.numColumns = GridView.AUTO_FIT
        val twoAcross = (host.resources.configuration.screenWidthDp - 28) / 2
        grid.columnWidth = dp(twoAcross.coerceIn(136, 172))
        grid.horizontalSpacing = dp(8)
        grid.verticalSpacing = dp(8)
        grid.emptyView = empty
        grid.adapter = adapter
        content.add(body, 1f)
        filter()
        dialog = editorDialog(content)
        dialog.setOnDismissListener { grid.removeCallbacks(paintNext); cache.evictAll() }
    }
}
