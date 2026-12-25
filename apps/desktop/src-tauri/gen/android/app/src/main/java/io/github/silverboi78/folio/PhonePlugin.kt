package io.github.silverboi78.folio

import android.app.Activity
import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.print.PrintManager
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import android.view.View
import android.webkit.WebView
import androidx.activity.result.ActivityResult
import androidx.core.content.FileProvider
import androidx.core.graphics.Insets
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File
import java.io.IOException
import java.util.Locale
import kotlin.concurrent.thread

private const val KEYBOARD_DELAY_MS = 250L
private const val PHOTO_KEPT_MS = 60L * 60 * 1000
private val USEFUL = setOf("md", "markdown", "png", "jpg", "jpeg", "gif", "webp", "avif")

@InvokeArg
class TokenArgs {
  lateinit var account: String
  var token: String? = null
}

@InvokeArg
class SaveArgs {
  lateinit var name: String
  lateinit var mime: String
  lateinit var path: String
}

@InvokeArg
class PickArgs {
  lateinit var into: String
}

@InvokeArg
class ShareArgs {
  lateinit var title: String
  var text: String? = null
  var mime: String? = null
  var path: String? = null
}

@InvokeArg
class LookArgs {
  var dark = true
  lateinit var color: String
}

@TauriPlugin
class PhonePlugin(private val activity: Activity) : Plugin(activity) {
  private val tokens = Tokens(activity)
  private val arrivals = Arrivals(activity)
  private var webView: WebView? = null
  private var edges = Insets.NONE
  private var background = Color.TRANSPARENT

  override fun load(webView: WebView) {
    this.webView = webView
    val content = activity.findViewById<View>(android.R.id.content)
    ViewCompat.setOnApplyWindowInsetsListener(content) { view, insets ->
      val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
      val keyboard = insets.getInsets(WindowInsetsCompat.Type.ime()).bottom
      view.setPadding(0, 0, 0, keyboard)
      edges = Insets.of(bars.left, bars.top, bars.right, if (keyboard > 0) 0 else bars.bottom)
      showEdges()
      WindowInsetsCompat.CONSUMED
    }
    ViewCompat.requestApplyInsets(content)
    arrivals.note(activity.intent)
    thread { forgetTakenPhotos() }
  }

  override fun onNewIntent(intent: Intent) {
    if (arrivals.note(intent)) {
      webView?.evaluateJavascript("window.dispatchEvent(new Event('folio-arrival'))", null)
    }
  }

  private fun forgetTakenPhotos() {
    val old = System.currentTimeMillis() - PHOTO_KEPT_MS
    activity.getExternalFilesDir(Environment.DIRECTORY_PICTURES)
      ?.listFiles { file -> file.lastModified() < old }
      ?.forEach { it.delete() }
  }

  private fun edgesInPage(): Map<String, Double> {
    val density = activity.resources.displayMetrics.density.toDouble()
    return mapOf(
      "top" to edges.top / density,
      "right" to edges.right / density,
      "bottom" to edges.bottom / density,
      "left" to edges.left / density,
    )
  }

  private fun showEdges() {
    val script = edgesInPage().entries.joinToString("") { (side, size) ->
      "document.documentElement.style.setProperty('--edge-$side','${String.format(Locale.ROOT, "%.2f", size)}px');"
    }
    webView?.evaluateJavascript(script, null)
  }

  @Command
  fun edges(invoke: Invoke) = invoke.resolveObject(edgesInPage())

  @Command
  fun look(invoke: Invoke) {
    val args = invoke.parseArgs(LookArgs::class.java)
    activity.runOnUiThread {
      val window = activity.window
      background = Color.parseColor(args.color)
      window.decorView.setBackgroundColor(background)
      webView?.setBackgroundColor(background)
      WindowCompat.getInsetsController(window, window.decorView).apply {
        isAppearanceLightStatusBars = !args.dark
        isAppearanceLightNavigationBars = !args.dark
      }
      invoke.resolve()
    }
  }

  @Command
  fun keyboard(invoke: Invoke) {
    activity.window.decorView.postDelayed({
      webView?.requestFocus()
      WindowCompat.getInsetsController(activity.window, activity.window.decorView).show(WindowInsetsCompat.Type.ime())
    }, KEYBOARD_DELAY_MS)
    invoke.resolve()
  }

  @Command
  fun readToken(invoke: Invoke) {
    val args = invoke.parseArgs(TokenArgs::class.java)
    attempt(invoke) { JSObject().apply { put("token", tokens.read(args.account)) } }
  }

  @Command
  fun keepToken(invoke: Invoke) {
    val args = invoke.parseArgs(TokenArgs::class.java)
    attempt(invoke) {
      tokens.keep(args.account, args.token.orEmpty())
      null
    }
  }

  @Command
  fun forgetToken(invoke: Invoke) {
    val args = invoke.parseArgs(TokenArgs::class.java)
    attempt(invoke) {
      tokens.forget(args.account)
      null
    }
  }

  @Command
  fun print(invoke: Invoke) {
    activity.runOnUiThread {
      val page = webView
      if (page == null) {
        invoke.reject("the page isn't ready")
      } else {
        val name = page.title.orEmpty().ifBlank { "Folio" }
        val printer = activity.getSystemService(Context.PRINT_SERVICE) as PrintManager
        page.setBackgroundColor(Color.WHITE)
        printer.print(name, Paper(page.createPrintDocumentAdapter(name)) { page.setBackgroundColor(background) }, null)
        invoke.resolve()
      }
    }
  }

  @Command
  fun save(invoke: Invoke) {
    val args = invoke.parseArgs(SaveArgs::class.java)
    val intent = Intent(Intent.ACTION_CREATE_DOCUMENT)
      .addCategory(Intent.CATEGORY_OPENABLE)
      .setType(args.mime)
      .putExtra(Intent.EXTRA_TITLE, args.name)
    open(invoke, intent, "saved")
  }

  @ActivityCallback
  fun saved(invoke: Invoke, result: ActivityResult) {
    val target = chosen(result) ?: return invoke.resolve(JSObject())
    val args = invoke.parseArgs(SaveArgs::class.java)
    inBackground(invoke) {
      val out = activity.contentResolver.openOutputStream(target, "wt") ?: throw IOException("that place can't be written to")
      out.use { File(args.path).inputStream().use { source -> source.copyTo(it) } }
      JSObject().apply { put("name", activity.contentResolver.nameOf(target) ?: args.name) }
    }
  }

  @Command
  fun takeArrival(invoke: Invoke) {
    val into = File(invoke.parseArgs(PickArgs::class.java).into)
    inBackground(invoke) { arrivals.take(into) }
  }

  @Command
  fun share(invoke: Invoke) {
    val args = invoke.parseArgs(ShareArgs::class.java)
    val intent = Intent(Intent.ACTION_SEND).putExtra(Intent.EXTRA_SUBJECT, args.title)
    val path = args.path
    if (path == null) {
      intent.setType("text/plain").putExtra(Intent.EXTRA_TEXT, args.text.orEmpty())
    } else {
      val file = FileProvider.getUriForFile(activity, "${activity.packageName}.fileprovider", File(path))
      intent.setType(args.mime).putExtra(Intent.EXTRA_STREAM, file).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
      intent.clipData = ClipData.newUri(activity.contentResolver, args.title, file)
    }
    activity.runOnUiThread {
      activity.startActivity(Intent.createChooser(intent, null))
      invoke.resolve()
    }
  }

  @Command
  fun installer(invoke: Invoke) {
    attempt(invoke) {
      val packages = activity.packageManager
      val name = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
        packages.getInstallSourceInfo(activity.packageName).installingPackageName
      } else {
        @Suppress("DEPRECATION")
        packages.getInstallerPackageName(activity.packageName)
      }
      JSObject().apply { put("name", name) }
    }
  }

  @Command
  fun pickFolder(invoke: Invoke) = open(invoke, Intent(Intent.ACTION_OPEN_DOCUMENT_TREE), "folderPicked")

  @ActivityCallback
  fun folderPicked(invoke: Invoke, result: ActivityResult) {
    val tree = chosen(result) ?: return invoke.resolve(JSObject())
    val into = File(invoke.parseArgs(PickArgs::class.java).into)
    inBackground(invoke) {
      val root = DocumentsContract.getTreeDocumentId(tree)
      copyFolder(tree, root, into)
      val name = activity.contentResolver.nameOf(DocumentsContract.buildDocumentUriUsingTree(tree, root))
      JSObject().apply { put("name", name ?: "Imported notes") }
    }
  }

  private fun copyFolder(tree: Uri, folder: String, into: File) {
    into.mkdirs()
    val columns = arrayOf(
      Document.COLUMN_DOCUMENT_ID,
      Document.COLUMN_DISPLAY_NAME,
      Document.COLUMN_MIME_TYPE,
      Document.COLUMN_SIZE,
      Document.COLUMN_LAST_MODIFIED,
    )
    val children = DocumentsContract.buildChildDocumentsUriUsingTree(tree, folder)
    activity.contentResolver.query(children, columns, null, null, null)?.use { found ->
      while (found.moveToNext()) {
        val id = found.getString(0)
        val name = found.getString(1).orEmpty()
        if (name.isEmpty() || name.startsWith(".") || name.contains('/')) continue
        val target = File(into, name)
        if (found.getString(2) == Document.MIME_TYPE_DIR) {
          copyFolder(tree, id, target)
        } else if (target.extension.lowercase(Locale.ROOT) in USEFUL && found.getLong(3) <= BIGGEST_FILE) {
          val source = DocumentsContract.buildDocumentUriUsingTree(tree, id)
          activity.contentResolver.openInputStream(source)?.use { from ->
            target.outputStream().use { from.copyTo(it) }
          }
          if (found.getLong(4) > 0) target.setLastModified(found.getLong(4))
        }
      }
    }
  }

  private fun chosen(result: ActivityResult): Uri? =
    if (result.resultCode == Activity.RESULT_OK) result.data?.data else null

  private fun open(invoke: Invoke, intent: Intent, callback: String) {
    try {
      startActivityForResult(invoke, intent, callback)
    } catch (_: android.content.ActivityNotFoundException) {
      invoke.reject("this phone has no app for choosing files")
    }
  }

  private fun inBackground(invoke: Invoke, work: () -> JSObject?) {
    thread { attempt(invoke, work) }
  }

  private fun attempt(invoke: Invoke, work: () -> JSObject?) {
    try {
      val result = work()
      if (result == null) invoke.resolve() else invoke.resolve(result)
    } catch (e: Exception) {
      invoke.reject(e.localizedMessage ?: e.toString())
    }
  }
}
