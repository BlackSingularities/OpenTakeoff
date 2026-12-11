package com.freemetar.app.domain

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class RetardDetectorTest {
    @Test
    fun `fires once on a normal descent sampled ten times a second`() {
        val d = RetardDetector()
        // ok. 600 ft/min = 1 stopa na odczyt
        val fired = (120 downTo 1).filter { d.update(false, it.toDouble()) }
        assertEquals(listOf(8), fired)
        assertFalse(d.update(true, 0.0))
    }

    @Test
    fun `fires at touchdown when the height is measured from the aircraft centre`() {
        val d = RetardDetector()
        (120 downTo 12).forEach { assertFalse(d.update(false, it.toDouble())) }
        assertTrue(d.update(true, 11.5))
        assertFalse(d.update(true, 11.5))
    }

    @Test
    fun `takeoff and bounce do not fire`() {
        val d = RetardDetector()
        assertFalse(d.update(true, 0.0))
        (1..40).forEach { assertFalse(d.update(false, it.toDouble())) }
        (40 downTo 0).forEach { assertFalse(d.update(false, it.toDouble())) }
        assertFalse(d.update(true, 0.0))
    }

    @Test
    fun `fires again after a go-around`() {
        val d = RetardDetector()
        val approach = { (100 downTo 1).count { d.update(false, it.toDouble()) } }
        assertEquals(1, approach())
        (1..100).forEach { assertFalse(d.update(false, it.toDouble())) }
        assertEquals(1, approach())
    }
}
