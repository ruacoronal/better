package io.github.ruacoronal.better

import android.net.Uri
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyGridState
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil3.compose.AsyncImage
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.time.LocalDate
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.DisposableEffect
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.layout.positionInWindow
import java.time.format.DateTimeFormatter
import java.util.Locale
import kotlin.math.roundToInt

/** Küçük resim isteği: Android'in kendi küçük resim önbelleğinden okunur. `stamp` değişince yenilenir. */
data class Thumb(val uri: Uri, val px: Int, val stamp: Long)

val Shot.thumb get() = Thumb(uri, 360, stamp)
val lang: Locale get() = if (turkish) Locale.forLanguageTag("tr-TR") else Locale.getDefault().takeIf { it.language == "en" } ?: Locale.UK

fun dayText(d: LocalDate, g: Group = Group.DAY, today: LocalDate = LocalDate.now()): String {
    fun f(p: String) = d.format(DateTimeFormatter.ofPattern(p, lang)).replaceFirstChar { it.titlecase(lang) }
    return when (g) {
        Group.YEAR -> d.year.toString()
        Group.MONTH -> f("LLLL yyyy")
        Group.DAY -> when {
            d == today -> tr("Bugün", "Today")
            d == today.minusDays(1) -> tr("Dün", "Yesterday")
            d.year == today.year -> f("d MMMM EEEE")
            else -> f("d MMMM yyyy")
        }
    }
}

fun say(s: Shot): String = listOfNotNull(
    if (s.video) tr("Video", "Video") + " " + clock(s.dur) else tr("Fotoğraf", "Photo"),
    s.day.format(DateTimeFormatter.ofPattern("d MMMM yyyy", lang)), if (s.fav) tr("favori", "favourite") else null, s.name,
).joinToString(", ")

@Composable
fun Tile(s: Shot, modifier: Modifier = Modifier, picking: Boolean = false, chosen: Boolean = false, small: Boolean = false, badge: String? = null, whole: Boolean = false) {
    val sway by animateDpAsState(if (chosen) 9.dp else 0.dp, label = "sec", animationSpec = androidx.compose.animation.core.spring(.6f, 600f))
    val pad = sway.coerceAtLeast(0.dp) // yay sıfırı aşıp eksiye iner; eksi boşluk uygulamayı kapatır
    Box(modifier.aspectRatio(1f).background(if (chosen) Skin.now.accent.copy(alpha = 0.22f) else Skin.now.fill)) {
        AsyncImage(s.thumb, null, Modifier.fillMaxSize().padding(pad).clip(RoundedCornerShape(pad)), contentScale = if (whole) ContentScale.Fit else ContentScale.Crop)
        if (!small) {
            if (s.video || s.fav || s.gif || badge != null) Row(
                Modifier.align(Alignment.BottomStart).fillMaxWidth().background(Brush.verticalGradient(listOf(Color.Transparent, Color(0x99000000)))).padding(horizontal = 6.dp, vertical = 4.dp),
                Arrangement.spacedBy(4.dp), Alignment.CenterVertically,
            ) {
                if (s.fav) Icon(Ic.heart, 14.dp, Color.White, true)
                Spacer(Modifier.weight(1f))
                if (badge != null) T(badge, 11.sp, 600, Color.White, max = 1)
                else if (s.gif) T("GIF", 11.sp, 700, Color.White)
                else if (s.video) T(clock(s.dur), 11.sp, 600, Color.White)
            }
        }
        if (picking) Box(Modifier.align(Alignment.TopEnd).padding(6.dp).clip(CircleShape).background(if (chosen) Color.White else Color(0x55000000))) {
            Icon(if (chosen) Ic.checkCircle else Ic.circle, 24.dp, if (chosen) Color(0xFF0066D6) else Color.White, chosen)
        }
    }
}

/** Parmakla büyütüp küçültülen sütun sayıları. */
private val STEPS = listOf(2, 3, 4, 6, 9)

/** Bütün galerilerin ortak ızgarası: gün başlıkları, iki parmakla yoğunluk, sürükleyerek seçme, tarihli hızlı kaydırma. */
@Composable
fun Grid(m: Model, src: Src, shots: List<Shot>, pad: PaddingValues, state: LazyGridState = rememberLazyGridState(), heads: Boolean = true, top: (@Composable () -> Unit)? = null) {
    val dens = LocalDensity.current
    val hap = LocalHapticFeedback.current
    var step by remember { mutableIntStateOf(m.prefs.getInt("sutun", 1).coerceIn(STEPS.indices)) }
    var origin by remember { mutableStateOf(Offset.Zero) }
    BoxWithConstraints(Modifier.fillMaxSize().onGloballyPositioned { origin = it.positionInWindow() }) {
        // Geniş ekranda (tablet, yatay) kareler büyümez, sayıları artar.
        val cols = (STEPS[step] * maxOf(1f, maxWidth.value / 420f)).roundToInt()
        val group = if (step >= 4) Group.YEAR else if (step == 3) Group.MONTH else Group.DAY
        val flat = remember(shots, group, heads) { if (heads) cells(shots, group) else shots.mapIndexed { i, s -> Cell.Item(i, s) } }
        val lead = if (top != null) 1 else 0
        val now by rememberUpdatedState(flat)
        val list by rememberUpdatedState(shots)
        var pull by remember { mutableFloatStateOf(0f) }

        DisposableEffect(state) {
            val b = Board(
                { id ->
                    val l = state.layoutInfo
                    l.visibleItemsInfo.firstOrNull { it.key == id }?.let { i -> Rect(Offset(origin.x + i.offset.x, origin.y + i.offset.y - l.viewportStartOffset), Size(i.size.width.toFloat(), i.size.height.toFloat())) }
                },
                { id -> val i = now.indexOfFirst { it is Cell.Item && it.shot.id == id }; if (i >= 0) state.scrollToItem(i + lead, -state.layoutInfo.viewportSize.height / 3) },
            )
            m.boards += b
            onDispose { m.boards -= b }
        }
        // Aylar görünümünden seçilen aya gidilir.
        val jump = m.jump
        if (src == Src.All && jump != null) LaunchedEffect(jump, flat) {
            val i = marks(flat).firstOrNull { it.date <= jump }?.row ?: 0
            state.scrollToItem(if (i == 0) 0 else i + lead)
            m.jump = null
        }

        fun at(p: Offset): Cell? {
            val y = p.y + state.layoutInfo.viewportStartOffset
            val hit = state.layoutInfo.visibleItemsInfo.firstOrNull { p.x >= it.offset.x && p.x < it.offset.x + it.size.width && y >= it.offset.y && y < it.offset.y + it.size.height }
            return hit?.let { now.getOrNull(it.index - lead) }
        }
        LazyVerticalGrid(
            GridCells.Fixed(cols),
            Modifier.fillMaxSize()
                .pointerInput(Unit) {
                    awaitEachGesture {
                        awaitFirstDown(false, PointerEventPass.Initial)
                        var z = 1f
                        do {
                            val e = awaitPointerEvent(PointerEventPass.Initial)
                            if (e.changes.count { it.pressed } > 1) {
                                z *= e.calculateZoom()
                                e.changes.forEach { it.consume() }
                                val n = if (z > 1.35f) step - 1 else if (z < 0.74f) step + 1 else step
                                if (n > STEPS.lastIndex && src == Src.All && heads) { m.scale = 1; z = 1f; hap.performHapticFeedback(HapticFeedbackType.SegmentTick) }
                                else if (n != step && n in STEPS.indices) { step = n; z = 1f; m.prefs.edit().putInt("sutun", n).apply(); hap.performHapticFeedback(HapticFeedbackType.SegmentTick) }
                            }
                        } while (e.changes.any { it.pressed })
                    }
                }
                .pointerInput(Unit) {
                    var from = -1
                    var base = emptySet<Long>()
                    var on = true
                    detectDragGesturesAfterLongPress(
                        onDragStart = { p ->
                            val c = at(p) as? Cell.Item
                            from = c?.index ?: -1
                            if (c != null) {
                                hap.performHapticFeedback(HapticFeedbackType.LongPress)
                                on = c.shot.id !in m.sel
                                base = m.sel
                                m.picking = true
                                m.sel = if (on) base + c.shot.id else base - c.shot.id
                            }
                        },
                        onDragEnd = { pull = 0f }, onDragCancel = { pull = 0f },
                    ) { ch, _ ->
                        ch.consume()
                        if (from >= 0) {
                            val edge = 110.dp.toPx()
                            pull = if (ch.position.y < edge) (ch.position.y - edge) / 9 else if (ch.position.y > size.height - edge) (ch.position.y - size.height + edge) / 9 else 0f
                            val to = (at(ch.position) as? Cell.Item)?.index
                            if (to != null) {
                                val part = (minOf(from, to)..maxOf(from, to)).mapNotNullTo(HashSet()) { list.getOrNull(it)?.id }
                                m.sel = if (on) base + part else base - part
                            }
                        }
                    }
                },
            state, pad, horizontalArrangement = Arrangement.spacedBy(if (cols > 8) 1.dp else 2.dp), verticalArrangement = Arrangement.spacedBy(if (cols > 8) 1.dp else 2.dp),
        ) {
            if (top != null) item("top", { GridItemSpan(maxLineSpan) }, "top") { top() }
            items(flat, { if (it is Cell.Item) it.shot.id else "h" + (it as Cell.Head).date + it.first }, { if (it is Cell.Head) GridItemSpan(maxLineSpan) else GridItemSpan(1) }, { if (it is Cell.Head) 0 else 1 }) { c ->
                when (c) {
                    is Cell.Head -> {
                        val ids = if (m.picking) remember(c, shots) { (c.first..c.last).mapNotNull { shots.getOrNull(it)?.id } } else emptyList()
                        val full = m.picking && ids.all { it in m.sel }
                        Row(Modifier.fillMaxWidth().padding(start = 12.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                            T(dayText(c.date, c.group), 16.sp, 700, modifier = Modifier.weight(1f).padding(vertical = 13.dp).semantics { heading() })
                            if (m.picking) IconBtn(if (full) Ic.checkCircle else Ic.circle, tr("Bu bölümü seç", "Select this section"), color = if (full) Skin.now.accent else Skin.now.dim, fill = full, chosen = full) { m.sel = if (full) m.sel - ids.toSet() else m.sel + ids }
                        }
                    }
                    is Cell.Item -> {
                        val s = c.shot
                        val on = s.id in m.sel
                        Tile(
                            s,
                            Modifier.animateItem().graphicsLayer { alpha = if (m.flying == s.id) 0f else 1f }.clickable(remember { MutableInteractionSource() }, null, onClickLabel = if (m.picking) tr("seç", "select") else tr("aç", "open")) { if (m.picking) m.toggle(s.id) else m.go(Page.View(src, s.id)) }
                                .semantics { contentDescription = say(s); if (m.picking) selected = on },
                            m.picking, on, cols > 8,
                            when (src) { Src.Trash -> trn(maxOf(0, ((s.expires * 1000 - System.currentTimeMillis()) / 86_400_000).toInt()), "%d gün", "%d day", "%d days"); Src.Big -> sizeText(s.size, lang); else -> null },
                            m.whole,
                        )
                    }
                }
            }
        }
        LaunchedEffect(pull != 0f) { while (isActive && pull != 0f) { state.scrollBy(pull); delay(16) } }
        if (shots.size > 24 && heads) Rail(state, flat, lead, pad)
    }
}

/** Alt sekmeler ve ana ekran. */
@Composable
fun Home(m: Model) {
    val b = rememberBackdrop()
    val grid = rememberLazyGridState()
    val keep = androidx.compose.runtime.saveable.rememberSaveableStateHolder()
    var sift by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    BackHandler(m.picking || m.tab != 0) { m.back() }
    Box(Modifier.fillMaxSize().background(Skin.now.bg)) {
        Box(Modifier.fillMaxSize().backdrop(b).background(Skin.now.bg)) {
            AnimatedContent(m.tab, transitionSpec = { (fadeIn(tween(190, 50)) + scaleIn(tween(220), .975f)).togetherWith(fadeOut(tween(110))) }, label = "sekme") { t ->
                keep.SaveableStateProvider(t) {
                    when (t) {
                        0 -> Timeline(m, grid)
                        1 -> AlbumsTab(m)
                        2 -> SearchTab(m)
                        else -> ToolsTab(m)
                    }
                }
            }
        }
        CompositionLocalProvider(LocalBackdrop provides b) {
            if (m.tab == 0) TopBar(m, tr("Fotoğraflar", "Photos"), Src.All) {
                val on = m.sift != Sift.ALL || m.noShots || m.byAdded
                IconBtn(Ic.funnelSimple, tr("Süz ve sırala", "Filter and sort"), color = if (on) Skin.now.accent else Skin.now.text, chosen = on) { sift = true }
            }
            if (m.tab == 2 && m.picking) TopBar(m, "", Src.Found(m.search))
            AnimatedVisibility(!m.picking, Modifier.align(Alignment.BottomCenter), fadeIn() + slideInVertically { it / 2 }, fadeOut() + slideOutVertically { it / 2 }) {
                Column(Modifier.navigationBarsPadding(), horizontalAlignment = Alignment.CenterHorizontally) {
                AnimatedVisibility(m.tab == 0 && m.ready && m.timeline.isNotEmpty()) {
                    Segments(listOf(tr("Yıllar", "Years"), tr("Aylar", "Months"), tr("Tümü", "All")), m.scale, Modifier.width(264.dp)) { n -> if (n == 2 && m.scale == 2) scope.launch { grid.animateScrollToItem(0) }; m.scale = n }
                }
                Row(Modifier.padding(horizontal = 16.dp, vertical = 10.dp).widthIn(max = 480.dp).fillMaxWidth().glass(CircleShape).padding(horizontal = 8.dp, vertical = 4.dp), Arrangement.SpaceBetween) {
                    val t = listOf(Triple(Ic.images, tr("Fotoğraflar", "Photos"), 0), Triple(Ic.squaresFour, tr("Albümler", "Albums"), 1), Triple(Ic.magnifyingGlass, tr("Ara", "Search"), 2), Triple(Ic.slidersHorizontal, tr("Araçlar", "Tools"), 3))
                    for ((i, l, n) in t) Tool(i, l, if (m.tab == n) Skin.now.accent else Skin.now.dim, m.tab == n, chosen = m.tab == n, modifier = Modifier.weight(1f)) {
                        if (m.tab == n && n == 0) scope.launch { grid.scrollToItem(0) }
                        m.tab = n
                    }
                }
                }
            }
            if (m.picking) PickBar(m, if (m.tab == 2) Src.Found(m.search) else Src.All, Modifier.align(Alignment.BottomCenter))
        }
    }
    if (sift) SiftSheet(m) { sift = false }
}

/** Seçim sırasında sayıyı ve "tümünü seç"i, değilse başlığı gösteren üst çubuk. */
@Composable
fun TopBar(m: Model, title: String, src: Src, back: (() -> Unit)? = null, actions: @Composable () -> Unit = {}) {
    Row(Modifier.topEdge().padding(horizontal = 12.dp, vertical = 6.dp).fillMaxWidth().glass(CircleShape).padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        if (m.picking) {
            IconBtn(Ic.x, tr("Seçimi bitir", "Finish selecting")) { m.unpick() }
            val v = m.sel.size
            val sum = remember(m.sel) { m.sel.sumOf { m.find(it)?.size ?: 0L } }
            T(trn(v, "%d seçili", "%d selected", "%d selected") + if (v > 0) " · " + sizeText(sum, lang) else "", 16.sp, 700, modifier = Modifier.weight(1f).padding(horizontal = 4.dp), max = 1)
            val every = m.list(src)
            val full = every.isNotEmpty() && v >= every.size
            IconBtn(Ic.selectionAll, if (full) tr("Hiçbirini seçme", "Select none") else tr("Tümünü seç", "Select all"), color = if (full) Skin.now.accent else Skin.now.text) { m.sel = if (full) emptySet() else every.mapTo(HashSet()) { it.id } }
        } else {
            if (back != null) IconBtn(Ic.caretLeft, tr("Geri", "Back"), click = back)
            T(title, 20.sp, 700, modifier = Modifier.weight(1f).padding(start = if (back == null) 14.dp else 4.dp, end = 4.dp).padding(vertical = 11.dp).semantics { heading() }, max = 1)
            actions()
            IconBtn(Ic.checkCircle, tr("Seç", "Select")) { m.picking = true }
            if (back == null) IconBtn(Ic.gear, tr("Ayarlar", "Settings")) { m.go(Page.Settings) }
        }
    }
}

@Composable
private fun Timeline(m: Model, grid: LazyGridState) {
    val scope = rememberCoroutineScope()
    val v = m.main
    if (!m.ready) return
    if (v.isEmpty() && m.timeline.isNotEmpty()) return Empty(Ic.funnelSimple, tr("Bu süzgeçle eşleşen öğe yok", "Nothing matches this filter"), "") { Pill(tr("Süzgeci kaldır", "Clear filter"), main = true) { m.sift = Sift.ALL; m.setGrid(shots = false) } }
    if (v.isEmpty()) return Empty(Ic.images, tr("Burada henüz bir şey yok", "Nothing here yet"), if (m.access == Access.PART) tr("Better yalnızca seçtiğiniz fotoğrafları görebiliyor.", "Better can only see the photos you selected.") else tr("Çektiğiniz fotoğraf ve videolar tarih sırasıyla burada durur.", "Your photos and videos will appear here by date.")) { if (m.access == Access.PART) AccessPill() }
    // Yıllar ve aylar çekim tarihine göredir; sıralama yalnız "Tümü"nü etkiler.
    val dated = if (m.byAdded) remember(v) { v.sortedByDescending { it.taken } } else v
    val years = rememberLazyListState()
    val months = rememberLazyListState()
    val pad = barPadding(76.dp, 150.dp)
    AnimatedContent(if (m.picking) 2 else m.scale, transitionSpec = {
        // Yakınlaşırken içerik büyüyerek gelir, uzaklaşırken küçülerek.
        val k = if (targetState > initialState) .86f else 1.12f
        (fadeIn(tween(230)) + scaleIn(spring(.9f, 380f), k)).togetherWith(fadeOut(tween(160)) + scaleOut(tween(230), 2f - k))
    }, label = "olcek") { scale -> when (scale) {
    0 -> YearsView(dated, years, pad) { d ->
        // Aylar henüz ekranda değil; kaydırma ilk ölçümüne bırakılır.
        months.requestScrollToItem(spans(dated, false).indexOfFirst { it.date.year == d.year }.coerceAtLeast(0))
        m.scale = 1
    }
    1 -> MonthsView(dated, months, pad, { m.extras[it.id]?.place ?: "" }) { d -> m.jump = d; m.scale = 2 }
    else -> Grid(m, Src.All, v, barPadding(68.dp, 150.dp), grid, heads = !m.byAdded) {
        Column {
            if (m.access == Access.PART) Row(Modifier.fillMaxWidth().padding(12.dp).clip(RoundedCornerShape(18.dp)).background(Skin.now.card).padding(start = 16.dp, end = 8.dp, top = 6.dp, bottom = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                T(tr("Yalnızca seçtiğiniz fotoğraflar görünüyor.", "Only the photos you selected are shown."), 14.sp, modifier = Modifier.weight(1f))
                AccessPill()
            }
            if (m.sift == Sift.ALL) Memories(m)
        }
    } } }
}

/** Geçmiş yıllarda bugüne denk gelen günler. */
@Composable
private fun Memories(m: Model) {
    val today = LocalDate.now()
    val v = remember(m.shown, today) { m.shown.filter { !it.screenshot }.filter { val d = it.day; d.monthValue == today.monthValue && d.dayOfMonth == today.dayOfMonth && d.year < today.year }.groupBy { it.day.year }.toList() }
    if (v.isEmpty() || !m.prefs.getBoolean("anilar", true)) return
    Column {
        T(tr("Bugün, geçmiş yıllarda", "On this day"), 16.sp, 700, modifier = Modifier.padding(start = 12.dp, top = 12.dp, bottom = 8.dp).semantics { heading() })
        Row(Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 12.dp), Arrangement.spacedBy(10.dp)) {
            for ((y, s) in v) Box(Modifier.size(132.dp, 172.dp).press(trn(today.year - y, "%d yıl önce", "%d year ago", "%d years ago")) { m.go(Page.View(Src.All, s[0].id, s.map { it.id })) }.clip(RoundedCornerShape(18.dp)).background(Skin.now.fill)) {
                AsyncImage(s[0].thumb.copy(px = 512), null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
                Column(Modifier.align(Alignment.BottomStart).fillMaxWidth().background(Brush.verticalGradient(listOf(Color.Transparent, Color(0xB3000000)))).padding(12.dp)) {
                    T(trn(today.year - y, "%d yıl önce", "%d year ago", "%d years ago"), 15.sp, 700, Color.White)
                    T(trn(s.size, "%d öğe", "%d item", "%d items"), 12.sp, 500, Color(0xE6FFFFFF))
                }
            }
        }
    }
}

/** Seçilenlerle yapılabilecekler. */
@Composable
fun PickBar(m: Model, src: Src, modifier: Modifier = Modifier) {
    val c = LocalContext.current
    var sheet by remember { mutableStateOf("") }
    val v = { m.picked(src) }
    val any = m.sel.isNotEmpty()
    Row(modifier.navigationBarsPadding().padding(horizontal = 12.dp, vertical = 10.dp).widthIn(max = 560.dp).fillMaxWidth().glass(RoundedCornerShape(28.dp)).padding(horizontal = 6.dp, vertical = 4.dp), Arrangement.SpaceEvenly) {
        if (src == Src.Trash) {
            Tool(Ic.clockCounterClockwise, tr("Geri yükle", "Restore"), on = any) { m.restore(v()) }
            Tool(Ic.trash, tr("Kalıcı sil", "Delete forever"), Skin.now.danger, on = any) { m.erase(v()) }
        } else {
            Tool(Ic.shareNetwork, tr("Paylaş", "Share"), on = any) { sheet = "paylas" }
            Tool(Ic.heart, tr("Favori", "Favourite"), on = any) { val p = v(); m.fav(p, !p.all { it.fav }) }
            Tool(Ic.folderSimplePlus, tr("Albüm", "Album"), on = any) { sheet = "album" }
            Tool(Ic.trash, tr("Sil", "Delete"), Skin.now.danger, on = any) { m.bin(v()) }
            Tool(Ic.dotsThree, tr("Diğer", "More"), on = any) { sheet = "diger" }
        }
    }
    val close = { sheet = "" }
    when (sheet) {
        "paylas" -> ShareSheet(m, remember { v() }, close)
        "album" -> AlbumSheet(m, remember { v() }, close)
        "etiket" -> TagSheet(m, remember { v() }, close)
        "aciklama" -> { val p = remember { v() }; AskText(tr("Açıklama", "Caption"), m.extras[p.firstOrNull()?.id]?.caption ?: "", tr("Kaydet", "Save"), close = close) { m.caption(p, it); m.unpick() } }
        "klasor" -> FolderSheet(m, remember { v() }, close)
        "donustur" -> ConvertSheet(m, remember { v() }, close)
        "diger" -> Sheet(close) {
            val p = remember { v() }
            val pics = p.filter { !it.video }
            Card {
                if (src is Src.Mine) Line(tr("Bu albümden çıkar", "Remove from this album"), tr("Dosyalar silinmez", "Files are not deleted"), Ic.minus) { m.take(p, src.aid); close() }
                Line(tr("Etiketle ve puanla", "Tag and rate"), icon = Ic.tag) { sheet = "etiket" }
                Line(tr("Klasöre taşı ya da kopyala", "Move or copy to a folder"), icon = Ic.folderOpen) { sheet = "klasor" }
                Line(tr("Slayt gösterisi", "Slideshow"), icon = Ic.slideshow) { val ids = p.map { it.id }; m.unpick(); m.go(Page.Slides(ids, 0)) }
                if (pics.size in 2..9) Line(tr("Kolaj yap", "Make a collage"), icon = Ic.layout) { val ids = pics.map { it.id }; m.unpick(); m.go(Page.Collage(ids)) }
                if (pics.isNotEmpty()) Line(tr("Boyutlandır ve dönüştür", "Resize and convert"), icon = Ic.fileImage) { sheet = "donustur" }
                m.copied?.let { q -> if (pics.isNotEmpty()) Line(tr("Son düzenlemeyi uygula", "Paste last edits"), tr("Renk ayarları yeni kopyalara uygulanır", "Applies the colour edits to new copies"), Ic.magicWand) { m.pasteEdit(pics, q); m.unpick(); close() } }
                Line(tr("Açıklama yaz", "Add caption"), icon = Ic.notePencil) { sheet = "aciklama" }
                Line(tr("Tarihi düzelt", "Adjust date"), tr("Hepsi aynı kadar kayar; dosyalar değişmez", "All shift by the same amount; files do not change"), Ic.calendarDots) { close(); askDate(c, p[0].taken) { m.redate(p, it); m.unpick() } }
                if (src == Src.Hidden) Line(tr("Gizlemeyi kaldır", "Unhide"), icon = Ic.eye) { m.hide(p, false); close() }
                else Line(tr("Gizle", "Hide"), tr("Better'da gizlenir; dosya yerinde kalır", "Hidden in Better; the file stays in place"), Ic.eyeSlash) { m.hide(p, true); close() }
            }
        }
    }
}

/** Bir klasörün, albümün, etiketin ya da özel listenin ekranı. */
@Composable
fun GridPage(m: Model, src: Src) {
    val b = rememberBackdrop()
    var v by remember(src) { mutableStateOf<List<Shot>?>(null) }
    LaunchedEffect(m.rev, m.unlocked, src) { v = withContext(Dispatchers.Default) { m.list(src) } }
    var ask by remember { mutableStateOf("") }
    BackHandler { m.back() }
    Box(Modifier.fillMaxSize().background(Skin.now.bg)) {
        Box(Modifier.fillMaxSize().backdrop(b).background(Skin.now.bg)) {
            val l = v
            if (src == Src.Hidden && !m.unlocked) Locked(tr("Gizli bölüm kilitli", "Hidden items are locked")) { m.unlocked = true }
            else if (l != null && l.isEmpty()) Empty(if (src == Src.Trash) Ic.trash else Ic.imageSquare, if (src == Src.Trash) tr("Çöp kutusu boş", "The bin is empty") else tr("Burada öğe yok", "No items here"), if (src == Src.Trash) tr("Sildikleriniz burada 30 gün bekler.", "Deleted items wait here for 30 days.") else if (src is Src.Mine) tr("Fotoğraf seçip Albüm düğmesine dokunarak ekleyin.", "Select photos and tap Album to add them.") else "")
            else if (l != null) Grid(m, src, l, barPadding(68.dp, 96.dp), heads = src != Src.Trash && src != Src.Big)
        }
        CompositionLocalProvider(LocalBackdrop provides b) {
            TopBar(m, m.title(src), src, { m.back() }) {
                if (src is Src.Mine) IconBtn(Ic.dotsThree, tr("Albüm seçenekleri", "Album options")) { ask = "menu" }
                if (src == Src.Trash && v?.isNotEmpty() == true) Pill(tr("Boşalt", "Empty"), danger = true) { m.erase(m.trash) }
            }
            if (m.picking) PickBar(m, src, Modifier.align(Alignment.BottomCenter))
        }
    }
    if (src is Src.Mine) when (ask) {
        "menu" -> Sheet({ ask = "" }) {
            Card {
                Line(tr("Adını değiştir", "Rename"), icon = Ic.pencilSimple) { ask = "ad" }
                Line(tr("Albümü kaldır", "Remove album"), tr("Fotoğraflar silinmez", "Photos are not deleted"), Ic.trash, Skin.now.danger) { ask = "sil" }
            }
        }
        "ad" -> AskText(tr("Albüm adı", "Album name"), m.title(src), tr("Kaydet", "Save"), close = { ask = "" }) { m.renameAlbum(src.aid, it) }
        "sil" -> Confirm(tr("Albüm kaldırılsın mı?", "Remove this album?"), tr("İçindeki fotoğraf ve videolar telefonunuzda kalır.", "The photos and videos in it stay on your phone."), tr("Albümü kaldır", "Remove album"), true, { ask = "" }) { m.dropAlbum(src.aid); m.back() }
    }
}
