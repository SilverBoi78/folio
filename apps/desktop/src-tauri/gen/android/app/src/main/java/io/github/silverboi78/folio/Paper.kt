package io.github.silverboi78.folio

import android.os.Bundle
import android.os.CancellationSignal
import android.os.ParcelFileDescriptor
import android.print.PageRange
import android.print.PrintAttributes
import android.print.PrintDocumentAdapter

class Paper(private val page: PrintDocumentAdapter, private val done: () -> Unit) : PrintDocumentAdapter() {
  override fun onStart() = page.onStart()

  override fun onLayout(
    before: PrintAttributes?,
    after: PrintAttributes,
    cancel: CancellationSignal?,
    callback: LayoutResultCallback,
    extras: Bundle?,
  ) = page.onLayout(before, after, cancel, callback, extras)

  override fun onWrite(
    pages: Array<out PageRange>,
    target: ParcelFileDescriptor,
    cancel: CancellationSignal?,
    callback: WriteResultCallback,
  ) = page.onWrite(pages, target, cancel, callback)

  override fun onFinish() {
    page.onFinish()
    done()
  }
}
