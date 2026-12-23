package io.github.ruacoronal.better

import android.content.Context
import android.graphics.Bitmap
import android.graphics.PointF
import android.media.MediaMetadataRetriever
import android.net.Uri
import android.provider.MediaStore
import androidx.exifinterface.media.ExifInterface
import com.google.android.gms.tasks.Tasks
import com.google.mlkit.vision.common.InputImage
import com.google.mlkit.vision.label.ImageLabeling
import com.google.mlkit.vision.label.defaults.ImageLabelerOptions
import com.google.mlkit.vision.text.Text
import com.google.mlkit.vision.text.TextRecognition
import com.google.mlkit.vision.text.latin.TextRecognizerOptions
import org.tensorflow.lite.Interpreter
import java.io.File
import java.io.IOException
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.TimeUnit
import kotlin.math.max

// Tanıma modelleri uygulamanın içindedir ve telefonda çalışır; uygulamanın internet izni yoktur.

/** Aranabilir biçim: sadeleştirilmiş, her sözcüğün başında tek boşluk. */
fun lookText(s: String): String = fold(s).split(Regex("[^\\p{L}\\p{N}]+")).filter { it.isNotEmpty() }.joinToString("") { " $it" }

val Seen.look: String get() {
    val t = things.split('|').filter { it.isNotEmpty() }.flatMap { listOf(thingName(it, true), thingName(it, false)) }
    val p = if (place.isEmpty()) emptyList() else listOf(place, placeName(place, false))
    return lookText((t + p + words).joinToString(" "))
}

/** Galeri taraması: bir öğenin nesnelerini, yazısını, yerini ve türünü çıkarır. */
class Eye(private val c: Context) {
    private val labels = lazy { ImageLabeling.getClient(ImageLabelerOptions.Builder().setConfidenceThreshold(0.62f).build()) }
    private val text = lazy { TextRecognition.getClient(TextRecognizerOptions.DEFAULT_OPTIONS) }

    /** Son başarılı tanımadan beri tanıyıcının hata verdiği öğeler. Çoğalırsa sorun dosyada değil, tanıyıcıdadır. */
    val failed = HashSet<Long>()

    fun see(s: Shot): Seen {
        var things = emptyList<String>()
        var words = ""
        var flags = 0
        var place = ""
        // Bozuk ya da desteklenmeyen dosya boş kayıtla geçilir; değişmedikçe her açılışta yeniden denenmez.
        if (s.video) runCatching { video(s) }.getOrNull()?.let { (f, p) -> flags = f; place = p }
        else {
            runCatching { exif(c, s.uri) }.getOrNull()?.let { e ->
                e.latLong?.let { place = placeOf(it[0], it[1])?.tr ?: "" }
                if ((e.getAttribute(ExifInterface.TAG_LENS_MODEL) ?: "").contains("front", true) || s.name.contains("selfie", true)) flags = flags or Flag.SELFIE
                if (motion(e, s.size) > 0) flags = flags or Flag.MOTION
            }
            if (!s.gif) runCatching { decode(c, s.uri, 1280) }.getOrNull()?.let { b ->
                try {
                    val i = InputImage.fromBitmap(b, 0)
                    things = Tasks.await(labels.value.process(i), 20, TimeUnit.SECONDS).sortedByDescending { it.confidence }.mapNotNull { thingKey(it.text) }.distinct().take(8)
                    words = Tasks.await(text.value.process(i), 30, TimeUnit.SECONDS).text.trim().take(3000)
                    flags = flags or textFlags(words)
                    failed.clear()
                } catch (x: InterruptedException) { throw x } catch (x: Throwable) {
                    android.util.Log.w("Better", "tanıma: ${s.id}", x)
                    failed += s.id
                }
                val small = if (max(b.width, b.height) > 900) Bitmap.createScaledBitmap(b, b.width * 2 / 3, b.height * 2 / 3, true) else b
                if (runCatching { readCode(small).isNotEmpty() }.getOrDefault(false)) flags = flags or Flag.CODE
            }
        }
        return Seen(s.id, s.stamp, things.joinToString("|"), words, place, flags)
    }

    private fun video(s: Shot): Pair<Int, String> = MediaMetadataRetriever().use { r ->
        runCatching { r.setDataSource(c, MediaStore.setRequireOriginal(s.uri)) }.getOrElse { r.setDataSource(c, s.uri) }
        val fps = r.extractMetadata(MediaMetadataRetriever.METADATA_KEY_CAPTURE_FRAMERATE)?.toFloatOrNull() ?: 0f
        val at = r.extractMetadata(MediaMetadataRetriever.METADATA_KEY_LOCATION)?.let { Regex("""([+-]\d+\.?\d*)([+-]\d+\.?\d*)""").find(it) }
        (if (fps >= 100) Flag.SLOW else 0) to (at?.let { placeOf(it.groupValues[1].toDouble(), it.groupValues[2].toDouble())?.tr } ?: "")
    }

    fun close() {
        if (labels.isInitialized()) labels.value.close()
        if (text.isInitialized()) text.value.close()
    }
}

// ---- Hareketli fotoğraf ----

private fun motion(e: ExifInterface, size: Long): Long = e.getAttributeBytes(ExifInterface.TAG_XMP)?.let { motionLength(String(it, Charsets.UTF_8)) }?.takeIf { it in 1 until size } ?: 0

/** Hareketli fotoğrafın içindeki videoyu ayrı bir dosyaya çıkarır; yoksa null. */
fun motionVideo(c: Context, s: Shot): File? {
    val n = exif(c, s.uri)?.let { motion(it, s.size) } ?: return null
    if (n <= 0) return null
    val f = File(File(c.cacheDir, "canli").apply { mkdirs() }, "${s.id}-${s.stamp}.mp4")
    if (f.length() == n) return f
    f.parentFile!!.listFiles()?.forEach { it.delete() }
    c.contentResolver.openFileDescriptor(s.uri, "r")!!.use { d ->
        java.io.FileInputStream(d.fileDescriptor).channel.use { a ->
            a.position(a.size() - n)
            val head = java.nio.ByteBuffer.allocate(12)
            a.read(head)
            // MP4'ün ilk kutusu "ftyp" değilse boy bilgisi yanlıştır.
            if (String(head.array(), 4, 4, Charsets.US_ASCII) != "ftyp") return null
            val part = File(f.path + ".yarim")
            java.io.FileOutputStream(part).channel.use { o -> var at = a.size() - n; while (at < a.size()) { val k = a.transferTo(at, a.size() - at, o); if (k <= 0) throw IOException("read"); at += k } }
            if (!part.renameTo(f)) throw IOException("rename")
        }
    }
    return f
}

// ---- Yazı ----

/** Ekranda seçilebilen tek sözcük. Köşeler görüntünün 0..1 oranlarıdır; eğik yazıda dörtgen de eğiktir. */
class Word(val text: String, val line: Int, val box: List<PointF>)

/** Fotoğraftaki yazıyı okuma sırasıyla, sözcük sözcük çıkarır. */
fun readWords(c: Context, u: Uri): List<Word> {
    val b = decode(c, u, 3000)
    return readWords(b)
}
fun readWords(b: Bitmap): List<Word> {
    val r = TextRecognition.getClient(TextRecognizerOptions.DEFAULT_OPTIONS)
    try {
        val t: Text = Tasks.await(r.process(InputImage.fromBitmap(b, 0)), 60, TimeUnit.SECONDS)
        val out = ArrayList<Word>()
        var n = 0
        for (k in t.textBlocks) for (l in k.lines) {
            for (e in l.elements) e.cornerPoints?.let { q -> out += Word(e.text, n, q.map { PointF(it.x / b.width.toFloat(), it.y / b.height.toFloat()) }) }
            n++
        }
        return out
    } finally { r.close() }
}

/** Seçilen sözcüklerin yazısı; satırlar korunur. */
fun joined(v: List<Word>, on: (Int) -> Boolean = { true }): String {
    val b = StringBuilder()
    var line = -1
    for ((i, w) in v.withIndex()) if (on(i)) {
        if (b.isNotEmpty()) b.append(if (w.line == line) ' ' else '\n')
        b.append(w.text)
        line = w.line
    }
    return b.toString()
}

// ---- Nesneyi ayırma ----

/** Kesilmiş nesne: saydam zeminli görüntü ve fotoğraftaki yeri (0..1). */
class Lifted(val pic: Bitmap, val l: Float, val t: Float, val r: Float, val b: Float)

private const val SIDE = 512

/**
 * `x,y` (0..1) noktasındaki nesneyi arka plandan ayırır; belirgin bir nesne yoksa null.
 * Model 512×512 boyutunda dört kanal ister: 0..1 arası renkler ve dokunulan yerde 1 olan bir kanal. Çıkışı, her noktanın nesneye ait olma olasılığıdır.
 */
fun lift(c: Context, b: Bitmap, x: Float, y: Float): Lifted? {
    val raw = c.assets.open("magic_touch.tflite").use { it.readBytes() }
    val model = ByteBuffer.allocateDirect(raw.size).order(ByteOrder.nativeOrder()).put(raw)
    val src = if (b.config == Bitmap.Config.ARGB_8888) b else b.copy(Bitmap.Config.ARGB_8888, false)
    val small = Bitmap.createScaledBitmap(src, SIDE, SIDE, true)
    val v = IntArray(SIDE * SIDE).also { small.getPixels(it, 0, SIDE, 0, 0, SIDE, SIDE) }
    val input = ByteBuffer.allocateDirect(SIDE * SIDE * 16).order(ByteOrder.nativeOrder())
    val tx = (x * SIDE).toInt().coerceIn(0, SIDE - 1)
    val ty = (y * SIDE).toInt().coerceIn(0, SIDE - 1)
    for ((i, q) in v.withIndex()) {
        val dx = i % SIDE - tx
        val dy = i / SIDE - ty
        input.putFloat((q shr 16 and 255) / 255f).putFloat((q shr 8 and 255) / 255f).putFloat((q and 255) / 255f).putFloat(if (dx * dx + dy * dy <= 9) 1f else 0f)
    }
    input.rewind()
    val output = ByteBuffer.allocateDirect(SIDE * SIDE * 4).order(ByteOrder.nativeOrder())
    Interpreter(model, Interpreter.Options().setNumThreads(4)).use { it.run(input, output) }
    output.rewind()
    val p = FloatArray(SIDE * SIDE).also { output.asFloatBuffer().get(it) }
    val w = SIDE
    val h = SIDE
    run {
        val k = cutOut(p, w, h, tx, ty) ?: return null
        // Maske fotoğraftan küçük olabilir; kesim fotoğrafın kendi çözünürlüğünde yapılır.
        val fx = src.width / w.toFloat()
        val fy = src.height / h.toFloat()
        val l = (k.l * fx).toInt()
        val t = (k.t * fy).toInt()
        val cw = (k.w * fx).toInt().coerceIn(1, src.width - l)
        val ch = (k.h * fy).toInt().coerceIn(1, src.height - t)
        val px = IntArray(cw * ch)
        src.getPixels(px, 0, cw, l, t, cw, ch)
        fun a(ix: Int, iy: Int) = k.alpha[iy.coerceIn(0, k.h - 1) * k.w + ix.coerceIn(0, k.w - 1)].toInt() and 255
        for (yy in 0 until ch) {
            val v = (yy + .5f) / fy - .5f
            val y0 = kotlin.math.floor(v).toInt()
            val q = v - y0
            for (xx in 0 until cw) {
                val u = (xx + .5f) / fx - .5f
                val x0 = kotlin.math.floor(u).toInt()
                val g = u - x0
                val al = ((a(x0, y0) * (1 - g) + a(x0 + 1, y0) * g) * (1 - q) + (a(x0, y0 + 1) * (1 - g) + a(x0 + 1, y0 + 1) * g) * q).toInt()
                val i = yy * cw + xx
                px[i] = (px[i] and 0xFFFFFF) or (((px[i] ushr 24) * al / 255) shl 24)
            }
        }
        val out = Bitmap.createBitmap(px, cw, ch, Bitmap.Config.ARGB_8888)
        return Lifted(out, l / src.width.toFloat(), t / src.height.toFloat(), (l + cw) / src.width.toFloat(), (t + ch) / src.height.toFloat())
    }
}
