package io.github.ruacoronal.better

import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.net.Uri
import android.os.Bundle
import android.provider.MediaStore
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.viewModels
import androidx.compose.animation.*
import androidx.compose.animation.core.*
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.*
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.*
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.*
import androidx.compose.ui.semantics.*
import androidx.compose.ui.unit.*
import coil3.SingletonImageLoader
import coil3.compose.AsyncImage
import coil3.request.ImageRequest
import kotlinx.coroutines.*
import kotlin.math.max
import kotlin.math.roundToInt
import kotlin.math.sqrt

// ---- Slayt gösterisi ----

@Composable
fun SlidesPage(m: Model, p: Page.Slides) {
    val c = LocalContext.current
    val v = remember { p.ids.mapNotNull { m.find(it) }.filter { !it.video } }
    if (v.isEmpty()) { LaunchedEffect(Unit) { m.note = tr("Gösterilecek fotoğraf yok.", "No photos to show."); m.back() }; return }
    var i by remember { mutableIntStateOf(v.indexOfFirst { it.id == p.ids.getOrNull(p.at) }.coerceAtLeast(0)) }
    var run by remember { mutableStateOf(true) }
    var bars by remember { mutableStateOf(false) }
    var sec by remember { mutableIntStateOf(m.prefs.getInt("slayt", 4)) }
    val view = LocalView.current
    BackHandler { m.back() }
    ImmersiveBars(bars)
    DisposableEffect(run) { view.keepScreenOn = run; onDispose { view.keepScreenOn = false } }
    LaunchedEffect(i, run, sec) {
        // Sıradaki fotoğraf önceden açılır; geçişte beklenmez.
        SingletonImageLoader.get(c).enqueue(ImageRequest.Builder(c).data(v[(i + 1) % v.size].uri).build())
        if (run) { delay(sec * 1000L); i = (i + 1) % v.size }
    }
    Box(Modifier.fillMaxSize().background(Color.Black).clickable(remember { androidx.compose.foundation.interaction.MutableInteractionSource() }, null, onClickLabel = tr("Denetimleri göster", "Show controls")) { bars = !bars }) {
        AnimatedContent(i, transitionSpec = { fadeIn(tween(900)) togetherWith fadeOut(tween(900)) }, label = "slayt") { n ->
            val k = remember { Animatable(1f) }
            LaunchedEffect(run) { if (run) k.animateTo(1.08f, tween(sec * 1000 + 900, easing = LinearEasing)) }
            AsyncImage(v[n].uri, say(v[n]), Modifier.fillMaxSize().graphicsLayer { scaleX = k.value; scaleY = k.value }, contentScale = ContentScale.Fit)
        }
        AnimatedVisibility(bars, Modifier.align(Alignment.BottomCenter), fadeIn(), fadeOut()) {
            CompositionLocalProvider(Skin.local provides DARK) {
                Row(Modifier.navigationBarsPadding().padding(16.dp).clip(CircleShape).background(Color(0xE61C1C20)).padding(6.dp, 2.dp), verticalAlignment = Alignment.CenterVertically) {
                    IconBtn(Ic.x, tr("Kapat", "Close")) { m.back() }
                    IconBtn(Ic.caretLeft, tr("Önceki", "Previous")) { i = (i - 1 + v.size) % v.size }
                    IconBtn(if (run) Ic.pause else Ic.play, if (run) tr("Duraklat", "Pause") else tr("Oynat", "Play"), fill = true) { run = !run }
                    IconBtn(Ic.caretRight, tr("Sonraki", "Next")) { i = (i + 1) % v.size }
                    Pill(trn(sec, "%d sn", "%d s", "%d s")) { sec = when (sec) { 2 -> 4; 4 -> 7; 7 -> 12; else -> 2 }; m.prefs.edit().putInt("slayt", sec).apply() }
                }
            }
        }
    }
}

// ---- Kolaj ----

/** `n` fotoğraf için satırlardaki kare sayıları. */
fun rows(n: Int): List<List<Int>> = when (n) {
    2 -> listOf(listOf(2), listOf(1, 1))
    3 -> listOf(listOf(1, 2), listOf(2, 1), listOf(3), listOf(1, 1, 1))
    4 -> listOf(listOf(2, 2), listOf(1, 3), listOf(3, 1), listOf(1, 2, 1))
    5 -> listOf(listOf(2, 3), listOf(3, 2), listOf(1, 2, 2), listOf(2, 1, 2))
    6 -> listOf(listOf(2, 2, 2), listOf(3, 3), listOf(1, 2, 3), listOf(3, 2, 1))
    7 -> listOf(listOf(2, 3, 2), listOf(3, 1, 3), listOf(1, 3, 3))
    8 -> listOf(listOf(3, 2, 3), listOf(2, 3, 3), listOf(2, 2, 2, 2), listOf(4, 4))
    else -> listOf(listOf(3, 3, 3), listOf(2, 3, 4), listOf(1, 4, 4))
}

/** Kolajın kareleri, 0..1 oranlarıyla. */
fun tiles(r: List<Int>): List<FloatArray> = r.flatMapIndexed { y, n -> (0 until n).map { x -> floatArrayOf(x / n.toFloat(), y / r.size.toFloat(), (x + 1) / n.toFloat(), (y + 1) / r.size.toFloat()) } }

private fun collage(v: List<Bitmap>, r: List<Int>, w: Int, ar: Float, gap: Float, round: Float, bg: Int): Bitmap {
    val h = (w / ar).roundToInt()
    val out = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
    val c = Canvas(out)
    c.drawColor(bg)
    val g = gap * w
    val p = Paint(Paint.FILTER_BITMAP_FLAG or Paint.ANTI_ALIAS_FLAG)
    for ((i, t) in tiles(r).withIndex()) {
        val b = v.getOrNull(i) ?: continue
        val d = RectF(g / 2 + t[0] * (w - g) + g / 2, g / 2 + t[1] * (h - g) + g / 2, g / 2 + t[2] * (w - g) - g / 2, g / 2 + t[3] * (h - g) - g / 2)
        val k = max(d.width() / b.width, d.height() / b.height)
        val s = RectF(d.centerX() - b.width * k / 2, d.centerY() - b.height * k / 2, d.centerX() + b.width * k / 2, d.centerY() + b.height * k / 2)
        c.save()
        c.clipPath(Path().apply { addRoundRect(d, round * w, round * w, Path.Direction.CW) })
        c.drawBitmap(b, null, s, p)
        c.restore()
    }
    return out
}

@Composable
fun CollagePage(m: Model, ids: List<Long>) = Screen(tr("Kolaj", "Collage"), { m.back() }) { pad ->
    BackHandler { m.back() }
    val c = LocalContext.current
    var order by remember { mutableStateOf(ids.mapNotNull { m.find(it) }.filter { !it.video }.take(9)) }
    var lay by remember { mutableIntStateOf(0) }
    var ar by remember { mutableFloatStateOf(1f) }
    var gap by remember { mutableFloatStateOf(0.016f) }
    var round by remember { mutableFloatStateOf(0.02f) }
    var bg by remember { mutableStateOf(Color.White) }
    val small by produceState<Map<Long, Bitmap>>(emptyMap()) { value = withContext(Dispatchers.IO) { order.mapNotNull { s -> runCatching { s.id to decode(c, s.uri, 700) }.getOrNull() }.toMap() } }
    val r = rows(order.size.coerceAtLeast(2)).let { it[lay % it.size] }
    val pic by produceState<Bitmap?>(null, small, order, r, ar, gap, round, bg) { if (small.isNotEmpty()) value = withContext(Dispatchers.Default) { collage(order.mapNotNull { small[it.id] }, r, 1080, ar, gap, round, bg.toArgb()) } }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(pad.plus(16.dp)), Arrangement.spacedBy(12.dp), Alignment.CenterHorizontally) {
        Box(Modifier.padding(top = 10.dp).heightIn(max = 440.dp).aspectRatio(ar).clip(RoundedCornerShape(8.dp)).background(Skin.now.fill), Alignment.Center) { pic?.let { Image(it.asImageBitmap(), tr("Kolaj önizlemesi", "Collage preview"), Modifier.fillMaxSize()) } ?: CircularProgressIndicator() }
        Row(Modifier.horizontalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) {
            Pill(tr("Yerleşimi değiştir", "Change layout"), icon = Ic.layout) { lay++ }
            Pill(tr("Fotoğrafları karıştır", "Shuffle photos"), icon = Ic.arrowClockwise) { order = order.drop(1) + order.take(1) }
        }
        Row(Modifier.horizontalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) { for ((n, a) in listOf("1:1" to 1f, "4:5" to .8f, "9:16" to 9f / 16, "4:3" to 4f / 3, "16:9" to 16f / 9)) Pill(n, chosen = ar == a) { ar = a } }
        Card {
            Column(Modifier.padding(16.dp, 6.dp)) {
                T(tr("Boşluk", "Spacing"), 14.sp, 500); Bar(gap, 0f..0.05f, tr("Boşluk", "Spacing"), "${(gap * 1000).toInt()}") { gap = it }
                T(tr("Köşe yuvarlaklığı", "Rounded corners"), 14.sp, 500); Bar(round, 0f..0.08f, tr("Köşe yuvarlaklığı", "Rounded corners"), "${(round * 1000).toInt()}") { round = it }
                Row { for ((n, x) in listOf(tr("Beyaz zemin", "White background") to Color.White, tr("Siyah zemin", "Black background") to Color.Black, tr("Krem zemin", "Cream background") to Color(0xFFF3EBDD), tr("Mavi zemin", "Blue background") to Color(0xFF24406B), tr("Pembe zemin", "Pink background") to Color(0xFFF7C6D0))) Box(Modifier.size(48.dp).press(n, chosen = bg == x) { bg = x }, Alignment.Center) { Box(Modifier.size(30.dp).clip(CircleShape).background(x).border(if (bg == x) 3.dp else 1.dp, if (bg == x) Skin.now.accent else Skin.now.dim, CircleShape)) } }
            }
        }
        Pill(tr("Kolajı kaydet", "Save collage"), Modifier.fillMaxWidth(), main = true, on = pic != null && m.work == null) {
            val o = order
            m.run(tr("Kolaj kaydediliyor", "Saving collage")) { tell ->
                val w = if (ar >= 1) 3600 else (3600 * sqrt(ar)).toInt()
                // Her kare yalnız kolajda kaplayacağı kadar büyük açılır.
                val b = o.mapIndexed { i, s -> tell(i / (o.size + 1f)); decode(c, s.uri, 2400) }
                val out = collage(b, r, w, ar, gap, round, bg.toArgb())
                val now = System.currentTimeMillis()
                save(c, false, "kolaj-" + at(now, "yyyyMMdd-HHmmss") + ".jpg", "Pictures/Better/", "image/jpeg", now) { u -> c.contentResolver.openOutputStream(u)!!.use { out.write(it, "image/jpeg", 95) }; stampDate(c, u, now) }
                m.note = tr("Kolaj fotoğraflarınıza kaydedildi.", "Collage saved to your photos.")
            }
            m.back()
        }
    }
}

// ---- Başka uygulamadan açma ----

/** Paylaşılan tek bir fotoğraf ya da videoyu gösterir; galeri izni gerekmez. */
class OpenActivity : Base2() {
    private val m: Model by viewModels()
    override fun onCreate(b: Bundle?) {
        super.onCreate(b)
        val u = intent.data ?: return finish()
        val type = intent.type ?: contentResolver.getType(u) ?: "image/*"
        setContent {
            BetterTheme(true) {
                Box(Modifier.fillMaxSize().background(Color.Black)) {
                    var edit by remember { mutableStateOf(intent.action == Intent.ACTION_EDIT) }
                    val name = remember { docName(this@OpenActivity, u).ifEmpty { "foto.jpg" } }
                    if (edit) Editor(m, remember { EditSrc(u, name, "Pictures/Better/", type, taken(u)) }) { if (intent.action == Intent.ACTION_EDIT && m.work == null) finish() else edit = false }
                    else Lone(m, u, type.startsWith("video"), name, { finish() }) { edit = true }
                    val w = m.work
                    val t = if (w != null) w.first + " %" + (w.second * 100).toInt() else m.note
                    if (t != null) T(t, 14.sp, 600, Color.White, Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(bottom = 110.dp).clip(RoundedCornerShape(20.dp)).background(Color(0xF22A2A2E)).padding(18.dp, 12.dp).semantics { liveRegion = LiveRegionMode.Polite })
                    LaunchedEffect(m.note) { if (m.note != null) { delay(3500); m.note = null } }
                }
            }
        }
    }
    private fun taken(u: Uri) = runCatching { contentResolver.query(u, arrayOf(MediaStore.MediaColumns.DATE_TAKEN), null, null, null)?.use { if (it.moveToFirst()) it.getLong(0) else 0L } }.getOrNull()?.takeIf { it > 0 } ?: System.currentTimeMillis()
}

@Composable
private fun Lone(m: Model, u: Uri, video: Boolean, name: String, close: () -> Unit, edit: () -> Unit) {
    val c = LocalContext.current
    var size by remember { mutableStateOf(0 to 0) }
    var bars by remember { mutableStateOf(true) }
    var bad by remember { mutableStateOf(false) }
    var sheet by remember { mutableStateOf("") }
    val z = remember { Zoom() }
    val p = rememberPlayer(m)
    ImmersiveBars(bars && !inPip.value)
    LaunchedEffect(u) {
        if (video) p.open(u, -1, 0)
        else runCatching { withContext(Dispatchers.IO) { android.graphics.ImageDecoder.decodeDrawable(android.graphics.ImageDecoder.createSource(c.contentResolver, u)) { d, i, _ -> size = i.size.width to i.size.height; d.setTargetSampleSize(32) } } }.onFailure { bad = true }
    }
    val s = remember(size) { Shot(-1, video, name, "", 0, "", 0, 0, size.first, size.second, 0, "") }
    Zoomable(z, size.first, size.second, { bars = !bars }, if (video) { o -> p.jump(o.x, z.box.width) } else null) {
        if (video) {
            val vs = p.exo?.videoSize
            if (p.exo != null) Surface(p.exo!!, if (p.shown) vs!!.width else 0, if (p.shown) vs!!.height else 0, p.shown)
        } else { AsyncImage(u, name, Modifier.fillMaxSize(), contentScale = ContentScale.Fit, onError = { bad = true }) }
    }
    if (bad || p.error != null) T(p.error ?: tr("Bu dosya açılamadı.", "Could not open this file."), 16.sp, 600, Color.White, Modifier.fillMaxSize().wrapContentSize())
    if (!inPip.value && bars) Column(Modifier.fillMaxSize().systemBarsPadding(), Arrangement.SpaceBetween) {
        Row(Modifier.background(Color(0x66000000), CircleShape).padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            IconBtn(Ic.caretLeft, tr("Geri", "Back"), color = Color.White, click = close)
            T(name, 16.sp, 600, Color.White, Modifier.weight(1f), max = 1)
            if (!video && !bad) Pill(tr("Düzenle", "Edit"), icon = Ic.slidersHorizontal, click = edit)
        }
        if (video) VideoBar(p, s) { sheet = it }
    }
    if (sheet == "video") VideoSheet(p, m) { sheet = "" }
}
