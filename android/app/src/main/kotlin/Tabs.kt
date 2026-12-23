package io.github.ruacoronal.better

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.lazy.grid.*
import androidx.compose.foundation.shape.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.*
import androidx.compose.ui.graphics.*
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.*
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.*
import coil3.compose.AsyncImage
import kotlinx.coroutines.*

import android.content.Intent
import android.net.Uri
import android.provider.Settings
import java.time.YearMonth

// ---- Seçim sayfaları ----

@Composable
fun ShareSheet(m: Model, v: List<Shot>, close: () -> Unit) = Sheet(close) {
    val c = LocalContext.current
    Card {
        Line(tr("Olduğu gibi paylaş", "Share as is"), tr("Konum ve kamera bilgisi dosyanın içinde gider", "Includes location and camera details"), Ic.shareNetwork) { m.send(c, v, false); m.unpick(); close() }
        Line(tr("Bilgisiz paylaş", "Share without details"), tr("Konum, tarih, kamera ve dosya adı çıkarılır; kalite değişmez", "Removes location, date, camera and file name; quality stays the same"), Ic.shieldCheck) { m.send(c, v, true); m.unpick(); close() }
    }
}

@Composable
fun AlbumSheet(m: Model, v: List<Shot>, close: () -> Unit) {
    var new by remember { mutableStateOf(m.albums.isEmpty()) }
    if (new) AskText(tr("Yeni albüm", "New album"), "", tr("Oluştur", "Create"), close = close) { m.newAlbum(it, v) }
    else Sheet(close) {
        T(tr("Albüme ekle", "Add to album"), 20.sp, 700)
        T(tr("Dosyalar yerinden oynamaz; bir fotoğraf birden çok albümde olabilir.", "Files stay where they are; a photo can be in several albums."), 13.sp, color = Skin.now.dim, modifier = Modifier.padding(top = 4.dp, bottom = 12.dp))
        LazyColumn(Modifier.heightIn(max = 420.dp).clip(RoundedCornerShape(20.dp)).background(Skin.now.card)) {
            item { Line(tr("Yeni albüm", "New album"), icon = Ic.plus) { new = true } }
            items(m.albums, { it.aid }) { a ->
                val n = remember(m.rev) { v.count { m.extras[it.id]?.albums?.contains(a.aid) == true } }
                Line(a.name, if (n == v.size) tr("Zaten içinde", "Already in it") else null, Ic.imageSquare) { m.put(v, a.aid); close() }
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun TagSheet(m: Model, v: List<Shot>, close: () -> Unit) = Sheet(close) {
    var t by remember { mutableStateOf("") }
    val x = v.map { m.extras[it.id] ?: NONE }
    T(if (v.size == 1) tr("Etiket ve puan", "Tags and rating") else trn(v.size, "%d öğe için etiket ve puan", "Tags and rating for %d item", "Tags and rating for %d items"), 20.sp, 700)
    Stars(x.map { it.rating }.distinct().singleOrNull() ?: 0) { m.rate(v, it) }
    Field(t, tr("Etiket ekle", "Add a tag"), Modifier.fillMaxWidth(), go = { m.tag(v, t); t = "" }) { t = it }
    val all = x.flatMap { it.tags }.distinct().sortedBy(::fold)
    FlowRow(Modifier.padding(vertical = 10.dp), Arrangement.spacedBy(8.dp)) {
        for (g in all) Pill("$g  ×", chosen = true) { m.untag(v, g) }
        for ((g, _) in m.tags.filter { it.first !in all && (t.isBlank() || fold(it.first).contains(fold(t))) }.take(14)) Pill(g) { m.tag(v, g); t = "" }
    }
    Pill(tr("Tamam", "Done"), Modifier.fillMaxWidth(), main = true) { if (t.isNotBlank()) m.tag(v, t); m.unpick(); close() }
}

@Composable
fun Stars(n: Int, set: (Int) -> Unit) = Row(Modifier.padding(vertical = 6.dp).semantics { stateDescription = trn(n, "%d yıldız", "%d star", "%d stars") }) {
    for (i in 1..5) IconBtn(Ic.star, trn(i, "%d yıldız ver", "Rate %d star", "Rate %d stars"), color = if (i <= n) Color(0xFFFFB400) else Skin.now.dim, fill = i <= n) { set(if (i == n) 0 else i) }
}

@Composable
fun FolderSheet(m: Model, v: List<Shot>, close: () -> Unit) {
    var dir by remember { mutableStateOf<String?>(null) }
    var new by remember { mutableStateOf(false) }
    val video = v.any { it.video }
    if (new) AskText(tr("Yeni klasör", "New folder"), "", tr("Devam", "Continue"), close = { new = false }) {
        val n = it.trim().replace(Regex("""[\\/:*?"<>|\u0000-\u001f]"""), "_").trim('.', ' ')
        if (n.isNotEmpty()) dir = "Pictures/$n/"
    }
    else Sheet(close) {
        val d = dir
        if (d == null) {
            T(tr("Hangi klasöre?", "Which folder?"), 20.sp, 700, modifier = Modifier.padding(bottom = 12.dp))
            val f = remember { m.folders.filter { writable(it.dir, video && v.all { s -> s.video }) == it.dir }.distinctBy { it.dir } }
            LazyColumn(Modifier.heightIn(max = 420.dp).clip(RoundedCornerShape(20.dp)).background(Skin.now.card)) {
                item { Line(tr("Yeni klasör", "New folder"), icon = Ic.folderSimplePlus) { new = true } }
                items(f, { it.dir }) { Line(it.name, it.dir.trimEnd('/'), Ic.folder) { dir = it.dir } }
            }
        } else {
            T(d.trimEnd('/').substringAfterLast('/'), 20.sp, 700, modifier = Modifier.padding(bottom = 12.dp))
            Card {
                Line(tr("Taşı", "Move"), tr("Dosyanın yeri değişir", "Changes where the file is stored"), Ic.folderOpen) { m.moveTo(v, d); close() }
                Line(tr("Kopyala", "Copy"), tr("Özgün dosya yerinde kalır", "The original stays in place"), Ic.copySimple) { m.copyTo(v, d); close() }
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun ConvertSheet(m: Model, v: List<Shot>, close: () -> Unit) = Sheet(close) {
    var mime by remember { mutableStateOf("image/jpeg") }
    var side by remember { mutableIntStateOf(16384) }
    var q by remember { mutableFloatStateOf(90f) }
    T(tr("Boyutlandır ve dönüştür", "Resize and convert"), 20.sp, 700)
    T(tr("Yeni kopyalar kaydedilir, özgün dosyalar değişmez.", "Saves new copies; the originals do not change."), 13.sp, color = Skin.now.dim, modifier = Modifier.padding(vertical = 6.dp))
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) { for ((k, n) in listOf("image/jpeg" to "JPEG", "image/png" to "PNG", "image/webp" to "WebP")) Pill(n, chosen = mime == k) { mime = k } }
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) { for ((k, n) in listOf(16384 to tr("Özgün boyut", "Original size"), 4096 to "4096", 2048 to "2048", 1280 to "1280")) Pill(n, chosen = side == k) { side = k } }
    if (mime != "image/png") {
        T(tr("Kalite", "Quality") + " %" + q.toInt(), 14.sp, 500, modifier = Modifier.padding(top = 8.dp))
        Bar(q, 40f..100f, tr("Kalite", "Quality"), q.toInt().toString()) { q = it }
    }
    Pill(tr("Kopyaları kaydet", "Save copies"), Modifier.fillMaxWidth().padding(top = 8.dp), main = true) { m.convert(v, mime, side, q.toInt()); close() }
}

// ---- Albümler ----

@Composable
private fun Cover(name: String, count: Int, cover: Shot?, icon: Int, click: () -> Unit) =
    Column(Modifier.press("$name, " + trn(count, "%d öğe", "%d item", "%d items"), click = click)) {
        Box(Modifier.fillMaxWidth().aspectRatio(1f).clip(RoundedCornerShape(18.dp)).background(Skin.now.fill), Alignment.Center) {
            if (cover != null) AsyncImage(cover.thumb.copy(px = 512), null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop) else Icon(icon, 40.dp, Skin.now.dim)
        }
        T(name, 15.sp, 600, modifier = Modifier.padding(top = 7.dp), max = 1)
        T(count.toString(), 13.sp, color = Skin.now.dim)
    }

@Composable
fun AlbumsTab(m: Model) {
    var new by remember { mutableStateOf(false) }
    val mine = remember(m.rev, m.albums) { m.albums.map { a -> a to m.list(Src.Mine(a.aid)) } }
    val span: LazyGridItemSpanScope.() -> GridItemSpan = { GridItemSpan(maxLineSpan) }
    LazyVerticalGrid(GridCells.Adaptive(150.dp), Modifier.fillMaxSize(), contentPadding = barPadding(8.dp, 104.dp).plus(16.dp), horizontalArrangement = Arrangement.spacedBy(14.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
        item(span = span) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                T(tr("Albümler", "Albums"), 30.sp, 700, modifier = Modifier.weight(1f).semantics { heading() })
                IconBtn(Ic.plus, tr("Yeni albüm", "New album"), color = Skin.now.accent) { new = true }
            }
        }
        item(span = span) {
            val fav = remember(m.rev) { m.list(Src.Fav) }
            Card {
                val end: @Composable RowScope.(Int) -> Unit = { T(it.toString(), 15.sp, color = Skin.now.dim); Icon(Ic.caretRight, 16.dp, Skin.now.dim) }
                Line(tr("Favoriler", "Favourites"), icon = Ic.heart, end = { end(fav.size) }) { m.go(Page.Grid(Src.Fav)) }
                Line(tr("Son eklenenler", "Recently added"), icon = Ic.plus) { m.go(Page.Grid(Src.Added)) }
                if (m.viewed.isNotEmpty()) Line(tr("Son bakılanlar", "Recently viewed"), icon = Ic.eyes) { m.go(Page.Grid(Src.Viewed)) }
                val ne = remember(m.rev) { m.shown.count { it.edited } }
                if (ne > 0) Line(tr("Düzenlenenler", "Edited"), icon = Ic.slidersHorizontal, end = { end(ne) }) { m.go(Page.Grid(Src.Edited)) }
                for ((k, i) in listOf(
                    Kind.VIDEO to Ic.videoCamera, Kind.SELFIE to Ic.userFocus, Kind.MOTION to Ic.live, Kind.SLOW to Ic.timer, Kind.SCREENSHOT to Ic.deviceMobile, Kind.RECORDING to Ic.record, Kind.GIF to Ic.gif,
                    Kind.PANO to Ic.panorama, Kind.RAW to Ic.aperture, Kind.TEXT to Ic.textT, Kind.RECEIPT to Ic.receipt, Kind.CODE to Ic.qrCode,
                )) {
                    val x = m.extras
                    val n = remember(m.shown, x) { m.shown.count { it.isKind(k, x[it.id] ?: NONE) } }
                    if (n > 0) Line(kindName(k), icon = i, end = { end(n) }) { m.go(Page.Grid(Src.Of(k))) }
                }
                Line(tr("Gizli", "Hidden"), icon = Ic.eyeSlash, end = { Icon(if (m.unlocked) Ic.lockOpen else Ic.lock, 18.dp, Skin.now.dim) }) { m.go(Page.Grid(Src.Hidden)) }
                Line(tr("Çöp kutusu", "Bin"), icon = Ic.trash, end = { end(m.trash.size) }) { m.go(Page.Grid(Src.Trash)) }
            }
        }
        if (mine.isNotEmpty()) {
            item(span = span) { Head(tr("Albümlerim", "My albums")) }
            items(mine, { "a" + it.first.aid }) { (a, v) -> Cover(a.name, v.size, v.firstOrNull(), Ic.imageSquare) { m.go(Page.Grid(Src.Mine(a.aid))) } }
        }
        @Composable fun shelf(title: String, v: List<Triple<String, String, Shot>>, go: (Int) -> Unit) = Column {
            Head(title)
            LazyRow(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                itemsIndexed(v) { i, (n, sub, s) ->
                    Box(Modifier.size(164.dp, 196.dp).press("$n, $sub") { go(i) }.clip(RoundedCornerShape(22.dp)).background(Skin.now.fill)) {
                        AsyncImage(s.thumb.copy(px = 512), null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
                        Column(Modifier.align(Alignment.BottomStart).fillMaxWidth().background(Brush.verticalGradient(listOf(Color.Transparent, Color(0xB3000000)))).padding(14.dp, 12.dp)) {
                            T(n, 16.sp, 700, Color.White, max = 2)
                            T(sub, 12.sp, 500, Color(0xE6FFFFFF), max = 1)
                        }
                    }
                }
            }
        }
        val many = { n: Int -> trn(n, "%d öğe", "%d item", "%d items") }
        if (m.events.isNotEmpty()) item(span = span) {
            val v = m.events.take(30)
            val names = v.map { e -> (if (e.place.isNotEmpty()) placeName(e.place, turkish) else if (e.from == e.to) dayText(e.from) else spanText(e.from, e.to)) to (if (e.place.isNotEmpty()) spanText(e.from, e.to) else many(e.shots.size)) }
            shelf(tr("Etkinlikler", "Events"), v.mapIndexed { i, e -> Triple(names[i].first, names[i].second, e.cover) }) { i -> m.go(Page.Grid(Src.Set(names[i].first, v[i].shots.map { it.id }))) }
        }
        if (m.places.isNotEmpty()) item(span = span) { val v = m.places.take(40); shelf(tr("Yerler", "Places"), v.map { Triple(placeName(it.first, turkish), many(it.second), it.third) }) { m.go(Page.Grid(Src.At(v[it].first))) } }
        if (m.things.isNotEmpty()) item(span = span) { val v = m.things.take(40); shelf(tr("İçinde ne var", "What's in them"), v.map { Triple(thingName(it.first, turkish), many(it.second), it.third) }) { m.go(Page.Grid(Src.Thing(v[it].first))) } }
        item(span = span) { Head(tr("Telefondaki klasörler", "Folders on this phone")) }
        items(m.folders, { "f" + it.bucket }) { f -> Cover(f.name, f.count, f.cover, Ic.folder) { m.go(Page.Grid(Src.Folder(f.bucket, f.name))) } }
    }
    if (new) AskText(tr("Yeni albüm", "New album"), "", tr("Oluştur", "Create"), close = { new = false }) { m.newAlbum(it, emptyList()) }
}

@Composable
fun PaddingValues.plus(side: Dp): PaddingValues {
    val d = LocalLayoutDirection.current
    return PaddingValues(calculateLeftPadding(d) + side, calculateTopPadding(), calculateRightPadding(d) + side, calculateBottomPadding())
}

// ---- Arama ----

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun SearchTab(m: Model) {
    var v by remember { mutableStateOf<List<Shot>?>(null) }
    LaunchedEffect(m.search, m.rev) {
        if (m.search.isBlank()) { v = null; return@LaunchedEffect }
        delay(120)
        v = withContext(Dispatchers.Default) { m.list(Src.Found(m.search)) }
    }
    val key = LocalSoftwareKeyboardController.current
    val pad = barPadding(0.dp, 96.dp)
    Column(Modifier.fillMaxSize()) {
        if (!m.picking) Column(Modifier.padding(top = pad.calculateTopPadding()).padding(horizontal = 16.dp)) {
            T(tr("Ara", "Search"), 30.sp, 700, modifier = Modifier.padding(top = 8.dp, bottom = 10.dp).semantics { heading() })
            Field(m.search, tr("Köpek, plaj, İzmir, fişteki yazı…", "Dog, beach, Izmir, text in a photo…"), Modifier.fillMaxWidth(), Ic.magnifyingGlass, go = { key?.hide() }) { m.search = it }
        }
        val l = v
        if (l == null || m.search.isBlank()) Column(Modifier.verticalScroll(rememberScrollState()).padding(horizontal = 16.dp).padding(bottom = pad.calculateBottomPadding())) {
            @Composable fun chips(title: String, c: List<String>) {
                if (c.isEmpty()) return
                Head(title)
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) { for (x in c) Pill(x) { m.search = x.let { if (title == TAGS()) "etiket:" + (if (' ' in it) "\"$it\"" else it) else it } } }
            }
            @Composable fun faces(title: String, v: List<Triple<String, Int, Shot>>, name: (String) -> String) {
                if (v.isEmpty()) return
                Head(title)
                LazyRow(horizontalArrangement = Arrangement.spacedBy(10.dp)) { items(v.take(24), { it.first }) { (k, _, s) ->
                    Column(Modifier.width(92.dp).press(name(k)) { m.search = name(k) }, horizontalAlignment = Alignment.CenterHorizontally) {
                        AsyncImage(s.thumb, null, Modifier.size(92.dp).clip(RoundedCornerShape(20.dp)).background(Skin.now.fill), contentScale = ContentScale.Crop)
                        T(name(k), 13.sp, 600, modifier = Modifier.padding(top = 5.dp), max = 1)
                    }
                } }
            }
            if (m.unseen > 0) T(trn(m.unseen, "Fotoğraflarınız telefonunuzda tanınıyor: %d öğe kaldı", "Recognising your photos on this phone: %d item left", "Recognising your photos on this phone: %d items left"), 13.sp, 500, Skin.now.dim, Modifier.padding(start = 4.dp, top = 12.dp))
            faces(tr("İçerik", "Content"), m.things) { thingName(it, turkish) }
            faces(tr("Yer", "Places"), m.places) { placeName(it, turkish) }
            val months = remember(m.rev, turkish) { m.shown.map { YearMonth.from(it.day) }.distinct().take(8).map { dayText(it.atDay(1), Group.MONTH) } }
            chips(tr("Tarih", "Date"), listOf(tr("bu hafta", "this week"), tr("geçen ay", "last month"), tr("geçen yıl", "last year")) + months)
            chips(tr("Tür", "Type"), listOf(tr("video", "video"), tr("ekran görüntüsü", "screenshot"), "gif", "panorama", tr("favori", "favourite").let { if (turkish) it else "favorites" }, tr("boyut:100mb", "size:100mb"), tr("puan:4", "rating:4")))
            chips(TAGS(), m.tags.take(16).map { it.first })
            val cams = remember(m.rev) { m.shown.mapNotNull { m.extras[it.id]?.camera?.ifEmpty { null } }.groupingBy { it }.eachCount().toList().sortedByDescending { it.second }.take(8).map { it.first } }
            chips(tr("Kamera", "Camera"), cams)
            T(tr("Koşulları birleştirebilirsiniz: “mayıs 2024 video etiket:tatil”.", "Combine terms: “may 2024 video tag:holiday”."), 13.sp, color = Skin.now.dim, modifier = Modifier.padding(top = 18.dp, start = 4.dp))
        } else if (l.isEmpty()) Empty(Ic.magnifyingGlass, tr("Sonuç yok", "No results"), tr("Daha kısa bir sözcük ya da yalnızca bir yıl deneyin.", "Try a shorter word, or just a year."))
        else {
            if (!m.picking) T(trn(l.size, "%d sonuç", "%d result", "%d results"), 13.sp, 500, Skin.now.dim, Modifier.padding(start = 20.dp, top = 8.dp, bottom = 4.dp).semantics { liveRegion = LiveRegionMode.Polite })
            Grid(m, Src.Found(m.search), l, PaddingValues(top = if (m.picking) pad.calculateTopPadding() + 68.dp else 0.dp, bottom = pad.calculateBottomPadding()))
        }
    }
}
private fun spanText(a: java.time.LocalDate, b: java.time.LocalDate): String {
    fun f(p: String, d: java.time.LocalDate) = d.format(java.time.format.DateTimeFormatter.ofPattern(p, lang))
    return if (a == b) f("d MMMM yyyy", a) else if (a.year == b.year && a.month == b.month) (if (turkish) "${a.dayOfMonth}–${b.dayOfMonth} " + f("MMMM yyyy", b) else f("MMMM", a) + " ${a.dayOfMonth}–${b.dayOfMonth}, ${b.year}") else f("d MMM", a) + " – " + f("d MMM yyyy", b)
}
private fun TAGS() = tr("Etiketler", "Tags")

// ---- Araçlar ----

@Composable
fun ToolsTab(m: Model) {
    val total = remember(m.rev) { m.all.sumOf { it.size } }
    val nv = remember(m.rev) { m.all.filter { it.video }.let { it.size to it.sumOf { s -> s.size } } }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(barPadding(8.dp, 104.dp).plus(16.dp)), Arrangement.spacedBy(16.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            T(tr("Araçlar", "Tools"), 30.sp, 700, modifier = Modifier.weight(1f).semantics { heading() })
            IconBtn(Ic.gear, tr("Ayarlar", "Settings")) { m.go(Page.Settings) }
        }
        Card {
            Column(Modifier.padding(16.dp, 12.dp)) {
                T(sizeText(total, lang), 28.sp, 700)
                val p = m.all.size - nv.first
                T(trn(p, "%d fotoğraf", "%d photo", "%d photos") + " · " + trn(nv.first, "%d video", "%d video", "%d videos"), 14.sp, color = Skin.now.dim)
                val f = if (total > 0) nv.second.toFloat() / total else 0f
                Row(Modifier.padding(top = 12.dp).fillMaxWidth().height(10.dp).clip(CircleShape).background(Skin.now.fill)) {
                    if (f < 1f) Box(Modifier.weight(maxOf(1 - f, .001f)).fillMaxHeight().background(Skin.now.accent))
                    if (f > 0f) Box(Modifier.weight(maxOf(f, .001f)).fillMaxHeight().background(Color(0xFFFF4F8B)))
                }
                Row(Modifier.padding(top = 8.dp), Arrangement.spacedBy(16.dp)) {
                    for ((c, t) in listOf(Skin.now.accent to tr("Fotoğraf", "Photos") + " " + sizeText(total - nv.second, lang), Color(0xFFFF4F8B) to "Video " + sizeText(nv.second, lang))) Row(verticalAlignment = Alignment.CenterVertically) {
                        Box(Modifier.size(9.dp).clip(CircleShape).background(c)); T(t, 13.sp, 500, modifier = Modifier.padding(start = 6.dp))
                    }
                }
            }
        }
        Card {
            Line(tr("Stickerlarım", "My stickers"), tr("Fotoğraftaki nesneye basılı tutarak yapılır", "Press and hold an object in a photo to make one"), Ic.sticker) { m.go(Page.Stickers) }
            Line(tr("Benzer fotoğraflar", "Similar photos"), tr("Aynı ve peş peşe çekilmiş kareleri bulur, en iyisini önerir", "Finds duplicates and bursts, and suggests the best one"), Ic.copy) { m.go(Page.Similar) }
            Line(tr("En çok yer kaplayanlar", "Largest files"), tr("Büyükten küçüğe ilk 200 dosya", "The 200 largest files"), Ic.hardDrives) { m.go(Page.Grid(Src.Big)) }
            Line(tr("Çöp kutusu", "Bin"), trn(m.trash.size, "%d öğe", "%d item", "%d items") + " · " + sizeText(m.trash.sumOf { it.size }, lang), Ic.trash) { m.go(Page.Grid(Src.Trash)) }
        }
        Card {
            Line(tr("Slayt gösterisi", "Slideshow"), tr("Favorilerden, favori yoksa son 200 fotoğraftan", "From your favourites, or the latest 200 photos"), Ic.slideshow) {
                val f = m.shown.filter { it.fav && !it.video }.ifEmpty { m.timeline.filter { !it.video }.take(200) }
                if (f.isEmpty()) m.note = tr("Gösterilecek fotoğraf yok.", "No photos to show.") else m.go(Page.Slides(f.map { it.id }, 0))
            }
            Line(tr("Kolaj", "Collage"), tr("2 ile 9 arası fotoğraf seçin", "Select 2 to 9 photos"), Ic.layout) { m.tab = 0; m.picking = true; m.note = tr("2-9 fotoğraf seçip Diğer › Kolaj yap'a dokunun.", "Select 2–9 photos, then More › Make a collage.") }
        }
    }
}

@Composable
fun SimilarPage(m: Model) = Screen(tr("Benzer fotoğraflar", "Similar photos"), { m.back() }, { if (m.scanning == null && m.similar != null) IconBtn(Ic.arrowClockwise, tr("Yeniden tara", "Scan again")) { m.findSimilar() } }) { pad ->
    BackHandler { m.sel = emptySet(); m.back() }
    val p = m.scanning
    val live = m.byId
    val g = remember(m.similar, m.rev) { m.similar?.map { a -> a to a.v.filter { it.id in live } }?.filter { it.second.size > 1 } }
    when {
        p != null -> Empty(Ic.copy, tr("Fotoğraflar karşılaştırılıyor", "Comparing photos"), "%" + (p * 100).toInt() + "\n" + tr("Hesap telefonunuzda yapılır, hiçbir fotoğraf gönderilmez.", "Everything happens on your phone; nothing is uploaded.")) { Pill(tr("Durdur", "Stop")) { m.stopScan() } }
        g == null -> Empty(Ic.copy, tr("Aynı ve benzer kareleri bulun", "Find duplicates and similar shots"), tr("Better hangisinin daha iyi olduğunu nedeniyle önerir. Neyin silineceğini siz seçersiniz.", "Better suggests the best shot and says why. You choose what to delete.")) { Pill(tr("Taramayı başlat", "Start scan"), main = true) { m.findSimilar() } }
        g.isEmpty() -> Empty(Ic.checkCircle, tr("Benzer fotoğraf yok", "No similar photos"), tr("Bütün fotoğraflarınız birbirinden farklı.", "All your photos are different."))
        else -> Box(Modifier.fillMaxSize()) {
            LazyColumn(contentPadding = PaddingValues(top = pad.calculateTopPadding() + 8.dp, bottom = pad.calculateBottomPadding() + 90.dp, start = 16.dp, end = 16.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
                item { T(trn(g.size, "%d öbek bulundu. Silmek istediklerinize dokunun.", "%d group found. Tap the ones you want to delete.", "%d groups found. Tap the ones you want to delete."), 14.sp, color = Skin.now.dim) }
                items(g, { it.second[0].id }) { (a, v) ->
                    Card {
                        val best = a.v.getOrNull(a.best)?.id
                        T(if (a.same) tr("Birebir aynı", "Exact duplicates") else tr("Benzer", "Similar"), 16.sp, 700, modifier = Modifier.padding(start = 14.dp, top = 10.dp))
                        T(if (best in v.map { it.id }) why(a) else tr("Belirgin bir fark yok", "No clear difference"), 13.sp, color = Skin.now.dim, modifier = Modifier.padding(start = 14.dp, bottom = 8.dp))
                        LazyRow(contentPadding = PaddingValues(horizontal = 14.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            items(v, { it.id }) { s ->
                                val on = s.id in m.sel
                                Column(Modifier.width(132.dp).padding(bottom = 10.dp)) {
                                    Box(Modifier.press(say(s) + if (s.id == best) ", " + tr("önerilen", "suggested") else "", chosen = on) { m.sel = if (on) m.sel - s.id else m.sel + s.id }.clip(RoundedCornerShape(14.dp))) {
                                        Tile(s, picking = true, chosen = on)
                                        if (s.id == best) Row(Modifier.padding(6.dp).clip(CircleShape).background(Color(0xE6187A3C)).padding(8.dp, 4.dp), verticalAlignment = Alignment.CenterVertically) { Icon(Ic.star, 12.dp, Color.White, true); T(tr("Önerilen", "Best"), 11.sp, 700, Color.White, Modifier.padding(start = 4.dp)) }
                                    }
                                    Row(verticalAlignment = Alignment.CenterVertically) {
                                        T("${s.w}×${s.h}\n" + sizeText(s.size, lang), 11.sp, color = Skin.now.dim, modifier = Modifier.weight(1f))
                                        IconBtn(Ic.arrowsOut, tr("Büyük gör", "View large"), size = 18.dp) { m.go(Page.View(Src.All, s.id, v.map { it.id })) }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            val pick = m.sel.mapNotNull { live[it] }
            if (pick.isNotEmpty()) Row(Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(16.dp).fillMaxWidth().clip(RoundedCornerShape(24.dp)).background(Skin.now.solid).border(1.dp, Skin.now.line, RoundedCornerShape(24.dp)).padding(12.dp, 6.dp), verticalAlignment = Alignment.CenterVertically) {
                val wipe = g.count { (_, v) -> v.all { it.id in m.sel } }
                T(trn(pick.size, "%d seçili", "%d selected", "%d selected") + " · " + sizeText(pick.sumOf { it.size }, lang) + if (wipe > 0) "\n" + trn(wipe, "%d öbeğin tümü seçili", "%d whole group selected", "%d whole groups selected") else "", 14.sp, 600, modifier = Modifier.weight(1f))
                Pill(tr("Çöpe taşı", "Move to bin"), icon = Ic.trash, danger = true) { m.bin(pick) }
            }
        }
    }
}

private fun why(a: Alike): String {
    if (a.best < 0) return tr("Belirgin bir fark yok", "No clear difference")
    val t = a.why.map {
        when (it) {
            Why.SHARP -> if (a.some) tr("bazılarından daha net", "sharper than some") else tr("daha net", "sharper")
            Why.BIG -> if (a.some) tr("bazılarından daha büyük", "larger than some") else tr("daha yüksek çözünürlük", "higher resolution")
            Why.LIGHT -> tr("ışığı daha dengeli", "better exposed")
            Why.STARS -> tr("puanı daha yüksek", "higher rated")
            Why.KEPT -> tr("albümde ya da etiketli", "in an album or tagged")
            Why.FAV -> tr("favorilerinizde", "in your favourites")
            Why.OLDER -> tr("ilk kaydedilen", "saved first")
        }
    }
    return tr("Önerilen: ", "Best: ") + t.joinToString(", ")
}

// ---- Ayarlar ----

@Composable
fun Locked(title: String, done: () -> Unit) {
    val c = LocalContext.current
    fun ask() = authenticate(c, title, done)
    LaunchedEffect(Unit) { ask() }
    Empty(Ic.lock, title, tr("Parmak izi, yüz ya da ekran kilidinizle açın.", "Unlock with fingerprint, face or your screen lock.")) { Pill(tr("Kilidi aç", "Unlock"), icon = Ic.fingerprint, main = true) { ask() } }
}

@Composable
fun AccessPill() {
    val c = LocalContext.current
    Pill(tr("Tümüne izin ver", "Allow all")) { runCatching { c.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", c.packageName, null))) } }
}

@Composable
fun SettingsPage(m: Model) = Screen(tr("Ayarlar", "Settings"), { m.back() }) { pad ->
    BackHandler { m.back() }
    val c = LocalContext.current
    val e = m.prefs.edit()
    var theme by remember { mutableIntStateOf(m.prefs.getInt("tema", 0)) }
    @Composable fun flag(key: String, def: Boolean, title: String, sub: String?, icon: Int, then: (Boolean) -> Unit = {}) {
        var on by remember { mutableStateOf(m.prefs.getBoolean(key, def)) }
        Toggle(title, sub, icon, on) { on = it; e.putBoolean(key, it).apply(); then(it) }
    }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(pad.plus(16.dp)), Arrangement.spacedBy(4.dp)) {
        Head(tr("Görünüm", "Appearance"))
        Card {
            Row(Modifier.padding(horizontal = 14.dp, vertical = 4.dp), Arrangement.spacedBy(8.dp)) {
                for ((i, n) in listOf(tr("Sistem", "System"), tr("Açık", "Light"), tr("Koyu", "Dark")).withIndex()) Pill(n, chosen = theme == i) { theme = i; e.putInt("tema", i).apply(); themeChoice = i }
            }
            if (android.os.Build.VERSION.SDK_INT >= 33) Line(tr("Dil", "Language"), tr("Türkçe", "English"), Ic.translate) { runCatching { c.startActivity(Intent(Settings.ACTION_APP_LOCALE_SETTINGS, Uri.fromParts("package", c.packageName, null))) } }
            flag("anilar", true, tr("Geçmiş yıllarda bugün", "On this day"), tr("Ana ekranın üstünde gösterilir", "Shown above your timeline"), Ic.clockCounterClockwise)
        }
        Head(tr("Oynatma", "Playback"))
        Card {
            flag("oto", true, tr("Videoları kendiliğinden başlat", "Autoplay videos"), null, Ic.play)
            flag("sessiz", false, tr("Sessiz başlat", "Start muted"), null, Ic.speakerSlash)
            flag("tekrar", false, tr("Videoyu tekrarla", "Loop videos"), null, Ic.repeat)
        }
        Head(tr("Tanıma", "Recognition"))
        Card {
            var on by remember { mutableStateOf(m.prefs.getBoolean("tani", true)) }
            Toggle(tr("Nesneleri ve yazıları tanı", "Recognise objects and text"), if (m.unseen > 0) trn(m.unseen, "%d öğe kaldı", "%d item left", "%d items left") else tr("Arama ve koleksiyonlar için; telefonunuzda yapılır", "For search and collections; done on your phone"), Ic.scan, on) { on = it; m.setLook(it) }
            flag("cikartmakenar", true, tr("Stickerlara beyaz kenar", "White outline on stickers"), null, Ic.sticker)
        }
        Head(tr("Gizlilik", "Privacy"))
        Card {
            if (m.viewed.isNotEmpty()) Line(tr("Son bakılanları temizle", "Clear recently viewed"), icon = Ic.eyes) { m.forgetViewed() }
            flag("kilit", false, tr("Better'ı kilitle", "Lock Better"), tr("Açılırken parmak izi ya da ekran kilidi ister", "Ask for fingerprint or screen lock when opening"), Ic.fingerprint) { secureChanged() }
            flag("bilgisiz", false, tr("Son uygulamalarda gizle", "Hide in recent apps"), tr("Ekran görüntüsü alınması da engellenir", "Also blocks screenshots of Better"), Ic.eyeSlash) { secureChanged() }
            Line(tr("İnternet izni yok", "No internet permission"), tr("Better internete bağlanamaz; fotoğraflarınız bu uygulamayla telefondan çıkmaz.", "Better cannot connect to the internet, so it cannot upload your photos."), Ic.wifiSlash)
        }
        Head(tr("Zaman çizelgesindeki klasörler", "Folders in the timeline"))
        Card {
            for (f in m.folders.distinctBy { it.cover.volume + it.dir }) {
                val k = f.cover.volume + ":" + f.dir
                Toggle(f.name, trn(f.count, "%d öğe", "%d item", "%d items"), Ic.folder, k !in m.outside) { m.setOutside(k, !it) }
            }
        }
        Head(tr("Hakkında", "About"))
        Card {
            Line("Better " + BuildConfig.VERSION_NAME, tr("Fotoğraf ve video galerisi. MIT lisansı.", "Photo and video gallery. MIT licence."), Ic.info)
            Line(tr("Açık kaynak lisansları", "Open source licences"), icon = Ic.scales) { m.go(Page.Licenses) }
        }
    }
}

@Composable
fun LicensesPage(m: Model) = Screen(tr("Lisanslar", "Licences"), { m.back() }) { pad ->
    BackHandler { m.back() }
    val c = LocalContext.current
    // Tanıma kitaplıklarının bildirimleri birkaç MB'tır; ekran beklemesin diye arkada okunur.
    val t by produceState(emptyList<String>()) { value = withContext(Dispatchers.IO) { listOf(R.raw.lisanslar, R.raw.ucuncu).flatMap { r -> c.resources.openRawResource(r).use { it.readBytes().decodeToString() }.split("\n\n") } } }
    LazyColumn(contentPadding = pad.plus(16.dp)) { items(t) { T(it, 13.sp, modifier = Modifier.padding(vertical = 6.dp)) } }
}
