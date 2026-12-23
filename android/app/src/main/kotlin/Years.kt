package io.github.ruacoronal.better

import androidx.compose.animation.*
import androidx.compose.animation.core.*
import androidx.compose.foundation.*
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.lazy.grid.LazyGridState
import androidx.compose.foundation.shape.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.*
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.*
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.*
import androidx.compose.ui.semantics.*
import androidx.compose.ui.unit.*
import coil3.compose.AsyncImage
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import java.time.LocalDate
import kotlin.math.abs
import kotlin.math.roundToInt

/** Ekrandaki ızgara: görüntüleyici açılırken fotoğraf kendi karesinden büyür, kapanırken karesine döner. */
class Board(val spot: (Long) -> Rect?, val show: suspend (Long) -> Unit)

/** Kayan seçili göstergesi olan bölmeli düğme. */
@Composable
fun Segments(names: List<String>, at: Int, modifier: Modifier = Modifier, set: (Int) -> Unit) {
    var w by remember { mutableIntStateOf(0) }
    val x by animateFloatAsState(at.toFloat(), spring(.78f, 420f), label = "bolme")
    val s = Skin.now
    Box(modifier.height(40.dp).glass(CircleShape).padding(3.dp).onSizeChanged { w = it.width }) {
        Box(Modifier.fillMaxHeight().fillMaxWidth(1f / names.size).graphicsLayer { translationX = x * w / names.size }.clip(CircleShape).background(if (s.dark) Color(0x40FFFFFF) else Color(0xF2FFFFFF)))
        Row(Modifier.fillMaxSize()) {
            for ((i, n) in names.withIndex()) Box(Modifier.weight(1f).fillMaxHeight().press(null, chosen = i == at) { set(i) }, Alignment.Center) { T(n, 14.sp, if (i == at) 700 else 500, if (i == at) s.text else s.dim, max = 1) }
        }
    }
}

// ---- Yıllar ve aylar ----

@Composable
private fun Photo(s: Shot, modifier: Modifier, px: Int = 768) = AsyncImage(s.thumb.copy(px = px), null, modifier.background(Skin.now.fill), contentScale = ContentScale.Crop)

private val SHADE = Brush.verticalGradient(0f to Color(0x99000000), .45f to Color.Transparent, .7f to Color.Transparent, 1f to Color(0x80000000))

@Composable
fun YearsView(v: List<Shot>, state: LazyListState, pad: PaddingValues, open: (LocalDate) -> Unit) {
    val y = remember(v) { spans(v, true) }
    val today = remember { LocalDate.now() }
    LazyColumn(Modifier.fillMaxSize(), state, pad.plus(16.dp), verticalArrangement = Arrangement.spacedBy(14.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        items(y, { it.date.year }) { s ->
            // Her yılın kapağı bugünün tarihine en yakın dönemden seçilir; liste her gün biraz değişir.
            val c = remember(s, today) { cover(s.shots.sortedBy { abs(it.day.dayOfYear - today.dayOfYear) }.take(12)) }
            val n = s.shots.size
            Box(Modifier.animateItem().widthIn(max = 720.dp).fillMaxWidth().aspectRatio(1.45f).press(s.date.year.toString() + ", " + trn(n, "%d öğe", "%d item", "%d items")) { open(s.date) }.clip(RoundedCornerShape(26.dp))) {
                Photo(c, Modifier.fillMaxSize())
                Box(Modifier.fillMaxSize().background(SHADE))
                T(s.date.year.toString(), 36.sp, 700, Color.White, Modifier.padding(20.dp, 14.dp))
                T(trn(n, "%d öğe", "%d item", "%d items"), 14.sp, 600, Color(0xE6FFFFFF), Modifier.align(Alignment.BottomStart).padding(20.dp, 16.dp))
            }
        }
    }
}

@Composable
fun MonthsView(v: List<Shot>, state: LazyListState, pad: PaddingValues, place: (Shot) -> String, open: (LocalDate) -> Unit) {
    val q = remember(v) { spans(v, false) }
    LazyColumn(Modifier.fillMaxSize(), state, pad.plus(16.dp), verticalArrangement = Arrangement.spacedBy(14.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        itemsIndexed(q, { _, s -> s.date.toEpochDay() }) { i, s ->
            val c = remember(s) { cover(s.shots) }
            val side = remember(s) { val r = s.shots.filter { it !== c && !it.screenshot }; if (r.size < 2) emptyList() else listOf(r[r.size / 4], r[r.size * 3 / 4]).distinct().takeIf { it.size == 2 } ?: r.take(2) }
            val where = remember(s) { s.shots.map(place).filter { it.isNotEmpty() }.groupingBy { it }.eachCount().toList().sortedByDescending { it.second }.take(2).joinToString(", ") { placeName(it.first, turkish) } }
            Column(Modifier.animateItem().widthIn(max = 720.dp)) {
                if (i == 0 || q[i - 1].date.year != s.date.year) T(s.date.year.toString(), 28.sp, 700, modifier = Modifier.padding(start = 4.dp, top = if (i == 0) 0.dp else 14.dp, bottom = 10.dp).semantics { heading() })
                val name = dayText(s.date, Group.MONTH)
                Column(Modifier.press("$name, " + trn(s.shots.size, "%d öğe", "%d item", "%d items")) { open(s.date) }.clip(RoundedCornerShape(24.dp)), Arrangement.spacedBy(2.dp)) {
                    Box(Modifier.fillMaxWidth().aspectRatio(1.6f)) {
                        Photo(c, Modifier.fillMaxSize())
                        Box(Modifier.fillMaxSize().background(SHADE))
                        Column(Modifier.padding(18.dp, 13.dp)) {
                            T(name.substringBeforeLast(' '), 24.sp, 700, Color.White)
                            if (where.isNotEmpty()) T(where, 14.sp, 600, Color(0xE6FFFFFF), max = 1)
                        }
                        T(trn(s.shots.size, "%d öğe", "%d item", "%d items"), 13.sp, 600, Color(0xE6FFFFFF), Modifier.align(Alignment.BottomEnd).padding(16.dp, 12.dp))
                    }
                    if (side.isNotEmpty()) Row(horizontalArrangement = Arrangement.spacedBy(2.dp)) { for (x in side) Photo(x, Modifier.weight(1f).aspectRatio(1.6f), 512) }
                }
            }
        }
    }
}

// ---- Sağdaki tarih çubuğu ----

/** Kaydırınca beliren tutamak. Sürüklerken yıllar ve aylar çubuğun üstünde yerlerine dizilir; bir yıla dokunmak oraya götürür. */
@Composable
fun BoxScope.Rail(state: LazyGridState, flat: List<Cell>, lead: Int, pad: PaddingValues) {
    val scope = rememberCoroutineScope()
    val hap = LocalHapticFeedback.current
    var drag by remember { mutableStateOf<Float?>(null) }
    var seen by remember { mutableStateOf(false) }
    var years by remember { mutableStateOf(false) }
    val at by remember { derivedStateOf { state.firstVisibleItemIndex } }
    val total = flat.size + lead
    val moving = state.isScrollInProgress
    LaunchedEffect(moving, drag) { if (moving || drag != null) seen = true else { delay(1600); seen = false } }
    LaunchedEffect(drag) { if (drag != null) years = true else { delay(2200); years = false } }
    val alpha by animateFloatAsState(if (seen || years) 1f else 0f, label = "kaydir")
    val fan by animateFloatAsState(if (years) 1f else 0f, spring(.8f, 380f), label = "yillar")
    val m = remember(flat) { marks(flat) }
    val s = Skin.now
    BoxWithConstraints(Modifier.align(Alignment.CenterEnd).fillMaxHeight().padding(top = pad.calculateTopPadding() + 6.dp, bottom = pad.calculateBottomPadding() + 6.dp, end = pad.calculateRightPadding(LayoutDirection.Ltr))) {
        val h = with(LocalDensity.current) { (maxHeight - 48.dp).toPx() }.coerceAtLeast(1f)
        val vis by remember { derivedStateOf { state.layoutInfo.visibleItemsInfo.size } } // kaydırırken her karede değil, sayı değişince
        val f = drag ?: (at.toFloat() / (total - vis).coerceAtLeast(1)).coerceIn(0f, 1f)
        val c = flat.getOrNull((if (drag != null) (f * (total - 1)).toInt() else at) - lead) ?: flat.firstOrNull()
        val day = when (c) { is Cell.Head -> c.date; is Cell.Item -> c.shot.day; null -> null }
        val text = day?.let { dayText(it, Group.MONTH) } ?: ""
        LaunchedEffect(text) { if (drag != null) hap.performHapticFeedback(HapticFeedbackType.SegmentFrequentTick) }
        if (fan > 0f) {
            // Ay noktaları: yalnız çizim, dokunuş almaz.
            Canvas(Modifier.align(Alignment.TopEnd).width(10.dp).fillMaxHeight().graphicsLayer { this.alpha = fan }) {
                for (x in m) drawCircle(s.dim, 1.6.dp.toPx(), Offset(size.width / 2, 24.dp.toPx() + x.at * h))
            }
            val l = remember(m, h) { yearLabels(m, 34f / (h / 3).coerceAtLeast(1f)) }
            for (x in l) {
                val here = x.date.year == day?.year
                Box(
                    Modifier.align(Alignment.TopEnd).offset { IntOffset(((1 - fan) * 40.dp.toPx()).roundToInt(), (x.at * h + 10.dp.toPx()).roundToInt()) }.graphicsLayer { this.alpha = fan }.padding(end = 46.dp)
                        .press(x.date.year.toString()) { scope.launch { state.scrollToItem(x.row + lead) }; hap.performHapticFeedback(HapticFeedbackType.SegmentTick) }
                        .clip(CircleShape).background(if (here) s.accent else s.solid).padding(horizontal = 10.dp, vertical = 4.dp),
                ) { T(x.date.year.toString(), 12.sp, 700, if (here) (if (s.dark) Color.Black else Color.White) else s.text) }
            }
        }
        if (alpha > 0f) Row(Modifier.align(Alignment.TopEnd).offset { IntOffset(0, (f * h).roundToInt()) }.graphicsLayer { this.alpha = alpha }, verticalAlignment = Alignment.CenterVertically) {
            AnimatedVisibility(drag != null, enter = fadeIn() + scaleIn(initialScale = .8f), exit = fadeOut() + scaleOut(targetScale = .8f)) {
                // Yıl yazılarının solunda durur; parmağın altında kalmaz.
                T(text, 17.sp, 700, modifier = Modifier.padding(end = 62.dp).glass(CircleShape).padding(horizontal = 18.dp, vertical = 11.dp))
            }
            Box(
                // Görünmezken dokunuşları yutmasın diye dinleyici yalnız görünürken takılır.
                Modifier.size(44.dp, 48.dp).semantics { contentDescription = tr("Tarihe göre hızlı kaydırma", "Fast scroll by date"); stateDescription = text }.then(
                    if (seen || years) Modifier.pointerInput(total, h) {
                        detectVerticalDragGestures({ drag = f(state, total) }, { drag = null }, { drag = null }) { ch, d ->
                            ch.consume()
                            val n = ((drag ?: 0f) + d / h).coerceIn(0f, 1f)
                            drag = n
                            scope.launch { state.scrollToItem((n * (total - 1)).toInt()) }
                        }
                    } else Modifier,
                ),
                Alignment.CenterEnd,
            ) {
                val k by animateFloatAsState(if (drag != null) 1.18f else 1f, spring(.6f, 500f), label = "tutamak")
                Box(Modifier.padding(end = 6.dp).graphicsLayer { scaleX = k; scaleY = k }.size(28.dp, 44.dp).shadow(4.dp, CircleShape).clip(CircleShape).background(s.solid), Alignment.Center) { Icon(Ic.arrowsDownUp, 17.dp, s.accent) }
            }
        }
    }
}
private fun f(state: LazyGridState, total: Int) = (state.firstVisibleItemIndex.toFloat() / (total - state.layoutInfo.visibleItemsInfo.size).coerceAtLeast(1)).coerceIn(0f, 1f)

// ---- Izgara seçenekleri ----

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun SiftSheet(m: Model, close: () -> Unit) = Sheet(close) {
    T(tr("Göster", "Show"), 20.sp, 700, modifier = Modifier.padding(bottom = 6.dp))
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        for ((k, n) in listOf(
            Sift.ALL to tr("Tümü", "All items"), Sift.FAV to tr("Favoriler", "Favourites"), Sift.PHOTO to tr("Fotoğraflar", "Photos"), Sift.VIDEO to tr("Videolar", "Videos"),
            Sift.EDITED to tr("Düzenlenenler", "Edited"), Sift.UNSORTED to tr("Albümde olmayanlar", "Not in an album"),
        )) Pill(n, chosen = m.sift == k) { m.sift = k }
    }
    T(tr("Sırala", "Sort by"), 16.sp, 700, modifier = Modifier.padding(top = 12.dp, bottom = 4.dp))
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Pill(tr("Çekim tarihi", "Date taken"), chosen = !m.byAdded) { m.setGrid(added = false) }
        Pill(tr("Eklenme tarihi", "Date added"), chosen = m.byAdded) { m.setGrid(added = true) }
    }
    Card(Modifier.padding(top = 14.dp)) {
        Toggle(tr("Ekran görüntülerini gösterme", "Hide screenshots"), icon = Ic.deviceMobile, on = m.noShots) { m.setGrid(shots = it) }
        Toggle(tr("Kendi oranlarında göster", "Show full aspect ratio"), tr("Fotoğraflar kareye kırpılmaz", "Photos are not cropped to squares"), Ic.frameCorners, m.whole) { m.setGrid(ratio = it) }
    }
}
