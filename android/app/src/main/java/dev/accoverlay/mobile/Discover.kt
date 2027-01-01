package dev.accoverlay.mobile

import android.app.AlertDialog
import android.content.Intent
import android.graphics.Color
import android.net.Uri
import android.view.View
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient

/** Single-purpose page. No JavaScript, local files, cookies from the app or JS interface. */
internal fun Ui.discover() {
    val language = if (english) "" else "ru/"
    val page = "https://mr-lexus.github.io/Ovelair/discover/mobile/${language}index.html"
    val exercise = "https://mr-lexus.github.io/SimGym/${language}#training"
    fun browser() {
        runCatching { host.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(exercise))) }
            .onFailure { toast(tr("Браузер недоступен", "Browser unavailable")) }
    }
    fun summary() = column(14).apply {
        background = shape(PANEL)
        add(label(tr("ТРЕНАЖЁР   /   WINDOWS", "TRAINING   /   WINDOWS"), 12, LIME, true))
        add(label("SimGym", 28, INK, true))
        add(label(tr("Отработайте торможение и плавное отпускание педали до заезда. Используйте педали или геймпад. Первое упражнение доступно в браузере.",
            "Practice braking and smooth pedal release before you drive. Use pedals or a controller. Try an exercise in your browser."), 15))
    }
    val web = try {
        if (WebView.getCurrentWebViewPackage() == null) null else WebView(host)
    } catch (_: RuntimeException) { null }
    if (web == null) {
        panel(tr("Другие приложения", "More apps"), column(12).apply {
            add(summary())
            add(button(tr("Открыть SimGym  ↗", "Open SimGym  ↗"), true) { browser() })
        })
        return
    }
    val offline = scroll(summary().apply {
        add(label(tr("Страница недоступна. Проверьте подключение.", "Page unavailable. Check your connection."), 13, MUTED))
    })
    offline.visibility = View.GONE
    fun failed() {
        web.visibility = View.GONE
        offline.visibility = View.VISIBLE
    }
    web.setBackgroundColor(Color.rgb(11,14,19))
    web.settings.apply {
        javaScriptEnabled = false
        allowFileAccess = false
        allowContentAccess = false
        domStorageEnabled = false
        blockNetworkImage = true
    }
    web.webViewClient = object : WebViewClient() {
        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
            val url = request.url.toString()
            if (request.hasGesture() && request.isForMainFrame && url == exercise) browser()
            return url != page
        }
        override fun onReceivedError(view: WebView, request: WebResourceRequest, error: WebResourceError) {
            if (request.isForMainFrame) failed()
        }
        override fun onReceivedHttpError(view: WebView, request: WebResourceRequest, response: WebResourceResponse) {
            if (request.isForMainFrame) failed()
        }
    }
    val box = column(10).apply {
        add(offline, 1f)
        add(web, 1f)
        add(row().apply {
            add(button(tr("Ещё раз", "Retry")) {
                offline.visibility = View.GONE
                web.visibility = View.VISIBLE
                web.loadUrl(page)
            }, 1f)
            add(button("SimGym ↗", true) { browser() }, 1f)
        })
    }
    val dialog = AlertDialog.Builder(host).setView(box).setPositiveButton(tr("Закрыть", "Close"), null).show()
    dialog.window?.setLayout(-1, -1)
    dialog.setOnDismissListener {
        web.stopLoading()
        box.removeView(web)
        web.destroy()
    }
    web.loadUrl(page)
}
