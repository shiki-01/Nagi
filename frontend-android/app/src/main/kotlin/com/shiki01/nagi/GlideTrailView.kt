package com.shiki01.nagi

import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.view.View

/**
 * グライド入力の軌跡を描く透明なオーバーレイ（半透明のパス）。タッチは受けない。
 * 点はキー領域のローカル座標で受け取り、[setOrigin] で渡したキー領域の左上（この View の座標）だけずらして描く。
 */
internal class GlideTrailView(context: Context, color: Int, widthPx: Float) : View(context) {
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeCap = Paint.Cap.ROUND
        strokeJoin = Paint.Join.ROUND
        strokeWidth = widthPx
        this.color = color
    }
    private val path = Path()
    private var originX = 0f
    private var originY = 0f
    private var points: List<GlideGesture.Sample> = emptyList()

    init {
        isClickable = false
        isFocusable = false
        importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO
    }

    /** 親（WRAP_CONTENT）の高さに影響させない。既定の測り方だとキーボード全体が画面いっぱいに伸びる */
    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        val width = MeasureSpec.getSize(widthMeasureSpec)
        val height = if (MeasureSpec.getMode(heightMeasureSpec) == MeasureSpec.EXACTLY) {
            MeasureSpec.getSize(heightMeasureSpec)
        } else {
            0
        }
        setMeasuredDimension(width, height)
    }

    fun setOrigin(x: Float, y: Float) {
        originX = x
        originY = y
    }

    fun setTrail(trail: List<GlideGesture.Sample>) {
        points = trail
        invalidate()
    }

    fun clear() {
        if (points.isEmpty()) return
        points = emptyList()
        invalidate()
    }

    override fun onDraw(canvas: Canvas) {
        val p = points
        if (p.size < 2) return
        path.rewind()
        path.moveTo((p[0].x + originX).toFloat(), (p[0].y + originY).toFloat())
        for (i in 1 until p.size) path.lineTo((p[i].x + originX).toFloat(), (p[i].y + originY).toFloat())
        canvas.drawPath(path, paint)
    }
}
