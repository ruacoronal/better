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
import kotlinx.coroutines.flow.first
import androidx.compose.foundation.interaction.collectIsDraggedAsState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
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
    if (ids != null && v.isEmpty()) { LaunchedEffect(Unit) { m.drop(p) }; return }
    var cur by rememberSaveable { mutableLongStateOf(p.id) }
    var last by rememberSaveable { mutableIntStateOf(0) }
    val fly = rememberFlight(m, p, cur)
    key(ids != null) {
        val start = v.indexOf(cur).let { if (it >= 0) it else last.coerceIn(v.indices) }
        val pager = rememberPagerState(start) { v.size }
        LaunchedEffect(pager.currentPage, v) { v.getOrNull(pager.currentPage)?.let { cur = it; last = pager.currentPage } }
        // Liste değişince (silme, yeni çekim) aynı fotoğrafta kalınır.
        LaunchedEffect(v) { val i = v.indexOf(cur); if (i >= 0 && i != pager.currentPage) pager.scrollToPage(i) }
        Viewer(m, p, v, pager, fly)
    }
}

/** Fotoğrafın ızgaradaki karesi ile tam ekran arasındaki uçuşu ve aşağı çekme hareketi. */
@Stable
class Flight(private val m: Model, private val p: Page.View) {
    /** 0: karesinde, 1: tam ekran. */
    val open = Animatable(0f)
    val slide = Animatable(Offset.Zero, Offset.VectorConverter)
    /** Uçulan kare; bilinmiyorsa yalnız solarak açılıp kapanır. */
    var spot by mutableStateOf<Rect?>(null)
    var leaving by mutableStateOf(false)
        private set
    val still get() = open.value == 1f && slide.value == Offset.Zero && !leaving

    suspend fun close(id: Long, z: Zoom?) = coroutineScope {
        if (leaving) return@coroutineScope
        leaving = true
        val b = m.boards.lastOrNull()
        if (b != null && b.spot(id) == null) { b.show(id); withFrameNanos { } }
        spot = b?.spot(id)
        if (z != null && z.zoomed) { launch { z.at.animateTo(Offset.Zero, spring(1f, 600f)) }; launch { z.k.animateTo(1f, spring(1f, 600f)) } }
        launch { slide.animateTo(Offset.Zero, spring(1f, 420f)) }
        open.animateTo(0f, spring(1f, 420f, .002f))
        m.flying = 0
        m.drop(p)
    }
}

@Composable
private fun rememberFlight(m: Model, p: Page.View, cur: Long): Flight {
    val f = remember { Flight(m, p) }
    // Ekran dönünce uçuş yinelenmez.
    var done by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        if (done) { f.open.snapTo(1f); return@LaunchedEffect }
        f.spot = m.boards.lastOrNull()?.spot(p.id)
        f.open.animateTo(1f, spring(.88f, 340f, .002f))
        done = true
    }
    LaunchedEffect(cur) { if (!f.leaving) m.flying = cur }
    DisposableEffect(Unit) { onDispose { m.flying = 0 } }
    return f
}

/** Görüntünün ortasından ölçülen, köşeleri yuvarlak pencere. */
private class Window(val w: Float, val h: Float, val r: Float) : Shape {
    override fun createOutline(size: Size, layoutDirection: LayoutDirection, density: Density) =
        Outline.Rounded(RoundRect((size.width - w) / 2, (size.height - h) / 2, (size.width + w) / 2, (size.height + h) / 2, CornerRadius(r)))
}

private fun Modifier.flight(f: Flight, s: Shot, whole: Boolean) = graphicsLayer {
    val t = f.open.value
    val d = f.slide.value
    val far = (1f - d.y / 3000f).coerceIn(.6f, 1f)
    val spot = f.spot
    if (spot == null) {
        alpha = t.coerceIn(0f, 1f)
        val k = (.92f + .08f * t) * far
        scaleX = k; scaleY = k; translationX = d.x; translationY = d.y
        return@graphicsLayer
    }
    val ar = if (s.w > 0 && s.h > 0) s.w.toFloat() / s.h else 1f
    val fit = if (size.width / size.height > ar) Size(size.height * ar, size.height) else Size(size.width, size.width / ar)
    // Kare, fotoğrafın ortasını kırpar; kendi oranında gösterimde bütün fotoğraf sığar.
    val k0 = if (whole) minOf(spot.width / fit.width, spot.height / fit.height) else maxOf(spot.width / fit.width, spot.height / fit.height)
    val k = (k0 + (far - k0) * t).coerceAtLeast(.01f)
    scaleX = k; scaleY = k
    translationX = (spot.center.x - size.width / 2) * (1 - t) + d.x * t
    translationY = (spot.center.y - size.height / 2) * (1 - t) + d.y * t
    if (t < .999f) {
        val u = t.coerceIn(0f, 1f)
        val w0 = minOf(spot.width / k0, fit.width)
        val h0 = minOf(spot.height / k0, fit.height)
        clip = true
        shape = Window(w0 + (fit.width - w0) * u, h0 + (fit.height - h0) * u, 6.dp.toPx() * (1 - u) / k)
    }
}

@Composable
private fun Viewer(m: Model, p: Page.View, v: List<Long>, pager: PagerState, fly: Flight) {
    val src = p.src
    val c = LocalContext.current
    val s = v.getOrNull(pager.currentPage)?.let { m.find(it) } ?: return
    var bars by remember { mutableStateOf(true) }
    var sheet by remember { mutableStateOf("") }
    /** Parmak şeritteyken: yalnız küçük resimler gösterilir, video açılmaz. */
    var scrub by remember { mutableStateOf(false) }
    val lifts = remember { Lifts() }
    val texts = remember { Texts() }
    val zooms = remember { HashMap<Long, Zoom>() }
    val scope = rememberCoroutineScope()
    val hap = LocalHapticFeedback.current
    val player = rememberPlayer(m)
    val pip = inPip.value
    val leave = { scope.launch { player.pause(); fly.close(s.id, zooms[s.id]) }; Unit }
    BackHandler { if (texts.on) texts.clear() else if (lifts.up != null) lifts.clear() else leave() }
    ImmersiveBars(bars && !pip)
    LaunchedEffect(s.id) { if (!s.video) player.release(); lifts.clear(); texts.clear() }
    LaunchedEffect(s.id, scrub) { if (!scrub && src != Src.Trash && src != Src.Hidden) { delay(700); m.saw(s.id) } }
    Box(Modifier.fillMaxSize().drawBehind { drawRect(Color.Black, alpha = (fly.open.value * (1f - fly.slide.value.y / 900f)).coerceIn(0f, 1f)) }) {
        HorizontalPager(pager, Modifier.fillMaxSize().flight(fly, s, m.whole), key = { v.getOrElse(it) { _ -> -it.toLong() } }, beyondViewportPageCount = 1, pageSpacing = 16.dp, userScrollEnabled = !texts.on && lifts.up == null) { i ->
            val q = v.getOrNull(i)?.let { m.find(it) } ?: return@HorizontalPager
            val z = remember { Zoom() }
            DisposableEffect(q.id) { zooms[q.id] = z; onDispose { if (zooms[q.id] === z) zooms.remove(q.id) } }
            val here = pager.settledPage == i && !scrub
            LaunchedEffect(pager.settledPage) { if (pager.settledPage != i) z.reset() }
            Zoomable(z, q.w, q.h, { if (lifts.up != null) lifts.clear() else if (texts.on) texts.pick(null) else bars = !bars }, if (q.video) { o -> player.jump(o.x, z.box.width) } else null, if (texts.on || lifts.up != null) null else { d, end ->
                scope.launch {
                    if (!end) { if (fly.slide.value == Offset.Zero && m.boards.lastOrNull()?.spot(q.id) == null) m.boards.lastOrNull()?.show(q.id); fly.slide.snapTo(d) }
                    else if (d.y > 220) leave() else fly.slide.animateTo(Offset.Zero, spring(.8f, 420f))
                }
            }, if (q.gif || texts.on || q.video && player.playing) null else { o ->
                hap.performHapticFeedback(HapticFeedbackType.LongPress)
                scope.launch { lifts.lift(c, m, q, o, if (q.video) player.pos else -1) }
            }) {
                Picture(q, !scrub)
                if (q.video) VideoPane(player, q, here, m) else if (here) { Sharp(z, q, true); Motion(q, m) }
                if (i == pager.currentPage) { LiftLayer(lifts, z); TextLayer(texts, z) }
            }
        }
        if (!pip) {
            LiftMenu(lifts, m, s)
            TextMenu(texts, m)
            AnimatedVisibility(bars && fly.still && lifts.up == null && !texts.on, Modifier.align(Alignment.TopCenter), fadeIn(tween(160)), fadeOut(tween(160))) {
                Row(Modifier.fillMaxWidth().background(Brush.verticalGradient(listOf(Color(0xB3000000), Color.Transparent))).topEdge().windowInsetsPadding(WindowInsets.displayCutout.only(WindowInsetsSides.Horizontal)).padding(horizontal = 6.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                    IconBtn(Ic.caretLeft, tr("Geri", "Back"), color = Color.White) { leave() }
                    Column(Modifier.weight(1f).padding(horizontal = 4.dp)) {
                        T(dayText(s.day), 16.sp, 700, Color.White, max = 1)
                        T(at(s.taken, "HH:mm") + (if (s.album.isNotEmpty()) " · " + s.album else ""), 13.sp, color = Color(0xCCFFFFFF), max = 1)
                    }
                    if (src != Src.Trash) IconBtn(Ic.heart, if (s.fav) tr("Favoriden çıkar", "Remove from favourites") else tr("Favorilere ekle", "Add to favourites"), color = if (s.fav) Color(0xFFFF4F6B) else Color.White, fill = s.fav, chosen = s.fav) { m.fav(listOf(s), !s.fav) }
                    IconBtn(Ic.info, tr("Bilgi", "Details"), color = Color.White) { sheet = "bilgi" }
                }
            }
            AnimatedVisibility(bars && fly.still && lifts.up == null && !texts.on, Modifier.align(Alignment.BottomCenter), fadeIn(tween(160)), fadeOut(tween(160))) {
                Column(Modifier.fillMaxWidth().background(Brush.verticalGradient(listOf(Color.Transparent, Color(0xCC000000)))).navigationBarsPadding().windowInsetsPadding(WindowInsets.displayCutout.only(WindowInsetsSides.Horizontal)), horizontalAlignment = Alignment.CenterHorizontally) {
                    if (s.video) VideoBar(player, s) { sheet = it }
                    // Yazısı olduğu bilinen fotoğrafta düğme kendiliğinden çıkar; her fotoğrafta "Diğer" listesinden de açılır.
                    if (!s.video && !scrub && (m.extras[s.id]?.words?.length ?: 0) >= 3) Row(Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 6.dp), Arrangement.End) {
                        Pill(tr("Yazıyı seç", "Select text"), icon = Ic.scan) { scope.launch { texts.start(c, m, s) } }
                    }
                    if (v.size > 1) Strip(m, v, pager, scrub) { scrub = it }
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
        "aciklama" -> AskText(tr("Açıklama", "Caption"), m.extras[s.id]?.caption ?: "", tr("Kaydet", "Save"), close = close) { m.caption(listOf(s), it) }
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
                    Line(tr("Fotoğraftaki yazıyı seç", "Select text in photo"), icon = Ic.scan) { close(); scope.launch { texts.start(c, m, s) } }
                    Line(tr("QR ya da barkod oku", "Read QR code or barcode"), icon = Ic.qrCode) { sheet = "qr" }
                    Line(tr("Yazdır ya da PDF yap", "Print or save as PDF"), icon = Ic.printer) { close(); printPhoto(c, s) }
                    m.copied?.let { q -> Line(tr("Son düzenlemeyi uygula", "Paste last edits"), icon = Ic.magicWand) { m.pasteEdit(listOf(s), q); close() } }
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
fun Picture(s: Shot, full: Boolean = true) {
    val c = LocalContext.current
    AsyncImage(s.thumb, if (full && !s.video) null else say(s), Modifier.fillMaxSize(), contentScale = ContentScale.Fit)
    if (!s.video && full) {
        val r = remember(s.id, s.stamp) { ImageRequest.Builder(c).data(s.uri).memoryCacheKey("t${s.id}:${s.stamp}").crossfade(false).build() }
        AsyncImage(r, say(s), Modifier.fillMaxSize(), contentScale = ContentScale.Fit)
    }
}

/**
 * Altta gezinme şeridi. Parmak şeritteyken ortaya gelen küçük resim ekrandaki fotoğraf olur; şerit durunca fotoğraf şeridi sürer.
 */
@Composable
private fun Strip(m: Model, v: List<Long>, pager: PagerState, scrub: Boolean, set: (Boolean) -> Unit) {
    val st = rememberLazyListState(pager.currentPage)
    val scope = rememberCoroutineScope()
    val hap = LocalHapticFeedback.current
    val held by st.interactionSource.collectIsDraggedAsState()
    LaunchedEffect(held) {
        if (held) set(true)
        else if (scrub) {
            // Savrulan şerit kendiliğinden durana kadar beklenir.
            snapshotFlow { st.isScrollInProgress }.first { !it }
            set(false)
        }
    }
    LaunchedEffect(scrub) {
        if (scrub) snapshotFlow { st.middle() }.collect { i ->
            if (i >= 0 && i != pager.currentPage) { pager.scrollToPage(i); hap.performHapticFeedback(HapticFeedbackType.SegmentFrequentTick) }
        }
    }
    LaunchedEffect(pager.currentPage, scrub) {
        if (scrub) return@LaunchedEffect
        if (abs(st.firstVisibleItemIndex - pager.currentPage) > 40) st.scrollToItem(pager.currentPage) else st.animateScrollToItem(pager.currentPage)
    }
    BoxWithConstraints(Modifier.fillMaxWidth().padding(vertical = 2.dp).semantics { testTagsAsResourceId = true }) {
        val side = (maxWidth - 46.dp) / 2
        LazyRow(Modifier.testTag("serit"), state = st, contentPadding = PaddingValues(horizontal = side), horizontalArrangement = Arrangement.spacedBy(2.dp)) {
            itemsIndexed(v, { _, id -> id }) { i, id ->
                val q = m.find(id)
                val on = i == pager.currentPage
                val w by animateDpAsState(if (on && !scrub) 46.dp else 30.dp, spring(.8f, 500f), label = "serit")
                val up by animateFloatAsState(if (on && scrub) 1f else 0f, spring(.7f, 700f), label = "ortadaki")
                Box(
                    Modifier.size(w, 50.dp).graphicsLayer { val k = 1f + .12f * up; scaleX = k; scaleY = k; transformOrigin = TransformOrigin(.5f, 1f) }.clip(RoundedCornerShape(6.dp)).background(Color(0x33FFFFFF))
                        .then(if (on) Modifier.border(1.5.dp, Color.White, RoundedCornerShape(6.dp)) else Modifier)
                        .clickable(onClickLabel = q?.let { say(it) }) { scope.launch { if (abs(i - pager.currentPage) == 1) pager.animateScrollToPage(i) else pager.scrollToPage(i) } },
                ) { if (q != null) AsyncImage(q.thumb, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop) }
            }
        }
    }
}

/** Şeridin ortasına en yakın öğe. */
private fun LazyListState.middle(): Int {
    val l = layoutInfo
    val c = (l.viewportStartOffset + l.viewportEndOffset) / 2
    return l.visibleItemsInfo.minByOrNull { abs(it.offset + it.size / 2 - c) }?.index ?: -1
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
    // Geri dönüş rengini ana kabuk belirler (Main.kt, Shell).
    LaunchedEffect(Unit) {
        val f = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
        w.insetsController?.setSystemBarsAppearance(0, f)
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
            Line(x.caption.ifEmpty { tr("Açıklama ekle", "Add a caption") }, null, Ic.notePencil, if (x.caption.isEmpty()) Skin.now.accent else Skin.now.text) { go("aciklama") }
            Line(tr("Tarihi düzelt", "Adjust date"), if (s.filed != 0L) tr("Dosyadaki tarih: ", "Date in file: ") + at(s.filed, "d MMMM yyyy HH:mm") else null, Ic.calendarDots) { close(); askDate(c, s.taken) { m.redate(listOf(s), it) } }
            if (s.filed != 0L) Line(tr("Özgün tarihe dön", "Restore original date"), icon = Ic.clockCounterClockwise) { m.redate(listOf(s), 0); close() }
            val mp = s.w.toLong() * s.h / 1e6
            Line(s.name, listOfNotNull(if (s.w > 0) "${s.w}×${s.h}" else null, if (mp >= 0.1 && !s.video) String.format(lang, "%.1f MP", mp) else null, sizeText(s.size, lang), if (s.video) clock(s.dur) else null).joinToString(" · "), if (s.video) Ic.videoCamera else Ic.imageSquare) { go("ad") }
            Line(s.dir.trimEnd('/').ifEmpty { "/" }, null, Ic.folder)
            if (k.camera.isNotEmpty() || k.shot.isNotEmpty()) Line(k.camera.ifEmpty { tr("Kamera", "Camera") }, listOf(k.shot, k.lens).filter { it.isNotEmpty() }.joinToString("\n").ifEmpty { null }, Ic.aperture)
            k.place?.let { (a, b) ->
                val t = String.format(Locale.ROOT, "%.5f, %.5f", a, b)
                Line(placeOf(a, b)?.let { if (turkish) it.tr + " yakını" else "Near " + it.en } ?: tr("Konum", "Location"), t + "\n" + tr("Harita uygulamasında aç", "Open in a map app"), Ic.mapPin) { runCatching { c.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("geo:$a,$b?q=$a,$b"))) }.onFailure { m.note = tr("Telefonda harita uygulaması yok.", "There is no map app on this phone.") } }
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
