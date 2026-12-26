package com.shiki01.nagi.tabs

import android.app.AlertDialog
import android.content.Context
import android.os.Handler
import android.os.Looper
import android.text.Editable
import android.text.TextWatcher
import android.view.Gravity
import android.view.ViewGroup
import android.widget.Button
import android.widget.LinearLayout
import android.widget.ScrollView
import com.shiki01.nagi.NagiRuntime
import com.shiki01.nagi.cText
import com.shiki01.nagi.cTextSecondary
import com.shiki01.nagi.dp
import com.shiki01.nagi.inputField
import com.shiki01.nagi.textOf
import com.shiki01.nagi.toast
import org.json.JSONObject

/**
 * 学習済みの語の確認・個別削除ダイアログ。入力した内容が画面に出るため、利用者が開いたときだけ
 * `list_learned_words` を呼び、閉じたら一覧は手元に残さない。
 */
internal fun Context.showLearnedWordsDialog() {
    val ctx = this
    val app = applicationContext
    val pageSize = 50
    val main = Handler(Looper.getMainLooper())

    val query = inputField("読み・表記で検索")
    val meta = textOf("", 12f, cTextSecondary)
    val list = LinearLayout(ctx).apply { orientation = LinearLayout.VERTICAL }
    val more = Button(ctx).apply { text = "さらに読み込む"; visibility = android.view.View.GONE }
    val body = LinearLayout(ctx).apply {
        orientation = LinearLayout.VERTICAL
        setPadding(dp(20), dp(8), dp(20), 0)
        addView(textOf("入力した内容が表示されます。周りに人がいないときに開いてください。", 12f, cTextSecondary))
        addView(query)
        addView(meta)
        addView(ScrollView(ctx).apply {
            addView(list)
        }, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(320)))
        addView(more)
    }

    var shown = 0
    var total = 0
    var generation = 0

    fun addRow(reading: String, surface: String, count: Int, onForget: () -> Unit) {
        val texts = LinearLayout(ctx).apply {
            orientation = LinearLayout.VERTICAL
            addView(textOf(surface, 15f, cText))
            addView(textOf("$reading ・ $count 回", 12f, cTextSecondary))
        }
        val del = Button(ctx).apply { text = "削除"; setOnClickListener { onForget() } }
        list.addView(LinearLayout(ctx).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            addView(texts, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
            addView(del)
        })
    }

    fun load(append: Boolean) {
        val mine = ++generation
        val q = query.text.toString().trim()
        val params = JSONObject().put("offset", if (append) shown else 0).put("limit", pageSize)
        if (q.isNotEmpty()) params.put("query", q)
        NagiRuntime.get(app).call("list_learned_words", params) { r ->
            if (mine != generation) return@call
            if (r == null) {
                app.toast("学習済みの語を取得できませんでした（コアが応答しません）")
                return@call
            }
            if (!append) {
                list.removeAllViews()
                shown = 0
            }
            total = r.optInt("total")
            val items = r.optJSONArray("items")
            for (i in 0 until (items?.length() ?: 0)) {
                val o = items!!.getJSONObject(i)
                val reading = o.optString("reading")
                val surface = o.optString("surface")
                addRow(reading, surface, o.optInt("count")) {
                    val p = JSONObject().put("reading", reading).put("surface", surface)
                    NagiRuntime.get(app).call("forget_learned_word", p) { res ->
                        if (res == null) app.toast("削除できませんでした（コアが応答しません）") else load(false)
                    }
                }
                shown++
            }
            meta.text = "$total 件"
            more.visibility = if (shown < total) android.view.View.VISIBLE else android.view.View.GONE
            if (total == 0) meta.text = if (q.isEmpty()) "学習した語はありません" else "該当する語はありません"
        }
    }

    var pending: Runnable? = null
    query.addTextChangedListener(object : TextWatcher {
        override fun beforeTextChanged(s: CharSequence?, st: Int, c: Int, a: Int) {}
        override fun onTextChanged(s: CharSequence?, st: Int, b: Int, c: Int) {}
        override fun afterTextChanged(s: Editable?) {
            pending?.let { main.removeCallbacks(it) }
            pending = Runnable { load(false) }.also { main.postDelayed(it, 250) }
        }
    })
    more.setOnClickListener { load(true) }

    AlertDialog.Builder(ctx)
        .setTitle("学習済みの語")
        .setView(body)
        .setPositiveButton("閉じる", null)
        .setOnDismissListener {
            // 閉じた後に、待機中の検索や通信中の応答で語が再格納されないようにする
            pending?.let { main.removeCallbacks(it) }
            generation++
            list.removeAllViews()
        }
        .show()
    load(false)
}
