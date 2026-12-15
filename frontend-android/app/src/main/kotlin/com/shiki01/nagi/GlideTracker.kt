package com.shiki01.nagi

import org.json.JSONArray
import org.json.JSONObject
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sqrt

/**
 * グライド入力（なぞり入力。docs/glide-input.md）の軌跡判定・間引き。android.* に依存しない純粋な処理。
 * iOS の `GlideStrokeTracker`（`frontend-ios-spike/Keyboard/TouchLogic.swift`）と同じ規則。
 * 座標・距離の単位は px。しきい値は画面密度で換算して [Limits] に渡す。
 */
internal object GlideGesture {
    /** コアへ送る点の最大数（`docs/glide-input.md`: 最大 2048 点） */
    const val MAX_POINTS = 2048

    /** 描画用の軌跡の最大数（超えたら古い点から捨てる） */
    const val MAX_TRAIL_POINTS = 400

    /** なぞりと判定するために通過するキーの数の下限 */
    const val MIN_DISTINCT_KEYS = 2

    /** 連続する 2 点の距離がキーの最小幅のこの倍率を超え、かつ [JUMP_WINDOW_MS] より短い間に起きたら飛びとみなす */
    const val JUMP_KEY_WIDTHS = 3.0
    const val JUMP_WINDOW_MS = 40.0

    // dp 単位の基準値（iOS の pt と同じ値）
    const val MIN_PATH_DP = 40.0
    const val MIN_POINT_SPACING_DP = 1.0
    const val TRAIL_SPACING_DP = 2.0
    const val KEY_SLACK_DP = 3.0

    /** 画面密度 [density] で px に換算したしきい値 */
    data class Limits(
        val minPathLength: Double,
        val minPointSpacing: Double,
        val trailSpacing: Double,
        val keySlack: Double,
    ) {
        companion object {
            fun forDensity(density: Double): Limits {
                val d = if (density.isFinite() && density > 0.0) density else 1.0
                return Limits(MIN_PATH_DP * d, MIN_POINT_SPACING_DP * d, TRAIL_SPACING_DP * d, KEY_SLACK_DP * d)
            }
        }
    }

    /**
     * 座標 (x, y) を当たり判定するキーの添字。矩形（[slack] だけ広げる）に入るキーのうち、中心が最も近いもの。無ければ -1
     */
    fun hitKey(x: Double, y: Double, keys: List<LayoutGeometryBuilder.KeyRect>, slack: Double): Int {
        var best = -1
        var bestDistance = Double.MAX_VALUE
        for ((index, k) in keys.withIndex()) {
            if (x < k.x - slack || x > k.x + k.w + slack || y < k.y - slack || y > k.y + k.h + slack) continue
            val dx = x - (k.x + k.w / 2)
            val dy = y - (k.y + k.h / 2)
            val d = dx * dx + dy * dy
            if (d < bestDistance) {
                best = index
                bestDistance = d
            }
        }
        return best
    }

    /** `glide_input` のパラメータ */
    fun toParams(sessionId: String, layoutId: String?, points: List<Sample>): JSONObject {
        val arr = JSONArray()
        for (p in points) arr.put(JSONObject().put("x", p.x).put("y", p.y).put("t", p.t))
        val o = JSONObject().put("session_id", sessionId).put("points", arr)
        if (layoutId != null) o.put("layout_id", layoutId)
        return o
    }

    /** 軌跡の点 1 つ。[t] はストロークの最初の点からの経過時間（ms） */
    data class Sample(val x: Double, val y: Double, val t: Double)
}

/**
 * 1 回のストローク（指を置いてから離すまで）の軌跡を集め、「なぞり」かどうかを判定する。
 *
 * - 始点がキーの上であること。キー以外（⇧・⌫・スペースなど）から始まったストロークは、なぞりにならない
 * - 道のりが [GlideGesture.Limits.minPathLength] 以上で、2 キー以上を通過したら「なぞり」（以後は戻らない）
 * - 座標はキー領域の範囲 `0..width` × `0..height` に収める
 * - 送る点は [GlideGesture.MAX_POINTS] 以内（超えたら半分に間引く）。最後の点は必ず含める
 *
 * @param keys 描画中のレイアウトのキー矩形（`set_layout_geometry` に渡したものと同じ。英字キーだけでなく `flick:*` も
 *   含んでよいが、当たり判定には英字キーだけを使う）
 */
internal class GlideTracker(
    keys: List<LayoutGeometryBuilder.KeyRect>,
    width: Double,
    height: Double,
    private val limits: GlideGesture.Limits,
) {
    private val keys = keys.filter { !it.id.startsWith("flick:") }
    private val width = if (width.isFinite()) max(width, 0.0) else 0.0
    private val height = if (height.isFinite()) max(height, 0.0) else 0.0
    private val jumpLimit: Double =
        (this.keys.map { it.w }.filter { it.isFinite() && it > 0.0 }.minOrNull() ?: 0.0) * GlideGesture.JUMP_KEY_WIDTHS
    private val visited = HashSet<Int>()
    private var startedOnKey = false
    private var originMs = 0.0
    private var lastRaw: GlideGesture.Sample? = null
    private var lastKept: GlideGesture.Sample? = null
    private var lastTrail: GlideGesture.Sample? = null
    private var spacing = limits.minPointSpacing

    private val kept = ArrayList<GlideGesture.Sample>()
    private val trailPoints = ArrayList<GlideGesture.Sample>()

    /** コアへ送る点（間引き後）のコピー */
    val samples: List<GlideGesture.Sample> get() = ArrayList(kept)

    /** 描画用の軌跡（なぞりと判定される前から溜める）のコピー */
    val trail: List<GlideGesture.Sample> get() = ArrayList(trailPoints)

    /** 指が動いた道のり（px） */
    var pathLength = 0.0
        private set

    /** なぞりと判定されたか */
    var isGlide = false
        private set

    /** 指の飛びなどで無効になったか（なぞりになる前に起きた場合。以後なぞりにならない） */
    var isInvalid = false
        private set

    val visitedKeyCount: Int get() = visited.size

    /**
     * 点を 1 つ加える。この呼び出しで「なぞり」と判定されたとき true。
     * 非数の座標・時刻は無視する。時刻は単調増加に直す（逆戻りは直前の時刻に揃える）
     */
    fun add(x: Double, y: Double, timeMs: Double): Boolean {
        if (!x.isFinite() || !y.isFinite() || !timeMs.isFinite() || isInvalid) return false
        val cx = min(max(x, 0.0), width)
        val cy = min(max(y, 0.0), height)
        val previous = lastRaw
        if (previous == null) {
            originMs = timeMs
            val first = GlideGesture.Sample(cx, cy, 0.0)
            lastRaw = first
            val key = GlideGesture.hitKey(cx, cy, keys, limits.keySlack)
            if (key >= 0) {
                startedOnKey = true
                visited.add(key)
                keep(first)
                addTrail(first)
            }
            return false
        }
        if (!startedOnKey) return false
        val sample = GlideGesture.Sample(cx, cy, max(timeMs - originMs, previous.t))
        val step = distance(sample, previous)
        if (jumpLimit > 0 && step > jumpLimit && sample.t - previous.t < GlideGesture.JUMP_WINDOW_MS) {
            // 飛びの点は取り込まない。なぞりの判定前なら、このストロークはなぞりにしない
            if (!isGlide) isInvalid = true
            return false
        }
        lastRaw = sample
        pathLength += step
        val key = GlideGesture.hitKey(cx, cy, keys, limits.keySlack)
        if (key >= 0) visited.add(key)
        val k = lastKept
        if (k == null || distance(sample, k) >= spacing) keep(sample)
        addTrail(sample)
        if (!isGlide && pathLength >= limits.minPathLength && visited.size >= GlideGesture.MIN_DISTINCT_KEYS) {
            isGlide = true
            return true
        }
        return false
    }

    /** ストロークの終わり。なぞりなら送る点（最後の点を含む）を返す。なぞりでなければ null */
    fun finish(): List<GlideGesture.Sample>? {
        if (!isGlide || isInvalid) return null
        val last = lastRaw
        if (last != null && last != kept.lastOrNull()) keep(last)
        return samples
    }

    private fun keep(s: GlideGesture.Sample) {
        if (kept.size >= GlideGesture.MAX_POINTS) {
            // 1 つおきに残して半分にし、以後の間隔も倍にする（長いストロークでも上限内に収める）
            val halved = kept.filterIndexed { i, _ -> i % 2 == 0 }
            kept.clear()
            kept.addAll(halved)
            spacing *= 2
        }
        kept.add(s)
        lastKept = s
    }

    private fun addTrail(s: GlideGesture.Sample) {
        val last = lastTrail
        if (last != null && distance(s, last) < limits.trailSpacing) return
        trailPoints.add(s)
        lastTrail = s
        val over = trailPoints.size - GlideGesture.MAX_TRAIL_POINTS
        if (over > 0) trailPoints.subList(0, over).clear()
    }

    private fun distance(a: GlideGesture.Sample, b: GlideGesture.Sample): Double {
        val dx = a.x - b.x
        val dy = a.y - b.y
        return sqrt(dx * dx + dy * dy)
    }
}
