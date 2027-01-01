package dev.accoverlay.mobile

import org.junit.Assert.*
import org.junit.Test

class FramePacerTest {
    @Test fun followsDisplayWithoutExceedingLimit() {
        for (rate in listOf(60, 90, 120, 144)) {
            for (limit in listOf(30, 60, 75, 90, 120, 144)) {
                val pacer = FramePacer()
                val frames = (0L until 10L * rate).count { tick ->
                    val jitter = if (tick % 2 == 0L) 80_000L else -80_000L
                    pacer.due(1_000_000_000L + tick * 1_000_000_000L / rate + jitter, limit, tick + 1)
                }
                assertEquals("$rate Hz display at $limit FPS", minOf(rate, limit) * 10, frames)
            }
        }
    }

    @Test fun customRatesAndDisplayChanges() {
        for (invalid in listOf("", "0", "-1", "481", "1.5", "99999999999")) assertNull(customRate(invalid))
        assertEquals(90, customRate("90"))
        assertEquals(120, requestedRate(0, 119.9f))
        assertEquals(75, requestedRate(75, 144f))
        assertEquals(60, requestedRate(120, 59.94f))
    }

    @Test fun neverRedrawsOldSamplesOrCatchesUpAfterStall() {
        val pacer = FramePacer()
        assertTrue(pacer.due(0, 60, 1))
        assertFalse(pacer.due(16_666_666, 60, 1))
        assertTrue(pacer.due(33_333_333, 60, 4))
        assertTrue(pacer.due(510_000_000, 60, 15))
        assertFalse(pacer.due(518_333_333, 60, 16))
        assertTrue(pacer.due(526_666_666, 60, 16))
        pacer.reset()
        assertTrue(pacer.due(526_666_666, 60, 16))
    }

    @Test fun slowTransportAndLimitChanges() {
        val pacer = FramePacer()
        val frames = (0L until 120L).count { i ->
            pacer.due(i * 1_000_000_000 / 60, 60, 1 + i * 25 / 60)
        }
        assertEquals(50, frames)
        assertTrue(pacer.due(2_000_000_000, 30, 51))
        assertFalse(pacer.due(2_016_666_667, 30, 52))
        assertTrue(pacer.due(2_033_333_333, 30, 53))
        assertTrue(pacer.due(2_050_000_000, 60, 54))
    }

    @Test fun onlyBuffersOneVeryRecentReadingAtSixtyFps() {
        val pacer = FramePacer()
        val period = 16_666_666L
        assertTrue(pacer.due(0, 60, 1, 0))
        assertTrue(pacer.due(period, 60, 3, 1))
        assertEquals(2L, pacer.selected)
        assertTrue(pacer.due(2 * period, 60, 3, 17))
        assertEquals(3L, pacer.selected)
        assertTrue(pacer.due(3 * period, 60, 5, 10))
        assertEquals(5L, pacer.selected)
        assertTrue(pacer.due(4 * period, 60, 8, 1))
        assertEquals(8L, pacer.selected)
        assertTrue(pacer.due(5 * period, 30, 10, 0))
        assertEquals(10L, pacer.selected)
    }

    @Test fun sixtyReadingsWithTenPairsStillProduceSixtyDistinctFrames() {
        val pacer = FramePacer()
        val period = 16_666_666L
        for (frame in 1L..60L) {
            // In each six-frame group two packets arrive just before the second
            // refresh. There is no new packet at the third refresh.
            val paired = frame % 6 == 2L
            val newest = if (paired) frame + 1 else frame
            val age = if (frame % 6 == 3L) 17L else 1L
            assertTrue(pacer.due(frame * period, 60, newest, age))
            assertEquals(frame, pacer.selected)
        }
        assertFalse(pacer.due(61 * period, 60, 60, 17L))
    }
}
