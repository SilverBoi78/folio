package io.github.silverboi78.folio

import android.app.Activity
import android.content.ContentResolver
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.ImageDecoder
import android.net.Uri
import android.os.Build
import androidx.core.content.IntentCompat
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import java.io.File

private const val SHORTCUT = "io.github.silverboi78.folio.shortcut."
private const val TAKEN = "folio.taken"
private const val LONGEST_TEXT = 1024 * 1024
private const val JPEG_QUALITY = 90
private val PICTURES = setOf("image/png", "image/jpeg", "image/gif", "image/webp", "image/avif")

class Arrivals(private val activity: Activity) {
  private var waiting: Intent? = null

  fun note(intent: Intent?): Boolean {
    if (intent == null || intent.getBooleanExtra(TAKEN, false)) return false
    if (intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) return false
    val action = intent.action.orEmpty()
    val known = action == Intent.ACTION_SEND || action == Intent.ACTION_SEND_MULTIPLE || action.startsWith(SHORTCUT)
    if (!known) return false
    waiting = Intent(intent)
    intent.putExtra(TAKEN, true)
    return true
  }

  fun take(into: File): JSObject {
    val intent = waiting ?: return JSObject()
    waiting = null
    val action = intent.action.orEmpty()
    if (action.startsWith(SHORTCUT)) {
      return JSObject().apply {
        put("kind", "shortcut")
        put("id", action.removePrefix(SHORTCUT))
      }
    }
    return shared(intent, into)
  }

  private fun shared(intent: Intent, into: File): JSObject {
    val text = StringBuilder(intent.getCharSequenceExtra(Intent.EXTRA_TEXT)?.take(LONGEST_TEXT) ?: "")
    val pictures = JSArray()
    var skipped = 0
    for ((index, uri) in files(intent).withIndex()) {
      val kept = try {
        keep(uri, intent.type, File(into, "$index"), text)
      } catch (_: Exception) {
        null
      }
      when (kept) {
        null -> skipped++
        Kind.TEXT -> {}
        Kind.PICTURE -> pictures.put(
          JSObject().apply {
            put("file", "$index")
            put("name", activity.contentResolver.nameOf(uri).orEmpty().substringBeforeLast('.'))
          },
        )
      }
    }
    val title = intent.getStringExtra(Intent.EXTRA_SUBJECT) ?: intent.getStringExtra(Intent.EXTRA_TITLE)
    return JSObject().apply {
      put("kind", "share")
      put("title", title.orEmpty())
      put("text", text.toString())
      put("pictures", pictures)
      put("skipped", skipped)
    }
  }

  private enum class Kind { TEXT, PICTURE }

  private fun files(intent: Intent): List<Uri> {
    val stream = Intent.EXTRA_STREAM
    val found = if (intent.action == Intent.ACTION_SEND_MULTIPLE) {
      IntentCompat.getParcelableArrayListExtra(intent, stream, Uri::class.java).orEmpty()
    } else {
      listOfNotNull(IntentCompat.getParcelableExtra(intent, stream, Uri::class.java))
    }
    return found.filterNotNull()
  }

  private fun keep(uri: Uri, fallback: String?, target: File, text: StringBuilder): Kind? {
    val resolver = activity.contentResolver
    if (uri.scheme != ContentResolver.SCHEME_CONTENT || uri.authority.orEmpty().startsWith(activity.packageName)) return null
    val type = resolver.getType(uri) ?: fallback.orEmpty()
    if (type.startsWith("text/")) {
      val read = resolver.openInputStream(uri)?.use { String(it.readUpTo(LONGEST_TEXT)) } ?: return null
      if (text.isNotEmpty()) text.append('\n')
      text.append(read)
      return Kind.TEXT
    }
    if (!type.startsWith("image/")) return null
    if (type in PICTURES) {
      resolver.openInputStream(uri)?.use { from -> target.outputStream().use { from.copyTo(it) } } ?: return null
      return Kind.PICTURE.takeIf { target.length() in 1..BIGGEST_FILE }
    }
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.P) return null
    val picture = ImageDecoder.decodeBitmap(ImageDecoder.createSource(resolver, uri)) { decoder, _, _ ->
      decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
    }
    target.outputStream().use { picture.compress(Bitmap.CompressFormat.JPEG, JPEG_QUALITY, it) }
    picture.recycle()
    return Kind.PICTURE
  }
}
