package dev.accoverlay.mobile

import android.Manifest
import android.annotation.SuppressLint
import android.app.AlertDialog
import android.bluetooth.BluetoothManager
import android.content.ActivityNotFoundException
import android.content.Intent
import android.content.SharedPreferences
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.Settings
import android.widget.LinearLayout
import org.json.JSONArray

internal class Connections(
    private val ui: Ui,
    private val prefs: SharedPreferences,
    private val link: MobileLink,
    private val connect: (String) -> Unit,
    private val disconnect: () -> Unit,
    private val scanQr: () -> Unit,
    private val requestPermission: (String) -> Unit
) {
    private var grantAction: (() -> Unit)? = null
    private var discovery: LinearLayout? = null
    private var panel: AlertDialog? = null
    private val found = linkedSetOf<String>()
    private val history: List<String> get() {
        val array = JSONArray(prefs.getString("history", "[]"))
        return List(array.length()) { array.getString(it) }
    }
    var active: String? = null
        private set
    val last get() = prefs.getString("lastAddress", null)

    fun accepted() {
        val address = active ?: return
        val endpoints = (listOf(address) + history).distinct().take(12)
        prefs.edit().putString("lastAddress", address)
            .putString("history", JSONArray(endpoints).toString()).apply()
    }

    private fun permission(name: String?, action: () -> Unit) {
        if (name == null || ui.host.checkSelfPermission(name) == PackageManager.PERMISSION_GRANTED) action()
        else {
            grantAction = action
            requestPermission(name)
        }
    }

    fun permissionResult(granted: Boolean) {
        val action = grantAction
        grantAction = null
        if (granted) action?.invoke()
        else ui.toast(ui.tr("Разрешение не предоставлено", "Permission denied"))
    }

    private fun bluetooth(run: () -> Unit) =
        permission(if (Build.VERSION.SDK_INT >= 31) Manifest.permission.BLUETOOTH_CONNECT else null, run)

    private fun network(run: () -> Unit) =
        permission(if (Build.VERSION.SDK_INT >= 37 && ui.host.applicationInfo.targetSdkVersion >= 37)
            "android.permission.ACCESS_LOCAL_NETWORK" else null, run)

    fun start(raw: String) {
        val input = raw.trim()
        val address = if (input.startsWith("ovelair://")) {
            val uri = Uri.parse(input)
            val host = uri.getQueryParameter("host")
            val port = uri.getQueryParameter("port")?.toIntOrNull()
            if (host.isNullOrBlank() || port == null || port !in 1..65535) {
                ui.toast(ui.tr("Неверный QR-код", "Invalid QR code"))
                return
            }
            "$host:$port"
        } else input
        fun open() {
            panel?.dismiss()
            active = address
            connect(input)
        }
        if (address.startsWith("bt:")) bluetooth(::open) else network(::open)
    }

    fun stop() {
        active = null
        disconnect()
    }

    @SuppressLint("MissingPermission")
    private fun paired() = with(ui) {
        bluetooth {
            val adapter = host.getSystemService(BluetoothManager::class.java)?.adapter
            if (adapter == null) {
                toast(tr("Bluetooth недоступен", "Bluetooth is unavailable"))
                return@bluetooth
            }
            val devices = adapter.bondedDevices.orEmpty().sortedBy { it.name }
            val settings = tr("Открыть настройки Bluetooth", "Open Bluetooth settings")
            val labels = devices.map { (it.name ?: "Bluetooth") + "   ·   " + it.address } + settings
            choose(tr("Сопряжённые устройства", "Paired devices"), labels) {
                if (it == devices.size) {
                    try {
                        host.startActivity(Intent(Settings.ACTION_BLUETOOTH_SETTINGS))
                    } catch (_: ActivityNotFoundException) {
                        toast(tr("Откройте настройки Bluetooth", "Open Bluetooth settings"))
                    }
                } else start("bt:" + devices[it].address)
            }
        }
    }

    fun show(): Unit = with(ui) {
        val actions = column(16)
        panel?.dismiss()
        val dialog = panel(tr("Подключение", "Connection"), actions, tr("Закрыть", "Close"))
        panel = dialog
        dialog.setOnDismissListener {
            if (panel === dialog) {
                panel = null
                discovery = null
                link.stopDiscovery()
            }
        }
        if (active != null) actions.add(button(tr("Отключить", "Disconnect") + "  ·  $active") {
            stop()
            dialog.dismiss()
        })
        actions.add(label(tr("На компьютере откройте Ovelair и включите мобильную панель.",
            "Enable the mobile display in Ovelair on the PC."), color = MUTED))
        if (host.packageManager.hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY)) {
            actions.add(button(tr("Сканировать QR-код", "Scan QR code"), true) {
                dialog.dismiss()
                scanQr()
            })
        }
        actions.add(button(tr("Ввести IP и порт", "Enter IP and port")) {
            prompt(tr("IP или IP:порт", "IP or IP:port"), last?.takeUnless { it.startsWith("bt:") } ?: "", 255) {
                val port = it.substringAfter(':', "39831").toIntOrNull()
                if (port == null || port !in 1..65535 || !Regex("[A-Za-z0-9._-]+(:[0-9]+)?").matches(it)) false
                else {
                    start(if (':' in it) it else "$it:39831")
                    true
                }
            }
        })
        actions.add(heading("Wi-Fi  /  USB"))
        actions.add(label(tr("Подключитесь к одной сети. Для кабеля включите USB-модем на телефоне. Выберите адрес ПК в этой сети.",
            "Use the same network. For a cable, enable USB tethering on the phone and select the PC address on that network."), color = MUTED))
        actions.add(button(tr("Найти компьютер в сети", "Find a PC on the network")) {
            network {
                link.stopDiscovery()
                found.clear()
                val devices = discovery ?: return@network
                devices.removeAllViews()
                devices.add(label(tr("Поиск…", "Searching…"), color = MUTED))
                link.discover { address ->
                    host.runOnUiThread {
                        if (discovery === devices && found.add(address)) {
                            if (found.size == 1) devices.removeAllViews()
                            devices.add(button(address) { start(address) })
                        }
                    }
                }
            }
        })
        discovery = column().also { actions.add(it) }
        actions.add(heading("Bluetooth"))
        actions.add(label(tr("Сначала выполните сопряжение в настройках Bluetooth.",
            "First pair the devices in Bluetooth settings."), color = MUTED))
        actions.add(button(tr("Выбрать устройство", "Choose paired device")) { paired() })
        if (history.isNotEmpty()) actions.add(heading(tr("Недавние подключения", "Recent connections")))
        for (address in history) {
            actions.add(row().apply {
                add(button(address) { start(address) }, 1f)
                add(button(tr("Забыть", "Forget")) {
                    confirm(tr("Забыть устройство?", "Forget device?"), address, tr("Забыть", "Forget")) {
                        if (address == active) stop()
                        link.forget(address)
                        val editor = prefs.edit().putString("history", JSONArray(history - address).toString())
                        if (address == last) editor.remove("lastAddress")
                        editor.apply()
                        dialog.dismiss()
                        show()
                    }
                })
            })
        }
    }
}
