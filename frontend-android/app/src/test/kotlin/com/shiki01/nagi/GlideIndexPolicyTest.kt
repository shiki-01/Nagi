package com.shiki01.nagi

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class GlideIndexPolicyTest {
    @Test
    fun noDictNeverBuilds() = assertFalse(GlideIndexPolicy.needsBuild(false, 0, false, 0))

    @Test
    fun missingIndexBuilds() = assertTrue(GlideIndexPolicy.needsBuild(true, 100, false, 0))

    @Test
    fun olderIndexBuilds() = assertTrue(GlideIndexPolicy.needsBuild(true, 200, true, 100))

    @Test
    fun freshIndexSkips() {
        assertFalse(GlideIndexPolicy.needsBuild(true, 100, true, 100))
        assertFalse(GlideIndexPolicy.needsBuild(true, 100, true, 200))
    }
}
