package io.github.ruacoronal.better

import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.media.MediaMetadataRetriever
import android.net.Uri
import androidx.compose.animation.*
import androidx.compose.animation.core.*
import androidx.compose.foundation.*
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.*
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.*
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.*
import kotlinx.coroutines.*
import kotlin.math.abs
import kotlin.math.roundToInt

// ---- Basılı tutunca nesneyi ayırma ----

/** Fotoğraftan kaldırılan nesnenin durumu. */
@Stable
class Lifts {
    var up by mutableStateOf<Lifted?>(null)
        private set
    /** Aranan nokta; arama sürerken parlar. */
    var seek by mutableStateOf<Offset?>(null)
        private set
    private var job: Job? = null

    /** `ms` sıfırdan büyükse videonun o anki karesinde arar. */
    suspend fun lift(c: Context, m: Model, s: Shot, at: Offset, ms: Long) = coroutineScope {
        clear()
        job = coroutineContext[Job]
        seek = at
        try {
            val r = withContext(Dispatchers.Default) {
                val b = if (s.video) MediaMetadataRetriever().use { it.setDataSource(c, s.uri); it.getFrameAtTime(ms * 1000, MediaMetadataRetriever.OPTION_CLOSEST) } else decode(c, s.uri, 2048)
                b?.let { lift(c, it, at.x, at.y) }
            }
            up = r
            if (r == null) m.note = tr("Burada ayrılabilecek bir nesne bulunamadı. Nesnenin ortasına basılı tutmayı deneyin.", "No object found here. Try holding the middle of the object.")
        } catch (e: CancellationException) { throw e } catch (e: Throwable) {
            android.util.Log.w("Better", "nesne", e)
            m.note = tr("Nesne ayrılamadı.", "Could not lift the object.")
        } finally { seek = null }
    }
    fun clear() { job?.cancel(); job = null; up = null; seek = null }
}

/** Kaldırılan nesne: arka plan kararır, nesne büyüyüp kenarından bir ışık geçer. */
@Composable
fun LiftLayer(l: Lifts, z: Zoom) {
    l.seek?.let { p ->
        val t by rememberInfiniteTransition(label = "ara").animateFloat(0f, 1f, infiniteRepeatable(tween(900, easing = LinearOutSlowInEasing)), label = "ara")
        Canvas(Modifier.fillMaxSize()) {
            val c = Offset((size.width - z.fit.width) / 2 + p.x * z.fit.width, (size.height - z.fit.height) / 2 + p.y * z.fit.height)
            drawCircle(Color.White, (16 + 70 * t).dp.toPx() / z.k.value, c, alpha = (1 - t) * .5f)
        }
    }
    val u = l.up ?: return
    val pop = remember(u) { Animatable(0f) }
    val shine = remember(u) { Animatable(0f) }
    LaunchedEffect(u) { launch { pop.animateTo(1f, spring(.55f, 260f)) }; shine.animateTo(1f, tween(900, 120)) }
    val pic = remember(u) { u.pic.asImageBitmap() }
    val rim = remember(u) { ring(u.pic).asImageBitmap() }
    Canvas(Modifier.fillMaxSize().semantics { contentDescription = tr("Ayrılan nesne", "Lifted object") }) {
        drawRect(Color.Black, Offset((size.width - z.fit.width) / 2, (size.height - z.fit.height) / 2), z.fit, alpha = .55f * pop.value.coerceIn(0f, 1f))
        val x = (size.width - z.fit.width) / 2 + u.l * z.fit.width
        val y = (size.height - z.fit.height) / 2 + u.t * z.fit.height
        val w = (u.r - u.l) * z.fit.width
        val h = (u.b - u.t) * z.fit.height
        val k = 1f + .05f * pop.value
        val o = IntOffset((x - w * (k - 1) / 2).roundToInt(), (y - h * (k - 1) / 2).roundToInt())
        val s = IntSize((w * k).roundToInt().coerceAtLeast(1), (h * k).roundToInt().coerceAtLeast(1))
        // Kenar halkası nesneden biraz büyüktür; resmin çevresindeki payı da hesaba katılır.
        val px = (w * k * RIM).roundToInt()
        val py = (h * k * RIM).roundToInt()
        drawImage(rim, dstOffset = o - IntOffset(px, py), dstSize = IntSize(s.width + 2 * px, s.height + 2 * py), alpha = pop.value.coerceIn(0f, 1f))
        drawImage(pic, dstOffset = o, dstSize = s)
        val q = shine.value
        if (q in .001f..<1f) drawImage(rim, dstOffset = o - IntOffset(px, py), dstSize = IntSize(s.width + 2 * px, s.height + 2 * py), alpha = (1 - q) * .9f, blendMode = BlendMode.Plus)
    }
}

private const val RIM = .06f

/** Nesnenin çevresinde ince beyaz bir halka; küçük boyutta çizilir. */
private fun ring(b: Bitmap): Bitmap {
    val k = 480f / maxOf(b.width, b.height)
    val s = Bitmap.createScaledBitmap(b, (b.width * k).roundToInt().coerceAtLeast(1), (b.height * k).roundToInt().coerceAtLeast(1), true)
    return halo(s, (s.width * RIM).roundToInt(), (s.height * RIM).roundToInt(), 5f)
}

/** `b`nin saydamlığını `r` piksel genişletip beyaza boyar. Çıktı her yandan `px`, `py` kadar geniştir. */
fun halo(b: Bitmap, px: Int, py: Int, r: Float): Bitmap {
    val out = Bitmap.createBitmap(b.width + 2 * px, b.height + 2 * py, Bitmap.Config.ARGB_8888)
    val a = b.extractAlpha()
    val c = android.graphics.Canvas(out)
    val p = android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG or android.graphics.Paint.FILTER_BITMAP_FLAG).apply { color = android.graphics.Color.WHITE }
    for (i in 0 until 36) { val t = i * Math.PI / 18; c.drawBitmap(a, px + (r * Math.cos(t)).toFloat(), py + (r * Math.sin(t)).toFloat(), p) }
    return out
}

/** Panoya resim kopyalar; alan uygulama dosyayı yalnız okuyabilir. */
fun copyPicture(c: Context, u: Uri) = c.getSystemService(android.content.ClipboardManager::class.java).setPrimaryClip(ClipData.newUri(c.contentResolver, "Better", u))
fun copyText(c: Context, t: String) = c.getSystemService(android.content.ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("Better", t))

@Composable
fun BoxScope.LiftMenu(l: Lifts, m: Model, s: Shot) {
    val c = LocalContext.current
    val u = l.up
    AnimatedVisibility(u != null, Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(16.dp, 20.dp), fadeIn() + slideInVertically(spring(.75f, 380f)) { it / 2 } + scaleIn(initialScale = .9f), fadeOut(tween(120))) {
        var hold by remember { mutableStateOf(u) }
        if (u != null) hold = u
        val x = hold ?: return@AnimatedVisibility
        CompositionLocalProvider(Skin.local provides DARK) {
            Row(Modifier.widthIn(max = 480.dp).fillMaxWidth().clip(RoundedCornerShape(28.dp)).background(Color(0xF2222226)).padding(8.dp, 6.dp), Arrangement.SpaceEvenly) {
                Tool(Ic.sticker, tr("Sticker yap", "Make sticker")) { l.clear(); m.keepSticker(x.pic) }
                Tool(Ic.copySimple, tr("Kopyala", "Copy")) { l.clear(); m.cutOut(x.pic) { u -> copyPicture(c, u); m.note = tr("Nesne kopyalandı.", "Object copied.") } }
                Tool(Ic.shareNetwork, tr("Paylaş", "Share")) { l.clear(); m.cutOut(x.pic) { u -> sharePicture(c, u, "image/png") } }
                Tool(Ic.export, tr("PNG kaydet", "Save PNG")) { l.clear(); m.savePng(x.pic, s) }
            }
        }
    }
}

// ---- Fotoğraftaki yazı ----

/** Yazı seçme kipi: sözcükler ve seçili aralık. */
@Stable
class Texts {
    var words by mutableStateOf<List<Word>>(emptyList())
        private set
    var on by mutableStateOf(false)
        private set
    var range by mutableStateOf<IntRange?>(null)
        private set
    private var job: Job? = null

    suspend fun start(c: Context, m: Model, s: Shot) = coroutineScope {
        clear()
        job = coroutineContext[Job]
        val v = withContext(Dispatchers.Default) { runCatching { readWords(c, s.uri) }.getOrNull() }
        if (v == null) m.note = tr("Yazı okunamadı.", "Could not read the text.")
        else if (v.isEmpty()) m.note = tr("Bu fotoğrafta yazı bulunamadı.", "No text found in this photo.")
        else { words = v; on = true }
    }
    fun pick(r: IntRange?) { range = r }
    fun all() { range = words.indices }
    fun clear() { job?.cancel(); job = null; on = false; words = emptyList(); range = null }
    val text get() = joined(words) { range?.contains(it) ?: true }

    /** `p` (0..1) noktasındaki sözcük; `near` ise en yakını. Yakınlık ekrandaki uzaklıkla ölçülür. */
    fun at(p: Offset, w: Float, h: Float, slop: Float, near: Boolean): Int {
        var best = -1
        var d = if (near) Float.MAX_VALUE else slop
        for ((i, q) in words.withIndex()) {
            val r = q.rect
            val dx = maxOf(r.left - p.x, 0f, p.x - r.right) * w
            val dy = maxOf(r.top - p.y, 0f, p.y - r.bottom) * h
            // Sürüklerken satır, sütundan önemlidir.
            val e = dx + dy * if (near) 3 else 1
            if (e < d) { d = e; best = i }
        }
        return best
    }
}

private val Word.rect get() = Rect(box.minOf { it.x }, box.minOf { it.y }, box.maxOf { it.x }, box.maxOf { it.y })

@Composable
fun TextLayer(t: Texts, z: Zoom) {
    if (!t.on) return
    val hap = LocalHapticFeedback.current
    val show = remember(t.words) { Animatable(0f) }
    LaunchedEffect(t.words) { show.animateTo(1f, tween(350)) }
    val blue = Color(0xFF4DA3FF)
    Canvas(
        Modifier.fillMaxSize().semantics { contentDescription = joined(t.words) }.pointerInput(t.words) {
            awaitEachGesture {
                val d = awaitFirstDown()
                fun to(o: Offset) = Offset((o.x - size.width / 2f) / z.fit.width + .5f, (o.y - size.height / 2f) / z.fit.height + .5f)
                val a = t.at(to(d.position), z.fit.width, z.fit.height, 14.dp.toPx() / z.k.value, false)
                // Yazının dışı fotoğrafa bırakılır: oradan yakınlaştırılıp kaydırılabilir.
                if (a < 0) return@awaitEachGesture
                d.consume()
                var moved = false
                while (true) {
                    val e = awaitPointerEvent()
                    if (e.changes.count { it.pressed } > 1) return@awaitEachGesture
                    val ch = e.changes.firstOrNull { it.id == d.id } ?: break
                    if (!moved && (ch.position - d.position).getDistance() > viewConfiguration.touchSlop / z.k.value) moved = true
                    if (moved) {
                        val b = t.at(to(ch.position), z.fit.width, z.fit.height, 0f, true)
                        val r = minOf(a, b)..maxOf(a, b)
                        if (r != t.range) { t.pick(r); hap.performHapticFeedback(androidx.compose.ui.hapticfeedback.HapticFeedbackType.TextHandleMove) }
                    }
                    ch.consume()
                    if (!ch.pressed) break
                }
                // Dokunmak bütün satırı seçer.
                if (!moved) { val l = t.words[a].line; t.pick(t.words.indexOfFirst { it.line == l }..t.words.indexOfLast { it.line == l }) }
            }
        },
    ) {
        val ox = (size.width - z.fit.width) / 2
        val oy = (size.height - z.fit.height) / 2
        drawRect(Color.Black, Offset(ox, oy), z.fit, alpha = .28f * show.value)
        for ((i, w) in t.words.withIndex()) {
            val sel = t.range?.contains(i) == true
            val p = Path().apply { for ((n, q) in w.box.withIndex()) { val x = ox + q.x * z.fit.width; val y = oy + q.y * z.fit.height; if (n == 0) moveTo(x, y) else lineTo(x, y) }; close() }
            drawPath(p, if (sel) blue else Color.White, alpha = (if (sel) .5f else .22f) * show.value)
        }
    }
}

@Composable
fun BoxScope.TextMenu(t: Texts, m: Model) {
    val c = LocalContext.current
    AnimatedVisibility(t.on, Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(14.dp), fadeIn() + slideInVertically { it / 2 }, fadeOut() + slideOutVertically { it / 2 }) {
        CompositionLocalProvider(Skin.local provides DARK) {
            val v = remember(t.words, t.range) { t.text }
            val f = remember(v) { finds(v).take(4) }
            Column(Modifier.widthIn(max = 520.dp).fillMaxWidth().clip(RoundedCornerShape(28.dp)).background(Color(0xF2222226)).padding(10.dp, 8.dp), Arrangement.spacedBy(4.dp)) {
                T(if (t.range == null) tr("Seçmek için yazıya dokunun ya da üstünde sürükleyin.", "Tap text or drag over it to select.") else v.replace('\n', ' '), 14.sp, 500, Color(0xCCFFFFFF), Modifier.fillMaxWidth().padding(10.dp, 4.dp), 2)
                if (f.isNotEmpty()) Row(Modifier.horizontalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) {
                    // Adres olduğu gibi gösterilir ve yalnız dokununca açılır.
                    for ((k, x) in f) Pill(x, icon = when (k) { Find.LINK -> Ic.link; Find.MAIL -> Ic.envelope; Find.PHONE -> Ic.phone }) {
                        val i = when (k) {
                            Find.LINK -> Intent(Intent.ACTION_VIEW, Uri.parse(if (x.startsWith("http", true)) x else "https://$x"))
                            Find.MAIL -> Intent(Intent.ACTION_SENDTO, Uri.fromParts("mailto", x, null))
                            Find.PHONE -> Intent(Intent.ACTION_DIAL, Uri.fromParts("tel", x.filter { it.isDigit() || it == '+' }, null))
                        }
                        runCatching { c.startActivity(i) }.onFailure { m.note = tr("Bunu açacak bir uygulama yok.", "No app can open this.") }
                    }
                }
                Row(Modifier.fillMaxWidth(), Arrangement.SpaceEvenly) {
                    Tool(Ic.selectionAll, tr("Tümünü seç", "Select all")) { t.all() }
                    Tool(Ic.copySimple, tr("Kopyala", "Copy")) { copyText(c, v); m.note = tr("Yazı kopyalandı.", "Text copied."); t.clear() }
                    Tool(Ic.shareNetwork, tr("Paylaş", "Share")) { runCatching { c.startActivity(Intent.createChooser(Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, v), null)) } }
                    Tool(Ic.x, tr("Bitir", "Done")) { t.clear() }
                }
            }
        }
    }
}

// ---- Hareketli fotoğraf ----

/** Hareketli fotoğrafta "Canlı" düğmesi: kısa videoyu fotoğrafın üstünde bir kez oynatır. */
@Composable
fun BoxScope.Motion(s: Shot, m: Model) {
    if ((m.extras[s.id]?.flags ?: 0) and Flag.MOTION == 0) return
    val c = LocalContext.current
    var play by remember(s.id) { mutableStateOf<Uri?>(null) }
    val scope = rememberCoroutineScope()
    play?.let { u ->
        val x = remember(u) { androidx.media3.exoplayer.ExoPlayer.Builder(c).build().apply { setMediaItem(androidx.media3.common.MediaItem.fromUri(u)); volume = if (m.prefs.getBoolean("sessiz", false)) 0f else 1f; prepare(); play() } }
        var up by remember(u) { mutableStateOf(false) }
        DisposableEffect(x) {
            val l = object : androidx.media3.common.Player.Listener {
                override fun onRenderedFirstFrame() { up = true }
                override fun onPlaybackStateChanged(k: Int) { if (k == androidx.media3.common.Player.STATE_ENDED) play = null }
                override fun onPlayerError(e: androidx.media3.common.PlaybackException) { play = null; m.note = tr("Hareketli bölüm oynatılamadı.", "Could not play the motion part.") }
            }
            x.addListener(l)
            onDispose { x.removeListener(l); x.release() }
        }
        Surface(x, s.w, s.h, up)
    }
    if (play == null) Pill(tr("Canlı", "Live"), Modifier.align(Alignment.TopStart).statusBarsPadding().padding(start = 14.dp, top = 64.dp), Ic.live) {
        scope.launch {
            val f = withContext(Dispatchers.IO) { runCatching { motionVideo(c, s) }.getOrNull() }
            if (f == null) m.note = tr("Hareketli bölüm okunamadı.", "Could not read the motion part.") else play = Uri.fromFile(f)
        }
    }
}
