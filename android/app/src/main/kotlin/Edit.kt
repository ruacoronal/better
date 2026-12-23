package io.github.ruacoronal.better

import android.graphics.Bitmap
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.*
import androidx.compose.foundation.gestures.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.shape.*
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.*
import androidx.compose.ui.geometry.*
import androidx.compose.ui.graphics.*
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.*
import androidx.compose.ui.semantics.*
import androidx.compose.ui.unit.*
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.conflate
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

private class Dial(val tr: String, val en: String, val icon: Int, val low: Int, val get: (Look) -> Int, val set: (Look, Int) -> Look)

private val DIALS = listOf(
    Dial("Işık", "Exposure", Ic.sun, -100, { it.light }, { l, v -> l.copy(light = v) }),
    Dial("Karşıtlık", "Contrast", Ic.circleHalf, -100, { it.contrast }, { l, v -> l.copy(contrast = v) }),
    Dial("Parlak alan", "Highlights", Ic.sparkle, -100, { it.high }, { l, v -> l.copy(high = v) }),
    Dial("Gölge", "Shadows", Ic.moon, -100, { it.shadow }, { l, v -> l.copy(shadow = v) }),
    Dial("Siyah", "Blacks", Ic.square, -100, { it.black }, { l, v -> l.copy(black = v) }),
    Dial("Sıcaklık", "Warmth", Ic.thermometerSimple, -100, { it.warm }, { l, v -> l.copy(warm = v) }),
    Dial("Ton", "Tint", Ic.drop, -100, { it.tint }, { l, v -> l.copy(tint = v) }),
    Dial("Doygunluk", "Saturation", Ic.palette, -100, { it.sat }, { l, v -> l.copy(sat = v) }),
    Dial("Canlılık", "Vibrance", Ic.swatches, -100, { it.vib }, { l, v -> l.copy(vib = v) }),
    Dial("Keskinlik", "Sharpness", Ic.triangle, 0, { it.sharp }, { l, v -> l.copy(sharp = v) }),
    Dial("Köşe karartma", "Vignette", Ic.aperture, -100, { it.vignette }, { l, v -> l.copy(vignette = v) }),
    Dial("Soldurma", "Fade", Ic.stack, 0, { it.fade }, { l, v -> l.copy(fade = v) }),
)
private val COLORS = listOf(0xFFFF3B30, 0xFFFF9500, 0xFFFFD60A, 0xFF34C759, 0xFF0A84FF, 0xFFAF52DE, 0xFFFFFFFF, 0xFF000000).map { it.toInt() }

@Composable
fun EditPage(m: Model, id: Long) {
    val s = m.find(id)
    if (s == null) { LaunchedEffect(Unit) { m.stack.lastOrNull { it is Page.Edit && it.id == id }?.let(m::drop) }; return }
    Editor(m, remember(id) { EditSrc(s.uri, s.name, s.dir, s.mime, s.taken) }) { m.back() }
}

/** Fotoğraf düzenleyici. Her değişiklik geri alınabilir; kayıt her zaman yeni bir kopyadır. */
@Composable
fun Editor(m: Model, src: EditSrc, close: () -> Unit) {
    val c = LocalContext.current
    val steps = remember { mutableStateListOf(Recipe()) }
    var at by remember { mutableIntStateOf(0) }
    var q by remember { mutableStateOf(Recipe()) }
    var tab by remember { mutableIntStateOf(0) }
    var raw by remember { mutableStateOf<Bitmap?>(null) }
    var bad by remember { mutableStateOf(false) }
    var pic by remember { mutableStateOf<Bitmap?>(null) }
    var before by remember { mutableStateOf(false) }
    var ask by remember { mutableStateOf("") }
    ImmersiveBars(true)
    fun commit(r: Recipe) { q = r; if (r != steps[at]) { while (steps.lastIndex > at) steps.removeAt(steps.lastIndex); steps += r; at = steps.lastIndex } }
    fun step(d: Int) { at = (at + d).coerceIn(steps.indices); q = steps[at] }
    val leave = { if (q.none) close() else ask = "cik" }
    BackHandler { leave() }
    LaunchedEffect(src.uri) { withContext(Dispatchers.IO) { inkFont(c); runCatching { decode(c, src.uri, 1600) } }.onSuccess { raw = it }.onFailure { bad = true } }
    LaunchedEffect(raw) {
        val b = raw ?: return@LaunchedEffect
        snapshotFlow { Triple(q, tab == 2, before) }.conflate().collect { (r, whole, old) ->
            pic = withContext(Dispatchers.Default) { render(b, if (old) Recipe(geo = r.geo) else r, crop = !whole) }
        }
    }
    val photo: @Composable (Modifier) -> Unit = { at ->
        Box(at.padding(if (tab == 2) 22.dp else 8.dp), Alignment.Center) {
            val b = pic
            val r = raw
            if (bad) T(tr("Bu dosya düzenlemek için açılamadı.", "This file could not be opened for editing."), 16.sp, 600)
            else if (b == null || r == null) CircularProgressIndicator(color = Color.White)
            else Box(Modifier.aspectRatio(b.width.toFloat() / b.height)) {
                Image(b.asImageBitmap(), tr("Düzenlenen fotoğraf", "Photo being edited"), Modifier.fillMaxSize(), contentScale = ContentScale.FillBounds)
                if (tab == 2) CropBox(q.geo, r, { q = q.copy(geo = it) }) { commit(q) }
                if (tab == 3) Inks(q, r, { q = it }, { commit(it) })
            }
        }
    }
    val tools: @Composable () -> Unit = {
        Box(Modifier.fillMaxWidth().heightIn(min = 158.dp), Alignment.BottomCenter) {
            when (tab) {
                0 -> Adjust(q, raw, { q = it }) { commit(q) }
                1 -> Filters(q, raw, { q = it }) { commit(it) }
                2 -> Crop(q, raw, { q = it }) { commit(it) }
                else -> InkBar(q) { commit(it) }
            }
        }
        Row(Modifier.widthIn(max = 480.dp).fillMaxWidth(), Arrangement.SpaceEvenly) {
            for ((i, t) in listOf(Ic.slidersHorizontal to tr("Ayarla", "Adjust"), Ic.sparkle to tr("Filtre", "Filters"), Ic.crop to tr("Kırp", "Crop"), Ic.paintBrush to tr("İşaretle", "Markup")).withIndex())
                Tool(t.first, t.second, if (tab == i) Skin.now.accent else Skin.now.dim, tab == i, chosen = tab == i) { tab = i }
        }
    }
    CompositionLocalProvider(Skin.local provides DARK) {
        Column(Modifier.fillMaxSize().background(Color(0xFF0B0B0D)).systemBarsPadding().windowInsetsPadding(WindowInsets.displayCutout.only(WindowInsetsSides.Horizontal))) {
            Row(Modifier.padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                IconBtn(Ic.x, tr("Kapat", "Close"), click = leave)
                IconBtn(Ic.arrowUUpLeft, tr("Geri al", "Undo"), on = at > 0) { step(-1) }
                IconBtn(Ic.arrowUUpRight, tr("Yinele", "Redo"), on = at < steps.lastIndex) { step(1) }
                Spacer(Modifier.weight(1f))
                if (!q.none) Box(Modifier.size(48.dp).semantics { contentDescription = tr("Özgün hali: basılı tutun", "Original: press and hold") }.pointerInput(Unit) { awaitEachGesture { awaitFirstDown(); before = true; waitForUpOrCancellation(); before = false } }, Alignment.Center) { Icon(Ic.eye, 24.dp) }
                Pill(tr("Kopyayı kaydet", "Save copy"), Modifier.padding(end = 6.dp), main = true, on = raw != null && !q.none && m.work == null) { m.saveEdit(src, q); close() }
            }
            // Yan ekranda araçlar fotoğrafın altına değil yanına gelir; yoksa fotoğrafa yer kalmaz.
            if (LocalConfiguration.current.run { screenWidthDp > screenHeightDp && screenHeightDp < 560 }) Row(Modifier.weight(1f)) {
                photo(Modifier.weight(1f).fillMaxHeight())
                Column(Modifier.width(360.dp).fillMaxHeight(), Arrangement.Bottom, Alignment.CenterHorizontally) { tools() }
            } else { photo(Modifier.weight(1f).fillMaxWidth()); Column(horizontalAlignment = Alignment.CenterHorizontally) { tools() } }
        }
    }
    if (ask == "cik") Confirm(tr("Değişiklikler atılsın mı?", "Discard changes?"), tr("Bu düzenleme henüz kaydedilmedi.", "This edit has not been saved."), tr("At", "Discard"), true, { ask = "" }, close)
}

@Composable
private fun Adjust(q: Recipe, raw: Bitmap?, live: (Recipe) -> Unit, done: () -> Unit) = Column(horizontalAlignment = Alignment.CenterHorizontally) {
    var i by remember { mutableIntStateOf(0) }
    val d = DIALS[i]
    val v = d.get(q.look)
    T(if (v > 0) "+$v" else "$v", 15.sp, 700, modifier = Modifier.clearAndSetSemantics {})
    Row(Modifier.padding(horizontal = 20.dp), verticalAlignment = Alignment.CenterVertically) {
        Bar(v.toFloat(), d.low.toFloat()..100f, tr(d.tr, d.en), "$v", Modifier.weight(1f), done) { x -> live(q.copy(look = d.set(q.look, x.roundToInt().let { if (abs(it) < 3) 0 else it }))) }
        IconBtn(Ic.arrowCounterClockwise, tr("Bu ayarı sıfırla", "Reset this setting"), on = v != 0, size = 20.dp) { live(q.copy(look = d.set(q.look, 0))); done() }
    }
    Row(Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 8.dp)) {
        Tool(Ic.magicWand, tr("Otomatik", "Auto"), if (raw == null) Skin.now.dim else Color(0xFFFFD60A)) {
            val b = raw ?: return@Tool
            val s = Bitmap.createScaledBitmap(b, 160, 160, true)
            val a = autoLook(IntArray(160 * 160).also { s.getPixels(it, 0, 160, 0, 0, 160, 160) })
            // İkinci dokunuş öneriyi geri alır.
            live(q.copy(look = if (q.look == a) Look() else a)); done()
        }
        for ((n, x) in DIALS.withIndex()) Tool(x.icon, tr(x.tr, x.en), if (n == i) Skin.now.accent else if (x.get(q.look) != 0) Color.White else Skin.now.dim, n == i, chosen = n == i) { i = n }
    }
}

@Composable
private fun Filters(q: Recipe, raw: Bitmap?, live: (Recipe) -> Unit, done: (Recipe) -> Unit) = Column(horizontalAlignment = Alignment.CenterHorizontally) {
    val small by produceState<List<Bitmap>>(emptyList(), raw, q.geo) {
        val b = raw ?: return@produceState
        value = withContext(Dispatchers.Default) { val s = render(b, Recipe(geo = q.geo), 200); FILTERS.indices.map { render(s, Recipe(filter = it)) } }
    }
    if (q.filter > 0) {
        T("%" + (q.amount * 100).toInt(), 15.sp, 700, modifier = Modifier.clearAndSetSemantics {})
        Bar(q.amount, 0f..1f, tr("Filtre gücü", "Filter strength"), "%" + (q.amount * 100).toInt(), Modifier.padding(horizontal = 24.dp), { done(q) }) { live(q.copy(amount = it)) }
    }
    LazyRow(contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        itemsIndexed(FILTERS) { i, f ->
            val on = q.filter == i
            Column(Modifier.press(null, chosen = on) { done(q.copy(filter = i, amount = 1f)) }, horizontalAlignment = Alignment.CenterHorizontally) {
                Box(Modifier.size(64.dp).clip(RoundedCornerShape(14.dp)).background(Skin.now.fill).then(if (on) Modifier.border(2.5.dp, Skin.now.accent, RoundedCornerShape(14.dp)) else Modifier)) { small.getOrNull(i)?.let { Image(it.asImageBitmap(), null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop) } }
                T(tr(f.tr, f.en), 11.sp, 500, if (on) Skin.now.accent else Skin.now.dim, Modifier.padding(top = 4.dp), max = 1)
            }
        }
    }
}

// ---- Kırpma ----

/** Oranı `ar` (genişlik/yükseklik) olan, ortası korunan en büyük alan. */
fun fitCrop(g: Geo, fw: Float, fh: Float, ar: Float): Geo {
    val w = min(1f, ar * fh / fw)
    val h = min(1f, fw / ar / fh)
    val cx = ((g.l + g.r) / 2).coerceIn(w / 2, 1 - w / 2)
    val cy = ((g.t + g.b) / 2).coerceIn(h / 2, 1 - h / 2)
    return g.copy(l = max(0f, cx - w / 2), t = max(0f, cy - h / 2), r = min(1f, cx + w / 2), b = min(1f, cy + h / 2))
}

private var ratio by mutableFloatStateOf(0f)

@Composable
private fun Crop(q: Recipe, raw: Bitmap?, live: (Recipe) -> Unit, done: (Recipe) -> Unit) = Column(horizontalAlignment = Alignment.CenterHorizontally) {
    val g = q.geo
    LaunchedEffect(Unit) { ratio = 0f }
    val (fw, fh) = raw?.let { g.frame(it.width.toFloat(), it.height.toFloat()) } ?: (1f to 1f)
    Row(Modifier.padding(horizontal = 12.dp), verticalAlignment = Alignment.CenterVertically) {
        IconBtn(Ic.arrowClockwise, tr("Sağa döndür", "Rotate right")) { if (ratio > 0) ratio = 1 / ratio; done(q.copy(geo = g.turn())) }
        IconBtn(Ic.flipHorizontal, tr("Aynala", "Flip")) { done(q.copy(geo = g.mirror())) }
        Bar(g.angle, -45f..45f, tr("Eğim", "Straighten"), "%.1f°".format(lang, g.angle), Modifier.weight(1f), { done(q) }) { live(q.copy(geo = g.copy(angle = if (abs(it) < 0.6f) 0f else (it * 10).roundToInt() / 10f))) }
        T("%.1f°".format(lang, g.angle), 13.sp, 600, modifier = Modifier.width(48.dp).clearAndSetSemantics {})
        IconBtn(Ic.arrowCounterClockwise, tr("Kırpmayı sıfırla", "Reset crop"), on = !g.none, size = 20.dp) { ratio = 0f; done(q.copy(geo = Geo())) }
    }
    Row(Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 12.dp, vertical = 4.dp), Arrangement.spacedBy(8.dp)) {
        val tall = fh > fw
        for ((n, a) in listOf(tr("Serbest", "Free") to 0f, tr("Özgün", "Original") to fw / fh, "1:1" to 1f, "4:3" to 4f / 3, "3:2" to 1.5f, "16:9" to 16f / 9, "4:5" to 0.8f, "9:16" to 9f / 16)) {
            val r = if (tall && a > 1f) 1 / a else a
            Pill(if (tall && a > 1f && ':' in n) n.split(":").reversed().joinToString(":") else n, chosen = abs(ratio - r) < 1e-3f) { ratio = r; if (r > 0) done(q.copy(geo = fitCrop(g, fw, fh, r))) }
        }
    }
}

@Composable
private fun CropBox(geo: Geo, raw: Bitmap, live: (Geo) -> Unit, done: () -> Unit) {
    val shown by rememberUpdatedState(geo)
    val put by rememberUpdatedState(live)
    val end by rememberUpdatedState(done)
    val (fw, fh) = geo.frame(raw.width.toFloat(), raw.height.toFloat())
    Canvas(
        Modifier.fillMaxSize().semantics { contentDescription = tr("Kırpma alanı", "Crop area") }.pointerInput(fw, fh) {
            var x = 0 // -1 sol, 1 sağ
            var y = 0
            var all = false
            var g = shown // hareketin kendi durumu: `shown` ancak ekran yeniden çizilince yenilenir
            fun go(n: Geo) { g = n; put(n) }
            detectDragGestures(
                onDragStart = { p ->
                    g = shown
                    val near = 34.dp.toPx()
                    val l = g.l * size.width; val r = g.r * size.width; val t = g.t * size.height; val b = g.b * size.height
                    x = if (abs(p.x - l) < near && abs(p.x - l) <= abs(p.x - r)) -1 else if (abs(p.x - r) < near) 1 else 0
                    y = if (abs(p.y - t) < near && abs(p.y - t) <= abs(p.y - b)) -1 else if (abs(p.y - b) < near) 1 else 0
                    all = x == 0 && y == 0
                },
                onDragEnd = { end() }, onDragCancel = { end() },
            ) { ch, d ->
                ch.consume()
                val dx = d.x / size.width
                val dy = d.y / size.height
                if (all) {
                    val mx = dx.coerceIn(-g.l, 1 - g.r); val my = dy.coerceIn(-g.t, 1 - g.b)
                    go(g.copy(l = g.l + mx, r = g.r + mx, t = g.t + my, b = g.b + my))
                    return@detectDragGestures
                }
                val m = 0.06f
                var l = if (x < 0) (g.l + dx).coerceIn(0f, g.r - m) else g.l
                var r = if (x > 0) (g.r + dx).coerceIn(g.l + m, 1f) else g.r
                var t = if (y < 0) (g.t + dy).coerceIn(0f, g.b - m) else g.t
                var b = if (y > 0) (g.b + dy).coerceIn(g.t + m, 1f) else g.b
                if (ratio > 0) {
                    val k = ratio * fh / fw // genişlik oranı / yükseklik oranı
                    // Tutulan kenarın karşısı sabit kalır; sığmıyorsa iki kenar birden küçülür.
                    var w = if (x != 0) r - l else (b - t) * k
                    val rw = if (x < 0) g.r else if (x > 0) 1 - g.l else 1f
                    val rh = if (y < 0) g.b else if (y > 0) 1 - g.t else 1f
                    w = min(w, min(rw, rh * k)).coerceAtLeast(m)
                    val h = w / k
                    if (x < 0) l = r - w else if (x > 0) r = l + w else { val cx = ((l + r) / 2).coerceIn(w / 2, 1 - w / 2); l = cx - w / 2; r = cx + w / 2 }
                    if (y < 0) t = b - h else if (y > 0) b = t + h else { val cy = ((t + b) / 2).coerceIn(h / 2, 1 - h / 2); t = cy - h / 2; b = cy + h / 2 }
                }
                go(g.copy(l = max(0f, l), t = max(0f, t), r = min(1f, r), b = min(1f, b)))
            }
        },
    ) {
        val r = Rect(geo.l * size.width, geo.t * size.height, geo.r * size.width, geo.b * size.height)
        val dim = Color(0x99000000)
        drawRect(dim, size = Size(size.width, r.top))
        drawRect(dim, Offset(0f, r.bottom), Size(size.width, size.height - r.bottom))
        drawRect(dim, Offset(0f, r.top), Size(r.left, r.height))
        drawRect(dim, Offset(r.right, r.top), Size(size.width - r.right, r.height))
        for (i in 1..2) {
            drawLine(Color(0x73FFFFFF), Offset(r.left + r.width * i / 3, r.top), Offset(r.left + r.width * i / 3, r.bottom))
            drawLine(Color(0x73FFFFFF), Offset(r.left, r.top + r.height * i / 3), Offset(r.right, r.top + r.height * i / 3))
        }
        drawRect(Color.White, r.topLeft, r.size, style = Stroke(1.5.dp.toPx()))
        val n = 20.dp.toPx(); val s = 4.dp.toPx()
        for ((px, sx) in listOf(r.left to 1, r.right to -1)) for ((py, sy) in listOf(r.top to 1, r.bottom to -1)) {
            drawLine(Color.White, Offset(px - sx * s / 2, py), Offset(px + sx * n, py), s)
            drawLine(Color.White, Offset(px, py - sy * s / 2), Offset(px, py + sy * n), s)
        }
    }
}

// ---- İşaretleme ----

private var pen by mutableStateOf<Pen?>(Pen.PEN)
private var color by mutableIntStateOf(0xFFFF3B30.toInt())
private var thick by mutableFloatStateOf(0.012f)
private var chosen by mutableIntStateOf(-1)

@Composable
private fun InkBar(q: Recipe, done: (Recipe) -> Unit) = Column(horizontalAlignment = Alignment.CenterHorizontally) {
    val c = LocalContext.current
    var pick by remember { mutableStateOf(false) }
    if (pick) Sheet({ pick = false }) {
        val v = remember { stickers(c) }
        T(tr("Sticker ekle", "Add sticker"), 20.sp, 700, modifier = Modifier.padding(bottom = 10.dp))
        if (v.isEmpty()) T(tr("Henüz sticker yok. Bir fotoğrafta nesnenin üstüne basılı tutarak yapabilirsiniz.", "No stickers yet. Press and hold an object in a photo to make one."), 15.sp, color = Skin.now.dim)
        else Row(Modifier.horizontalScroll(rememberScrollState()), Arrangement.spacedBy(10.dp)) {
            for (f in v) coil3.compose.AsyncImage(f, null, Modifier.size(96.dp).press(tr("Sticker", "Sticker")) { pick = false; pen = null; chosen = q.inks.size; done(q.copy(inks = q.inks + Ink(Pen.STICKER, listOf((q.geo.l + q.geo.r) / 2 to (q.geo.t + q.geo.b) / 2), 0, .014f, q.geo.copy(l = 0f, t = 0f, r = 1f, b = 1f), f.path))) })
        }
    }
    LaunchedEffect(q.inks.size) { if (chosen >= q.inks.size) chosen = -1 }
    if (pen == null) Row(Modifier.height(52.dp), verticalAlignment = Alignment.CenterVertically) {
        if (chosen < 0) T(tr("Bir işarete dokunup sürükleyin", "Tap a mark, then drag it"), 14.sp, color = Skin.now.dim)
        else q.inks.getOrNull(chosen)?.takeIf { it.pen == Pen.STICKER || it.pen == Pen.TEXT }?.let { i ->
            Bar(i.width, 0.004f..0.036f, tr("Boyut", "Size"), "${(i.width * 1000).toInt()}", Modifier.width(150.dp)) { w -> done(q.copy(inks = q.inks.mapIndexed { n, x -> if (n == chosen) x.copy(width = w) else x })) }
        }
        if (chosen >= 0) Pill(tr("İşareti sil", "Delete mark"), icon = Ic.trash, danger = true) { done(q.copy(inks = q.inks.filterIndexed { i, _ -> i != chosen })); chosen = -1 }
    }
    else if (pen == Pen.PIXEL) T(tr("Gizlenecek alanı parmağınızla çizin. Kaydedilen kopyada altı geri getirilemez.", "Drag over the area to hide. It cannot be recovered from the saved copy."), 13.sp, color = Skin.now.dim, modifier = Modifier.padding(horizontal = 24.dp).heightIn(min = 52.dp), align = androidx.compose.ui.text.style.TextAlign.Center)
    else Row(Modifier.padding(horizontal = 12.dp).height(52.dp), verticalAlignment = Alignment.CenterVertically) {
        Row(Modifier.weight(1f).horizontalScroll(rememberScrollState())) {
            val names = listOf(tr("Kırmızı", "Red"), tr("Turuncu", "Orange"), tr("Sarı", "Yellow"), tr("Yeşil", "Green"), tr("Mavi", "Blue"), tr("Mor", "Purple"), tr("Beyaz", "White"), tr("Siyah", "Black"))
            for ((i, x) in COLORS.withIndex()) Box(Modifier.size(40.dp, 48.dp).press(names[i], chosen = color == x) { color = x }, Alignment.Center) {
                Box(Modifier.size(if (color == x) 32.dp else 24.dp).clip(CircleShape).background(Color(x)).border(if (color == x) 3.dp else 1.dp, if (color == x) Color.White else Color(0x66FFFFFF), CircleShape))
            }
        }
        if (pen != Pen.COVER) Bar(thick, 0.004f..0.03f, tr("Kalınlık", "Thickness"), "${(thick * 1000).toInt()}", Modifier.width(110.dp)) { thick = it }
    }
    Row(Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 8.dp)) {
        Tool(Ic.sticker, tr("Sticker", "Sticker"), Skin.now.dim) { pick = true }
        for ((p, i, n) in listOf(
            Triple(null, Ic.arrowsHorizontal, tr("Taşı", "Move")), Triple(Pen.PEN, Ic.pen, tr("Kalem", "Pen")), Triple(Pen.HIGH, Ic.highlighterCircle, tr("Vurgula", "Highlight")), Triple(Pen.ARROW, Ic.arrowUpRight, tr("Ok", "Arrow")),
            Triple(Pen.BOX, Ic.rectangle, tr("Kutu", "Box")), Triple(Pen.OVAL, Ic.circle, tr("Daire", "Oval")), Triple(Pen.TEXT, Ic.textT, tr("Yazı", "Text")), Triple(Pen.PIXEL, Ic.checkerboard, tr("Gizle", "Hide")), Triple(Pen.COVER, Ic.square, tr("Kapat", "Cover")),
        )) Tool(i, n, if (pen == p) Skin.now.accent else Skin.now.dim, pen == p && p != Pen.BOX, chosen = pen == p) { pen = p; chosen = -1 }
    }
}

@Composable
private fun Inks(q: Recipe, raw: Bitmap, live: (Recipe) -> Unit, done: (Recipe) -> Unit) {
    val now by rememberUpdatedState(q)
    val put by rememberUpdatedState(live)
    val end by rememberUpdatedState(done)
    val hap = LocalHapticFeedback.current
    var text by remember { mutableStateOf<Pair<Float, Float>?>(null) }
    val w = raw.width.toFloat()
    val h = raw.height.toFloat()
    // Ekrandaki nokta → bütün çerçevenin 0..1 oranı.
    fun frame(o: Offset, s: IntSize): Pair<Float, Float> { val g = now.geo; return (g.l + o.x / s.width * (g.r - g.l)) to (g.t + o.y / s.height * (g.b - g.t)) }
    /** Şimdiki çerçevedeki noktayı, işaretin çizildiği çerçeveye çevirir. */
    fun into(p: Pair<Float, Float>, i: Ink): Pair<Float, Float> {
        val (fw, fh) = now.geo.frame(w, h)
        val (gw, gh) = i.geo.frame(w, h)
        val m = mul(i.geo.matrix(w, h), inv(now.geo.matrix(w, h)))
        val x = p.first * fw; val y = p.second * fh
        return (m[0] * x + m[1] * y + m[2]) / gw to (m[3] * x + m[4] * y + m[5]) / gh
    }
    fun hit(p: Pair<Float, Float>): Int = now.inks.indices.reversed().firstOrNull { n ->
        val i = now.inks[n]
        val (x, y) = into(p, i)
        bounds(i, w, h).apply { inset(-0.03f, -0.03f) }.contains(x, y)
    } ?: -1
    // Sürükleme ancak parmak biraz oynayınca başlar; çizgi yine de ilk değilen yerden çıkmalı.
    val down = remember { arrayOf(Offset.Zero) }
    Box(
        Modifier.fillMaxSize().semantics { contentDescription = tr("Çizim alanı", "Drawing area") }
            .pointerInput(Unit) { awaitEachGesture { down[0] = awaitFirstDown(false, PointerEventPass.Initial).position } }
            .pointerInput(Unit) { detectTapGestures { o -> val p = frame(o, size); if (pen == null) chosen = hit(p) else if (pen == Pen.TEXT) text = p } }
            .pointerInput(Unit) {
                var from = 0f to 0f
                var base: List<Ink> = emptyList()
                // `now` ancak ekran yeniden çizilince yenilenir; hareketin kendi durumu bu yüzden burada tutulur.
                var ink: Ink? = null
                var out = now
                fun show(v: List<Ink>) { out = now.copy(inks = v); put(out) }
                detectDragGestures(
                    onDragStart = {
                        from = frame(down[0], size)
                        base = now.inks; out = now; ink = null
                        val k = pen
                        if (k == null) { chosen = hit(from); if (chosen >= 0) hap.performHapticFeedback(HapticFeedbackType.GestureThresholdActivate) }
                        else if (k != Pen.TEXT) { val n = Ink(k, listOf(from, from), color, thick, now.geo.copy(l = 0f, t = 0f, r = 1f, b = 1f)); ink = n; show(base + n) }
                    },
                    onDragEnd = { if (out.inks != base) end(out) }, onDragCancel = { show(base) },
                ) { ch, _ ->
                    ch.consume()
                    val p = frame(ch.position, size).let { it.first.coerceIn(0f, 1f) to it.second.coerceIn(0f, 1f) }
                    val k = pen
                    if (k == null) {
                        val i = base.getOrNull(chosen) ?: return@detectDragGestures
                        val a = into(from, i); val b = into(p, i)
                        show(base.mapIndexed { n, x -> if (n == chosen) x.copy(pts = x.pts.map { it.first + b.first - a.first to it.second + b.second - a.second }) else x })
                    } else ink?.let { i ->
                        val n = i.copy(pts = if (i.pen == Pen.PEN || i.pen == Pen.HIGH) i.pts + p else listOf(from, p))
                        ink = n; show(base + n)
                    }
                }
            },
    )
    text?.let { p -> AskText(tr("Yazı", "Text"), "", tr("Ekle", "Add"), close = { text = null }) { t -> done(q.copy(inks = q.inks + Ink(Pen.TEXT, listOf(p), color, thick, q.geo.copy(l = 0f, t = 0f, r = 1f, b = 1f), t.trim()))) } }
}
