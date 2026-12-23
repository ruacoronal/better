package io.github.ruacoronal.better

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.BitmapRegionDecoder
import android.graphics.Matrix
import android.graphics.Rect
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.VectorConverter
import androidx.compose.animation.core.exponentialDecay
import androidx.compose.animation.core.spring
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculateCentroid
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.exifinterface.media.ExifInterface
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

/** Yakınlaştırma durumu. `at`: ekranın ortasına göre kayma, piksel. */
@Stable
class Zoom {
    val k = Animatable(1f)
    val at = Animatable(Offset.Zero, Offset.VectorConverter)
    /** Sığdırılmış görüntünün ve kutunun ölçüleri. */
    var fit by mutableStateOf(Size.Zero)
    var box by mutableStateOf(Size.Zero)
    var top = 8f
    val zoomed get() = k.value > 1.02f

    fun bound(o: Offset, z: Float = k.value): Offset {
        val x = max(0f, (fit.width * z - box.width) / 2)
        val y = max(0f, (fit.height * z - box.height) / 2)
        return Offset(o.x.coerceIn(-x, x), o.y.coerceIn(-y, y))
    }
    suspend fun reset() { k.snapTo(1f); at.snapTo(Offset.Zero) }
}

/**
 * İçeriği yakınlaştırılabilir yapar. Yakınken tek parmak kaydırır; kenara dayanınca hareket sayfaya bırakılır.
 * Uzaktayken aşağı çekmek görüntüleyiciyi kapatır.
 */
@Composable
fun Zoomable(z: Zoom, w: Int, h: Int, tap: () -> Unit, twice: ((Offset) -> Boolean)? = null, dismiss: ((Offset, Boolean) -> Unit)? = null, hold: ((Offset) -> Unit)? = null, content: @Composable BoxScope.() -> Unit) {
    val scope = rememberCoroutineScope()
    val dens = LocalDensity.current
    val onTap by rememberUpdatedState(tap)
    val onTwice by rememberUpdatedState(twice)
    val onDismiss by rememberUpdatedState(dismiss)
    val onHold by rememberUpdatedState(hold)
    BoxWithConstraints(Modifier.fillMaxSize(), Alignment.Center) {
        val box = with(dens) { Size(maxWidth.toPx(), maxHeight.toPx()) }
        val ar = if (w > 0 && h > 0) w.toFloat() / h else 1f
        val fit = if (box.width / box.height > ar) Size(box.height * ar, box.height) else Size(box.width, box.width / ar)
        LaunchedEffect(box, fit) {
            z.box = box; z.fit = fit
            // Küçük resimde de en az 4 kat; büyük resimde piksel başına üç noktaya kadar.
            z.top = max(4f, w / fit.width * 3)
            z.at.snapTo(z.bound(z.at.value))
        }
        Box(
            Modifier.fillMaxSize()
                .pointerInput(Unit) {
                    detectTapGestures(onLongPress = { p ->
                        // Ekrandaki noktadan görüntünün 0..1 oranına.
                        val q = (p - Offset(size.width / 2f, size.height / 2f) - z.at.value) / z.k.value
                        val r = Offset(q.x / z.fit.width + .5f, q.y / z.fit.height + .5f)
                        if (r.x in 0f..1f && r.y in 0f..1f) onHold?.invoke(r)
                    }, onDoubleTap = { p ->
                        if (onTwice?.invoke(p) == true) return@detectTapGestures
                        val c = p - Offset(size.width / 2f, size.height / 2f)
                        scope.launch {
                            if (z.zoomed) { launch { z.at.animateTo(Offset.Zero) }; z.k.animateTo(1f) }
                            else {
                                // Ekranı dolduracak kadar, en az 2,5 kat.
                                val n = max(2.5f, max(z.box.width / z.fit.width, z.box.height / z.fit.height)).coerceAtMost(z.top)
                                launch { z.at.animateTo(z.bound(c * (1 - n), n)) }
                                z.k.animateTo(n)
                            }
                        }
                    }) { onTap() }
                }
                .pointerInput(Unit) {
                    awaitEachGesture {
                        awaitFirstDown(false)
                        val v = VelocityTracker()
                        var mode = 0 // 0 belirsiz, 1 yakınlaştırma/kaydırma, 2 kapatma, 3 sayfaya bırakıldı
                        var total = Offset.Zero
                        var slide = Offset.Zero
                        do {
                            val e = awaitPointerEvent()
                            val n = e.changes.count { it.pressed }
                            if (n == 0) break
                            val pan = e.calculatePan()
                            total += pan
                            if (n > 1 && mode != 2) mode = 1
                            else if (mode == 0 && total.getDistance() > viewConfiguration.touchSlop) mode = when {
                                z.zoomed -> {
                                    val edge = z.bound(z.at.value + total) - z.at.value
                                    if (abs(total.x) > abs(total.y) * 1.2f && abs(edge.x) < 1f) 3 else 1
                                }
                                onDismiss != null && total.y > 0 && total.y > abs(total.x) * 1.4f -> 2
                                else -> 3
                            }
                            when (mode) {
                                1 -> {
                                    val f = if (n > 1) e.calculateZoom() else 1f
                                    val c = e.calculateCentroid(false) - Offset(size.width / 2f, size.height / 2f)
                                    val k = (z.k.value * f).coerceIn(0.8f, z.top)
                                    val g = k / z.k.value
                                    val o = (z.at.value - c) * g + c + pan
                                    scope.launch { z.k.snapTo(k); z.at.snapTo(z.bound(o, k)) }
                                    if (n == 1) e.changes.firstOrNull { it.pressed }?.let { v.addPosition(it.uptimeMillis, it.position) } else v.resetTracking()
                                    e.changes.forEach { if (it.positionChange() != Offset.Zero) it.consume() }
                                }
                                2 -> { slide = Offset(slide.x + pan.x, max(0f, slide.y + pan.y)); onDismiss?.invoke(slide, false); e.changes.forEach { it.consume() } }
                            }
                        } while (true)
                        if (mode == 1) {
                            val s = v.calculateVelocity()
                            scope.launch {
                                if (z.k.value < 1f) { launch { z.at.animateTo(Offset.Zero) }; z.k.animateTo(1f, spring()) }
                                else {
                                    val x = z.bound(Offset(-1e9f, -1e9f)); val y = z.bound(Offset(1e9f, 1e9f))
                                    z.at.updateBounds(x, y)
                                    z.at.animateDecay(Offset(s.x, s.y), exponentialDecay(2f))
                                    z.at.updateBounds(null, null)
                                }
                            }
                        }
                        if (mode == 2) onDismiss?.invoke(slide, true)
                    }
                },
            Alignment.Center,
        ) {
            Box(Modifier.fillMaxSize().graphicsLayer { scaleX = z.k.value; scaleY = z.k.value; translationX = z.at.value.x; translationY = z.at.value.y }, Alignment.Center, content = content)
        }
    }
}

/** Dosyanın döndürülmemiş piksellerinden, ekranda görünen (yönü düzeltilmiş) alanı açar. */
class Region(private val d: BitmapRegionDecoder, private val turn: Int, private val flip: Boolean) {
    private val sw = if (turn % 180 == 0) d.width else d.height
    private val sh = if (turn % 180 == 0) d.height else d.width

    /** `l,t,r,b`: görüntünün 0..1 oranları; `px`: istenen genişlik. */
    fun load(l: Float, t: Float, r: Float, b: Float, px: Float): Bitmap? {
        val v = Rect((l * sw).toInt(), (t * sh).toInt(), (r * sw).roundToInt(), (b * sh).roundToInt())
        if (v.width() < 2 || v.height() < 2) return null
        // Görünen yönden dosyadaki yöne.
        val a = if (flip) Rect(sw - v.right, v.top, sw - v.left, v.bottom) else v
        val q = when (turn) {
            90 -> Rect(a.top, sw - a.right, a.bottom, sw - a.left)
            180 -> Rect(sw - a.right, sh - a.bottom, sw - a.left, sh - a.top)
            270 -> Rect(sh - a.bottom, a.left, sh - a.top, a.right)
            else -> a
        }
        val o = BitmapFactory.Options()
        var s = 1
        while (v.width() / (s * 2) >= px) s *= 2
        o.inSampleSize = s
        val m = synchronized(d) { if (d.isRecycled) null else d.decodeRegion(q, o) } ?: return null
        if (turn == 0 && !flip) return m
        val x = Matrix().apply { postRotate(turn.toFloat()); if (flip) postScale(-1f, 1f) }
        return Bitmap.createBitmap(m, 0, 0, m.width, m.height, x, true)
    }
    fun close() = synchronized(d) { d.recycle() }

    companion object {
        fun open(c: Context, s: Shot): Region? = runCatching {
            val o = c.contentResolver.openInputStream(s.uri)!!.use { ExifInterface(it) }
            Region(c.contentResolver.openInputStream(s.uri)!!.use { if (android.os.Build.VERSION.SDK_INT >= 31) BitmapRegionDecoder.newInstance(it)!! else @Suppress("DEPRECATION") BitmapRegionDecoder.newInstance(it, false)!! }, o.rotationDegrees, o.isFlipped)
        }.getOrNull()
    }
}

/** Yakınlaştırınca yalnız görünen parçayı tam çözünürlükte üstüne çizer; dev fotoğraflar da belleği doldurmadan net görünür. */
@Composable
fun Sharp(z: Zoom, s: Shot, active: Boolean) {
    val c = LocalContext.current
    var tile by remember(s.id, s.stamp) { mutableStateOf<Pair<Bitmap, androidx.compose.ui.geometry.Rect>?>(null) }
    LaunchedEffect(s.id, s.stamp, active) {
        if (!active || s.gif) { tile = null; return@LaunchedEffect }
        var d: Region? = null
        var tried = false
        try {
            snapshotFlow { Triple(z.k.value, z.at.value, z.box) }.collectLatest { (k, at, box) ->
                if (k < 1.05f || s.w <= z.fit.width * 1.1f) { tile = null; return@collectLatest }
                delay(140)
                if (!tried) { tried = true; d = withContext(Dispatchers.IO) { Region.open(c, s) } }
                val r = d ?: return@collectLatest
                val w = z.fit.width * k
                val h = z.fit.height * k
                val x0 = (box.width - w) / 2 + at.x
                val y0 = (box.height - h) / 2 + at.y
                val m = 0.1f
                val l = ((-box.width * m - x0) / w).coerceIn(0f, 1f)
                val t = ((-box.height * m - y0) / h).coerceIn(0f, 1f)
                val e = ((box.width * (1 + m) - x0) / w).coerceIn(0f, 1f)
                val b = ((box.height * (1 + m) - y0) / h).coerceIn(0f, 1f)
                val p = withContext(Dispatchers.IO) { runCatching { r.load(l, t, e, b, (e - l) * w) }.getOrNull() }
                if (p != null) tile = p to androidx.compose.ui.geometry.Rect(l, t, e, b)
            }
        } finally { d?.close() }
    }
    val (p, r) = tile ?: return
    Canvas(Modifier.fillMaxSize()) {
        val x = (size.width - z.fit.width) / 2
        val y = (size.height - z.fit.height) / 2
        drawImage(
            p.asImageBitmap(), dstOffset = IntOffset((x + r.left * z.fit.width).roundToInt(), (y + r.top * z.fit.height).roundToInt()),
            dstSize = IntSize((r.width * z.fit.width).roundToInt(), (r.height * z.fit.height).roundToInt()),
        )
    }
}
