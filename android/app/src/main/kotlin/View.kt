package io.github.ruacoronal.better

import android.app.WallpaperManager
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.net.Uri
import android.view.WindowInsetsController
import androidx.activity.compose.BackHandler
import androidx.compose.animation.*
import androidx.compose.animation.core.*
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.pager.*
import androidx.compose.foundation.shape.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.*
import androidx.compose.ui.graphics.*
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.*
import androidx.compose.ui.semantics.*
import androidx.compose.ui.unit.*
import androidx.exifinterface.media.ExifInterface
import coil3.compose.AsyncImage
import coil3.request.ImageRequest
import coil3.request.crossfade
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.MultiFormatReader
import com.google.zxing.RGBLuminanceSource
import com.google.zxing.common.HybridBinarizer
import kotlinx.coroutines.*
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale
import kotlin.math.abs
import kotlin.math.roundToInt

/** Tam ekran görüntüleyici: yana kaydırma, yakınlaştırma, video, bilgi ve işlemler. */
@Composable
fun ViewPage(m: Model, p: Page.View) {
    var ids by remember { mutableStateOf<List<Long>?>(null) }
    // İlk karede bütün listeyi süzmek beklenmez; önce yalnız dokunulan öğe gösterilir.
    LaunchedEffect(m.rev, m.unlocked) {
        ids = p.list?.filter { m.find(it) != null } ?: withContext(Dispatchers.Default) { m.list(p.src).map { it.id } }
    }
    val v = ids ?: listOf(p.id)
    if (ids != null && v.isEmpty()) { LaunchedEffect(Unit) { m.back() }; return }
    var cur by remember { mutableLongStateOf(p.id) }
    var last by remember { mutableIntStateOf(0) }
    key(ids != null) {
        val start = v.indexOf(cur).let { if (it >= 0) it else last.coerceIn(v.indices) }
        val pager = rememberPagerState(start) { v.size }
        LaunchedEffect(pager.currentPage, v) { v.getOrNull(pager.currentPage)?.let { cur = it; last = pager.currentPage } }
        // Liste değişince (silme, yeni çekim) aynı fotoğrafta kalınır.
        LaunchedEffect(v) { val i = v.indexOf(cur); if (i >= 0 && i != pager.currentPage) pager.scrollToPage(i) }
        Viewer(m, p.src, v, pager)
    }
}

@Composable
private fun Viewer(m: Model, src: Src, v: List<Long>, pager: PagerState) {
    val c = LocalContext.current
    val s = v.getOrNull(pager.currentPage)?.let { m.find(it) } ?: return
    var bars by remember { mutableStateOf(true) }
    var sheet by remember { mutableStateOf("") }
    var slide by remember { mutableFloatStateOf(0f) }
    val scope = rememberCoroutineScope()
    val player = rememberPlayer(m)
    val pip = inPip.value
    BackHandler { m.back() }
    ImmersiveBars(bars && !pip)
    LaunchedEffect(s.id) { if (!s.video) player.release() }
    Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = (1f - slide / 900f).coerceIn(0.3f, 1f)))) {
        HorizontalPager(pager, Modifier.fillMaxSize().graphicsLayer { translationY = slide; val k = (1f - slide / 3000f).coerceIn(0.7f, 1f); scaleX = k; scaleY = k }, key = { v.getOrElse(it) { _ -> -it.toLong() } }, beyondViewportPageCount = 1, pageSpacing = 16.dp) { i ->
            val q = v.getOrNull(i)?.let { m.find(it) } ?: return@HorizontalPager
            val z = remember { Zoom() }
            val here = pager.settledPage == i
            LaunchedEffect(pager.settledPage) { if (!here) z.reset() }
            Zoomable(z, q.w, q.h, { bars = !bars }, if (q.video) { o -> player.jump(o.x, z.box.width) } else null, { y, end ->
                slide = y
                if (end) { if (y > 260) m.back() else scope.launch { animate(y, 0f) { a, _ -> slide = a } } }
            }) {
                Picture(q)
                if (q.video) VideoPane(player, q, here, m) else Sharp(z, q, here)
            }
        }
        if (!pip) {
            AnimatedVisibility(bars && slide == 0f, Modifier.align(Alignment.TopCenter), fadeIn(tween(160)), fadeOut(tween(160))) {
                Row(Modifier.fillMaxWidth().background(Brush.verticalGradient(listOf(Color(0xB3000000), Color.Transparent))).topEdge().windowInsetsPadding(WindowInsets.displayCutout.only(WindowInsetsSides.Horizontal)).padding(horizontal = 6.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                    IconBtn(Ic.caretLeft, tr("Geri", "Back"), color = Color.White) { m.back() }
                    Column(Modifier.weight(1f).padding(horizontal = 4.dp)) {
                        T(dayText(s.day), 16.sp, 700, Color.White, max = 1)
                        T(at(s.taken, "HH:mm") + (if (s.album.isNotEmpty()) " · " + s.album else ""), 13.sp, color = Color(0xCCFFFFFF), max = 1)
                    }
                    if (src != Src.Trash) IconBtn(Ic.heart, if (s.fav) tr("Favoriden çıkar", "Remove from favourites") else tr("Favorilere ekle", "Add to favourites"), color = if (s.fav) Color(0xFFFF4F6B) else Color.White, fill = s.fav, chosen = s.fav) { m.fav(listOf(s), !s.fav) }
                    IconBtn(Ic.info, tr("Bilgi", "Details"), color = Color.White) { sheet = "bilgi" }
                }
            }
            AnimatedVisibility(bars && slide == 0f, Modifier.align(Alignment.BottomCenter), fadeIn(tween(160)), fadeOut(tween(160))) {
                Column(Modifier.fillMaxWidth().background(Brush.verticalGradient(listOf(Color.Transparent, Color(0xCC000000)))).navigationBarsPadding().windowInsetsPadding(WindowInsets.displayCutout.only(WindowInsetsSides.Horizontal)), horizontalAlignment = Alignment.CenterHorizontally) {
                    if (s.video) VideoBar(player, s) { sheet = it }
                    if (v.size > 1) Strip(m, v, pager)
                    Row(Modifier.widthIn(max = 560.dp).fillMaxWidth().padding(horizontal = 6.dp, vertical = 4.dp), Arrangement.SpaceEvenly) {
                        val w = Color.White
                        if (src == Src.Trash) {
                            Tool(Ic.clockCounterClockwise, tr("Geri yükle", "Restore"), w) { m.restore(listOf(s)) }
                            Tool(Ic.trash, tr("Kalıcı sil", "Delete forever"), Color(0xFFFF6961)) { m.erase(listOf(s)) }
                        } else {
                            Tool(Ic.shareNetwork, tr("Paylaş", "Share"), w) { sheet = "paylas" }
                            if (s.video) Tool(Ic.scissors, tr("Kes", "Trim"), w) { player.release(); m.go(Page.Trim(s.id)) } else Tool(Ic.slidersHorizontal, tr("Düzenle", "Edit"), w) { m.go(Page.Edit(s.id)) }
                            Tool(Ic.folderSimplePlus, tr("Albüm", "Album"), w) { sheet = "album" }
                            Tool(Ic.trash, tr("Sil", "Delete"), w) { m.bin(listOf(s)) }
                            Tool(Ic.dotsThree, tr("Diğer", "More"), w) { sheet = "diger" }
                        }
                    }
                }
            }
        }
    }
    val close = { sheet = "" }
    when (sheet) {
        "bilgi" -> InfoSheet(m, s, close) { sheet = it }
        "paylas" -> ShareSheet(m, listOf(s), close)
        "album" -> AlbumSheet(m, listOf(s), close)
        "etiket" -> TagSheet(m, listOf(s), close)
        "klasor" -> FolderSheet(m, listOf(s), close)
        "donustur" -> ConvertSheet(m, listOf(s), close)
        "ad" -> AskText(tr("Dosya adı", "File name"), stem(s.name), tr("Kaydet", "Save"), close = close) { m.rename(s, it) }
        "qr" -> QrSheet(m, s, close)
        "video" -> VideoSheet(player, m, close)
        "diger" -> Sheet(close) {
            Card {
                Line(tr("Etiketle ve puanla", "Tag and rate"), icon = Ic.tag) { sheet = "etiket" }
                Line(tr("Adını değiştir", "Rename"), icon = Ic.textbox) { sheet = "ad" }
                Line(tr("Klasöre taşı ya da kopyala", "Move or copy to a folder"), icon = Ic.folderOpen) { sheet = "klasor" }
                if (!s.video) {
                    Line(tr("Boyutlandır ve dönüştür", "Resize and convert"), icon = Ic.fileImage) { sheet = "donustur" }
                    Line(tr("QR ya da barkod oku", "Read QR code or barcode"), icon = Ic.qrCode) { sheet = "qr" }
                    Line(tr("Duvar kâğıdı yap", "Set as wallpaper"), icon = Ic.deviceMobile) { runCatching { c.startActivity(WallpaperManager.getInstance(c).getCropAndSetWallpaperIntent(s.uri)) }.onFailure { m.note = tr("Bu dosya duvar kâğıdı yapılamadı.", "This file cannot be used as wallpaper.") }; close() }
                }
                Line(tr("Slayt gösterisi", "Slideshow"), icon = Ic.slideshow) { close(); m.go(Page.Slides(v, pager.currentPage)) }
                Line(tr("Başka uygulamada aç", "Open in another app"), icon = Ic.export) { runCatching { c.startActivity(Intent.createChooser(Intent(Intent.ACTION_VIEW).setDataAndType(s.uri, s.mime).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION), null)) }; close() }
                val hid = m.extras[s.id]?.hidden == true
                Line(if (hid) tr("Gizlemeyi kaldır", "Unhide") else tr("Gizle", "Hide"), if (hid) null else tr("Better'da gizlenir; dosya yerinde kalır", "Hidden in Better; the file stays in place"), if (hid) Ic.eye else Ic.eyeSlash) { m.hide(listOf(s), !hid); close() }
            }
        }
    }
}

/** Önce hazır küçük resim, sonra ekran boyutunda görüntü: kaydırırken boş kare görünmez. */
@Composable
fun Picture(s: Shot) {
    val c = LocalContext.current
    AsyncImage(s.thumb, null, Modifier.fillMaxSize(), contentScale = ContentScale.Fit)
    if (!s.video) {
        val r = remember(s.id, s.stamp) { ImageRequest.Builder(c).data(s.uri).memoryCacheKey("t${s.id}:${s.stamp}").crossfade(false).build() }
        AsyncImage(r, say(s), Modifier.fillMaxSize(), contentScale = ContentScale.Fit)
    }
}

/** Altta gezinme şeridi. */
@Composable
private fun Strip(m: Model, v: List<Long>, pager: PagerState) {
    val st = rememberLazyListState(pager.currentPage)
    val scope = rememberCoroutineScope()
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val side = (maxWidth - 40.dp) / 2
        LaunchedEffect(pager.currentPage) { if (abs(st.firstVisibleItemIndex - pager.currentPage) > 30) st.scrollToItem(pager.currentPage) else st.animateScrollToItem(pager.currentPage) }
        LazyRow(state = st, contentPadding = PaddingValues(horizontal = side), horizontalArrangement = Arrangement.spacedBy(3.dp)) {
            itemsIndexed(v, { _, id -> id }) { i, id ->
                val q = m.find(id)
                val on = i == pager.currentPage
                val w by animateDpAsState(if (on) 40.dp else 28.dp, label = "serit")
                Box(Modifier.size(w, 44.dp).clip(RoundedCornerShape(6.dp)).background(Color(0x33FFFFFF)).clickable(onClickLabel = q?.let { say(it) }) { scope.launch { pager.scrollToPage(i) } }) {
                    if (q != null) AsyncImage(q.thumb, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
                }
            }
        }
    }
}

fun at(ms: Long, p: String): String = Instant.ofEpochMilli(ms).atZone(ZoneId.systemDefault()).format(DateTimeFormatter.ofPattern(p, lang))

/** Sistem çubuklarını araçlarla birlikte gizler; görüntüleyici kapanınca geri getirir. */
@Composable
fun ImmersiveBars(show: Boolean) {
    val w = androidx.activity.compose.LocalActivity.current!!.window
    DisposableEffect(show) {
        w.insetsController?.apply {
            systemBarsBehavior = WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            if (show) show(android.view.WindowInsets.Type.systemBars()) else hide(android.view.WindowInsets.Type.systemBars())
        }
        onDispose { w.insetsController?.show(android.view.WindowInsets.Type.systemBars()) }
    }
    val dark = Skin.now.dark
    DisposableEffect(Unit) {
        val f = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
        w.insetsController?.setSystemBarsAppearance(0, f)
        onDispose { if (!dark) w.insetsController?.setSystemBarsAppearance(f, f) }
    }
}

private class Facts(val camera: String, val lens: String, val shot: String, val place: Pair<Double, Double>?, val hist: Array<IntArray>?)

private fun facts(c: Context, s: Shot): Facts {
    if (s.video) return Facts("", "", "", null, null)
    val e = exif(c, s.uri)
    fun g(t: String) = e?.getAttribute(t)?.trim() ?: ""
    fun d(t: String) = e?.getAttributeDouble(t, 0.0) ?: 0.0
    val make = g(ExifInterface.TAG_MAKE)
    val model = g(ExifInterface.TAG_MODEL)
    val f = d(ExifInterface.TAG_F_NUMBER)
    val x = d(ExifInterface.TAG_EXPOSURE_TIME)
    val iso = g(ExifInterface.TAG_PHOTOGRAPHIC_SENSITIVITY)
    val mm = d(ExifInterface.TAG_FOCAL_LENGTH_IN_35MM_FILM).takeIf { it > 0 } ?: d(ExifInterface.TAG_FOCAL_LENGTH)
    val shot = listOfNotNull(
        if (f > 0) "ƒ/" + String.format(Locale.ROOT, "%.1f", f).removeSuffix(".0") else null,
        if (x > 0) (if (x < 0.4) "1/" + (1 / x).roundToInt() else String.format(Locale.ROOT, "%.1f", x).removeSuffix(".0")) + " s" else null,
        if (iso.isNotEmpty() && iso != "0") "ISO $iso" else null, if (mm > 0) mm.roundToInt().toString() + " mm" else null,
    ).joinToString("  ")
    val h = runCatching {
        val b = decode(c, s.uri, 320)
        val px = IntArray(b.width * b.height).also { b.getPixels(it, 0, b.width, 0, 0, b.width, b.height) }
        histogram(px)
    }.getOrNull()
    val ll = e?.latLong?.let { it[0] to it[1] }?.takeIf { it.first != 0.0 || it.second != 0.0 }
    return Facts(if (model.startsWith(make, true)) model else "$make $model".trim(), g(ExifInterface.TAG_LENS_MODEL), shot, ll, h)
}

@Composable
private fun InfoSheet(m: Model, s: Shot, close: () -> Unit, go: (String) -> Unit) {
    val c = LocalContext.current
    val f by produceState<Facts?>(null, s.id, s.stamp) { value = withContext(Dispatchers.IO) { facts(c, s) } }
    // Açılırken boyu değişen alt sayfa kendini kapatır; bu yüzden bilgiler hazır olunca açılır.
    f?.let { InfoBody(m, s, it, close, go) }
}

@Composable
private fun InfoBody(m: Model, s: Shot, k: Facts, close: () -> Unit, go: (String) -> Unit) = Sheet(close) {
    val c = LocalContext.current
    val x = m.extras[s.id] ?: NONE
    Column(Modifier.heightIn(max = 560.dp).verticalScroll(rememberScrollState())) {
        T(s.day.format(DateTimeFormatter.ofPattern("d MMMM yyyy EEEE", lang)) + ", " + at(s.taken, "HH:mm"), 18.sp, 700)
        Stars(x.rating) { m.rate(listOf(s), it) }
        Card {
            val mp = s.w.toLong() * s.h / 1e6
            Line(s.name, listOfNotNull(if (s.w > 0) "${s.w}×${s.h}" else null, if (mp >= 0.1 && !s.video) String.format(lang, "%.1f MP", mp) else null, sizeText(s.size, lang), if (s.video) clock(s.dur) else null).joinToString(" · "), if (s.video) Ic.videoCamera else Ic.imageSquare) { go("ad") }
            Line(s.dir.trimEnd('/').ifEmpty { "/" }, null, Ic.folder)
            if (k.camera.isNotEmpty() || k.shot.isNotEmpty()) Line(k.camera.ifEmpty { tr("Kamera", "Camera") }, listOf(k.shot, k.lens).filter { it.isNotEmpty() }.joinToString("\n").ifEmpty { null }, Ic.aperture)
            k.place?.let { (a, b) ->
                val t = String.format(Locale.ROOT, "%.5f, %.5f", a, b)
                Line(tr("Konum", "Location"), t + "\n" + tr("Harita uygulamasında aç", "Open in a map app"), Ic.mapPin) { runCatching { c.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("geo:$a,$b?q=$a,$b"))) }.onFailure { m.note = tr("Telefonda harita uygulaması yok.", "There is no map app on this phone.") } }
            }
            Line(tr("Etiketler", "Tags"), x.tags.sortedBy(::fold).joinToString(", ").ifEmpty { tr("Etiket ekle", "Add tags") }, Ic.tag) { go("etiket") }
            val al = m.albums.filter { it.aid in x.albums }.joinToString(", ") { it.name }
            if (al.isNotEmpty()) Line(tr("Albümler", "Albums"), al, Ic.squaresFour)
        }
        k.hist?.let { h ->
            Head(tr("Işık dağılımı", "Histogram"))
            Canvas(Modifier.fillMaxWidth().height(96.dp).clip(RoundedCornerShape(16.dp)).background(Color(0xFF111114)).padding(8.dp).semantics { contentDescription = tr("Işık dağılımı grafiği", "Histogram chart") }) {
                val top = h.maxOf { a -> a.drop(2).dropLast(2).max() }.coerceAtLeast(1)
                for ((i, col) in listOf(Color(0xFFFF453A), Color(0xFF32D74B), Color(0xFF0A84FF)).withIndex()) {
                    val p = Path().apply { moveTo(0f, size.height); for (n in 0..255) lineTo(n / 255f * size.width, size.height * (1 - (h[i][n].toFloat() / top).coerceAtMost(1f))); lineTo(size.width, size.height); this.close() }
                    drawPath(p, col.copy(alpha = 0.55f), blendMode = BlendMode.Screen)
                }
            }
        }
    }
}

/** Fotoğraftaki QR kodunu ve barkodu okur. Bağlantı kendiliğinden açılmaz; adres gösterilir. */
@Composable
private fun QrSheet(m: Model, s: Shot, close: () -> Unit) = Sheet(close) {
    val c = LocalContext.current
    val clip = LocalClipboard.current
    val scope = rememberCoroutineScope()
    val r by produceState<String?>(null) { value = withContext(Dispatchers.Default) { runCatching { readCode(decode(c, s.uri, 2048)) }.getOrDefault("") } }
    val t = r
    T(if (t == null) tr("Aranıyor…", "Looking…") else if (t.isEmpty()) tr("Kod bulunamadı", "No code found") else tr("Kodun içeriği", "Code content"), 20.sp, 700)
    if (t != null && t.isEmpty()) T(tr("Kod net ve bütün görünmüyorsa fotoğrafı kırpıp yeniden deneyin.", "If the code is small or cut off, crop the photo and try again."), 14.sp, color = Skin.now.dim, modifier = Modifier.padding(vertical = 8.dp))
    if (!t.isNullOrEmpty()) {
        T(t, 16.sp, modifier = Modifier.padding(vertical = 12.dp).heightIn(max = 260.dp).verticalScroll(rememberScrollState()))
        Pill(tr("Kopyala", "Copy"), Modifier.fillMaxWidth(), Ic.copySimple, true) { scope.launch { clip.setClipEntry(ClipEntry(android.content.ClipData.newPlainText("QR", t))); m.note = tr("Kopyalandı", "Copied"); close() } }
        val u = runCatching { Uri.parse(t.trim()) }.getOrNull()
        if (u != null && u.scheme?.lowercase() in setOf("http", "https") && !u.host.isNullOrEmpty()) Pill(u.host + tr(" adresini aç", ": open link"), Modifier.fillMaxWidth(), Ic.link) { runCatching { c.startActivity(Intent(Intent.ACTION_VIEW, u)) }; close() }
    }
}

fun readCode(b: Bitmap): String {
    val px = IntArray(b.width * b.height).also { b.getPixels(it, 0, b.width, 0, 0, b.width, b.height) }
    val src = RGBLuminanceSource(b.width, b.height, px)
    val h = mapOf(DecodeHintType.TRY_HARDER to true)
    for (q in listOf(src, src.invert())) runCatching { return MultiFormatReader().decode(BinaryBitmap(HybridBinarizer(q)), h).text }
    return ""
}
