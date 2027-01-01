package dev.accoverlay.mobile

import android.app.Activity
import android.content.Intent
import android.content.pm.PackageInfo
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.Settings
import android.widget.LinearLayout
import androidx.activity.ComponentActivity
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.content.FileProvider
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.OutputStream
import java.net.URL
import java.security.MessageDigest
import javax.net.ssl.HttpsURLConnection

internal data class Release(val version: String, val code: Int, val url: String,
                            val hash: String, val size: Int, val notes: String) {
    companion object {
        const val PAGES = "https://mr-lexus.github.io/Ovelair/updates/"
        private const val DOWNLOADS = "https://github.com/mr-lexus/Ovelair/releases/download/"
        fun parse(json: JSONObject, channel: String, current: Int): Release? {
            require(channel == "stable" || channel == "beta")
            require(json.getString("channel") == channel && json.getString("platform") == "android")
            require(json.getString("package") == BuildConfig.APPLICATION_ID)
            val code = json.getInt("versionCode")
            if (code <= current) return null
            val version = json.getString("version")
            val tag = json.getString("tag")
            val pattern = Regex("""[0-9]+\.[0-9]+\.[0-9]+(?:-beta\.[0-9]+)?""")
            require(pattern.matches(version) && pattern.matches(tag))
            require(("-beta." in version) == (channel == "beta"))
            val url = json.getString("url")
            require(url == "${DOWNLOADS}v$tag/Ovelair-Mobile-$version.apk")
            val size = json.getInt("bytes")
            require(size in 1..64 * 1024 * 1024)
            val hash = json.getString("sha256")
            require(hash.matches(Regex("[a-f0-9]{64}")))
            return Release(version, code, url, hash, size, json.optString("notes").take(1500))
        }
    }
}

@Suppress("DEPRECATION")
internal class Updates(private val host: ComponentActivity, private val ui: Ui,
                       private val ready: () -> Boolean) {
    private val prefs = host.getSharedPreferences("updates", Activity.MODE_PRIVATE)
    private var channel = prefs.getString("channel", null)?.takeIf { it == "stable" || it == "beta" }
        ?: BuildConfig.CHANNEL
    private var release: Release? = null
    private var status = ""
    private var panel: LinearLayout? = null
    private var busy = false
    private var installing = false
    @Volatile private var generation = 0
    @Volatile private var connection: HttpsURLConnection? = null
    private val file get() = File(host.cacheDir, "updates/ovelair.apk")
    private val permission = host.registerForActivityResult(ActivityResultContracts.StartActivityForResult()) {
        if (host.packageManager.canRequestPackageInstalls()) download()
        else message(ui.tr("Разрешение не выдано. Повторите установку.", "Permission denied. Try again."))
    }
    private val installer = host.registerForActivityResult(ActivityResultContracts.StartActivityForResult()) {
        installing = false
        file.delete()
        message(if (it.resultCode == Activity.RESULT_OK) ui.tr("Готово", "Done")
            else ui.tr("Установка отменена или отклонена", "Installation cancelled or declined"))
    }

    private fun message(text: String) {
        status = text
        panel?.let(::display)
    }
    fun close() { panel = null }
    fun cancel() {
        generation++
        busy = false
        val request = connection
        if (request != null) Thread { request.disconnect() }.start()
        message(ui.tr("Загрузка отменена", "Download cancelled"))
    }
    fun display(box: LinearLayout) = with(ui) {
        panel = box
        box.removeAllViews()
        box.add(heading(tr("Обновления", "Updates") + "  ·  " + BuildConfig.VERSION_NAME))
        box.add(select(tr("Канал", "Channel"), listOf(tr("Стабильный","Stable"), "Beta"),
            if (channel == "stable") 0 else 1) {
            channel = if (it == 0) "stable" else "beta"
            prefs.edit().putString("channel", channel).apply()
            release = null
            check()
        }.apply { isEnabled = !busy && !installing })
        release?.let { offer ->
            box.add(label("v${offer.version}   ·   ${offer.size / 1024} KB\n${offer.notes}"))
            if (!busy && !installing) box.add(button(tr("Обновить", "Update"), true) {
                try {
                    if (host.packageManager.canRequestPackageInstalls()) download()
                    else permission.launch(Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                        Uri.parse("package:${host.packageName}")))
                } catch (_: Exception) { message(tr("Установщик недоступен", "Installer unavailable")) }
            })
        }
        if (status.isNotBlank()) box.add(label(status, 14, MUTED))
        if (busy) box.add(button(tr("Отмена","Cancel")) { cancel() })
        else if (!installing) box.add(button(tr("Проверить обновления", "Check for updates")) { check() })
    }

    // Open only the fixed Pages manifest or this repository's release asset.
    private fun read(url: String, max: Int, out: OutputStream, id: Int, progress: (Int) -> Unit = {}) {
        var next = URL(url)
        repeat(4) {
            kotlin.check(id == generation)
            val c = next.openConnection() as HttpsURLConnection
            connection = c
            try {
                c.connectTimeout = 8000
                c.readTimeout = 15000
                c.useCaches = false
                c.instanceFollowRedirects = false
                if (c.responseCode in listOf(301, 302, 303, 307, 308)) {
                    next = URL(next, c.getHeaderField("Location"))
                    require(url.startsWith("https://github.com/") && next.protocol == "https" &&
                        next.host in setOf("release-assets.githubusercontent.com", "objects.githubusercontent.com") &&
                        next.port in listOf(-1, 443) && next.userInfo == null)
                    return@repeat
                }
                require(c.responseCode == 200 && c.contentLengthLong <= max)
                c.inputStream.use { input ->
                    var count = 0
                    val buffer = ByteArray(32768)
                    while (true) {
                        kotlin.check(id == generation)
                        val length = input.read(buffer)
                        if (length < 0) break
                        count += length
                        require(count <= max)
                        out.write(buffer, 0, length)
                        progress(count)
                    }
                }
                return
            } finally {
                c.disconnect()
                if (connection === c) connection = null
            }
        }
        error("Too many redirects")
    }

    fun check(background: Boolean = false) {
        if (busy || installing) return
        val id = ++generation
        val selected = channel
        busy = true
        message(ui.tr("Проверка…", "Checking…"))
        Thread {
            val result = runCatching {
                val data = ByteArrayOutputStream()
                read("${Release.PAGES}android-$selected.json", 65536, data, id)
                Release.parse(JSONObject(data.toString("UTF-8")), selected, BuildConfig.VERSION_CODE)
            }
            host.runOnUiThread {
                if (generation != id || host.isDestroyed) return@runOnUiThread
                busy = false
                release = result.getOrNull()
                message(when {
                    result.isFailure -> ui.tr("Не удалось проверить канал. Повторите позже.", "Channel unavailable. Try again later.")
                    release == null -> ui.tr("Новых версий нет", "Up to date")
                    else -> ""
                })
                if (background && release != null && ready()) ui.toast(ui.tr("Доступно обновление в настройках", "Update available in Settings"))
            }
        }.start()
    }

    private fun verify(apk: File, offer: Release) {
        require(apk.length() == offer.size.toLong())
        val sha = MessageDigest.getInstance("SHA-256")
        apk.inputStream().use { input ->
            val bytes = ByteArray(65536)
            while (true) {
                val n = input.read(bytes)
                if (n < 0) break
                sha.update(bytes, 0, n)
            }
        }
        require(sha.digest().hex() == offer.hash)
        val pm = host.packageManager
        val flags = if (Build.VERSION.SDK_INT >= 28) PackageManager.GET_SIGNING_CERTIFICATES else PackageManager.GET_SIGNATURES
        val info = requireNotNull(pm.getPackageArchiveInfo(apk.path, flags))
        val current = pm.getPackageInfo(host.packageName, flags)
        fun signers(p: PackageInfo) = if (Build.VERSION.SDK_INT >= 28)
            p.signingInfo?.apkContentsSigners?.toSet() else p.signatures?.toSet()
        require(info.packageName == host.packageName && info.versionName == offer.version)
        val code = if (Build.VERSION.SDK_INT >= 28) info.longVersionCode else info.versionCode.toLong()
        require(code == offer.code.toLong() && code > BuildConfig.VERSION_CODE)
        if (signers(current).isNullOrEmpty() || signers(info) != signers(current)) throw SecurityException()
    }

    private fun download() {
        val offer = release ?: return
        if (busy || installing || !ready()) return message(ui.tr("Сначала завершите заезд или правку.", "Finish driving or editing first."))
        val id = ++generation
        busy = true
        message("0 %")
        Thread {
            val tmp = File(file.parentFile, "download-$id.part.apk")
            val result = runCatching {
                tmp.parentFile?.mkdirs()
                var reported = 0
                tmp.outputStream().use { out ->
                    read(offer.url, offer.size, out, id) { bytes ->
                        val percent = (bytes * 100L / offer.size).toInt()
                        if (percent >= reported + 5 || percent == 100) {
                            reported = percent
                            host.runOnUiThread { if (id == generation) message("$percent %") }
                        }
                    }
                }
                verify(tmp, offer)
            }
            host.runOnUiThread {
                if (id != generation || host.isDestroyed) { tmp.delete(); return@runOnUiThread }
                busy = false
                if (result.isFailure || !ready() || !tmp.renameTo(file)) {
                    tmp.delete()
                    message(if (result.exceptionOrNull() is SecurityException)
                        ui.tr("Подпись APK отличается. Установленная версия сохранена.", "APK signature differs. Installed version kept.")
                    else ui.tr("Установка остановлена. Проверьте сеть и повторите.", "Update stopped. Check the connection and retry."))
                    return@runOnUiThread
                }
                try {
                    val uri = FileProvider.getUriForFile(host, host.packageName + ".updates", file)
                    installing = true
                    installer.launch(Intent(Intent.ACTION_INSTALL_PACKAGE, uri)
                        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION).putExtra(Intent.EXTRA_RETURN_RESULT, true))
                    message(ui.tr("Подтвердите установку Android", "Confirm in the Android installer"))
                } catch (_: Exception) {
                    installing = false
                    message(ui.tr("Установщик недоступен", "Installer unavailable"))
                }
            }
        }.start()
    }
}
