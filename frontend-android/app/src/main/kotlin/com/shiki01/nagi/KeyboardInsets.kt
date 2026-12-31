package com.shiki01.nagi

import androidx.core.view.WindowInsetsCompat

/** ビューに付ける左・上・右・下の余白（px） */
internal data class EdgePadding(val left: Int, val top: Int, val right: Int, val bottom: Int)

/**
 * ナビゲーションバーとディスプレイカットアウトの重なりを避ける余白の計算。
 * targetSdk 35（Android 15）では IME のウィンドウにも Edge-to-Edge が強制されるため、
 * キーボード自身で避ける。キーボードは画面下部に置くので、上の余白は付けない
 */
internal object KeyboardInsets {
    fun compute(
        navLeft: Int,
        navRight: Int,
        navBottom: Int,
        cutoutLeft: Int,
        cutoutRight: Int,
        cutoutBottom: Int,
    ): EdgePadding = EdgePadding(
        left = maxOf(0, navLeft, cutoutLeft),
        top = 0,
        right = maxOf(0, navRight, cutoutRight),
        bottom = maxOf(0, navBottom, cutoutBottom),
    )

    fun fromWindowInsets(insets: WindowInsetsCompat): EdgePadding {
        val nav = insets.getInsets(WindowInsetsCompat.Type.navigationBars())
        val cut = insets.getInsets(WindowInsetsCompat.Type.displayCutout())
        return compute(nav.left, nav.right, nav.bottom, cut.left, cut.right, cut.bottom)
    }
}
