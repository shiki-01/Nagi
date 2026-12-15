package com.shiki01.nagi

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class LayoutGeometryBuilderTest {
    private fun textKey(id: String, ch: String) =
        LayoutKey(id, 1.0, null, null, KeyRole.NORMAL, KeyAction.Text(ch, null), emptyList())

    private fun flickKey(id: String, ch: String, up: String?, down: String? = null) = LayoutKey(
        id, 1.0, null, null, KeyRole.NORMAL,
        KeyAction.Flick(null, null, ch, null, up, null, down), emptyList(),
    )

    private fun layout(mode: LayoutMode, keys: List<LayoutKey>) =
        LayoutModel("qwerty-1", "q", mode, listOf(LayoutRow(1.0, keys)))

    private fun boundsFor(keys: List<LayoutKey>): Map<String, LayoutGeometryBuilder.Bounds> =
        keys.withIndex().associate { (i, k) -> k.id to LayoutGeometryBuilder.Bounds(i * 10.0, 0.0, 9.0, 40.0) }

    private val letters = "qwertyuiopasdfghjklzxcvbnm".map { it.toString() }

    @Test
    fun 英字キーが10個未満なら送らない() {
        val keys = letters.take(9).map { textKey("k$it", it) }
        assertNull(LayoutGeometryBuilder.snapshot(layout(LayoutMode.KANA, keys), boundsFor(keys), 300.0, 40.0))
    }

    @Test
    fun 絵文字と空の領域は送らない() {
        val keys = letters.map { textKey("k$it", it) }
        assertNull(LayoutGeometryBuilder.snapshot(layout(LayoutMode.EMOJI, keys), boundsFor(keys), 300.0, 40.0))
        assertNull(LayoutGeometryBuilder.snapshot(layout(LayoutMode.KANA, keys), boundsFor(keys), 0.0, 40.0))
    }

    @Test
    fun 英字キーの矩形を測った値で組み立てる() {
        val keys = letters.map { textKey("k$it", it.uppercase()) } + textKey("sp", " ")
        val s = LayoutGeometryBuilder.snapshot(layout(LayoutMode.KANA, keys), boundsFor(keys), 300.0, 40.0)
        assertNotNull(s)
        s!!
        assertEquals("qwerty", s.mode)
        assertEquals("qwerty-1", s.layoutId)
        assertEquals(26, s.keys.size)
        assertEquals("q", s.keys[0].label)
        assertEquals(10.0, s.keys[1].x, 0.0)
    }

    @Test
    fun 上フリックが数字のキーは_flick_矩形を足す() {
        val keys = letters.mapIndexed { i, c -> flickKey("k$c", c, if (i < 10) "${(i + 1) % 10}" else null) }
        val s = LayoutGeometryBuilder.snapshot(layout(LayoutMode.KANA, keys), boundsFor(keys), 300.0, 40.0)!!
        val flicks = s.keys.filter { it.id.startsWith("flick:") }
        assertEquals(10, flicks.size)
        val q = flicks.first { it.id == "flick:up:q" }
        assertEquals("1", q.label)
        assertEquals(s.keys.first { it.id == "kq" }.x, q.x, 0.0)
        // 英字の矩形は flick で水増ししない
        assertEquals(26, s.keys.count { !it.id.startsWith("flick:") })
    }

    @Test
    fun フリック先が英字や複数文字なら矩形にしない() {
        val key = flickKey("kq", "q", up = "a", down = "12")
        val rects = LayoutGeometryBuilder.flickRects(key, "q", LayoutGeometryBuilder.Bounds(0.0, 0.0, 9.0, 9.0))
        assertTrue(rects.isEmpty())
    }

    @Test
    fun グライド対象はかなモードで英字20個以上() {
        val twenty = letters.take(20).map { textKey("k$it", it) }
        assertTrue(LayoutGeometryBuilder.supportsGlide(layout(LayoutMode.KANA, twenty)))
        assertFalse(LayoutGeometryBuilder.supportsGlide(layout(LayoutMode.ALPHA, twenty)))
        assertFalse(LayoutGeometryBuilder.supportsGlide(layout(LayoutMode.KANA, twenty.take(19))))
    }

    @Test
    fun params_の形はプロトコルに合う() {
        val keys = letters.map { textKey("k$it", it) }
        val o = LayoutGeometryBuilder.snapshot(layout(LayoutMode.KANA, keys), boundsFor(keys), 300.0, 40.0)!!.toParams("android")
        assertEquals("android", o.getString("session_id"))
        assertEquals("qwerty-1", o.getString("layout_id"))
        assertEquals(300.0, o.getDouble("width"), 0.0)
        val k0 = o.getJSONArray("keys").getJSONObject(0)
        assertEquals("kq", k0.getString("id"))
        assertEquals("q", k0.getString("label"))
        assertTrue(k0.has("x") && k0.has("y") && k0.has("w") && k0.has("h"))
    }
}
