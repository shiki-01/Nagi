package com.shiki01.nagi

import org.json.JSONArray
import org.json.JSONObject

/**
 * `set_layout_geometry`（曖昧入力・グライド入力・フリック誤爆訂正に使うキー矩形）を組み立てる純粋ロジック。
 * android.* に依存しない。iOS の `LayoutGeometry`（`frontend-ios-spike/Shared/LayoutGeometry.swift`）と規約を揃える。
 *
 * 矩形は描画後に測った値（キー領域のローカル座標。左上が原点、単位 px）を [RectF] で受け取る。
 * 行・キーの比から計算し直さないので、描画と食い違わない。
 */
object LayoutGeometryBuilder {
    /** キー 1 つの矩形 */
    data class KeyRect(val id: String, val label: String, val x: Double, val y: Double, val w: Double, val h: Double)

    /** 測ったキーの矩形（左上と大きさ） */
    data class Bounds(val x: Double, val y: Double, val w: Double, val h: Double)

    /** コアへ送る内容。前回送ったものと等しければ送り直さない */
    data class Snapshot(
        val layoutId: String,
        val mode: String,
        val keys: List<KeyRect>,
        val width: Double,
        val height: Double,
    ) {
        fun toParams(sessionId: String?): JSONObject {
            val arr = JSONArray()
            for (k in keys) {
                arr.put(
                    JSONObject().put("id", k.id).put("label", k.label)
                        .put("x", k.x).put("y", k.y).put("w", k.w).put("h", k.h),
                )
            }
            val o = JSONObject()
            if (sessionId != null) o.put("session_id", sessionId)
            return o.put("layout_id", layoutId).put("mode", mode).put("keys", arr)
                .put("width", width).put("height", height)
        }
    }

    /** コアが QWERTY として扱う最小のキー数（コア側も 10 個未満のレイアウトは無視する） */
    const val MIN_LETTER_KEYS = 10

    /** グライド入力の対象にする英字キーの最小数（QWERTY のレイアウトだけが満たす） */
    const val MIN_GLIDE_LETTER_KEYS = 20

    private val DIRECTIONS = listOf("up", "down", "left", "right")

    /**
     * コアへ送る内容。英字キーが [MIN_LETTER_KEYS] 個に満たない（12 キーのかな・数字・記号など）か、
     * 絵文字・領域が空のときは null（送らない）。
     * @param bounds キー ID → 測った矩形（測れていないキーは含めない）
     */
    internal fun snapshot(layout: LayoutModel, bounds: Map<String, Bounds>, width: Double, height: Double): Snapshot? {
        if (layout.mode == LayoutMode.EMOJI) return null
        if (!(width > 0.0) || !(height > 0.0) || !width.isFinite() || !height.isFinite()) return null
        val letters = ArrayList<KeyRect>()
        val flicks = ArrayList<KeyRect>()
        for (row in layout.rows) {
            for (key in row.keys) {
                val letter = letterLabel(key) ?: continue
                val b = bounds[key.id] ?: continue
                if (!(b.w > 0.0) || !(b.h > 0.0)) continue
                letters.add(KeyRect(key.id, letter, b.x, b.y, b.w, b.h))
                flicks.addAll(flickRects(key, letter, b))
            }
        }
        if (letters.size < MIN_LETTER_KEYS) return null
        return Snapshot(layout.id, "qwerty", letters + flicks, width, height)
    }

    /**
     * `flick` キーの上下左右のフリック先が非英字 1 文字（数字・記号）のとき、コアへ伝える矩形。
     * 規約: `id = "flick:<up|down|left|right>:<英字>"`、`label` = フリックで出る 1 文字、矩形は元のキーと同じ
     */
    internal fun flickRects(key: LayoutKey, letter: String, b: Bounds): List<KeyRect> {
        val a = key.action as? KeyAction.Flick ?: return emptyList()
        val texts = listOf(a.up, a.down, a.left, a.right)
        val out = ArrayList<KeyRect>()
        for (i in DIRECTIONS.indices) {
            val text = texts[i] ?: continue
            if (text.codePointCount(0, text.length) != 1) continue
            val c = text.codePointAt(0)
            if (c in 0x41..0x5A || c in 0x61..0x7A) continue
            out.add(KeyRect("flick:${DIRECTIONS[i]}:$letter", text, b.x, b.y, b.w, b.h))
        }
        return out
    }

    /** グライド入力の対象のレイアウトか。かなモードの QWERTY（英字 1 文字のキーが [MIN_GLIDE_LETTER_KEYS] 個以上）だけ */
    internal fun supportsGlide(layout: LayoutModel): Boolean {
        if (layout.mode != LayoutMode.KANA) return false
        return layout.rows.sumOf { r -> r.keys.count { letterLabel(it) != null } } >= MIN_GLIDE_LETTER_KEYS
    }

    /**
     * `text` キー（`flick` キーは中央の文字、無ければ `label`）の文字が英字 1 文字ならその小文字。
     * シフト時の表示には依存しない
     */
    internal fun letterLabel(key: LayoutKey): String? {
        val source = when (val a = key.action) {
            is KeyAction.Text -> a.text.ifEmpty { key.label }
            is KeyAction.Flick -> a.center ?: key.label
            else -> null
        } ?: return null
        if (source.codePointCount(0, source.length) != 1) return null
        val c = source.codePointAt(0)
        return when (c) {
            in 0x61..0x7A -> source
            in 0x41..0x5A -> source.lowercase()
            else -> null
        }
    }
}
