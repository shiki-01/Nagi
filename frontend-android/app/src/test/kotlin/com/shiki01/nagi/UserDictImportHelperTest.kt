package com.shiki01.nagi

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream

class UserDictImportHelperTest {
    private fun zip(vararg entries: Pair<String, ByteArray>): ByteArray {
        val out = ByteArrayOutputStream()
        ZipOutputStream(out).use { z ->
            for ((name, data) in entries) {
                z.putNextEntry(ZipEntry(name))
                z.write(data)
                z.closeEntry()
            }
        }
        return out.toByteArray()
    }

    private val gboard = "# Gboard Dictionary version:1\nあ\tああ\tja-JP\n".toByteArray()

    @Test
    fun nonZipIsReturnedAsIs() {
        val text = "あ\tア\t名詞\n".toByteArray()
        assertArrayEquals(text, UserDictImportHelper.extractImportPayload(text))
        assertArrayEquals(ByteArray(0), UserDictImportHelper.extractImportPayload(ByteArray(0)))
    }

    @Test
    fun extractsGboardDictionaryAndIgnoresMacosxEntries() {
        val z = zip(
            "__MACOSX/._dictionary.txt" to "junk".toByteArray(),
            "other.txt" to "other".toByteArray(),
            "dictionary.txt" to gboard,
        )
        assertArrayEquals(gboard, UserDictImportHelper.extractImportPayload(z))
    }

    @Test
    fun fallsBackToFirstTxtOrTsv() {
        val tsv = "あ\tア\n".toByteArray()
        val z = zip("readme.md" to "x".toByteArray(), "dir/words.tsv" to tsv)
        assertArrayEquals(tsv, UserDictImportHelper.extractImportPayload(z))
    }

    @Test
    fun zipWithoutDictionaryThrows() {
        val z = zip("image.png" to ByteArray(10), "__MACOSX/a.txt" to "x".toByteArray())
        try {
            UserDictImportHelper.extractImportPayload(z)
            fail("IOException expected")
        } catch (e: IOException) {
            assertTrue(e.message!!.contains("見つかりません"))
        }
    }

    @Test
    fun oversizedExpansionThrows() {
        val z = zip("dictionary.txt" to ByteArray(10_000) { 'a'.code.toByte() })
        try {
            UserDictImportHelper.extractImportPayload(z, maxBytes = 1000)
            fail("IOException expected")
        } catch (e: IOException) {
            assertTrue(e.message!!.contains("大きすぎます"))
        }
    }

    @Test
    fun formatImportErrorPassesCoreReasonWithoutSystemDictClaim() {
        val msg = UserDictImportHelper.formatImportError("形式を判定できません", 10000)
        assertTrue(msg.contains("形式を判定できません"))
        assertFalse(msg.contains("システム辞書"))
        assertFalse(UserDictImportHelper.formatImportError(null, null).contains("システム辞書"))
        assertTrue(UserDictImportHelper.formatImportError(null, null).contains("再起動"))
        assertEquals(false, UserDictImportHelper.formatImportError("x", null).contains("上限"))
    }
}
