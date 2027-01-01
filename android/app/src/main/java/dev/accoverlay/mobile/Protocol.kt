package dev.accoverlay.mobile

import org.json.JSONObject
import java.io.DataInputStream
import java.io.DataOutputStream
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.net.Socket
import java.security.MessageDigest
import java.security.SecureRandom
import java.security.cert.CertificateException
import java.security.cert.X509Certificate
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLSocket
import javax.net.ssl.X509TrustManager

internal fun ByteArray.hex() = joinToString("") { "%02x".format(it.toInt() and 255) }
private fun sha(bytes: ByteArray) = MessageDigest.getInstance("SHA-256").digest(bytes).hex()

/**
 * A local PC has a persistent, self-signed identity. For manual pairing, use
 * a fresh credential and verify the binding code on the PC. Never offer an
 * existing credential to a different certificate, even at the same address.
 */
internal class PcIdentity(private val expected: String?) : X509TrustManager {
    lateinit var pin: String
        private set

    override fun checkClientTrusted(chain: Array<out X509Certificate>?, authType: String?) {
        throw CertificateException("Client certificates are not accepted")
    }

    override fun checkServerTrusted(chain: Array<out X509Certificate>, authType: String) {
        val cert = chain.singleOrNull() ?: throw CertificateException("Expected a single PC certificate")
        cert.checkValidity()
        cert.verify(cert.publicKey)
        val actual = sha(cert.encoded)
        if (expected != null && actual != expected) throw CertificateException("PC certificate changed")
        pin = actual
    }

    override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()

    fun secure(socket: Socket, port: Int): SSLSocket {
        val context = SSLContext.getInstance("TLS")
        context.init(null, arrayOf(this), SecureRandom())
        val tls = context.socketFactory.createSocket(socket, "ovelair.local", port, true) as SSLSocket
        tls.enabledProtocols = tls.supportedProtocols.filter { it == "TLSv1.3" || it == "TLSv1.2" }.toTypedArray()
        tls.startHandshake()
        return tls
    }
}

internal fun pairingCode(pin: String, token: String): String =
    sha("Ovelair v1\n$pin\n$token".toByteArray()).take(12).uppercase()

internal fun hello(id: String, name: String, token: String, width: Int, height: Int): JSONObject =
    JSONObject().put("type", "hello").put("version", 1).put("id", id).put("name", name)
        .put("token", token).put("width", width).put("height", height)

internal class Protocol(input: InputStream, output: OutputStream) {
    private val reader = DataInputStream(input)
    private val writer = DataOutputStream(output)
    private var bytes = ByteArray(4096)
    private var fragments = ByteArray(0)
    private var offset = 0
    private val streamId = Native.begin()
    private val maxPacket = 1024 * 1024
    private var metadata: String? = null
    private var telemetry: JSONObject? = null

    @Synchronized fun write(message: JSONObject) {
        val raw = Native.pack(message.toString()) ?: throw IOException("MessagePack encoding error")
        if (raw.size !in 1..maxPacket) throw IOException("Invalid packet size")
        writer.writeInt(raw.size)
        writer.write(raw)
        writer.flush()
    }

    fun read(authorized: Boolean): JSONObject? {
        val header = reader.readInt()
        val length = header and 0x3fffffff
        if (length !in 1..maxPacket) throw IOException("Invalid packet size")
        val packet: ByteArray
        val size: Int
        if (header < 0) {
            // The high bit marks a fragment, the next bit the end of the
            // message. Regular telemetry is independent of this buffer.
            if (length > 4096 || offset + length > maxPacket) throw IOException("Invalid fragment")
            if (offset + length > fragments.size) {
                fragments = fragments.copyOf(maxOf(8192, fragments.size * 2))
            }
            reader.readFully(fragments, offset, length)
            offset += length
            if (header and 0x40000000 == 0) return null
            packet = fragments
            size = offset
            offset = 0
        } else {
            if (header != length) throw IOException("Invalid frame flags")
            if (length > bytes.size) bytes = ByteArray(length)
            reader.readFully(bytes, 0, length)
            packet = bytes
            size = length
        }
        val json = Native.unpack(streamId, packet, size, authorized)
            ?: throw IOException("Invalid MessagePack packet")
        if (json.isEmpty()) return null
        // All readings stay in Rust. Reuse this read-only notice until the
        // simulator, phase or stream changes. Control messages always pass through.
        if (json == metadata) return telemetry
        val message = JSONObject(json)
        if (message.optString("type") == "telemetry") {
            metadata = json
            telemetry = message
        }
        return message
    }
}
