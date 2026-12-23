package io.github.ruacoronal.better

import android.app.DatePickerDialog
import android.app.TimePickerDialog
import android.content.Context
import android.graphics.RectF
import android.os.Bundle
import android.os.CancellationSignal
import android.os.ParcelFileDescriptor
import android.print.PageRange
import android.print.PrintAttributes
import android.print.PrintDocumentAdapter
import android.print.PrintDocumentInfo
import android.print.PrintManager
import android.print.pdf.PrintedPdfDocument
import java.io.FileOutputStream
import java.time.Instant
import java.time.LocalDateTime
import java.time.ZoneId
import kotlin.math.min

/** Tarih ve saat sorar, sonucu milisaniye olarak verir. */
fun askDate(c: Context, start: Long, done: (Long) -> Unit) {
    val z = ZoneId.systemDefault()
    val d = Instant.ofEpochMilli(start).atZone(z)
    DatePickerDialog(c, { _, y, m, day ->
        TimePickerDialog(c, { _, h, n -> done(LocalDateTime.of(y, m + 1, day, h, n, d.second).atZone(z).toInstant().toEpochMilli()) }, d.hour, d.minute, android.text.format.DateFormat.is24HourFormat(c)).show()
    }, d.year, d.monthValue - 1, d.dayOfMonth).show()
}

/** Fotoğrafı sayfaya ortalayıp Android'in yazdırma ekranını açar; PDF olarak kaydetmek de oradan yapılır. */
fun printPhoto(c: Context, s: Shot) {
    val a = c.activity() ?: return
    a.getSystemService(PrintManager::class.java).print(s.name, object : PrintDocumentAdapter() {
        private var at: PrintAttributes? = null
        override fun onLayout(old: PrintAttributes?, new: PrintAttributes, k: CancellationSignal, r: LayoutResultCallback, x: Bundle?) {
            at = new
            r.onLayoutFinished(PrintDocumentInfo.Builder(stem(s.name) + ".pdf").setContentType(PrintDocumentInfo.CONTENT_TYPE_PHOTO).setPageCount(1).build(), new != old)
        }
        override fun onWrite(p: Array<out PageRange>, out: ParcelFileDescriptor, k: CancellationSignal, r: WriteResultCallback) {
            Thread {
                try {
                    val b = decode(a, s.uri, 3000)
                    val d = PrintedPdfDocument(a, at!!)
                    val g = d.startPage(0)
                    val q = RectF(g.info.contentRect)
                    val n = min(q.width() / b.width, q.height() / b.height)
                    val w = b.width * n
                    val h = b.height * n
                    g.canvas.drawBitmap(b, null, RectF(q.centerX() - w / 2, q.centerY() - h / 2, q.centerX() + w / 2, q.centerY() + h / 2), android.graphics.Paint(android.graphics.Paint.FILTER_BITMAP_FLAG))
                    d.finishPage(g)
                    FileOutputStream(out.fileDescriptor).use { d.writeTo(it) }
                    d.close()
                    r.onWriteFinished(arrayOf(PageRange.ALL_PAGES))
                } catch (e: Throwable) { r.onWriteFailed(null) }
            }.start()
        }
    }, PrintAttributes.Builder().setMediaSize(if (s.w > s.h) PrintAttributes.MediaSize.ISO_A4.asLandscape() else PrintAttributes.MediaSize.ISO_A4).build())
}
