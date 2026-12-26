package com.shiki01.nagi

import android.content.Context
import com.shiki01.nagi.core.NagiCore
import java.io.File
import java.util.concurrent.atomic.AtomicBoolean

/** 索引を作り直す必要があるかの判定（純粋関数。端末なしで試せるように切り出している） */
internal object GlideIndexPolicy {
    /** 辞書があり、索引が無いか辞書より古ければ true */
    fun needsBuild(dictExists: Boolean, dictModified: Long, indexExists: Boolean, indexModified: Long): Boolean =
        dictExists && (!indexExists || indexModified < dictModified)
}

/**
 * グライド入力（なぞり入力）の索引 `<data>/dict/nagi-glide.bin` を、辞書（`nagi-dict.bin`）から作る。
 * IME サービスのコアはこのファイルだけを使う（`FLAG_GLIDE_INDEX_FILE_ONLY`）ので、初回のなぞりで
 * 1.3 秒・39MB の構築をサービス内で走らせずに済む。iOS の `GlideIndexBuilder.swift`（H-84）に対応する。
 *
 * 書き出しの一時ファイル→原子的 rename はコアの `nagi_build_glide_index` が行う。
 * 失敗しても例外は投げず、ログに残すだけ（その間グライドは使えないが、ほかの入力には影響しない）。
 */
internal object GlideIndexBuilder {
    private val running = AtomicBoolean(false)

    fun indexFile(ctx: Context): File = File(DataInstaller.dataDir(ctx), "dict/nagi-glide.bin")

    fun needsBuild(ctx: Context): Boolean {
        val dict = DataInstaller.dictFile(ctx)
        val index = indexFile(ctx)
        return GlideIndexPolicy.needsBuild(dict.exists(), dict.lastModified(), index.exists(), index.lastModified())
    }

    /** 設定 `input.glide` がオンで索引が無い・古いときだけ、バックグラウンドで作る（呼び出しスレッドは問わない） */
    fun ensureIfEnabled(ctx: Context) {
        val app = ctx.applicationContext
        NagiRuntime.get(app).call("get_settings") { r ->
            val items = if (r != null) SettingsSchema.parseItems(r) else emptyList()
            if (items.firstOrNull { it.key == "input.glide" }?.value == true) ensure(app)
        }
    }

    /** 索引が無い・辞書より古ければ、専用スレッドで作る。作成中なら何もしない */
    fun ensure(ctx: Context) {
        val app = ctx.applicationContext
        if (!needsBuild(app) || !running.compareAndSet(false, true)) return
        Thread({
            try {
                val dict = DataInstaller.dictFile(app)
                val out = indexFile(app)
                val t0 = System.nanoTime()
                val error = try {
                    NagiCore.nativeBuildGlideIndex(dict.path, out.path)
                } catch (e: Throwable) {
                    e.message ?: e.toString()
                }
                val ms = (System.nanoTime() - t0) / 1_000_000
                DiagLog.event(app, "glide", if (error == null) "index built ${ms}ms" else "index build failed: $error")
            } finally {
                running.set(false)
            }
        }, "nagi-glide-index").start()
    }
}
