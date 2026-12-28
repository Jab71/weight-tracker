package com.example.weighttracker

import org.junit.Assert.assertEquals
import org.junit.Test

class DisplayLineTest {

    @Test
    fun standardRecordShowsDateAndWeightWithoutTime() {
        assertEquals(
            "29.12.2026 | 90 kg",
            displayLine("29.12.2026 14:05:09 90 kg")
        )
    }

    @Test
    fun poundRecordKeepsUnit() {
        assertEquals(
            "01.01.2026 | 82.5 lb",
            displayLine("01.01.2026 08:00:00 82.5 lb")
        )
    }

    @Test
    fun extraSpacesAreCollapsed() {
        assertEquals(
            "01.01.2026 | 82.5 lb",
            displayLine("01.01.2026  08:00:00  82.5  lb")
        )
    }

    @Test
    fun shortLineIsShownAsIs() {
        assertEquals("weird", displayLine("weird"))
        assertEquals("", displayLine(""))
    }

    @Test
    fun normalizeWeightAcceptsCommaDecimal() {
        assertEquals("82.5", normalizeWeight("82,5"))
        assertEquals("90", normalizeWeight(" 90 "))
        assertEquals("82.5", normalizeWeight("82.5"))
    }

    @Test
    fun normalizeWeightKeepsGarbageForRustRejection() {
        assertEquals("abc", normalizeWeight("abc"))
        assertEquals("", normalizeWeight("   "))
    }
}
