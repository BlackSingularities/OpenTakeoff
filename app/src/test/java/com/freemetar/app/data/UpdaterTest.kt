package com.freemetar.app.data

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class UpdaterTest {
    private val hash = "a".repeat(64)

    @Test
    fun findsChecksumOfExactFile() {
        val sums = "${"b".repeat(64)}  OpenTakeoff-Setup-3.15.0.exe\n${hash.uppercase()}  OpenTakeoff-3.15.0.apk\n"
        assertEquals(hash, Updater.expectedSha256(sums, "OpenTakeoff-3.15.0.apk"))
        assertEquals(hash, Updater.expectedSha256("$hash *OpenTakeoff-3.15.0.apk", "OpenTakeoff-3.15.0.apk"))
    }

    @Test
    fun missingOrMalformedChecksumIsNull() {
        assertNull(Updater.expectedSha256("", "OpenTakeoff-3.15.0.apk"))
        assertNull(Updater.expectedSha256("$hash  Other-OpenTakeoff-3.15.0.apk", "OpenTakeoff-3.15.0.apk"))
        assertNull(Updater.expectedSha256("<html>  OpenTakeoff-3.15.0.apk", "OpenTakeoff-3.15.0.apk"))
    }
}
