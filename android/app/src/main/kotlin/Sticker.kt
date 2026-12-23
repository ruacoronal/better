package io.github.ruacoronal.better

import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.content.res.AssetFileDescriptor
import android.database.Cursor
import android.database.MatrixCursor
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import android.net.Uri
import android.os.ParcelFileDescriptor
import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.*
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.grid.*
import androidx.compose.foundation.shape.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.*
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.*
import androidx.core.content.FileProvider
import coil3.compose.AsyncImage
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.FileNotFoundException
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

// ---- Sticker kitaplığı: uygulamanın kendi klasöründe saydam PNG'ler ----

fun stickerDir(c: Context) = File(c.filesDir, "cikartma").apply { mkdirs() }
/** Yeniden eskiye. */
fun stickers(c: Context): List<File> = stickerDir(c).listFiles { f -> f.extension == "png" }?.sortedByDescending { it.name } ?: emptyList()
var stickerTick by mutableIntStateOf(0)

fun fileUri(c: Context, f: File): Uri = FileProvider.getUriForFile(c, c.packageName + ".dosya", f)

fun sharePicture(c: Context, u: Uri, mime: String) {
    val i = Intent(Intent.ACTION_SEND).setType(mime).putExtra(Intent.EXTRA_STREAM, u).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    i.clipData = ClipData.newRawUri(null, u)
    runCatching { c.startActivity(Intent.createChooser(i, null)) }
}

/** En uzun kenarı `side` olacak biçimde küçültür; küçükse olduğu gibi bırakır. */
private fun Bitmap.within(side: Int): Bitmap {
    val k = side / max(width, height).toFloat()
    return if (k >= 1f) this else Bitmap.createScaledBitmap(this, max(1, (width * k).roundToInt()), max(1, (height * k).roundToInt()), true)
}

fun Model.keepSticker(b: Bitmap) = run(tr("Sticker hazırlanıyor", "Making sticker")) {
    val c = getApplication<App>()
    val s = b.within(900)
    val out = if (prefs.getBoolean("cikartmakenar", true)) {
        val r = max(6f, max(s.width, s.height) * .018f)
        val p = r.roundToInt() + 2
        halo(s, p, p, r).also { Canvas(it).drawBitmap(s, p.toFloat(), p.toFloat(), null) }
    } else s
    val f = File(stickerDir(c), "${System.currentTimeMillis()}.png")
    val part = File(f.path + ".yarim")
    part.outputStream().use { out.write(it, "image/png", 100) }
    if (!part.renameTo(f)) throw java.io.IOException("rename")
    stickerTick++
    note = tr("Sticker hazır. Araçlar › Stickerlarım'da duruyor.", "Sticker ready. Find it in Tools › My stickers.")
}

/** Kesilen nesneyi geçici bir PNG yapıp `done`a adresini verir. */
fun Model.cutOut(b: Bitmap, done: (Uri) -> Unit) = run(tr("Hazırlanıyor", "Preparing")) {
    val c = getApplication<App>()
    val f = File(c.cacheDir, "paylas/${System.currentTimeMillis()}/" + tr("nesne", "object") + ".png")
    f.parentFile!!.mkdirs()
    f.outputStream().use { b.write(it, "image/png", 100) }
    withContext(Dispatchers.Main) { done(fileUri(c, f)) }
}

fun Model.savePng(b: Bitmap, s: Shot?) = run(tr("Kaydediliyor", "Saving")) {
    val c = getApplication<App>()
    save(c, false, (s?.let { stem(it.name) + "-" } ?: "") + tr("nesne", "object") + ".png", "Pictures/Better/", "image/png", System.currentTimeMillis()) { u -> c.contentResolver.openOutputStream(u)!!.use { b.write(it, "image/png", 100) } }
    note = tr("Saydam zeminli PNG kaydedildi: Pictures/Better", "Transparent PNG saved: Pictures/Better")
}

@Composable
fun StickersPage(m: Model) = Screen(tr("Stickerlarım", "My stickers"), { m.back() }) { pad ->
    BackHandler { m.back() }
    val c = LocalContext.current
    val v = remember(stickerTick) { stickers(c) }
    var open by remember { mutableStateOf<File?>(null) }
    if (v.isEmpty()) Empty(Ic.sticker, tr("Henüz sticker yok", "No stickers yet"), tr("Bir fotoğrafı açıp istediğiniz kişinin, hayvanın ya da eşyanın üstüne basılı tutun, sonra “Sticker yap”a dokunun.", "Open a photo, press and hold a person, pet or object, then tap “Make sticker”."))
    else Box(Modifier.fillMaxSize()) {
        LazyVerticalGrid(GridCells.Adaptive(104.dp), Modifier.fillMaxSize(), contentPadding = PaddingValues(16.dp, pad.calculateTopPadding() + 8.dp, 16.dp, pad.calculateBottomPadding() + 90.dp), horizontalArrangement = Arrangement.spacedBy(12.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            items(v, { it.name }) { f ->
                Box(Modifier.animateItem().aspectRatio(1f).press(tr("Sticker", "Sticker")) { open = f }.clip(RoundedCornerShape(20.dp)).background(Skin.now.fill).padding(10.dp)) { AsyncImage(f, null, Modifier.fillMaxSize(), contentScale = ContentScale.Fit) }
            }
        }
        Pill(tr("WhatsApp'a ekle", "Add to WhatsApp"), Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(16.dp), Ic.whatsapp, true) { m.toWhatsApp(c, v) }
    }
    open?.let { f ->
        Sheet({ open = null }) {
            Box(Modifier.fillMaxWidth().height(220.dp), Alignment.Center) {
                val k = remember { Animatable(.7f) }
                LaunchedEffect(Unit) { k.animateTo(1f, spring(.45f, 260f)) }
                AsyncImage(f, null, Modifier.fillMaxSize().graphicsLayer { scaleX = k.value; scaleY = k.value }, contentScale = ContentScale.Fit)
            }
            Card(Modifier.padding(top = 10.dp)) {
                Line(tr("Paylaş", "Share"), icon = Ic.shareNetwork) { sharePicture(c, fileUri(c, f), "image/png"); open = null }
                Line(tr("Kopyala", "Copy"), icon = Ic.copySimple) { copyPicture(c, fileUri(c, f)); m.note = tr("Sticker kopyalandı.", "Sticker copied."); open = null }
                Line(tr("Galeriye PNG kaydet", "Save PNG to gallery"), icon = Ic.export) { BitmapFactory.decodeFile(f.path)?.let { m.savePng(it, null) }; open = null }
                Line(tr("Sil", "Delete"), icon = Ic.trash, color = Skin.now.danger) { f.delete(); stickerTick++; open = null }
            }
        }
    }
}

// ---- WhatsApp paketi ----

private const val PACK = "better"
private fun packDir(c: Context) = File(c.filesDir, "paket")

/** WhatsApp'ın istediği biçim: 512×512, 100 KB altında WebP; en az 3, en çok 30 sticker; 96×96 simge. */
fun Model.toWhatsApp(c: Context, v: List<File>) {
    if (v.size < 3) { note = tr("WhatsApp bir pakette en az 3 sticker istiyor; %d sticker daha yapın.", "WhatsApp needs at least 3 stickers in a pack; make %d more.").format(3 - v.size); return }
    run(tr("Paket hazırlanıyor", "Preparing pack")) { tell ->
        val app = getApplication<App>()
        val next = File(app.filesDir, "paket.yeni").apply { deleteRecursively(); mkdirs() }
        val p = v.take(30)
        for ((i, f) in p.withIndex()) {
            val b = BitmapFactory.decodeFile(f.path) ?: continue
            if (i == 0) File(next, "simge.png").outputStream().use { square(b, 96, 2f).write(it, "image/png", 100) }
            File(next, f.nameWithoutExtension + ".webp").writeBytes(webp(square(b, 512, 16f)))
            tell((i + 1f) / p.size)
        }
        packDir(app).deleteRecursively()
        if (!next.renameTo(packDir(app))) throw java.io.IOException("rename")
        app.contentResolver.notifyChange(Uri.parse("content://${app.packageName}.cikartma/metadata"), null)
        withContext(Dispatchers.Main) {
            val i = Intent("com.whatsapp.intent.action.ENABLE_STICKER_PACK").putExtra("sticker_pack_id", PACK).putExtra("sticker_pack_authority", app.packageName + ".cikartma").putExtra("sticker_pack_name", "Better")
            try { @Suppress("DEPRECATION") c.activity()!!.startActivityForResult(i, 77) } catch (e: ActivityNotFoundException) { note = tr("Telefonda WhatsApp bulunamadı.", "WhatsApp is not installed.") }
        }
    }
}

private fun square(b: Bitmap, side: Int, margin: Float): Bitmap {
    val o = Bitmap.createBitmap(side, side, Bitmap.Config.ARGB_8888)
    val k = min((side - 2 * margin) / b.width, (side - 2 * margin) / b.height)
    val w = b.width * k
    val h = b.height * k
    Canvas(o).drawBitmap(b, null, RectF((side - w) / 2, (side - h) / 2, (side + w) / 2, (side + h) / 2), Paint(Paint.FILTER_BITMAP_FLAG or Paint.ANTI_ALIAS_FLAG))
    return o
}
private fun webp(b: Bitmap): ByteArray {
    var q = 90
    while (true) {
        val o = ByteArrayOutputStream()
        b.compress(Bitmap.CompressFormat.WEBP_LOSSY, q, o)
        if (o.size() < 98_000 || q <= 10) return o.toByteArray()
        q -= 10
    }
}

/** WhatsApp paketi buradan okur. Bildirimdeki okuma izni WhatsApp'ındır; başka uygulama erişemez. */
class StickerProvider : ContentProvider() {
    override fun onCreate() = true
    private fun files() = packDir(context!!).listFiles { f -> f.extension == "webp" }?.sortedByDescending { it.name } ?: emptyList()

    override fun query(u: Uri, p: Array<String>?, s: String?, a: Array<String>?, o: String?): Cursor {
        val g = u.pathSegments
        return when (g.firstOrNull()) {
            "metadata" -> MatrixCursor(arrayOf(
                "sticker_pack_identifier", "sticker_pack_name", "sticker_pack_publisher", "sticker_pack_icon", "android_play_store_link", "ios_app_download_link", "sticker_pack_publisher_email", "sticker_pack_publisher_website",
                "sticker_pack_privacy_policy_website", "sticker_pack_license_agreement_website", "image_data_version", "whatsapp_will_not_cache_stickers", "animated_sticker_pack",
            )).apply {
                val f = files()
                if (f.size >= 3 && (g.size == 1 || g[1] == PACK)) addRow(arrayOf<Any>(PACK, "Better", "Better", "simge.png", "", "", "", "", "", "", f.joinToString { it.name }.hashCode().toString(), 0, 0))
            }
            "stickers" -> MatrixCursor(arrayOf("sticker_file_name", "sticker_emoji", "sticker_accessibility_text")).apply { if (g.getOrNull(1) == PACK) for (f in files()) addRow(arrayOf(f.name, "🙂", "")) }
            else -> throw IllegalArgumentException(u.toString())
        }.apply { setNotificationUri(context!!.contentResolver, u) }
    }
    override fun getType(u: Uri): String {
        val g = u.pathSegments
        val a = u.authority
        return when {
            g.firstOrNull() == "metadata" -> "vnd.android.cursor.${if (g.size == 1) "dir" else "item"}/vnd.$a.metadata"
            g.firstOrNull() == "stickers" -> "vnd.android.cursor.dir/vnd.$a.stickers"
            u.path!!.endsWith(".png") -> "image/png"
            else -> "image/webp"
        }
    }
    override fun openAssetFile(u: Uri, mode: String) = openFile(u, mode).let { AssetFileDescriptor(it, 0, it.statSize) }
    override fun openFile(u: Uri, mode: String): ParcelFileDescriptor {
        val g = u.pathSegments
        // Yalnız paketteki dosya adları kabul edilir; adresle başka dosyaya ulaşılamaz.
        val f = if (g.size == 3 && g[0] == "stickers_asset" && g[1] == PACK) packDir(context!!).listFiles()?.firstOrNull { it.name == g[2] } else null
        return ParcelFileDescriptor.open(f ?: throw FileNotFoundException(u.toString()), ParcelFileDescriptor.MODE_READ_ONLY)
    }
    override fun insert(u: Uri, v: ContentValues?): Uri? = throw UnsupportedOperationException()
    override fun delete(u: Uri, s: String?, a: Array<String>?) = throw UnsupportedOperationException()
    override fun update(u: Uri, v: ContentValues?, s: String?, a: Array<String>?) = throw UnsupportedOperationException()
}
