package io.github.ruacoronal.better

import android.app.ActivityManager
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BlurMaskFilter
import android.graphics.Canvas
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PorterDuff
import android.graphics.PorterDuffXfermode
import android.graphics.RectF
import android.graphics.Typeface
import android.net.Uri
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.ensureActive
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sin

enum class Pen { PEN, HIGH, ARROW, BOX, OVAL, TEXT, PIXEL, COVER, STICKER }

/**
 * Bir işaret. Noktalar, çizildiği andaki çerçevenin (`geo`) 0..1 oranlarıdır; fotoğraf sonradan döndürülse de
 * işaret aynı yerin üstünde kalır. `width` çerçevenin kısa kenarına orandır.
 */
data class Ink(val pen: Pen, val pts: List<Pair<Float, Float>>, val color: Int, val width: Float, val geo: Geo, val text: String = "")

data class Recipe(val geo: Geo = Geo(), val look: Look = Look(), val filter: Int = 0, val amount: Float = 1f, val inks: List<Ink> = emptyList()) {
    val none get() = this == Recipe() || geo.none && inks.isEmpty() && tone.none
    val tone get() = if (filter == 0) look else look + FILTERS[filter].look.part(amount)
}

private fun Matrix.of(m: FloatArray) = apply { setValues(floatArrayOf(m[0], m[1], m[2], m[3], m[4], m[5], 0f, 0f, 1f)) }

/** Tarifin sonucunu üretir. `side`: çıktının en uzun kenarı en çok bu kadar olur. `crop` kapalıysa bütün çerçeve verilir. */
suspend fun render(src: Bitmap, q: Recipe, side: Int = Int.MAX_VALUE, crop: Boolean = true): Bitmap {
    val w = src.width.toFloat()
    val h = src.height.toFloat()
    val (fw, fh) = q.geo.frame(w, h)
    val g = if (crop) q.geo else q.geo.copy(l = 0f, t = 0f, r = 1f, b = 1f)
    val cw = (g.r - g.l) * fw
    val ch = (g.b - g.t) * fh
    val k = min(1f, side / max(cw, ch))
    val ow = max(1, (cw * k).roundToInt())
    val oh = max(1, (ch * k).roundToInt())
    val out = Bitmap.createBitmap(ow, oh, Bitmap.Config.ARGB_8888)
    out.setHasAlpha(src.hasAlpha())
    // Çerçeve pikselinden çıktı pikseline.
    val view = floatArrayOf(ow / cw, 0f, -g.l * fw * ow / cw, 0f, oh / ch, -g.t * fh * oh / ch)
    val now = q.geo.matrix(w, h)
    val c = Canvas(out)
    c.drawBitmap(src, Matrix().of(mul(view, now)), Paint(Paint.FILTER_BITMAP_FLAG))
    val t = q.tone
    if (!t.none) tone(out, t)
    if (q.inks.isEmpty()) return out
    fun to(i: Ink) = mul(view, mul(now, inv(i.geo.matrix(w, h))))
    // Önce gizleme: üstüne çizilen işaretler okunur kalır, gizlenen alanın altındaki hiçbir piksel çıktıya geçmez.
    if (q.inks.any { it.pen == Pen.PIXEL }) {
        val s = coarse(out)
        for (i in q.inks) if (i.pen == Pen.PIXEL) {
            val p = Path().apply { addRect(rect(i, w, h), Path.Direction.CW); transform(Matrix().of(to(i))) }
            c.save()
            c.clipPath(p)
            c.drawBitmap(s, null, RectF(0f, 0f, ow.toFloat(), oh.toFloat()), Paint().apply { isFilterBitmap = false })
            c.restore()
        }
        s.recycle()
    }
    for (i in q.inks) if (i.pen != Pen.PIXEL) { c.save(); c.concat(Matrix().of(to(i))); draw(c, i, w, h); c.restore() }
    return out
}

/** Uzun kenarda 36 hücre kalana dek ortalama alır. Bu kadar az bilgiden yüz, plaka ya da yazı geri çıkarılamaz. */
private fun coarse(b: Bitmap): Bitmap {
    var s = b
    while (max(s.width, s.height) > 72) {
        val n = Bitmap.createScaledBitmap(s, max(1, s.width / 2), max(1, s.height / 2), true)
        if (s !== b) s.recycle()
        s = n
    }
    val k = 36f / max(s.width, s.height)
    val n = if (k < 1f) Bitmap.createScaledBitmap(s, max(1, (s.width * k).roundToInt()), max(1, (s.height * k).roundToInt()), true) else s
    if (n !== s && s !== b) s.recycle()
    return if (n === b) b.copy(Bitmap.Config.ARGB_8888, false) else n
}

fun rect(i: Ink, w: Float, h: Float): RectF {
    val (fw, fh) = i.geo.frame(w, h)
    val a = i.pts.first()
    val b = i.pts.last()
    return RectF(min(a.first, b.first) * fw, min(a.second, b.second) * fh, max(a.first, b.first) * fw, max(a.second, b.second) * fh)
}

/** İşaretin kapladığı alan, kendi çerçevesinin 0..1 oranlarıyla; seçmek ve taşımak için. */
fun bounds(i: Ink, w: Float, h: Float): RectF {
    val (fw, fh) = i.geo.frame(w, h)
    if (i.pen == Pen.TEXT) {
        val p = textPaint(i, min(fw, fh))
        val l = i.text.lines()
        val x = i.pts[0].first * fw
        val y = i.pts[0].second * fh
        val m = l.maxOf { p.measureText(it) }
        return RectF((x - m / 2) / fw, y / fh, (x + m / 2) / fw, (y + p.fontSpacing * l.size) / fh)
    }
    if (i.pen == Pen.STICKER) return stamp(i, fw, fh).let { RectF(it.left / fw, it.top / fh, it.right / fw, it.bottom / fh) }
    return RectF(i.pts.minOf { it.first }, i.pts.minOf { it.second }, i.pts.maxOf { it.first }, i.pts.maxOf { it.second })
}

/** Son kullanılan sticker görüntüleri. Dosya silinse de açık düzenlemede kalır. */
private val stamps = android.util.LruCache<String, Bitmap>(8)
private fun stampOf(path: String): Bitmap? = stamps[path] ?: android.graphics.BitmapFactory.decodeFile(path)?.also { stamps.put(path, it) }
/** Sticker'ın çerçevedeki yeri, piksel. */
private fun stamp(i: Ink, fw: Float, fh: Float): RectF {
    val b = stampOf(i.text)
    val s = i.width * min(fw, fh) * 28
    val ar = if (b == null) 1f else b.width / b.height.toFloat()
    val w = if (ar > 1) s else s * ar
    val h = if (ar > 1) s / ar else s
    val x = i.pts[0].first * fw
    val y = i.pts[0].second * fh
    return RectF(x - w / 2, y - h / 2, x + w / 2, y + h / 2)
}

private var face: Typeface? = null
fun inkFont(c: Context) { if (face == null) face = Typeface.create(c.resources.getFont(R.font.inter), 700, false) }

private fun textPaint(i: Ink, m: Float) = Paint(Paint.ANTI_ALIAS_FLAG).apply { textSize = i.width * m * 5f; typeface = face; color = i.color; textAlign = Paint.Align.CENTER }

private fun draw(c: Canvas, i: Ink, w: Float, h: Float) {
    val (fw, fh) = i.geo.frame(w, h)
    val m = min(fw, fh)
    val p = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = i.color; style = Paint.Style.STROKE; strokeWidth = i.width * m; strokeCap = Paint.Cap.ROUND; strokeJoin = Paint.Join.ROUND }
    val v = i.pts.map { it.first * fw to it.second * fh }
    when (i.pen) {
        Pen.PEN, Pen.HIGH -> {
            if (i.pen == Pen.HIGH) { p.strokeWidth *= 4; p.strokeCap = Paint.Cap.SQUARE; p.alpha = 105; p.xfermode = PorterDuffXfermode(PorterDuff.Mode.MULTIPLY) }
            val t = Path()
            t.moveTo(v[0].first, v[0].second)
            if (v.size == 1) t.lineTo(v[0].first + .1f, v[0].second)
            for (n in 1 until v.size) t.quadTo(v[n - 1].first, v[n - 1].second, (v[n - 1].first + v[n].first) / 2, (v[n - 1].second + v[n].second) / 2)
            t.lineTo(v.last().first, v.last().second)
            c.drawPath(t, p)
        }
        Pen.BOX -> { val r = rect(i, w, h); c.drawRoundRect(r, p.strokeWidth, p.strokeWidth, p) }
        Pen.OVAL -> c.drawOval(rect(i, w, h), p)
        Pen.COVER -> { p.style = Paint.Style.FILL; p.alpha = 255; c.drawRect(rect(i, w, h), p) }
        Pen.ARROW -> {
            val (ax, ay) = v.first()
            val (bx, by) = v.last()
            val a = atan2(by - ay, bx - ax)
            val s = min(p.strokeWidth * 4.5f, kotlin.math.hypot(bx - ax, by - ay) * 0.6f)
            c.drawLine(ax, ay, bx - s * 0.7f * cos(a), by - s * 0.7f * sin(a), p)
            val t = Path().apply { moveTo(bx, by); for (d in listOf(2.65f, -2.65f)) lineTo(bx + s * cos(a + d), by + s * sin(a + d)); close() }
            p.style = Paint.Style.FILL_AND_STROKE; p.strokeWidth *= 0.4f
            c.drawPath(t, p)
        }
        Pen.TEXT -> {
            val t = textPaint(i, m)
            val dark = (android.graphics.Color.luminance(i.color) > 0.5f)
            val y0 = v[0].second - t.fontMetrics.ascent
            for ((n, l) in i.text.lines().withIndex()) {
                val y = y0 + n * t.fontSpacing
                // Her zeminde okunsun diye karşıt renkte yumuşak gölge.
                val s = Paint(t).apply { color = if (dark) 0xB0000000.toInt() else 0xB0FFFFFF.toInt(); maskFilter = BlurMaskFilter(max(1f, t.textSize * 0.08f), BlurMaskFilter.Blur.NORMAL) }
                c.drawText(l, v[0].first, y, s)
                c.drawText(l, v[0].first, y, t)
            }
        }
        Pen.STICKER -> stampOf(i.text)?.let { c.drawBitmap(it, null, stamp(i, fw, fh), Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG)) }
        Pen.PIXEL -> {}
    }
}

private const val STRIP = 128

private suspend fun tone(b: Bitmap, l: Look) = coroutineScope {
    val w = b.width
    val h = b.height
    val f = Tone(l)
    if (l.copy(sharp = 0) != Look()) {
        val n = Runtime.getRuntime().availableProcessors().coerceIn(2, 6)
        (0 until n).map { t ->
            async(Dispatchers.Default) {
                val px = IntArray(w * STRIP)
                for (y in t * STRIP until h step STRIP * n) {
                    ensureActive()
                    val r = min(STRIP, h - y)
                    b.getPixels(px, 0, w, 0, y, w, r)
                    f.run(px, w, r, y, w, h)
                    b.setPixels(px, 0, w, 0, y, w, r)
                }
            }
        }.awaitAll()
    }
    if (l.sharp > 0) {
        // Şeritlerin komşu satırları, üstlerine yazılmadan önceki halleriyle kullanılır.
        var above = IntArray(w).also { b.getPixels(it, 0, w, 0, 0, w, 1) }
        val px = IntArray(w * (STRIP + 2))
        for (y in 0 until h step STRIP) {
            ensureActive()
            val r = min(STRIP, h - y)
            above.copyInto(px)
            b.getPixels(px, w, w, 0, y, w, r)
            b.getPixels(px, w * (r + 1), w, 0, min(y + r, h - 1), w, 1)
            above = px.copyOfRange(w * r, w * (r + 1))
            b.setPixels(sharpen(px, w, r, l.sharp), 0, w, 0, y, w, r)
        }
    }
}

/** Düzenlenen dosya: galeriden ya da başka uygulamadan gelmiş olabilir. */
class EditSrc(val uri: Uri, val name: String, val dir: String, val mime: String, val taken: Long)

/** Telefonun belleğine rahat sığan en büyük kenar. Düzenleme iki tam boy görüntü tutar. */
fun roomFor(c: Context, w: Int, h: Int): Int {
    val i = ActivityManager.MemoryInfo().also { c.getSystemService(ActivityManager::class.java).getMemoryInfo(it) }
    val can = (i.availMem - i.threshold).coerceAtLeast(64L shl 20) / 2 / 8
    val px = w.toLong() * h
    return if (px <= can) max(w, h) else (max(w, h) * kotlin.math.sqrt(can.toDouble() / px)).toInt()
}

fun Model.saveEdit(s: EditSrc, q: Recipe) = run(tr("Kaydediliyor", "Saving")) { tell ->
    if (!q.tone.none) copied = Recipe(look = q.look, filter = q.filter, amount = q.amount)
    val (cut, side) = keepEdit(s, q, tell)
    note = if (cut) tr("Kopya kaydedildi. Bellek yetmediği için boyutu küçültüldü: ", "Copy saved. It was resized because of limited memory: ") + side + " px" else tr("Yeni kopya kaydedildi, özgün fotoğraf değişmedi.", "Saved as a new copy; the original did not change.")
}

/** Kopyalanan renk ayarlarını birçok fotoğrafa uygular; her biri yeni kopyadır. */
fun Model.pasteEdit(v: List<Shot>, q: Recipe) = run(tr("Düzenleme uygulanıyor", "Applying edits")) { tell ->
    var bad = 0
    for ((i, s) in v.withIndex()) {
        try { keepEdit(EditSrc(s.uri, s.name, s.dir, s.mime, s.taken), q) {} } catch (e: kotlinx.coroutines.CancellationException) { throw e } catch (e: Throwable) { bad++ }
        tell((i + 1f) / v.size)
    }
    val n = v.size - bad
    note = trn(n, "%d kopya kaydedildi", "%d copy saved", "%d copies saved") + if (bad > 0) ". " + trn(bad, "%d fotoğraf açılamadı.", "%d photo could not be opened.", "%d photos could not be opened.") else ""
}

/** Düzenlenmiş kopyayı kaydeder. Bellek yetmeyip küçültüldüyse ilk değer true, ikincisi yeni kenardır. */
private suspend fun Model.keepEdit(s: EditSrc, q: Recipe, tell: (Float) -> Unit): Pair<Boolean, Int> {
    val c = getApplication<App>()
    inkFont(c)
    val size = android.graphics.ImageDecoder.createSource(c.contentResolver, s.uri).let { x ->
        var r = 0 to 0
        runCatching { android.graphics.ImageDecoder.decodeDrawable(x) { d, i, _ -> r = i.size.width to i.size.height; d.setTargetSampleSize(64) } }
        r
    }
    val full = max(size.first, size.second)
    val side = if (full > 0) roomFor(c, size.first, size.second) else 4096
    val src = decode(c, s.uri, side)
    tell(0.3f)
    val out = render(src, q)
    src.recycle()
    tell(0.7f)
    val png = s.mime == "image/png" || out.hasAlpha()
    val mime = if (png) "image/png" else "image/jpeg"
    save(c, false, stem(s.name) + tr("-düzenlenmiş", "-edited") + if (png) ".png" else ".jpg", s.dir, mime, s.taken) { u ->
        c.contentResolver.openOutputStream(u)!!.use { out.write(it, mime, 95) }
        copyExif(c, exif(c, s.uri), u)
        if (exif(c, u)?.getAttribute(androidx.exifinterface.media.ExifInterface.TAG_DATETIME_ORIGINAL) == null) stampDate(c, u, s.taken)
    }
    out.recycle()
    return (full > side) to side
}
