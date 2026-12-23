package io.github.ruacoronal.better

import android.content.ContentUris
import android.content.ContentValues
import android.content.Context
import android.graphics.Bitmap
import android.graphics.ColorSpace
import android.graphics.ImageDecoder
import android.media.MediaCodec
import android.media.MediaExtractor
import android.media.MediaFormat
import android.media.MediaMetadataRetriever
import android.media.MediaMuxer
import android.net.Uri
import android.os.Bundle
import android.provider.MediaStore
import android.provider.MediaStore.Files.FileColumns as C
import androidx.exifinterface.media.ExifInterface
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.nio.ByteBuffer
import kotlin.math.max
import kotlin.math.roundToInt

val Shot.uri: Uri
    get() = ContentUris.withAppendedId(if (video) MediaStore.Video.Media.EXTERNAL_CONTENT_URI else MediaStore.Images.Media.EXTERNAL_CONTENT_URI, id)

/** Telefondaki fotoğraf ve videoları yeniden eskiye okur. `trashed`: yalnızca çöp kutusundakiler. */
fun query(c: Context, trashed: Boolean): List<Shot> {
    val cols = arrayOf(C._ID, C.MEDIA_TYPE, C.DISPLAY_NAME, C.RELATIVE_PATH, C.BUCKET_ID, C.BUCKET_DISPLAY_NAME, "datetaken", C.DATE_MODIFIED, C.SIZE, C.WIDTH, C.HEIGHT, C.ORIENTATION, C.DURATION, C.MIME_TYPE, C.IS_FAVORITE, C.DATE_EXPIRES, C.VOLUME_NAME)
    val args = Bundle().apply {
        putString(android.content.ContentResolver.QUERY_ARG_SQL_SELECTION, "${C.MEDIA_TYPE} IN (${C.MEDIA_TYPE_IMAGE}, ${C.MEDIA_TYPE_VIDEO})")
        putInt(MediaStore.QUERY_ARG_MATCH_TRASHED, if (trashed) MediaStore.MATCH_ONLY else MediaStore.MATCH_EXCLUDE)
    }
    val out = ArrayList<Shot>()
    // Sorgu null dönerse galeri boş sayılmaz: çağıran eski listeyi korur.
    val cur = c.contentResolver.query(MediaStore.Files.getContentUri(MediaStore.VOLUME_EXTERNAL), cols, args, null) ?: throw IOException("MediaStore")
    cur.use { q ->
        while (q.moveToNext()) {
            val stamp = q.getLong(7)
            val turned = q.getInt(11) % 180 != 0
            val w = q.getInt(9)
            val h = q.getInt(10)
            val dir = q.getString(3) ?: ""
            val taken = q.getLong(6)
            out += Shot(
                q.getLong(0), q.getInt(1) == C.MEDIA_TYPE_VIDEO, q.getString(2) ?: "", dir, q.getLong(4),
                q.getString(5) ?: dir.trimEnd('/').substringAfterLast('/'),
                taken.takeIf { it > 0 } ?: (stamp * 1000), q.getLong(8), if (turned) h else w, if (turned) w else h, q.getLong(12),
                q.getString(13) ?: "", q.getInt(14) != 0, stamp, q.getLong(15), q.getString(16) ?: "external_primary", taken > 0,
            )
        }
    }
    return out
}

/** Dosyanın içindeki çekim anı. Saat dilimi yazılmamışsa telefonunki sayılır. */
fun ExifInterface.taken(): Long {
    val t = getAttribute(ExifInterface.TAG_DATETIME_ORIGINAL) ?: getAttribute(ExifInterface.TAG_DATETIME_DIGITIZED) ?: getAttribute(ExifInterface.TAG_DATETIME) ?: return 0
    val zone = (getAttribute(ExifInterface.TAG_OFFSET_TIME_ORIGINAL) ?: getAttribute(ExifInterface.TAG_OFFSET_TIME))?.let { runCatching { java.time.ZoneId.of(it.trim()) }.getOrNull() } ?: java.time.ZoneId.systemDefault()
    return runCatching { java.time.LocalDateTime.parse(t.trim(), java.time.format.DateTimeFormatter.ofPattern("yyyy:MM:dd HH:mm:ss", java.util.Locale.ROOT)).atZone(zone).toInstant().toEpochMilli() }.getOrDefault(0)
        .takeIf { it > 315_532_800_000 } ?: 0 // 1980 öncesi: saati ayarlanmamış makine
}

/** Görüntüyü yönü uygulanmış ve en uzun kenarı `side` olacak biçimde açar. */
fun decode(c: Context, uri: Uri, side: Int, mutable: Boolean = false): Bitmap =
    ImageDecoder.decodeBitmap(ImageDecoder.createSource(c.contentResolver, uri)) { d, info, _ ->
        d.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
        d.isMutableRequired = mutable
        d.setTargetColorSpace(ColorSpace.get(ColorSpace.Named.SRGB))
        val m = max(info.size.width, info.size.height)
        if (m > side) {
            val k = side.toFloat() / m
            d.setTargetSize(max(1, (info.size.width * k).roundToInt()), max(1, (info.size.height * k).roundToInt()))
        }
    }

/** Yeni dosya, tamamlanana kadar diğer uygulamalara görünmez; yarıda kalırsa silinir. Var olan hiçbir dosyanın üstüne yazılmaz. */
fun save(c: Context, video: Boolean, name: String, dir: String, mime: String, taken: Long, write: (Uri) -> Unit): Uri {
    val r = c.contentResolver
    val v = ContentValues().apply {
        put(C.DISPLAY_NAME, name)
        put(C.MIME_TYPE, mime)
        put(C.RELATIVE_PATH, writable(dir, video))
        put("datetaken", taken)
        put(C.IS_PENDING, 1)
    }
    val root = if (video) MediaStore.Video.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY) else MediaStore.Images.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY)
    val u = r.insert(root, v) ?: throw IOException("insert")
    try {
        write(u)
        r.update(u, ContentValues().apply { put(C.IS_PENDING, 0) }, null, null)
        return u
    } catch (e: Throwable) {
        runCatching { r.delete(u, null, null) }
        throw e
    }
}

/** Android'in uygulamalara yazma izni verdiği klasör; olmuyorsa Pictures/Better. */
fun writable(dir: String, video: Boolean): String {
    val top = dir.substringBefore('/')
    return if (top == "DCIM" || top == "Pictures" || video && top == "Movies") dir else if (video) "Movies/Better/" else "Pictures/Better/"
}

fun stem(name: String) = name.substringBeforeLast('.', name)

/** Düzenlenen kopyaya taşınan çekim bilgileri. Küçük resim ve üretici notu bilerek yok: gizlenen bir alan orada kalabilir. */
private val KEEP = listOf(
    ExifInterface.TAG_DATETIME, ExifInterface.TAG_DATETIME_ORIGINAL, ExifInterface.TAG_DATETIME_DIGITIZED, ExifInterface.TAG_OFFSET_TIME, ExifInterface.TAG_OFFSET_TIME_ORIGINAL,
    ExifInterface.TAG_SUBSEC_TIME_ORIGINAL, ExifInterface.TAG_MAKE, ExifInterface.TAG_MODEL, ExifInterface.TAG_LENS_MODEL, ExifInterface.TAG_F_NUMBER, ExifInterface.TAG_EXPOSURE_TIME,
    ExifInterface.TAG_PHOTOGRAPHIC_SENSITIVITY, ExifInterface.TAG_FOCAL_LENGTH, ExifInterface.TAG_FOCAL_LENGTH_IN_35MM_FILM, ExifInterface.TAG_FLASH, ExifInterface.TAG_EXPOSURE_BIAS_VALUE,
    ExifInterface.TAG_GPS_LATITUDE, ExifInterface.TAG_GPS_LATITUDE_REF, ExifInterface.TAG_GPS_LONGITUDE, ExifInterface.TAG_GPS_LONGITUDE_REF, ExifInterface.TAG_GPS_ALTITUDE, ExifInterface.TAG_GPS_ALTITUDE_REF,
)

/** Konum, izin verilmişse özgün dosyadan; verilmemişse konumsuz okunur. */
fun exif(c: Context, uri: Uri): ExifInterface? {
    val r = c.contentResolver
    return runCatching { r.openInputStream(MediaStore.setRequireOriginal(uri))!!.use { ExifInterface(it) } }.getOrNull()
        ?: runCatching { r.openInputStream(uri)!!.use { ExifInterface(it) } }.getOrNull()
}

fun copyExif(c: Context, from: ExifInterface?, to: Uri) {
    if (from == null) return
    c.contentResolver.openFileDescriptor(to, "rw")!!.use { f ->
        val e = ExifInterface(f.fileDescriptor)
        for (t in KEEP) from.getAttribute(t)?.let { e.setAttribute(t, it) }
        e.setAttribute(ExifInterface.TAG_ORIENTATION, "1")
        e.setAttribute(ExifInterface.TAG_SOFTWARE, "Better")
        e.saveAttributes()
    }
}

fun Bitmap.write(o: OutputStream, mime: String, quality: Int) {
    val f = when (mime) { "image/png" -> Bitmap.CompressFormat.PNG; "image/webp" -> Bitmap.CompressFormat.WEBP_LOSSY; else -> Bitmap.CompressFormat.JPEG }
    if (!compress(f, quality, o)) throw IOException("compress")
}

/**
 * JPEG'i yeniden sıkıştırmadan bütün bilgilerinden ayırır: konum, kamera, küçük resim, açıklama ve dosyanın sonuna eklenmiş
 * her şey (hareketli fotoğrafın videosu gibi) gider. Yalnız görüntü, renk profili ve yön kalır.
 */
fun stripJpeg(b: ByteArray, orientation: Int): ByteArray {
    fun u(i: Int) = b[i].toInt() and 255
    if (b.size < 4 || u(0) != 0xFF || u(1) != 0xD8) throw IOException("jpeg")
    val o = ByteArrayOutputStream(b.size)
    o.write(b, 0, 2)
    if (orientation in 2..8) o.write(byteArrayOf(-1, 0xE1.toByte(), 0, 34, 'E'.code.toByte(), 'x'.code.toByte(), 'i'.code.toByte(), 'f'.code.toByte(), 0, 0, 'M'.code.toByte(), 'M'.code.toByte(), 0, 42, 0, 0, 0, 8, 0, 1, 1, 0x12, 0, 3, 0, 0, 0, 1, 0, orientation.toByte(), 0, 0, 0, 0, 0, 0))
    var i = 2
    while (true) {
        if (i + 4 > b.size || u(i) != 0xFF) throw IOException("jpeg")
        val m = u(i + 1)
        if (m == 0xFF) { i++; continue }
        if (m == 0xD9) { o.write(b, i, 2); return o.toByteArray() }
        val n = (u(i + 2) shl 8) + u(i + 3) + 2
        if (n < 4 || i + n > b.size) throw IOException("jpeg")
        val icc = m == 0xE2 && n > 18 && String(b, i + 4, 11, Charsets.US_ASCII) == "ICC_PROFILE"
        // APP14 (Adobe) renk dönüşümünü bildirir; atılırsa renkler bozulur.
        if (m !in 0xE0..0xEF && m != 0xFE || m == 0xE0 || m == 0xEE || icc) o.write(b, i, n)
        i += n
        if (m == 0xDA) {
            // Sıkıştırılmış veri: bir sonraki gerçek işarete kadar olduğu gibi kopyalanır.
            val s = i
            while (i + 1 < b.size && !(u(i) == 0xFF && u(i + 1) != 0 && u(i + 1) !in 0xD0..0xD7 && u(i + 1) != 0xFF)) i++
            if (i + 1 >= b.size) throw IOException("jpeg")
            o.write(b, s, i - s)
        }
    }
}

/** Videoyu yeniden kodlamadan yeni bir kaba aktarır; konum ve cihaz bilgileri taşınmaz. */
fun remux(c: Context, uri: Uri, out: File) {
    val x = MediaExtractor()
    val turn = MediaMetadataRetriever().use { it.setDataSource(c, uri); it.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_ROTATION)?.toIntOrNull() ?: 0 }
    var mux: MediaMuxer? = null
    try {
        x.setDataSource(c, uri, null)
        mux = MediaMuxer(out.path, MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4).apply { setOrientationHint(turn) }
        val map = HashMap<Int, Int>()
        var cap = 1 shl 20
        for (i in 0 until x.trackCount) {
            val f = x.getTrackFormat(i)
            val m = f.getString(MediaFormat.KEY_MIME) ?: continue
            // Zamanlı bilgi izleri (konum, algılayıcı) alınmaz.
            if (!m.startsWith("video/") && !m.startsWith("audio/")) continue
            if (f.containsKey(MediaFormat.KEY_MAX_INPUT_SIZE)) cap = max(cap, f.getInteger(MediaFormat.KEY_MAX_INPUT_SIZE))
            map[i] = mux.addTrack(f)
            x.selectTrack(i)
        }
        if (map.isEmpty()) throw IOException("no track")
        mux.start()
        val buf = ByteBuffer.allocateDirect(cap)
        val info = MediaCodec.BufferInfo()
        while (true) {
            val n = x.readSampleData(buf, 0)
            if (n < 0) break
            info.set(0, n, x.sampleTime, if (x.sampleFlags and MediaExtractor.SAMPLE_FLAG_SYNC != 0) MediaCodec.BUFFER_FLAG_KEY_FRAME else 0)
            mux.writeSampleData(map.getValue(x.sampleTrackIndex), buf, info)
            x.advance()
        }
        mux.stop()
    } finally {
        x.release()
        runCatching { mux?.release() }
    }
}

/** Paylaşım için bilgilerinden arındırılmış kopya; özgün dosyaya dokunulmaz. */
fun cleanCopy(c: Context, s: Shot, dir: File, n: Int): File {
    dir.mkdirs()
    // Dosya adı da çekim anını söyler; sıra numarası verilir.
    if (s.video) return File(dir, "video-$n.mp4").also { remux(c, s.uri, it) }
    if (s.mime == "image/jpeg") {
        val b = c.contentResolver.openInputStream(s.uri)!!.use(InputStream::readBytes)
        val turn = exif(c, s.uri)?.getAttributeInt(ExifInterface.TAG_ORIENTATION, 1) ?: 1
        runCatching { stripJpeg(b, turn) }.getOrNull()?.let { return File(dir, "foto-$n.jpg").apply { writeBytes(it) } }
    }
    if (s.gif) return File(dir, "foto-$n.gif").also { f -> c.contentResolver.openInputStream(s.uri)!!.use { i -> f.outputStream().use { i.copyTo(it) } } }
    val bmp = decode(c, s.uri, 16384)
    val png = s.mime == "image/png" || bmp.hasAlpha()
    return File(dir, "foto-$n." + if (png) "png" else "jpg").also { f -> f.outputStream().use { bmp.write(it, if (png) "image/png" else "image/jpeg", 95) } }
}

/** Arabelleği doldurana ya da akış bitene kadar okur (`readNBytes` Android 13'ten önce yoktur). */
private fun InputStream.fill(x: ByteArray): Int { var n = 0; while (n < x.size) { val r = read(x, n, x.size - n); if (r < 0) break; n += r }; return n }

fun sameBytes(a: InputStream, b: InputStream): Boolean {
    val x = ByteArray(1 shl 16)
    val y = ByteArray(1 shl 16)
    while (true) {
        val n = a.fill(x)
        if (n != b.fill(y)) return false
        if (n == 0) return true
        for (i in 0 until n) if (x[i] != y[i]) return false
    }
}
