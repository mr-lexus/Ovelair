package dev.accoverlay.mobile

import android.annotation.SuppressLint
import android.bluetooth.BluetoothManager
import android.content.Context
import android.net.Uri
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import org.json.JSONObject
import java.io.Closeable
import java.io.IOException
import java.net.InetSocketAddress
import java.net.Socket
import java.security.SecureRandom
import java.util.Locale
import java.util.UUID
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicReference
import javax.net.ssl.SSLHandshakeException
import kotlin.concurrent.thread
import kotlin.math.max

internal class MobileLink(
    context: Context,
    private val onMessage: (JSONObject) -> Unit,
    private val onStatus: (String) -> Unit
) {
    private val app = context.applicationContext
    private val prefs = app.getSharedPreferences("paired", Context.MODE_PRIVATE)
    private val main = Handler(Looper.getMainLooper())
    private val nsd = app.getSystemService(NsdManager::class.java)
    private var discovery: NsdManager.DiscoveryListener? = null
    private val service = UUID.fromString("873d481a-ad14-4aeb-93de-1a834ecfe777")
    @Volatile private var current: Session? = null
    @Volatile var language: String = Locale.getDefault().language
    @Volatile var latencyMs = -1L
        private set
    val connected get() = current?.ready == true
    val samples get() = current?.samples ?: 0L
    val lastPacket get() = current?.lastFrame ?: 0L

    private fun tr(ru: String, en: String) = if (language == "ru") ru else en

    fun connect(address: String, viewport: Viewport) {
        disconnect()
        val qr = if (address.startsWith("ovelair://")) Uri.parse(address) else null
        val target = if (qr == null) address else
            qr.getQueryParameter("host") + ":" + qr.getQueryParameter("port")
        val session = Session(target, qr?.getQueryParameter("pin"), viewport)
        current = session
        thread(name = "Ovelair reader") { session.run() }
    }

    fun viewport(size: Viewport) {
        val session = current ?: return
        if (size == session.size) return
        session.size = size
        send(size.applyTo(JSONObject().put("type", "viewport")))
    }

    fun send(message: JSONObject) { current?.send(message) }

    fun disconnect() {
        val session = current
        current = null
        session?.stop()
        latencyMs = -1
    }

    fun forget(address: String) {
        if (current?.address == address) disconnect()
        val pin = prefs.getString("pin.$address", null)
        prefs.edit().remove("pin.$address").remove("token.$pin").remove("device.$pin").apply()
    }

    private inner class Session(val address: String, val qrPin: String?, @Volatile var size: Viewport) {
        @Volatile private var transport: Closeable? = null
        @Volatile private var protocol: Protocol? = null
        @Volatile var ready = false
        @Volatile private var lastReceive = 0L
        @Volatile var lastFrame = 0L
        @Volatile var samples = 0L
        private val latest = AtomicReference<JSONObject?>()
        private val deliver = Runnable {
            if (active) latest.getAndSet(null)?.let(onMessage)
        }
        private val writer = Executors.newSingleThreadScheduledExecutor()
        private val active get() = current === this
        private fun ui(block: () -> Unit) { main.post { if (active) block() } }

        fun stop() {
            writer.shutdownNow()
            closeSocket()
        }

        private fun closeSocket() {
            try {
                transport?.close()
            } catch (_: IOException) {
                // Already disconnected.
            }
        }

        fun send(data: JSONObject) {
            val channel = protocol ?: return
            if (!ready || writer.isShutdown) return
            writer.execute { if (channel === protocol) write(channel, data) }
        }

        private fun write(channel: Protocol, data: JSONObject) {
            try {
                channel.write(data)
            } catch (_: IOException) {
                if (channel === protocol) closeSocket()
            }
        }

        fun run() {
            var delay = 1000L
            while (active) {
                ui { onStatus(tr("Подключение…", "Connecting…")) }
                var retry = true
                var message = tr("Соединение потеряно. Повторное подключение…", "Connection lost. Reconnecting…")
                try {
                    session()
                } catch (_: SSLHandshakeException) {
                    retry = false
                    message = tr("Проверьте сертификат ПК. Сканируйте новый QR-код.", "Check the PC certificate. Scan a new QR code.")
                } catch (e: SecurityException) {
                    retry = false
                    message = tr("Подключение отклонено. Проверьте сопряжение и разрешения.",
                        "Connection rejected. Check pairing and permissions.")
                } catch (_: IOException) {
                    // A change of Wi-Fi, USB link or sleep state is recoverable.
                } catch (_: Exception) {
                    retry = false
                    message = tr("Ошибка протокола Ovelair", "Ovelair protocol error")
                } finally {
                    if (ready) delay = 1000L
                    ready = false
                    protocol = null
                    latest.set(null)
                    lastFrame = 0
                    closeSocket()
                    transport = null
                    ui { onStatus(message) }
                }
                if (!retry || !active) break
                Thread.sleep(delay)
                delay = minOf(8000L, delay * 2)
            }
            writer.shutdownNow()
        }

        @SuppressLint("MissingPermission")
        private fun session() {
            lastReceive = SystemClock.elapsedRealtime()
            val timeout = Runnable {
                if (!active || SystemClock.elapsedRealtime() - lastReceive > 10_000) closeSocket()
            }
            // Runs on the main looper so a blocked write cannot suppress its own timeout.
            val timer = object : Runnable {
                override fun run() {
                    if (!active) return
                    timeout.run()
                    if (lastFrame != 0L && SystemClock.elapsedRealtime() - lastFrame >= 350) {
                        lastFrame = 0
                        onMessage(JSONObject().put("type", "telemetry").put("phase", "stale"))
                    }
                    main.postDelayed(this, 50)
                }
            }
            main.post(timer)
            try {
                val pin: String
                val channel: Protocol
                val known = prefs.getString("pin.$address", null)
                if (address.startsWith("bt:")) {
                    val adapter = app.getSystemService(BluetoothManager::class.java)?.adapter ?: throw SecurityException()
                    val socket = adapter.getRemoteDevice(address.substringAfter(':')).createRfcommSocketToServiceRecord(service)
                    transport = socket
                    if (!active) return
                    socket.connect()
                    pin = "bluetooth"
                    channel = Protocol(socket.inputStream, socket.outputStream)
                } else {
                    val host = address.substringBefore(':')
                    val port = address.substringAfter(':', "39831").toInt()
                    val socket = Socket()
                    transport = socket
                    if (!active) return
                    socket.tcpNoDelay = true
                    socket.soTimeout = 10_000
                    socket.connect(InetSocketAddress(host, port), 5000)
                    val identity = PcIdentity(qrPin ?: known)
                    val tls = identity.secure(socket, port)
                    pin = identity.pin
                    channel = Protocol(tls.inputStream, tls.outputStream)
                }
                if (!active) return
                val key = if (pin == "bluetooth") address else pin
                val stored = prefs.getString("token.$key", null)
                val token = stored ?: ByteArray(32).apply { SecureRandom().nextBytes(this) }.hex()
                val id = prefs.getString("device.$key", null) ?: UUID.randomUUID().toString()
                samples = 0
                val viewport = size
                channel.write(viewport.applyTo(hello(id, Build.MODEL.ifBlank { "Android" }.take(96), token,
                    viewport.width, viewport.height)))
                protocol = channel
                val heartbeat = writer.scheduleWithFixedDelay({
                    if (active && channel === protocol) write(channel, JSONObject().put("type", "ping")
                        .put("time", SystemClock.elapsedRealtime()))
                }, 1, 2, TimeUnit.SECONDS)
                try {
                    var verified = stored != null || pin == qrPin
                    while (active) {
                        val msg = channel.read(ready)
                        if (!active) break
                        lastReceive = SystemClock.elapsedRealtime()
                        if (msg == null) continue
                        when (msg.getString("type")) {
                            "pending" -> {
                                if (ready || msg.getString("code") != pairingCode(pin, token)) throw SecurityException()
                                verified = true
                                ui { onMessage(msg) }
                            }
                            "welcome" -> {
                                if (!verified || ready || msg.getInt("version") != 1) throw SecurityException()
                                checkProfile(msg.getJSONObject("profile"))
                                prefs.edit().putString("pin.$address", key).putString("device.$key", id)
                                    .putString("token.$key", token).apply()
                                ready = true
                                ui { onStatus(tr("Подключено", "Connected")); onMessage(msg) }
                            }
                            "pong" -> latencyMs = max(0L, lastReceive - msg.getLong("time"))
                            "telemetry" -> {
                                lastFrame = lastReceive
                                samples++
                                // At most one wakeup, even if several packets arrive together.
                                if (latest.getAndSet(msg) == null) main.post(deliver)
                            }
                            "error" -> {
                                if (!ready) throw SecurityException()
                                ui { onMessage(msg) }
                            }
                            "profile", "preview", "page" -> {
                                if (!ready) throw SecurityException()
                                msg.optJSONObject("profile")?.let(::checkProfile)
                                ui { onMessage(msg) }
                            }
                            else -> throw IOException("Unsupported message")
                        }
                    }
                } finally {
                    heartbeat.cancel(false)
                }
            } finally {
                main.removeCallbacks(timer)
            }
        }
    }

    private fun checkProfile(profile: JSONObject) {
        val layouts = profile.getJSONObject("layouts")
        require(profile.getInt("version") == 1 && layouts.length() in 1..32)
        require(layouts.has(profile.getString("activeLayoutId")))
        profile.getJSONObject("units")
        for (id in layouts.keys()) {
            val layout = layouts.getJSONObject(id)
            layout.getString("name")
            layout.getJSONArray("widgets")
            require((layout.optJSONArray("extras")?.length() ?: 0) <= 64)
        }
    }

    @Suppress("DEPRECATION")
    fun discover(onFound: (String) -> Unit) {
        stopDiscovery()
        val listener = object : NsdManager.DiscoveryListener {
            override fun onDiscoveryStarted(type: String) = Unit
            override fun onDiscoveryStopped(type: String) = Unit
            override fun onStartDiscoveryFailed(type: String, code: Int) {
                main.post { onStatus(tr("Поиск недоступен. Введите IP.", "Discovery unavailable. Enter an IP.")) }
            }
            override fun onStopDiscoveryFailed(type: String, code: Int) = Unit
            override fun onServiceLost(info: NsdServiceInfo) = Unit
            override fun onServiceFound(info: NsdServiceInfo) {
                val owner = this
                nsd?.resolveService(info, object : NsdManager.ResolveListener {
                    override fun onResolveFailed(service: NsdServiceInfo, code: Int) = Unit
                    override fun onServiceResolved(service: NsdServiceInfo) {
                        val ip = service.host?.hostAddress ?: return
                        if (':' !in ip) main.post { if (discovery === owner) onFound("$ip:${service.port}") }
                    }
                })
            }
        }
        try {
            discovery = listener
            nsd?.discoverServices("_ovelair._tcp.", NsdManager.PROTOCOL_DNS_SD, listener)
        } catch (_: SecurityException) {
            discovery = null
            onStatus(tr("Нет доступа к локальной сети.", "Local network permission denied."))
        }
    }

    fun stopDiscovery() {
        val listener = discovery ?: return
        discovery = null
        try {
            nsd?.stopServiceDiscovery(listener)
        } catch (_: IllegalArgumentException) {
            // The platform has already stopped this registration.
        }
    }
}
