package dev.accoverlay.mobile

import android.app.AlertDialog
import android.content.pm.ActivityInfo
import android.content.res.Configuration
import android.graphics.Color
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.GestureDetector
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.view.WindowManager
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import androidx.activity.ComponentActivity
import androidx.activity.OnBackPressedCallback
import androidx.activity.result.contract.ActivityResultContracts
import com.journeyapps.barcodescanner.ScanContract
import org.json.JSONObject
import org.json.JSONArray
import java.util.Locale
import kotlin.math.abs
import kotlin.math.roundToInt

class MainActivity : ComponentActivity() {
    private enum class Screen { HOME, HUD, DEMO, EDIT }

    private val prefs by lazy { getSharedPreferences("display", MODE_PRIVATE) }
    private val handler = Handler(Looper.getMainLooper())
    private lateinit var updates: Updates
    private lateinit var ui: Ui
    private lateinit var root: FrameLayout
    private lateinit var stage: FrameLayout
    private lateinit var hud: HudView
    private lateinit var controls: FrameLayout
    private lateinit var link: MobileLink
    private lateinit var connections: Connections
    private lateinit var sync: ProfileSync
    private var screen = Screen.HOME
    private var editor: Editor? = null
    private var preview: JSONObject? = null
    private var status = ""
    private var phase = "waiting"
    private var simulator = ""
    private val lastPacket get() = link.lastPacket
    private var latestTelemetry: JSONObject? = null
    private var previousSamples = 0L
    private var frequency = 0
    private var sampleStart = 0L
    private var page = 0
    private var offsets = JSONObject()
    private var demoOffsets = JSONObject()
    private var links = JSONObject()
    private var cutout = Viewport.noCutout
    private var keyboard = Viewport.noCutout
    private var edge = false
    private var protect = true
    private val gallery by lazy { DemoGallery(ui.assets) }
    private var galleryProfile: JSONObject? = null
    private var demoAc = false
    private var demoStart = 0L
    private var frameIndex = -1
    private var demoTime = 0L
    private var demoCaption: TextView? = null
    private var demoFrames: JSONObject? = null
    private var firstStart = true
    private var running = false
    private var pairing: AlertDialog? = null
    private var banner: TextView? = null
    private var diagnostics: TextView? = null
    private var homeStatus: TextView? = null
    private var autoOpen = false
    private var scanned: String? = null
    private val camera = registerForActivityResult(ScanContract()) { result ->
        val text = result.contents ?: return@registerForActivityResult
        val address = PairQr.parse(text)
        if (address == null) ui.toast(ui.tr("Неверный QR-код", "Invalid QR code"))
        else if (running) connections.start(address) else scanned = address
    }
    private val permission = registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        connections.permissionResult(granted)
    }

    private fun readAsset(name: String) = assets.open(name).bufferedReader().use { JSONObject(it.readText()) }
    private val online get() = sync.online && link.connected
    private val displayed get() = when {
        screen == Screen.DEMO -> galleryProfile ?: sync.current
        screen == Screen.HUD && online -> preview ?: sync.saved
        else -> sync.current
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        ui = Ui(this, readAsset("mobile.json"))
        updates = Updates(this, ui) {
            running && screen == Screen.HOME && !sync.sending && phase !in listOf("live", "paused", "stale")
        }
        val initial = ui.assets.getJSONObject("profile").copyJson()
        if (Locale.getDefault().language != "ru") {
            initial.put("locale", "en")
            val name = initial.layout().getString("name")
            initial.layout().put("name", ui.assets.getJSONObject("english").getString(name))
        }
        sync = ProfileSync(prefs.getString("saved", null)?.let(::JSONObject) ?: initial,
            prefs.getString("draft", null)?.let(::JSONObject))
        link = MobileLink(this, ::message, ::connectionStatus)
        connections = Connections(ui, prefs, link, ::connect, ::disconnect,
            { camera.launch(PairQr.options()) }, { permission.launch(it) })
        orientation()
        // Clear previous menu contents even on drivers that preserve the window surface.
        root = FrameLayout(this).apply { setBackgroundColor(Color.BLACK) }
        stage = FrameLayout(this)
        hud = HudView(this)
        controls = FrameLayout(this)
        root.addView(stage, MATCH_PARENT, MATCH_PARENT)
        stage.addView(hud, MATCH_PARENT, MATCH_PARENT)
        stage.addView(controls, MATCH_PARENT, MATCH_PARENT)
        root.addOnLayoutChangeListener { _, left, top, right, bottom, l, t, r, b ->
            if (right > left && bottom > top && (right - left != r - l || bottom - top != b - t))
                updateViewport()
        }
        setContentView(root)
        immersive()
        onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
            override fun handleOnBackPressed() = back()
        })
        show(Screen.HOME)
    }

    private fun orientation() {
        requestedOrientation = if (prefs.getBoolean("portrait", false)) ActivityInfo.SCREEN_ORIENTATION_SENSOR_PORTRAIT
            else ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
    }

    @Suppress("DEPRECATION")
    private fun immersive() {
        if (Build.VERSION.SDK_INT >= 28) {
            val mode = if (Build.VERSION.SDK_INT >= 30) WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
                else WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
            if (window.attributes.layoutInDisplayCutoutMode != mode)
                window.attributes = window.attributes.apply { layoutInDisplayCutoutMode = mode }
            root.setOnApplyWindowInsetsListener { _, insets ->
                cutout = insets.displayCutout?.run {
                    listOf(safeInsetLeft, safeInsetTop, safeInsetRight, safeInsetBottom)
                } ?: Viewport.noCutout
                if (Build.VERSION.SDK_INT >= 30) {
                    keyboard = insets.getInsets(WindowInsets.Type.ime()).run { listOf(left, top, right, bottom) }
                }
                updateViewport()
                insets
            }
        }
        if (Build.VERSION.SDK_INT >= 30) {
            window.setDecorFitsSystemWindows(false)
            window.insetsController?.apply {
                systemBarsBehavior = WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
                hide(WindowInsets.Type.systemBars())
            }
        } else {
            window.decorView.systemUiVisibility = View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY or
                View.SYSTEM_UI_FLAG_FULLSCREEN or View.SYSTEM_UI_FLAG_HIDE_NAVIGATION or
                View.SYSTEM_UI_FLAG_LAYOUT_STABLE or View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN or
                View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
        }
    }

    private fun viewport(): Viewport {
        val metrics = resources.displayMetrics
        return Viewport.of(root.width.takeIf { it > 0 } ?: metrics.widthPixels,
            root.height.takeIf { it > 0 } ?: metrics.heightPixels, cutout)
            .copy(fps = hud.limit(SystemClock.uptimeMillis()))
    }

    private fun applyInsets(layout: JSONObject) {
        edge = screen != Screen.HOME && layout.optBoolean("edgeToEdge", false)
        protect = layout.optBoolean("protectCutout", true)
        updateViewport()
    }

    private fun updateViewport() {
        fun pad(i: Int) = maxOf(if (edge) 0 else cutout[i], keyboard[i])
        root.setPadding(pad(0), pad(1), pad(2), pad(3))
        val size = viewport()
        hud.setViewport(if (edge) 960f else size.insetSpan, if (edge && protect) size.safe else Viewport.noCutout)
        if (online) link.viewport(size)
    }

    override fun onWindowFocusChanged(focus: Boolean) {
        super.onWindowFocusChanged(focus)
        if (focus && ::root.isInitialized) immersive()
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        if (::root.isInitialized && screen == Screen.HOME) show(Screen.HOME)
    }

    override fun onStart() {
        super.onStart()
        running = true
        hud.visibility = if (screen == Screen.HOME) View.GONE else View.VISIBLE
        // A QR result can arrive before onStart. Retain the full pinned URL for the first connection.
        val resume = scanned ?: connections.active
        scanned = null
        if (resume != null) connections.start(resume)
        else if (firstStart && prefs.getBoolean("autoConnect", true)) connections.last?.let(connections::start)
        if (firstStart) updates.check(background = true)
        firstStart = false
        tick.run()
        if (screen == Screen.DEMO) demo.run()
    }

    override fun onDestroy() {
        updates.close()
        updates.cancel()
        super.onDestroy()
    }

    override fun onStop() {
        running = false
        handler.removeCallbacksAndMessages(null)
        hud.removeCallbacks(demo)
        hud.visibility = View.GONE
        link.stopDiscovery()
        disconnect()
        super.onStop()
    }

    private fun connect(address: String) {
        disconnect()
        autoOpen = screen == Screen.HOME && prefs.getBoolean("autoHud", false)
        link.connect(address, viewport())
    }

    private fun disconnect() {
        val wasSaving = sync.sending
        link.disconnect()
        sync.disconnect()
        pairing?.dismiss()
        pairing = null
        latestTelemetry = null
        phase = "waiting"
        preview = null
        status = ""
        if (screen == Screen.HUD) refreshHud()
        if (screen == Screen.HOME && wasSaving) show(Screen.HOME)
        updateStatus()
    }

    private fun connectionStatus(value: String) {
        if (!running) return
        status = value
        if (!link.connected) {
            val wasSaving = sync.sending
            sync.disconnect()
            pairing?.dismiss()
            pairing = null
            preview = null
            phase = "waiting"
            latestTelemetry = null
            if (screen == Screen.HUD) refreshHud()
            if (screen == Screen.HOME && wasSaving) show(Screen.HOME)
        }
        updateStatus()
    }

    private fun persist() {
        prefs.edit().putString("saved", sync.saved.toString())
            .putString("draft", sync.pending?.toString()).apply()
    }

    private fun message(data: JSONObject) {
        if (!running) return
        when (val type = data.optString("type")) {
            "telemetry" -> {
                if (data === latestTelemetry) {
                    if (screen == Screen.HUD && phase == "live") hud.scheduleFrame()
                    return
                }
                val previous = phase
                phase = data.optString("phase", "waiting")
                simulator = data.optString("simulator", "")
                latestTelemetry = data
                if (screen == Screen.HUD) {
                    if (phase == "demo") {
                        refreshHud()
                    } else {
                        if (previous == "demo") {
                            hud.removeCallbacks(demo)
                            demoFrames = null
                        }
                        hud.setTelemetry(data, link)
                    }
                }
            }
            "pending" -> {
                pairing?.dismiss()
                pairing = AlertDialog.Builder(this)
                    .setTitle(data.getString("code"))
                    .setMessage(ui.tr("Сравните коды на телефоне и ПК. Если они совпадают, разрешите подключение в Ovelair на ПК.",
                        "Compare the codes on your phone and PC. If they match, approve the connection in Ovelair on the PC."))
                    .setNegativeButton(ui.tr("Отмена", "Cancel")) { _, _ -> connections.stop() }
                    .setOnCancelListener { connections.stop() }
                    .show()
            }
            "welcome", "profile" -> {
                pairing?.dismiss()
                pairing = null
                val welcome = type == "welcome"
                val waiting = sync.sending
                sync.receive(data.getJSONObject("profile"), data.getLong("revision"), welcome)
                links = data.optJSONObject("links") ?: JSONObject()
                status = ""
                preview = null
                if (welcome || waiting) {
                    page = 0
                    offsets = JSONObject()
                }
                persist()
                if (welcome) {
                    connections.accepted()
                    link.viewport(viewport())
                }
                when (screen) {
                    Screen.HOME -> show(if (welcome && autoOpen && sync.pending == null) Screen.HUD else Screen.HOME)
                    Screen.HUD -> refreshHud()
                    Screen.DEMO -> if (sync.pending == null) refreshHud()
                    Screen.EDIT -> Unit // Never replace an open editor's copy.
                }
                if (waiting && sync.pending != null) ui.toast(ui.tr(
                    "На ПК другая версия. Черновик остался на телефоне.", "PC version changed. Your draft is still on the phone."))
            }
            "preview" -> {
                preview = data.optJSONObject("profile")
                if (screen == Screen.HUD) refreshHud()
            }
            "page" -> {
                page = data.optInt("offset")
                offsets = data.optJSONObject("offsets") ?: JSONObject()
                if (screen == Screen.HUD) refreshHud()
            }
            "error" -> {
                sync.failed()
                status = data.optString("message")
                ui.toast(status)
                if (screen == Screen.HOME) show(Screen.HOME)
            }
        }
    }

    private fun refreshHud() {
        val live = screen == Screen.HUD
        applyInsets(displayed.layout())
        hud.setProfile(displayed, false, if (live) page else 0, if (live) offsets else demoOffsets)
        if (live && online && phase == "demo") {
            // The desktop demo sends indicator pulses only. All other instruments
            // use the same local fixtures as the desktop catalog.
            demoAc = simulator == "assettoCorsa"
            loadDemo()
            hud.removeCallbacks(demo)
            demo.run()
        } else if (live) {
            hud.setTelemetry(latestTelemetry ?: JSONObject().put("phase", "waiting"), link)
        }
    }

    private fun sendDraft(revision: Long) {
        if (!online) return
        val request = sync.request(revision)
        if (request != null) link.send(request)
        else if (sync.pending != null) ui.toast(ui.tr("Профиль изменился на ПК. Проверьте черновик.",
            "Profile changed on the PC. Review your draft."))
    }

    private fun edit() {
        val revision = sync.revision
        val base = sync.saved
        val canSend = online && sync.pending == null
        val draft = LayoutDraft(sync.current)
        ui.ac = simulator == "assettoCorsa"
        editor = Editor(ui, hud, draft, ::applyInsets, ::back) {
            val invalid = draft.invalidThresholds(ui.catalog)
            when {
                invalid != null -> ui.toast(invalid + " · " + ui.tr(
                    "Нижний порог должен быть меньше верхнего.", "The low threshold must be below the high threshold."))
                draft.profile.toString().toByteArray().size > 512 * 1024 ->
                    ui.toast(ui.tr("Профиль превышает 512 КиБ.", "Profile exceeds 512 KiB."))
                else -> {
                    sync.edit(draft.profile)
                    persist()
                    if (canSend && online && sync.saved === base) sendDraft(revision)
                    show(Screen.HOME)
                }
            }
        }
        show(Screen.EDIT)
    }

    private fun resolveDraft() = with(ui) {
        val revision = sync.revision
        val base = sync.saved
        val previous = sync.pending ?: return@with
        val action = tr("Заменить на ПК", "Replace on PC")
        val copy = tr("Сохранить активную раскладку как копию", "Save active layout as a copy")
        val drop = tr("Удалить черновик", "Discard draft")
        val labels = mutableListOf(tr("Редактировать черновик", "Edit draft"))
        if (online) labels.addAll(listOf(copy, action))
        labels.add(drop)
        choose(tr("Локальный черновик", "Local draft"), labels) {
            if (sync.pending === previous) when (labels[it]) {
                copy -> {
                    val name = previous.layout().getString("name").take(56) + tr(" · копия", " · copy")
                    confirm(copy, name + "\n\n" + tr(
                        "Все раскладки ПК сохранятся. Из черновика добавится только активная раскладка.",
                        "Keep every PC layout. Only the active layout from this draft will be added."
                    ), tr("Сохранить", "Save")) {
                        when {
                            !online || sync.saved !== base || sync.pending !== previous || sync.revision != revision ->
                                toast(tr("Профиль изменился на ПК. Проверьте черновик.", "Profile changed on the PC. Review your draft."))
                            base.getJSONObject("layouts").length() >= 32 ->
                                toast(tr("Можно сохранить до 32 мобильных раскладок.", "Up to 32 mobile layouts."))
                            else -> sync.request(revision, name)?.let(link::send)
                                ?: toast(tr("Профиль превышает 512 КиБ.", "Profile exceeds 512 KiB."))
                        }
                        show(Screen.HOME)
                    }
                }
                action -> confirm(action, tr("Все мобильные раскладки на ПК заменятся версиями с телефона.",
                    "All mobile layouts on the PC will be replaced with this phone’s versions."), action) {
                    if (sync.pending === previous && sync.saved === base) sendDraft(revision)
                    else toast(tr("Профиль изменился на ПК. Проверьте черновик.", "Profile changed on the PC. Review your draft."))
                    show(Screen.HOME)
                }
                drop -> confirm(drop, tr("Останется последняя версия с ПК.", "Keep the last profile from the PC."), drop) {
                    if (sync.pending === previous) sync.discard()
                    persist()
                    show(Screen.HOME)
                }
                else -> edit()
            }
        }
    }

    private fun show(next: Screen) {
        screen = next
        if (next != Screen.EDIT) editor = null
        if (next != Screen.DEMO) {
            demoFrames = null
            galleryProfile = null
            demoCaption = null
        }
        frameIndex = -1
        ui.english = sync.current.optString("locale") == "en"
        link.language = if (ui.english) "en" else "ru"
        hud.removeCallbacks(demo)
        controls.removeAllViews()
        controls.setOnTouchListener(null)
        homeStatus = null
        banner = null
        val display = next == Screen.HUD || next == Screen.DEMO
        if (display) hud.startMeasurement()
        hud.visibility = if (next == Screen.HOME) View.GONE else View.VISIBLE
        hud.fpsLimit = prefs.getInt("fps", 0)
        stage.keepScreenOn = display
        window.attributes = window.attributes.apply {
            val modes = root.display?.supportedModes.orEmpty().filter {
                it.physicalWidth == root.display?.mode?.physicalWidth && it.physicalHeight == root.display?.mode?.physicalHeight
            }
            val wanted = hud.fpsLimit
            preferredRefreshRate = if (!display) 0f else
                modes.filter { wanted > 0 && it.refreshRate + .5f >= wanted }.minOfOrNull { it.refreshRate }
                    ?: modes.maxOfOrNull { it.refreshRate } ?: 0f
            val brightness = prefs.getInt("brightness", 0)
            screenBrightness = if (display && brightness > 0) brightness / 100f else -1f
        }
        when (next) {
            Screen.HOME -> {
                applyInsets(sync.current.layout())
                home()
            }
            Screen.EDIT -> {
                editor!!.attach(controls)
                if (!prefs.getBoolean("editorHint", false)) {
                    ui.toast(ui.tr("Перетаскивайте виджеты. Меняйте размер двумя пальцами.",
                        "Drag widgets to move. Pinch to resize."))
                    prefs.edit().putBoolean("editorHint", true).apply()
                }
            }
            Screen.HUD, Screen.DEMO -> {
                refreshHud()
                drive()
                if (next == Screen.DEMO) demo.run()
            }
        }
        updateStatus()
    }

    private fun home() = with(ui) {
        val wide = resources.configuration.orientation == Configuration.ORIENTATION_LANDSCAPE
        val layout = sync.current.layout()
        val left = column(20).apply {
            gravity = Gravity.CENTER_VERTICAL
            add(label("OVELAIR   /   MOBILE", 15, LIME, true).apply { letterSpacing = .12f })
            add(label(layout.getString("name"), 31, INK, true).apply { maxLines = 2 })
            val count = (layout.optJSONArray("extras")?.length() ?: 0) +
                if (layout.optBoolean("assistEnabled", true)) layout.getJSONArray("widgets").length() else 0
            val theme = if (layout.optString("theme") == "gt90") "GT 90" else tr("Классика", "Classic")
            add(label("$theme   ·   $count " + tr("видж.", "widgets"), 15, MUTED))
            if (online && sync.pending == null) {
                val id = sync.saved.getString("activeLayoutId")
                links.optJSONObject(id)?.let { template ->
                    val name = template.optString("name")
                    val paths = template.optJSONArray("overrides") ?: JSONArray()
                    val title = tr("Шаблон", "Template") + " · " + name
                    if (paths.length() == 0) add(label(title, 14, LIME))
                    else add(button(title + " · " + paths.length()) { resetOverrides(id, paths) })
                }
            }
            homeStatus = label("", 15, MUTED).also { add(it) }
            add(button(tr("Подключение", "Connection")) { connections.show() })
        }
        val right = column(16).apply {
            setBackgroundColor(PANEL)
            gravity = Gravity.CENTER_VERTICAL
            if (sync.pending != null) {
                val text = if (sync.sending) tr("Сохранение…", "Saving…")
                    else tr("Черновик на телефоне", "Draft on this phone")
                add(button(text) { resolveDraft() }.apply {
                    isEnabled = !sync.sending
                    setTextColor(WARNING)
                })
            }
            add(button(tr("Запустить HUD", "Start HUD"), true) {
                if (online || connections.active != null) show(Screen.HUD) else connections.show()
            })
            add(button(tr("Настроить HUD", "Edit HUD")) { edit() }.apply { isEnabled = !sync.sending })
            add(row().apply {
                add(button(tr("Демо", "Demo") + " AC") { startDemo(true) }, 1f)
                add(button(tr("Демо", "Demo") + " ACC") { startDemo(false) }, 1f)
            })
            add(button(tr("Настройки", "Settings")) { settings() })
            add(button(tr("Диагностика", "Diagnostics")) { stats() })
        }
        val body = if (wide) row() else column()
        body.setBackgroundColor(BG)
        if (wide) {
            body.addView(scroll(left), LinearLayout.LayoutParams(0, MATCH_PARENT, 1f))
            body.addView(scroll(right), LinearLayout.LayoutParams(0, MATCH_PARENT, 1f))
            controls.addView(body, MATCH_PARENT, MATCH_PARENT)
        } else {
            body.add(left)
            body.add(right)
            controls.addView(scroll(body), MATCH_PARENT, MATCH_PARENT)
        }
    }

    private fun resetOverrides(id: String, paths: JSONArray) = with(ui) {
        val revision = sync.revision
        val base = sync.saved
        val widgets = base.layout().optJSONArray("extras")?.objects().orEmpty().associateBy { it.optString("id") }
        val entries = (0 until paths.length()).map { paths.getJSONArray(it) }
        val labels = entries.map { path ->
            (0 until path.length()).map { path.getString(it) }.filter { it !in setOf("extras", "options") }
                .joinToString(" · ") { part ->
                    val key = widgets[part]?.optString("key")
                    when {
                        key != null && catalog.containsKey(key) -> title(key)
                        part.isEmpty() -> tr("Порядок", "Order")
                        part == "at" -> tr("Положение", "Position")
                        part == "frame" -> tr("Размер", "Size")
                        part == "width" -> tr("Ширина", "Width")
                        part == "height" -> tr("Высота", "Height")
                        part == "scale" -> tr("Масштаб", "Scale")
                        part == "opacity" -> tr("Непрозрачность", "Opacity")
                        else -> part
                    }
                }
        } + tr("Все местные изменения", "All local changes")
        val reset = tr("Вернуть как в шаблоне", "Restore from template")
        choose(reset, labels) { index ->
            confirm(reset, labels[index], tr("Сбросить", "Reset")) {
                if (!online || sync.saved !== base || sync.pending != null || sync.revision != revision) {
                    toast(tr("Профиль изменился. Откройте настройки заново.", "Profile changed. Reopen settings."))
                } else {
                    link.send(JSONObject().put("type", "reset").put("layoutId", id)
                        .put("revision", revision).put("path", entries.getOrNull(index)))
                }
            }
        }
    }

    private fun settings() = with(ui) {
        val content = column(16)
        val dialog = panel(tr("Настройки", "Settings"), content)
        fun check(key: String, label: String, default: Boolean) {
            content.add(toggle(label, prefs.getBoolean(key, default)) {
                prefs.edit().putBoolean(key, it).apply()
                if (key == "portrait") orientation()
            })
        }
        content.add(select(tr("Язык", "Language"), listOf("Русский", "English"), if (english) 1 else 0) { choice ->
            val language = if (choice == 0) "ru" else "en"
            if (!sync.sending && sync.current.optString("locale") != language) {
                val canSend = online && sync.pending == null
                sync.edit(sync.current.copyJson().put("locale", language))
                persist()
                if (canSend) sendDraft(sync.revision)
                dialog.dismiss()
                show(Screen.HOME)
            }
        }.apply { isEnabled = !sync.sending })
        content.add(heading(tr("Экран", "Display")))
        val fps = listOf(0, 30, 60, 75, 120)
        val auto = tr("Авто", "Auto")
        fun caption() = "FPS   ·   " + (hud.fpsLimit.takeIf { it > 0 }?.toString() ?: auto) + "  ▾"
        lateinit var rate: android.widget.Button
        fun saveRate(value: Int) {
            prefs.edit().putInt("fps", value).apply()
            hud.fpsLimit = value
            rate.text = caption()
            updateViewport()
        }
        rate = button(caption()) {
            choose("FPS", listOf(auto, "30", "60", "75", "120", tr("Своё значение…", "Custom…")),
                fps.indexOf(hud.fpsLimit).let { if (it < 0) fps.size else it }) { index ->
                if (index < fps.size) saveRate(fps[index])
                else prompt("FPS  ·  1–480", (hud.fpsLimit.takeIf { it > 0 } ?: 90).toString(), 6,
                    android.text.InputType.TYPE_CLASS_NUMBER) { value ->
                    customRate(value)?.let { saveRate(it); true } ?: false
                }
            }
        }
        content.add(rate)
        content.add(label(tr("Частоту ограничивают экран, игра и соединение. Bluetooth передаёт до 25 Гц.",
            "The screen, game and link determine actual FPS. Bluetooth sends up to 25 Hz."), 13, MUTED))
        content.add(slider(tr("Яркость HUD, % · 0 по системе", "HUD brightness, % · 0 for system"),
            prefs.getInt("brightness", 0).toDouble(), 0.0, 100.0, 1.0) {
            prefs.edit().putInt("brightness", it.toInt()).apply()
        })
        check("portrait", tr("Портретная ориентация", "Portrait orientation"), false)
        check("locked", tr("Блокировать свайпы в заезде", "Lock swipes while driving"), false)
        check("metrics", tr("Показывать FPS и задержку", "Show FPS and latency"), false)
        val releases = column()
        updates.display(releases)
        content.add(releases)
        content.add(button(tr("Другие приложения · SimGym", "More apps · SimGym")) { discover() })
        dialog.setOnDismissListener { updates.close() }
        content.add(heading(tr("Запуск", "Startup")))
        check("autoConnect", tr("Подключаться к последнему ПК", "Reconnect to last PC"), true)
        check("autoHud", tr("Открывать HUD при подключении", "Open HUD on connection"), false)
        content.add(label(tr("Листайте страницы свайпом. Удерживайте экран, чтобы вернуться в меню.",
            "Swipe to change pages. Hold the screen to return to the menu."), color = MUTED))
    }

    private fun stats() = with(ui) {
        val text = label("")
        diagnostics = text
        panel(tr("Диагностика", "Diagnostics"), column(16).apply { add(text) })
            .setOnDismissListener { diagnostics = null }
        updateStatus()
    }

    private fun startDemo(ac: Boolean) {
        demoAc = ac
        demoOffsets = JSONObject()
        galleryProfile = gallery.preview(sync.current)
        demoStart = SystemClock.uptimeMillis()
        show(Screen.DEMO)
        loadDemo()
    }

    private fun demoPage(step: Int) {
        gallery.move(step)
        galleryProfile = gallery.preview(sync.current)
        refreshHud()
        updateStatus()
    }

    private fun cyclePage() {
        val count = ui.assets.getJSONArray("pages").length()
        val key = gallery.key
        demoOffsets.put(key, (demoOffsets.optInt(key) + 1) % count)
        refreshHud()
    }

    private var loadingDemo = false
    private val playingDemo get() = screen == Screen.DEMO || (screen == Screen.HUD && online && phase == "demo")

    private fun loadDemo() {
        if (demoFrames != null || loadingDemo) return
        loadingDemo = true
        Thread {
            val frames = readAsset("demo.json")
            runOnUiThread {
                loadingDemo = false
                if (!isDestroyed && playingDemo) demoFrames = frames
            }
        }.start()
    }

    private val continuous = listOf("speedKmh", "rpm", "steering", "brake", "clutch", "throttle", "fuelLiters", "deltaMs")
    private val demo = object : Runnable {
        override fun run() {
            if (!running || !playingDemo) return
            val now = SystemClock.uptimeMillis()
            val interval = 1_000_000_000L / hud.limit(now)
            val stamp = System.nanoTime()
            if (stamp + 500_000 >= demoTime) {
                demoTime = if (stamp - demoTime > interval) stamp + interval else demoTime + interval
                val elapsed = now - if (screen == Screen.DEMO) demoStart else 0L
                val data = demoFrames?.getJSONArray(if (demoAc) "ac" else "acc")
                val base = ui.assets.getJSONObject(if (demoAc) "acDemo" else "demo")
                val index = if (data == null) -2 else ((elapsed / 100) % data.length()).toInt()
                if (frameIndex != index) {
                    frameIndex = index
                    if (data == null) hud.setTelemetry(base) else {
                        val packet = data.getJSONObject(index)
                        val sample = packet.getJSONObject("sample")
                        val history = base.getJSONObject("sample").getJSONObject("race").getJSONObject("analysis")
                        val analysis = demoFrames!!.getJSONArray("analysis").getJSONObject(index)
                        if (!analysis.has("demo")) {
                            // Reference shared lap history while preserving this tick's changing values.
                            for (key in history.keys()) if (!analysis.has(key)) analysis.put(key, history.get(key))
                        }
                        sample.getJSONObject("race").put("analysis", analysis)
                        val next = data.getJSONObject((index + 1) % data.length()).getJSONObject("sample")
                        val blend = JSONObject()
                        for (key in continuous) {
                            if (key == "rpm" && sample.optInt("gear") != next.optInt("gear")) continue
                            if (!next.isNull(key)) blend.put(key, next.get(key))
                        }
                        packet.put("blend", blend)
                        hud.setTelemetry(packet)
                    }
                }
                if (data != null) hud.interpolate((elapsed % 100) / 100f)
            }
            hud.removeCallbacks(this)
            hud.postOnAnimation(this)
        }
    }

    private fun drive() = with(ui) {
        val locked = prefs.getBoolean("locked", false) && screen == Screen.HUD
        val detector = GestureDetector(host, object : GestureDetector.SimpleOnGestureListener() {
            override fun onDown(event: MotionEvent) = true
            override fun onLongPress(event: MotionEvent) { show(Screen.HOME) }
            override fun onFling(first: MotionEvent?, last: MotionEvent, vx: Float, vy: Float): Boolean {
                if (locked || first == null || abs(vx) <= abs(vy) || abs(last.x - first.x) < dp(40)) return false
                val step = if (last.x > first.x) -1 else 1
                if (screen == Screen.DEMO) {
                    demoPage(step)
                    return true
                }
                val target = pageTarget(displayed.layout(), catalog, hud.regions(),
                    first.x * hud.sceneWidth / hud.width.coerceAtLeast(1),
                    first.y * hud.sceneHeight / hud.height.coerceAtLeast(1)) ?: return false
                if (online) link.send(JSONObject().put("type", "page").put("step", step).put("widgetId", target))
                return true
            }
        })
        controls.setOnTouchListener { _, event -> detector.onTouchEvent(event) }
        banner = label("", 13, WARNING, true).apply {
            setPadding(dp(9), dp(3), dp(9), dp(3))
            setBackgroundColor(0xc00b0e13.toInt())
            controls.addView(this, FrameLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT, Gravity.TOP or Gravity.END))
        }
        if (screen == Screen.DEMO) {
            val bar = row().apply {
                setPadding(dp(10), 0, dp(10), dp(6))
                add(button("‹") { demoPage(-1) })
                demoCaption = label("", 13, LIME, true).apply {
                    gravity = Gravity.CENTER
                    maxLines = 2
                    setOnClickListener {
                        if (gallery.current.has("cockpit")) cyclePage()
                        else choose(tr("Виджеты", "Widgets"), gallery.items.map { title(it.getString("key")) }, gallery.index) {
                            demoPage(it - gallery.index)
                        }
                    }
                }
                add(demoCaption!!, 1f)
                add(button("›") { demoPage(1) })
            }
            controls.addView(bar, FrameLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT, Gravity.BOTTOM))
            controls.addView(button(if (demoAc) "AC" else "ACC") {
                demoAc = !demoAc
                frameIndex = -1
                show(Screen.DEMO)
            }, FrameLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT, Gravity.TOP or Gravity.START))
        }
        if (!prefs.getBoolean("hintSeen", false)) {
            toast(tr("Удерживайте экран для выхода", "Hold the screen to exit"))
            prefs.edit().putBoolean("hintSeen", true).apply()
        }
    }

    private val tick = object : Runnable {
        override fun run() {
            if (!running) return
            val now = SystemClock.elapsedRealtime()
            if (now - sampleStart >= 1000) {
                val samples = link.samples
                frequency = ((samples - previousSamples).coerceAtLeast(0) * 1000.0 / (now - sampleStart)).roundToInt()
                if (online && screen == Screen.HUD) updateViewport()
                previousSamples = samples
                sampleStart = now
            }
            updateStatus()
            handler.postDelayed(this, 500)
        }
    }

    private fun updateStatus() = with(ui) {
        val game = if (simulator == "assettoCorsa") "AC" else if (simulator == "competizione") "ACC" else ""
        val state = when {
            !online -> status.ifEmpty { tr("Нет подключения", "Disconnected") }
            lastPacket != 0L && SystemClock.elapsedRealtime() - lastPacket > 350 -> tr("Нет свежих данных", "Data stale")
            else -> when (phase) {
                "live" -> tr("На трассе", "On track")
                "demo" -> tr("Деморежим", "Demo mode")
                "paused" -> tr("Пауза", "Paused")
                "replay" -> tr("Повтор", "Replay")
                "unsupported" -> tr("Несовместимая версия", "Unsupported version")
                "stale" -> tr("Нет свежих данных", "Data stale")
                else -> tr("Ожидание игры", "Waiting for game")
            }
        }
        homeStatus?.apply {
            text = if (online) "${connections.active}   ·   $game $state" else state
            setTextColor(if (online) LIME else MUTED)
        }
        val delay = if (online && link.latencyMs >= 0) "${link.latencyMs} ms" else "—"
        val fps = if (hud.fps > 0) hud.fps.toString() else "—"
        val rate = "$fps FPS   ·   $frequency Hz   ·   RTT $delay"
        diagnostics?.apply {
            val cost = if (hud.drawP95Micros > 0) tr("Подготовка кадра (CPU, p95)", "Frame recording (CPU, p95)") +
                "   " + String.format(Locale.ROOT, "%.2f ms", hud.drawP95Micros / 1000.0) else null
            text = listOfNotNull(connections.active, "$game $state", rate, cost,
                "${stage.width} × ${stage.height}", tr("Версия профиля", "Profile revision") +
                    "   " + if (sync.online) sync.revision.toString() else "—").joinToString("\n\n")
        }
        demoCaption?.let {
            val item = gallery.current
            val title = tr((if (demoAc) item.optJSONObject("ac") ?: item else item).getString("title"))
            val hint = if (item.has("cockpit")) tr(" · Страница ↻", " · Page ↻") else "  ▾"
            it.text = "${gallery.index + 1}/${gallery.items.size}   $title$hint"
        }
        banner?.apply {
            val note = when {
                screen == Screen.DEMO -> tr("Демо", "Demo") + if (demoAc) "  AC" else "  ACC"
                preview != null -> tr("Предпросмотр", "Preview")
                online && phase == "live" && SystemClock.elapsedRealtime() - lastPacket <= 350 -> ""
                else -> state
            }
            text = if (prefs.getBoolean("metrics", false)) "$note   $rate" else note
            visibility = if (text.isEmpty()) View.GONE else View.VISIBLE
        }
    }

    private fun back() {
        when (screen) {
            Screen.EDIT -> ui.confirm(ui.tr("Закрыть редактор?", "Close editor?"),
                ui.tr("Несохранённые изменения пропадут.", "Unsaved changes will be lost."),
                ui.tr("Закрыть", "Close")) { show(Screen.HOME) }
            Screen.HOME -> finish()
            else -> show(Screen.HOME)
        }
    }
}
