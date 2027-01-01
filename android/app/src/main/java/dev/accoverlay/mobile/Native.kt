package dev.accoverlay.mobile

import java.nio.ByteBuffer

internal object Native {
    init { System.loadLibrary("ovelair_mobile") }

    external fun begin(): Long
    external fun pack(message: String): ByteArray?
    external fun unpack(session: Long, bytes: ByteArray, length: Int, authorized: Boolean): String?
    external fun create(advances: FloatArray): Long
    external fun destroy(view: Long)
    external fun configure(view: Long, profile: String, editing: Boolean, page: Int): Boolean
    external fun preview(view: Long, data: String)
    external fun interpolate(view: Long, fraction: Float)
    external fun frame(view: Long, source: Long, width: Float, height: Float, dest: ByteBuffer, sequence: Long = 0): Int
    external fun regions(view: Long): String
}
