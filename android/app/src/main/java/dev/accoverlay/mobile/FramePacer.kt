package dev.accoverlay.mobile

internal fun requestedRate(limit: Int, refresh: Float): Int {
    val hz = Math.round(refresh).takeIf { it > 0 } ?: 60
    return (if (limit > 0) minOf(hz, limit) else hz).coerceIn(1, 480)
}

internal fun customRate(value: String): Int? =
    value.toIntOrNull()?.takeIf { it in 1..480 }

/** Drive the display from vsync, not the arrival time of each TCP packet. */
internal class FramePacer {
    private var deadline = 0L
    var selected = 0L
        private set
    private var limit = 0

    fun reset() {
        deadline = 0
        selected = 0
    }

    fun due(vsyncNs: Long, fps: Int, sample: Long, ageMs: Long = Long.MAX_VALUE): Boolean {
        if (sample == selected) return false
        val period = 1_000_000_000L / fps
        // Keep the cadence on 90/120 Hz screens. Allow for small variations in
        // the display clock without skipping a whole refresh at 59.94/60 Hz.
        if (limit != fps || deadline == 0L || vsyncNs - deadline >= period) {
            deadline = vsyncNs
            limit = fps
        }
        if (vsyncNs + 500_000L < deadline) return false
        deadline += period
        // Two readings straddled a refresh. Preserve the earlier one only
        // when the second just arrived. Skip backlog on slower displays.
        selected = if (fps >= 60 && selected != 0L && sample == selected + 2 && ageMs in 0..(400L / fps))
            sample - 1 else sample
        return true
    }
}
