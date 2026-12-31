package com.shiki01.nagi

import org.junit.Assert.assertEquals
import org.junit.Test

class KeyboardInsetsTest {
    private fun c(nl: Int = 0, nr: Int = 0, nb: Int = 0, cl: Int = 0, cr: Int = 0, cb: Int = 0) =
        KeyboardInsets.compute(nl, nr, nb, cl, cr, cb)

    @Test
    fun 三ボタンナビの縦向きは下だけ空ける() {
        assertEquals(EdgePadding(0, 0, 0, 144), c(nb = 144))
    }

    @Test
    fun 三ボタンナビの横向きは左右を空ける() {
        assertEquals(EdgePadding(144, 0, 0, 0), c(nl = 144))
        assertEquals(EdgePadding(0, 0, 144, 0), c(nr = 144))
    }

    @Test
    fun ジェスチャーナビは下を空ける() {
        assertEquals(EdgePadding(0, 0, 0, 72), c(nb = 72))
    }

    @Test
    fun カットアウトとナビは大きい方を採る() {
        assertEquals(EdgePadding(100, 0, 144, 72), c(nl = 40, nr = 144, nb = 72, cl = 100, cr = 20, cb = 10))
    }

    @Test
    fun インセットが無ければ余白なし() {
        assertEquals(EdgePadding(0, 0, 0, 0), c())
    }

    @Test
    fun 負値は0にそろえる() {
        assertEquals(EdgePadding(0, 0, 0, 0), c(nl = -5, nr = -1, nb = -9, cl = -3, cr = -2, cb = -4))
    }

    @Test
    fun 上は常に0() {
        assertEquals(0, c(nl = 1, nr = 2, nb = 3, cl = 4, cr = 5, cb = 6).top)
    }
}
