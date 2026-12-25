package io.github.silverboi78.folio

import android.content.ContentResolver
import android.net.Uri
import android.provider.OpenableColumns
import java.io.InputStream

const val BIGGEST_FILE = 25L * 1024 * 1024

fun ContentResolver.nameOf(document: Uri): String? =
  query(document, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
    if (it.moveToFirst()) it.getString(0) else null
  }

fun InputStream.readUpTo(limit: Int): ByteArray {
  val bytes = ByteArray(limit)
  var size = 0
  while (size < limit) {
    val read = read(bytes, size, limit - size)
    if (read < 0) break
    size += read
  }
  return bytes.copyOf(size)
}
