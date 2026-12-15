package com.shiki01.nagi

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class GlideTrackerTest {
    // 幅 30・高さ 40 のキーを 10 個横に並べる（隙間 0。幅 300 × 高さ 40）
    private val keys = (0 until 10).map {
        LayoutGeometryBuilder.KeyRect("k$it", "${'a' + it}", it * 30.0, 0.0, 30.0, 40.0)
    }
    private val limits = GlideGesture.Limits(
        minPathLength = 40.0, minPointSpacing = 1.0, trailSpacing = 2.0, keySlack = 3.0,
    )

    private fun tracker() = GlideTracker(keys, 300.0, 40.0, limits)

    @Test
    fun 同じキーの上の小さな動きはなぞりにならない() {
        val t = tracker()
        t.add(15.0, 20.0, 0.0)
        assertFalse(t.add(20.0, 20.0, 10.0))
        assertFalse(t.isGlide)
        assertNull(t.finish())
    }

    @Test
    fun 道のりと通過キー数を満たすとなぞり() {
        val t = tracker()
        t.add(15.0, 20.0, 0.0)
        var fired = false
        var x = 15.0
        var ms = 0.0
        while (x < 95.0) {
            x += 5.0
            ms += 16.0
            if (t.add(x, 20.0, ms)) fired = true
        }
        assertTrue(fired)
        assertTrue(t.isGlide)
        val pts = t.finish()
        assertNotNull(pts)
        assertEquals(0.0, pts!!.first().t, 0.0)
        assertEquals(95.0, pts.last().x, 0.0)
    }

    @Test
    fun キー以外から始まったストロークはなぞりにならない() {
        val t = GlideTracker(keys, 300.0, 100.0, limits)
        t.add(150.0, 90.0, 0.0) // キー領域の外（下）
        var x = 150.0
        repeat(30) { x += 5.0; t.add(minOf(x, 299.0), 90.0, it * 16.0) }
        assertFalse(t.isGlide)
    }

    @Test
    fun 飛びは取り込まずなぞり前なら無効にする() {
        val t = tracker()
        t.add(15.0, 20.0, 0.0)
        t.add(200.0, 20.0, 5.0) // 5ms で 185px（最小幅 30 の 3 倍 = 90 超）
        assertTrue(t.isInvalid)
        assertFalse(t.add(210.0, 20.0, 100.0))
        assertNull(t.finish())
    }

    @Test
    fun 座標は領域に収め_非数は無視する() {
        val t = tracker()
        t.add(-50.0, 20.0, 0.0)
        assertEquals(0.0, t.samples.first().x, 0.0)
        assertFalse(t.add(Double.NaN, 1.0, 1.0))
        assertEquals(1, t.samples.size)
    }

    @Test
    fun 点は上限内に間引かれ_最後の点を含む() {
        val wide = (0 until 10).map {
            LayoutGeometryBuilder.KeyRect("k$it", "${'a' + it}", it * 3000.0, 0.0, 3000.0, 40.0)
        }
        val t = GlideTracker(wide, 30000.0, 40.0, limits)
        t.add(1.0, 20.0, 0.0)
        for (i in 1..6000) t.add(1.0 + i * 4.0, 20.0, i * 20.0)
        val pts = t.finish()!!
        assertTrue(pts.size <= GlideGesture.MAX_POINTS)
        assertEquals(1.0 + 6000 * 4.0, pts.last().x, 0.0)
    }

    @Test
    fun 時刻は逆戻りしない() {
        val t = tracker()
        t.add(15.0, 20.0, 100.0)
        t.add(25.0, 20.0, 90.0)
        val s = t.samples
        assertTrue(s.zipWithNext().all { (a, b) -> b.t >= a.t })
    }

    @Test
    fun 当たり判定は中心が最も近いキーでflickは使わない() {
        assertEquals(1, GlideGesture.hitKey(31.0, 20.0, keys, 3.0))
        assertEquals(0, GlideGesture.hitKey(-2.0, 20.0, keys, 3.0))
        assertEquals(-1, GlideGesture.hitKey(15.0, 60.0, keys, 3.0))
        val withFlick = keys + LayoutGeometryBuilder.KeyRect("flick:up:a", "1", 0.0, 0.0, 30.0, 40.0)
        val t = GlideTracker(withFlick, 300.0, 40.0, limits)
        t.add(15.0, 20.0, 0.0)
        assertEquals(1, t.visitedKeyCount)
    }

    @Test
    fun params_の形はプロトコルに合う() {
        val o = GlideGesture.toParams("android", "qwerty-1", listOf(GlideGesture.Sample(1.0, 2.0, 3.0)))
        assertEquals("android", o.getString("session_id"))
        assertEquals("qwerty-1", o.getString("layout_id"))
        val p = o.getJSONArray("points").getJSONObject(0)
        assertEquals(1.0, p.getDouble("x"), 0.0)
        assertEquals(3.0, p.getDouble("t"), 0.0)
        assertFalse(GlideGesture.toParams("a", null, emptyList()).has("layout_id"))
    }

    @Test
    fun density_換算() {
        val l = GlideGesture.Limits.forDensity(2.0)
        assertEquals(80.0, l.minPathLength, 0.0)
        assertEquals(1.0, GlideGesture.Limits.forDensity(0.0).minPointSpacing / 1.0, 0.0)
    }
}
