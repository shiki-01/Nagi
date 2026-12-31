package com.shiki01.nagi

import java.io.ByteArrayOutputStream
import java.io.IOException
import java.util.zip.ZipInputStream

/** ユーザー辞書の取り込みの前処理とエラー表示（Android 依存なし。単体テスト対象） */
internal object UserDictImportHelper {
    private val ZIP_MAGIC = byteArrayOf(0x50, 0x4B, 0x03, 0x04)

    /**
     * 取り込むバイト列を取り出す。Gboard の書き出し（`.zip` の中の `dictionary.txt`）は展開し、
     * それ以外はそのまま返す。展開後が [maxBytes] を超えたら [IOException]
     */
    fun extractImportPayload(bytes: ByteArray, maxBytes: Int = MozcTsv.MAX_IMPORT_BYTES): ByteArray {
        if (bytes.size < 4 || !bytes.copyOfRange(0, 4).contentEquals(ZIP_MAGIC)) return bytes
        var best: ByteArray? = null
        var bestIsDictionary = false
        ZipInputStream(bytes.inputStream()).use { zip ->
            while (true) {
                val entry = zip.nextEntry ?: break
                val name = entry.name
                val base = name.substringAfterLast('/').substringAfterLast('\\')
                val lower = base.lowercase()
                if (entry.isDirectory || name.startsWith("__MACOSX/") || base.startsWith("._")) continue
                val isDictionary = lower == "dictionary.txt"
                if (!isDictionary && !(lower.endsWith(".txt") || lower.endsWith(".tsv"))) continue
                if (best != null && (bestIsDictionary || !isDictionary)) continue
                best = readLimited(zip, maxBytes)
                bestIsDictionary = isDictionary
                if (bestIsDictionary) break
            }
        }
        return best ?: throw IOException("ZIP ファイル内に辞書テキスト（.txt / .tsv）が見つかりません")
    }

    private fun readLimited(zip: ZipInputStream, maxBytes: Int): ByteArray {
        val out = ByteArrayOutputStream()
        val buf = ByteArray(64 * 1024)
        var total = 0
        while (true) {
            val n = zip.read(buf)
            if (n < 0) break
            total += n
            if (total > maxBytes) throw IOException("展開後のファイルが大きすぎます（16MiB まで）")
            out.write(buf, 0, n)
        }
        return out.toByteArray()
    }

    /** 取り込み失敗の説明。[errorMessage] はコアが返した理由（通信自体の失敗なら null） */
    fun formatImportError(errorMessage: String?, maxEntries: Int?): String {
        if (errorMessage.isNullOrBlank()) {
            return "コアと通信できず、取り込めませんでした。\n\n" +
                "ファイルが大きすぎる可能性があります。ファイルを分割するか、アプリを再起動してからもう一度お試しください。"
        }
        val limit = if (maxEntries != null) "\n\n登録できる上限は ${maxEntries} 件です。上限を超える取り込みは、一部だけ入れずに全体を断ります。" else ""
        return "取り込みに失敗しました。\n\n理由: $errorMessage$limit"
    }
}
