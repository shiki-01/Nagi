package com.shiki01.nagi

/**
 * ダウンロードできるスタイル変換モデル（Qwen2.5-Instruct の GGUF。`core/datafetch/src/model.rs` と同じ URL・SHA-256）。
 * 置き場は変換モデルと同じ `models/` だが、変換モデルの一覧・選択には混ぜない（[ModelStore.list] が除外する）。
 * サイズは表示と空き容量の確認用の概算で、整合性は SHA-256 で確かめる。android.* に依存しない。
 */
internal object StyleModelCatalog {
    val CATALOG: List<ModelSource> = listOf(
        ModelSource(
            id = "qwen2.5-1.5b",
            label = "Qwen2.5-1.5B（標準）",
            fileName = "qwen2.5-1.5b-instruct-q4_k_m.gguf",
            url = "https://huggingface.co/Qwen/Qwen2.5-1.5B-Instruct-GGUF/resolve/main/" +
                "qwen2.5-1.5b-instruct-q4_k_m.gguf",
            pageUrl = "https://huggingface.co/Qwen/Qwen2.5-1.5B-Instruct-GGUF",
            sizeBytes = 1_117_320_736L,
            sha256 = "6a1a2eb6d15622bf3c96857206351ba97e1af16c30d7a74ee38970e434e9407e",
        ),
        ModelSource(
            id = "qwen2.5-0.5b",
            label = "Qwen2.5-0.5B（軽量）",
            fileName = "qwen2.5-0.5b-instruct-q4_k_m.gguf",
            url = "https://huggingface.co/Qwen/Qwen2.5-0.5B-Instruct-GGUF/resolve/main/" +
                "qwen2.5-0.5b-instruct-q4_k_m.gguf",
            pageUrl = "https://huggingface.co/Qwen/Qwen2.5-0.5B-Instruct-GGUF",
            sizeBytes = 491_400_032L,
            sha256 = "74a4da8c9fdbcd15bd1f6d01d621410d31c6fc00986f5eb687824e7b93d7a9db",
        ),
    )

    /** カタログのスタイル変換モデルのファイル名か（大文字小文字は区別しない） */
    fun isStyleModel(fileName: String): Boolean = CATALOG.any { it.fileName.equals(fileName, ignoreCase = true) }
}
