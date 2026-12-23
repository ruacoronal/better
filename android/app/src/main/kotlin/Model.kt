package io.github.ruacoronal.better

import android.Manifest
import android.app.Application
import android.app.PendingIntent
import android.content.ClipData
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.database.ContentObserver
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.provider.MediaStore
import android.util.Size
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.FileProvider
import androidx.exifinterface.media.ExifInterface
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.conflate
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import java.io.File

/** Bir ızgaranın içeriği. */
sealed interface Src {
    data object All : Src
    data class Folder(val bucket: Long, val name: String) : Src
    data class Mine(val aid: Long) : Src
    data class Tagged(val tag: String) : Src
    data class Of(val kind: Kind) : Src
    data object Fav : Src
    data object Hidden : Src
    data object Trash : Src
    data object Big : Src
    data class Found(val text: String) : Src
    data class Thing(val key: String) : Src
    data class At(val place: String) : Src
    /** Sabit bir küme: etkinlik gibi. */
    data class Set(val name: String, val ids: List<Long>) : Src
    data object Added : Src
    data object Edited : Src
    data object Viewed : Src
}

sealed interface Page {
    data class Grid(val src: Src) : Page
    /** `list`: sabit bir küme (benzerler gibi); yoksa `src` canlı izlenir. */
    data class View(val src: Src, val id: Long, val list: List<Long>? = null) : Page
    data class Edit(val id: Long) : Page
    data class Trim(val id: Long) : Page
    data class Slides(val ids: List<Long>, val at: Int) : Page
    data class Collage(val ids: List<Long>) : Page
    data object Similar : Page
    data object Stickers : Page
    data object Settings : Page
    data object Licenses : Page
}

/** Ana ızgaranın süzgeci ve sırası. */
enum class Sift { ALL, FAV, PHOTO, VIDEO, EDITED, UNSORTED }

enum class Access { NONE, PART, FULL }

class FolderInfo(val bucket: Long, val name: String, val dir: String, val cover: Shot, val count: Int)

class Model(private val app: Application) : AndroidViewModel(app) {
    private val db = (app as App).db.shelf()
    val prefs = (app as App).prefs
    private val seen = (app as App).seen.glass()
    private val res = app.contentResolver

    var access by mutableStateOf(Access.NONE)
        private set
    var ready by mutableStateOf(false)
        private set
    var all by mutableStateOf<List<Shot>>(emptyList())
        private set
    var trash by mutableStateOf<List<Shot>>(emptyList())
        private set
    var extras by mutableStateOf<Map<Long, Extra>>(emptyMap())
        private set
    var albums by mutableStateOf<List<Album>>(emptyList())
        private set
    /** Liste ya da bilgiler her değiştiğinde artar; uzun listeleri karşılaştırmak yerine buna bakılır. */
    var rev by mutableIntStateOf(0)
        private set
    var outside by mutableStateOf(prefs.getStringSet("disarida", emptySet())!!.toSet())
        private set

    var sift by mutableStateOf(Sift.ALL)
    var noShots by mutableStateOf(prefs.getBoolean("ekransiz", false)); private set
    var byAdded by mutableStateOf(prefs.getBoolean("eklenme", false)); private set
    /** Izgarada fotoğraflar kareye kırpılmadan, kendi oranlarında gösterilir. */
    var whole by mutableStateOf(prefs.getBoolean("oran", false)); private set
    fun setGrid(shots: Boolean = noShots, added: Boolean = byAdded, ratio: Boolean = whole) {
        noShots = shots; byAdded = added; whole = ratio
        prefs.edit().putBoolean("ekransiz", shots).putBoolean("eklenme", added).putBoolean("oran", ratio).apply()
    }
    /** Ana ekranın ölçeği: 0 yıllar, 1 aylar, 2 tümü. */
    var scale by mutableIntStateOf(2)

    val byId by derivedStateOf { all.associateBy { it.id } }
    val shown by derivedStateOf { val x = extras; all.filter { x[it.id]?.hidden != true } }
    val timeline by derivedStateOf { val o = outside; if (o.isEmpty()) shown else shown.filter { it.volume + ":" + it.dir !in o } }
    /** Ana ızgarada görünenler: süzgeç ve sıra uygulanmış. */
    val main by derivedStateOf {
        val x = extras
        val v = if (sift == Sift.ALL && !noShots) timeline else timeline.filter { s ->
            (!noShots || !s.screenshot) && when (sift) {
                Sift.ALL -> true; Sift.FAV -> s.fav; Sift.PHOTO -> !s.video; Sift.VIDEO -> s.video; Sift.EDITED -> s.edited
                Sift.UNSORTED -> x[s.id]?.albums.isNullOrEmpty()
            }
        }
        if (byAdded) v.sortedWith(compareByDescending<Shot> { it.stamp }.thenByDescending { it.id }) else v
    }
    val things by derivedStateOf { val x = extras; group { x[it.id]?.things ?: emptySet() }.filter { it.first !in DULL } }
    val places by derivedStateOf { val x = extras; group { s -> x[s.id]?.place?.takeIf { it.isNotEmpty() }?.let(::setOf) ?: emptySet() } }
    val events by derivedStateOf { val x = extras; happenings(shown, { x[it.id]?.place ?: "" }) }
    private fun group(f: (Shot) -> Set<String>): List<Triple<String, Int, Shot>> {
        val m = HashMap<String, MutableList<Shot>>()
        for (s in shown) for (k in f(s)) m.getOrPut(k) { ArrayList() } += s
        return m.map { (k, v) -> Triple(k, v.size, cover(v.take(60))) }.sortedByDescending { it.second }
    }
    val tags by derivedStateOf { val x = extras; shown.flatMap { x[it.id]?.tags ?: emptySet() }.groupingBy { it }.eachCount().toList().sortedWith(compareByDescending<Pair<String, Int>> { it.second }.thenBy { fold(it.first) }) }
    val folders by derivedStateOf {
        val m = LinkedHashMap<Long, MutableList<Shot>>()
        for (s in shown) m.getOrPut(s.bucket) { ArrayList() } += s
        m.map { (b, v) -> FolderInfo(b, v[0].album.ifEmpty { "/" }, v[0].dir, v[0], v.size) }
    }
    private val names by derivedStateOf { albums.associate { it.aid to it.name } }

    val stack = mutableStateListOf<Page>()
    var tab by mutableIntStateOf(0)
    var sel by mutableStateOf<Set<Long>>(emptySet())
    var picking by mutableStateOf(false)
    var search by mutableStateOf("")
    var note by mutableStateOf<String?>(null)
    /** Süren uzun iş: başlık ve 0..1 ilerleme. */
    var work by mutableStateOf<Pair<String, Float>?>(null)
        private set
    private var workJob: Job? = null
    /** Gizli bölüm bu oturumda açıldı mı? */
    var unlocked by mutableStateOf(false)

    var similar by mutableStateOf<List<Alike>?>(null)
    var scanning by mutableStateOf<Float?>(null)
        private set
    private var scan: Job? = null

    private val poke = Channel<Unit>(Channel.CONFLATED)
    private val writing = Mutex()
    private val watcher = object : ContentObserver(Handler(Looper.getMainLooper())) {
        override fun onChange(self: Boolean) { poke.trySend(Unit) }
    }

    init {
        checkAccess()
        res.registerContentObserver(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, true, watcher)
        res.registerContentObserver(MediaStore.Video.Media.EXTERNAL_CONTENT_URI, true, watcher)
        viewModelScope.launch {
            for (x in poke) {
                load()
                delay(400)
            }
        }
        viewModelScope.launch {
            combine(combine(db.marks(), db.tags(), db.inside(), db.cams()) { m, t, i, c ->
                val tag = t.groupBy({ it.id }, { it.tag })
                val al = i.groupBy({ it.id }, { it.aid })
                val cam = c.associate { it.id to it.camera }
                val out = HashMap<Long, Extra>()
                for (k in m) out[k.id] = Extra(k.rating, k.hidden, tag[k.id]?.toSet() ?: emptySet(), al[k.id]?.toSet() ?: emptySet(), cam[k.id] ?: "")
                for ((id, v) in cam) if (v.isNotEmpty() && id !in out) out[id] = Extra(camera = v)
                out
            }, db.owns(), seen.all()) { base, own, see ->
                val out = HashMap(base)
                for (o in own) if (o.caption.isNotEmpty()) out[o.id] = (out[o.id] ?: NONE).copy(caption = o.caption, look = lookText(o.caption))
                for (s in see) if (s.things.isNotEmpty() || s.words.isNotEmpty() || s.place.isNotEmpty() || s.flags != 0) {
                    val e = out[s.id] ?: NONE
                    val th = if (s.things.isEmpty()) emptySet() else s.things.split('|').toSet()
                    out[s.id] = e.copy(things = th, place = s.place, flags = s.flags, words = s.words, look = e.look + s.look)
                }
                out
            }.flowOn(Dispatchers.Default).conflate().collect { extras = it; rev++ }
        }
        viewModelScope.launch { db.albums().collect { albums = it } }
        File(app.cacheDir, "paylas").let { d -> viewModelScope.launch(Dispatchers.IO) { d.deleteRecursively() } }
    }

    override fun onCleared() = res.unregisterContentObserver(watcher)

    private fun has(p: String) = app.checkSelfPermission(p) == PackageManager.PERMISSION_GRANTED

    fun checkAccess() {
        val a = when {
            Build.VERSION.SDK_INT < 33 -> if (has(Manifest.permission.READ_EXTERNAL_STORAGE)) Access.FULL else Access.NONE
            has(Manifest.permission.READ_MEDIA_IMAGES) && has(Manifest.permission.READ_MEDIA_VIDEO) -> Access.FULL
            has(Manifest.permission.READ_MEDIA_IMAGES) || has(Manifest.permission.READ_MEDIA_VIDEO) -> Access.PART
            Build.VERSION.SDK_INT >= 34 && has(Manifest.permission.READ_MEDIA_VISUAL_USER_SELECTED) -> Access.PART
            else -> Access.NONE
        }
        access = a
        if (a != Access.NONE) poke.trySend(Unit)
    }

    private suspend fun load() {
        if (access == Access.NONE) return
        val got = withContext(Dispatchers.IO) { runCatching { query(app, false) to query(app, true) }.getOrNull() }
        if (got == null) { ready = true; return }
        val dates = withContext(Dispatchers.IO) { db.camStamps().associateBy { it.id } }
        // Android, saat dilimi yazılmamış fotoğraflarda çekim anını boş bırakır; dosyanın içindeki, o da yoksa adındaki tarih kullanılır.
        val own = withContext(Dispatchers.IO) { db.dated().associate { it.id to it.taken } }
        val (live0, bin) = withContext(Dispatchers.Default) {
            fun fix(v: List<Shot>) = v.map { s -> if (s.dated) s else (dates[s.id]?.takeIf { it.stamp == s.stamp && it.taken > 0 }?.taken ?: dateInName(s.name))?.let { s.copy(taken = it) } ?: s }
            fix(got.first).sortedWith(compareByDescending<Shot> { it.taken }.thenByDescending { it.id }) to fix(got.second).sortedBy { it.expires }
        }
        // Elle düzeltilen tarih en son uygulanır; dosyayı tanımak için özgün tarih kullanılmaya devam eder.
        val live = live0
        // Çöpe giden dosyanın adı değişir ama kimliği kalır; bilgileri bekletilmesin diye iki liste birlikte sayılır.
        withContext(Dispatchers.IO) {
            writing.withLock {
                val m = db.allMarks()
                if (m.isNotEmpty()) {
                    val ids = bin.mapTo(HashSet()) { it.id }
                    val move = reconcile(m.filter { it.id !in ids }.map { Known(it.id, it.path, it.size, it.taken) }, live)
                    val by = live.associateBy { it.id }
                    val now = m.mapNotNull { k ->
                        val s = by[move[k.id] ?: k.id] ?: return@mapNotNull null
                        Mark(s.id, s.path, s.size, s.taken).takeIf { it.path != k.path || it.size != k.size || it.taken != k.taken }
                    }
                    if (move.isNotEmpty() || now.isNotEmpty()) db.remap(move, now)
                }
            }
        }
        val fixed = if (own.isEmpty()) own else withContext(Dispatchers.IO) { db.dated().associate { it.id to it.taken } } // kimlikler az önce değişmiş olabilir
        all = if (fixed.isEmpty()) live else withContext(Dispatchers.Default) {
            live.map { s -> fixed[s.id]?.let { s.copy(taken = it, filed = s.taken) } ?: s }.sortedWith(compareByDescending<Shot> { it.taken }.thenByDescending { it.id })
        }
        trash = bin
        ready = true
        rev++
        if (sel.isNotEmpty()) { val ids = live.mapTo(HashSet()) { it.id }; bin.mapTo(ids) { it.id }; sel = sel.filterTo(HashSet()) { it in ids } }
        cameras()
        look()
    }

    fun list(src: Src): List<Shot> = when (src) {
        Src.All -> main
        is Src.Folder -> shown.filter { it.bucket == src.bucket }
        is Src.Mine -> shown.filter { extras[it.id]?.albums?.contains(src.aid) == true }
        is Src.Tagged -> shown.filter { extras[it.id]?.tags?.contains(src.tag) == true }
        is Src.Of -> shown.filter { it.isKind(src.kind, extras[it.id] ?: NONE) }
        Src.Fav -> shown.filter { it.fav }
        Src.Hidden -> if (unlocked) all.filter { extras[it.id]?.hidden == true } else emptyList()
        Src.Trash -> trash
        Src.Big -> shown.sortedByDescending { it.size }.take(200)
        is Src.Thing -> shown.filter { extras[it.id]?.things?.contains(src.key) == true }
        is Src.At -> shown.filter { extras[it.id]?.place == src.place }
        is Src.Set -> { val x = extras; src.ids.mapNotNull { byId[it] }.filter { x[it.id]?.hidden != true } }
        Src.Added -> shown.sortedByDescending { it.stamp }.take(300)
        Src.Edited -> shown.filter { it.edited }
        Src.Viewed -> { val x = extras; viewed.mapNotNull { byId[it] }.filter { x[it.id]?.hidden != true } }
        is Src.Found -> parse(src.text).let { q -> if (q.empty) emptyList() else shown.filter { s -> hits(q, s, extras[s.id] ?: NONE, names) } }
    }

    fun find(id: Long): Shot? = byId[id] ?: trash.firstOrNull { it.id == id }

    fun title(src: Src): String = when (src) {
        Src.All -> tr("Fotoğraflar", "Photos")
        is Src.Folder -> src.name
        is Src.Mine -> names[src.aid] ?: ""
        is Src.Tagged -> "#" + src.tag
        is Src.Of -> kindName(src.kind)
        Src.Fav -> tr("Favoriler", "Favourites")
        Src.Hidden -> tr("Gizli", "Hidden")
        Src.Trash -> tr("Çöp kutusu", "Bin")
        Src.Big -> tr("En çok yer kaplayanlar", "Largest files")
        is Src.Found -> src.text
        is Src.Thing -> thingName(src.key, turkish)
        is Src.At -> placeName(src.place, turkish)
        is Src.Set -> src.name
        Src.Added -> tr("Son eklenenler", "Recently added")
        Src.Edited -> tr("Düzenlenenler", "Edited")
        Src.Viewed -> tr("Son bakılanlar", "Recently viewed")
    }

    // ---- Son bakılanlar ----

    var viewed by mutableStateOf(prefs.getString("bakilan", "")!!.split(',').mapNotNull { it.toLongOrNull() })
        private set
    /** Gizli öğeler listeye hiç yazılmaz. */
    fun saw(id: Long) {
        if (id !in byId || extras[id]?.hidden == true || viewed.firstOrNull() == id) return
        viewed = (listOf(id) + (viewed - id)).take(100)
        prefs.edit().putString("bakilan", viewed.joinToString(",")).apply()
    }
    fun forgetViewed() { viewed = emptyList(); prefs.edit().remove("bakilan").apply() }

    /** Ekrandaki ızgaralar; en üstteki sondadır. */
    val boards = ArrayList<Board>()
    /** Görüntüleyicide açık olan öğe: ızgaradaki karesi boş görünür, fotoğraf oradan uçar ve oraya döner. */
    var flying by mutableLongStateOf(0L)
    /** Izgaranın gideceği ay. */
    /** Son kaydedilen düzenlemenin renk ayarları; başka fotoğraflara uygulanabilir. */
    var copied by mutableStateOf<Recipe?>(null)
    var jump by mutableStateOf<java.time.LocalDate?>(null)

    fun go(p: Page) { stack += p }
    /** Yalnız bu sayfa hâlâ en üstteyse kapatır: kapanırken çizilmeye devam eden bir sayfa altındakini de kapatmasın. */
    fun drop(p: Page) { if (stack.lastOrNull() === p) { unpick(); stack.removeAt(stack.lastIndex) } }
    fun back(): Boolean = when {
        picking -> { unpick(); true }
        stack.isNotEmpty() -> { stack.removeAt(stack.lastIndex); true }
        tab != 0 -> { tab = 0; true }
        else -> false
    }
    fun unpick() { picking = false; sel = emptySet() }
    fun toggle(id: Long) { picking = true; sel = if (id in sel) sel - id else sel + id }
    fun picked(src: Src) = list(src).filter { it.id in sel }

    fun setOutside(key: String, out: Boolean) {
        outside = if (out) outside + key else outside - key
        prefs.edit().putStringSet("disarida", outside).apply()
    }

    // ---- Sistem onayı isteyen işler ----

    /** Etkinlik bağlar: Android'in kendi onay penceresini gösterir. */
    var ask: ((PendingIntent) -> Unit)? = null
    private var answer: CompletableDeferred<Boolean>? = null
    fun answered(ok: Boolean) { answer?.complete(ok); answer = null }

    private suspend fun allowed(v: List<Shot>, f: (List<Uri>) -> PendingIntent): Boolean {
        // Çok büyük listeler tek istekte taşınamaz.
        for (p in v.chunked(1500)) {
            val a = ask ?: return false
            answer?.complete(false)
            val d = CompletableDeferred<Boolean>().also { answer = it }
            a(f(p.map { it.uri }))
            if (!d.await()) return false
        }
        return true
    }

    private fun act(f: suspend () -> Unit) = viewModelScope.launch {
        try { f() } catch (e: CancellationException) { throw e } catch (e: Exception) { note = fail(e) }
    }

    fun fail(e: Throwable) = when {
        e is SecurityException -> tr("Android bu dosyaya erişime izin vermedi.", "Android did not allow access to this file.")
        e.message?.contains("ENOSPC") == true -> tr("Telefonda yer kalmadı.", "The phone is out of space.")
        e is OutOfMemoryError -> tr("Bu dosya telefonun belleğine sığmıyor.", "This file does not fit in the phone's memory.")
        else -> tr("İşlem tamamlanamadı.", "Could not finish.")
    }

    fun bin(v: List<Shot>) = act {
        if (v.isEmpty()) return@act
        if (allowed(v) { MediaStore.createTrashRequest(res, it, true) }) {
            unpick()
            note = trn(v.size, "%d öğe çöp kutusuna taşındı", "%d item moved to the bin", "%d items moved to the bin")
        }
    }
    fun restore(v: List<Shot>) = act { if (v.isNotEmpty() && allowed(v) { MediaStore.createTrashRequest(res, it, false) }) unpick() }
    fun erase(v: List<Shot>) = act { if (v.isNotEmpty() && allowed(v) { MediaStore.createDeleteRequest(res, it) }) unpick() }
    fun fav(v: List<Shot>, on: Boolean) = act { if (v.isNotEmpty() && allowed(v) { MediaStore.createFavoriteRequest(res, it, on) }) unpick() }

    fun rename(s: Shot, name: String) = act {
        val ext = s.name.substringAfterLast('.', "")
        val clean = name.trim().replace(Regex("""[\\/:*?"<>|\u0000-\u001f]"""), "_").trimStart('.')
        if (clean.isEmpty()) return@act
        if (!allowed(listOf(s)) { MediaStore.createWriteRequest(res, it) }) return@act
        val n = withContext(Dispatchers.IO) { res.update(s.uri, ContentValues().apply { put(MediaStore.MediaColumns.DISPLAY_NAME, if (ext.isEmpty()) clean else "$clean.$ext") }, null, null) }
        if (n == 0) note = tr("Ad değiştirilemedi.", "Could not rename.")
    }

    fun moveTo(v: List<Shot>, dir: String) = act {
        val go = v.filter { it.dir != dir }
        if (go.isEmpty()) return@act
        if (!allowed(go) { MediaStore.createWriteRequest(res, it) }) return@act
        var bad = 0
        run(tr("Taşınıyor", "Moving")) { tell ->
            for ((i, s) in go.withIndex()) {
                val ok = runCatching { res.update(s.uri, ContentValues().apply { put(MediaStore.MediaColumns.RELATIVE_PATH, dir) }, null, null) }.getOrDefault(0)
                if (ok == 0) bad++
                tell((i + 1f) / go.size)
            }
            unpick()
            note = if (bad == 0) trn(go.size, "%d öğe taşındı", "%d item moved", "%d items moved") else trn(bad, "%d öğe taşınamadı, yerinde duruyor", "%d item could not be moved and stays where it was", "%d items could not be moved and stay where they were")
        }
    }

    fun copyTo(v: List<Shot>, dir: String) = run(tr("Kopyalanıyor", "Copying")) { tell ->
        for ((i, s) in v.withIndex()) {
            save(app, s.video, s.name, dir, s.mime, s.taken) { u -> open(s.uri).use { a -> res.openOutputStream(u)!!.use { a.copyTo(it) } } }
            tell((i + 1f) / v.size)
        }
        unpick()
        note = trn(v.size, "%d öğe kopyalandı", "%d item copied", "%d items copied")
    }

    /** Konum bilgisi izin varsa korunur. */
    private fun open(u: Uri) = runCatching { res.openInputStream(MediaStore.setRequireOriginal(u)) }.getOrNull() ?: res.openInputStream(u)!!

    // ---- Uzun işler ----

    /** Aynı anda tek uzun iş: arka planda çalışır, ilerlemesi görünür ve durdurulabilir. */
    fun run(title: String, f: suspend (tell: (Float) -> Unit) -> Unit): Job? {
        if (workJob?.isActive == true) { note = tr("Önce süren iş bitmeli.", "Wait for the current task to finish."); return null }
        work = title to 0f
        val j = viewModelScope.launch {
            try {
                withContext(Dispatchers.IO) { f { p -> if (!isActive) throw CancellationException(); work = title to p } }
            } catch (e: CancellationException) {
                note = tr("Durduruldu.", "Stopped.")
                throw e
            } catch (e: Throwable) { note = fail(e) } finally { work = null }
        }
        workJob = j
        return j
    }
    fun stopWork() { workJob?.cancel() }

    fun send(c: Context, v: List<Shot>, clean: Boolean) {
        if (v.isEmpty()) return
        if (!clean) return share(c, v.map { it.uri }, v.map { it.mime })
        run(tr("Hazırlanıyor", "Preparing")) { tell ->
            val dir = File(app.cacheDir, "paylas/" + System.currentTimeMillis())
            val f = v.mapIndexed { i, s -> cleanCopy(app, s, dir, i + 1).also { tell((i + 1f) / v.size) } }
            withContext(Dispatchers.Main) {
                share(c, f.map { FileProvider.getUriForFile(app, app.packageName + ".dosya", it) }, f.map { if (it.extension == "mp4") "video/mp4" else if (it.extension == "jpg") "image/jpeg" else "image/" + it.extension })
            }
        }
    }

    private fun share(c: Context, u: List<Uri>, types: List<String>) {
        val t = types.distinct().singleOrNull() ?: if (types.all { it.startsWith("image/") }) "image/*" else if (types.all { it.startsWith("video/") }) "video/*" else "*/*"
        val i = if (u.size == 1) Intent(Intent.ACTION_SEND).putExtra(Intent.EXTRA_STREAM, u[0]) else Intent(Intent.ACTION_SEND_MULTIPLE).putParcelableArrayListExtra(Intent.EXTRA_STREAM, ArrayList(u))
        i.type = t
        i.clipData = ClipData.newRawUri(null, u[0]).apply { u.drop(1).forEach { addItem(ClipData.Item(it)) } }
        i.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        runCatching { c.startActivity(Intent.createChooser(i, null)) }.onFailure { note = tr("Paylaşım açılamadı.", "Could not open sharing.") }
    }

    fun convert(v: List<Shot>, mime: String, side: Int, quality: Int) = run(tr("Dönüştürülüyor", "Converting")) { tell ->
        val p = v.filter { !it.video }
        val ext = when (mime) { "image/png" -> "png"; "image/webp" -> "webp"; else -> "jpg" }
        for ((i, s) in p.withIndex()) {
            val b = decode(app, s.uri, side)
            save(app, false, stem(s.name) + "-" + (if (side < 16384) "$side." else "yeni.") + ext, s.dir, mime, s.taken) { u ->
                res.openOutputStream(u)!!.use { b.write(it, mime, quality) }
                copyExif(app, exif(app, s.uri), u)
            }
            b.recycle()
            tell((i + 1f) / p.size)
        }
        unpick()
        note = trn(p.size, "%d kopya kaydedildi", "%d copy saved", "%d copies saved")
    }

    // ---- Albüm, etiket, puan ----

    private fun edit(v: List<Shot>, f: suspend (List<Long>) -> Unit) = act {
        withContext(Dispatchers.IO) { writing.withLock { v.map { Mark(it.id, it.path, it.size, it.origin) }.chunked(500).forEach { db.ensure(it) }; f(v.map { it.id }) } }
    }
    fun rate(v: List<Shot>, r: Int) = edit(v) { it.inParts { p -> db.rate(p, r) } }
    fun caption(v: List<Shot>, t: String) = edit(v) { ids -> ids.chunked(500).forEach { p -> db.ensureOwn(p.map { Own(it) }); db.caption(p, t.trim().take(500)) } }
    /** İlk öğe `to` anına gelir, ötekiler aynı kadar kayar; aralarındaki sıra bozulmaz. `to` sıfırsa özgün tarihlere dönülür. */
    fun redate(v: List<Shot>, to: Long) {
        if (v.isEmpty()) return
        val d = to - v[0].taken
        edit(v) { ids -> db.ensureOwn(ids.map { Own(it) }); for (s in v) db.date(s.id, if (to == 0L) 0 else s.taken + d) }.invokeOnCompletion { poke.trySend(Unit) }
        note = if (to == 0L) tr("Özgün tarihe dönüldü.", "Original date restored.") else trn(v.size, "%d öğenin tarihi düzeltildi. Dosya değişmedi.", "Date adjusted for %d item. The file did not change.", "Date adjusted for %d items. The files did not change.")
    }
    fun hide(v: List<Shot>, h: Boolean) {
        edit(v) { it.inParts { p -> db.hide(p, h) } }
        unpick()
        if (h) note = trn(v.size, "%d öğe gizlendi. Diğer uygulamalarda görünmeye devam eder.", "%d item hidden. Other apps can still see it.", "%d items hidden. Other apps can still see them.")
    }
    fun tag(v: List<Shot>, t: String) { val c = t.trim().trimStart('#').replace(Regex("[\\s\"]+"), " ").trim().take(60); if (c.isNotEmpty()) edit(v) { ids -> db.addTags(ids.map { Tag(it, tags.firstOrNull { x -> fold(x.first) == fold(c) }?.first ?: c) }) } }
    fun untag(v: List<Shot>, t: String) = edit(v) { it.inParts { p -> db.dropTag(t, p) } }
    fun put(v: List<Shot>, a: Long) { edit(v) { ids -> val n = System.currentTimeMillis(); db.put(ids.map { InAlbum(a, it, n) }) }; unpick(); note = trn(v.size, "%d öğe albüme eklendi", "%d item added to the album", "%d items added to the album") }
    fun take(v: List<Shot>, a: Long) { edit(v) { it.inParts { p -> db.take(a, p) } }; unpick() }
    private fun albumNamed(n: String, but: Long = -1) = albums.firstOrNull { it.aid != but && fold(it.name) == fold(n.trim().take(80)) }
    /** Aynı adlı albüm varsa ikincisi açılmaz; seçilenler var olana eklenir. */
    fun newAlbum(name: String, v: List<Shot>) = act {
        val old = albumNamed(name)
        if (old != null) { if (v.isEmpty()) note = tr("Bu adda bir albüm zaten var.", "There is already an album with this name.") else put(v, old.aid); return@act }
        val id = withContext(Dispatchers.IO) { db.addAlbum(Album(name = name.trim().take(80), made = System.currentTimeMillis())) }
        if (v.isNotEmpty()) put(v, id)
    }
    fun renameAlbum(a: Long, n: String) = act { if (albumNamed(n, a) != null) note = tr("Bu adda bir albüm zaten var.", "There is already an album with this name.") else if (n.isNotBlank()) withContext(Dispatchers.IO) { db.rename(a, n.trim().take(80)) } }
    fun dropAlbum(a: Long) = act { withContext(Dispatchers.IO) { db.dropAlbum(a) } }

    // ---- Kamera adları ----

    private var camJob: Job? = null
    /** Kamera adı medya veritabanında yoktur; dosyalardan bir kez arka planda okunur. */
    private fun cameras() {
        if (camJob?.isActive == true) return
        camJob = viewModelScope.launch(Dispatchers.IO) {
            val have = db.camStamps().associate { it.id to it.stamp }
            val todo = all.filter { !it.video && have[it.id] != it.stamp && (it.mime == "image/jpeg" || it.mime.contains("hei") || it.raw) }.sortedBy { it.dated }
            var moved = false
            for ((n, p) in todo.chunked(200).withIndex()) {
                val out = p.map { s ->
                    var t = 0L
                    val n = runCatching {
                        res.openInputStream(s.uri)!!.use { ExifInterface(it) }.let { e ->
                            t = e.taken()
                            val make = e.getAttribute(ExifInterface.TAG_MAKE)?.trim() ?: ""
                            val model = e.getAttribute(ExifInterface.TAG_MODEL)?.trim() ?: ""
                            if (model.startsWith(make, true)) model else "$make $model".trim()
                        }
                    }.getOrDefault("")
                    if (!isActive) return@launch
                    if (!s.dated && t > 0) moved = true
                    Cam(s.id, s.stamp, n, t)
                }
                db.putCams(out)
                // Tarihi düzelen fotoğraflar yerlerine geçsin; uzun taramada ara ara.
                if (moved && (n % 5 == 4 || p.last() === todo.last() || p.last().dated)) { moved = false; poke.trySend(Unit) }
                delay(30)
            }
        }
    }

    // ---- İçerik tanıma ----

    private var lookJob: Job? = null
    /** Tanınmayı bekleyen öğe sayısı. */
    var unseen by mutableIntStateOf(0)
        private set
    fun setLook(on: Boolean) {
        prefs.edit().putBoolean("tani", on).apply()
        if (on) look() else { lookJob?.cancel(); lookJob = null; unseen = 0; viewModelScope.launch(Dispatchers.IO) { seen.clear() } }
    }
    /** Nesne, yazı ve yer bilgisi bir kez, uygulama açıkken ve sırayla çıkarılır; pil tasarrufunda durur. */
    private fun look() {
        if (lookJob?.isActive == true || !prefs.getBoolean("tani", true)) return
        lookJob = viewModelScope.launch(Dispatchers.Default) {
            val power = app.getSystemService(android.os.PowerManager::class.java)
            val eye = Eye(app)
            try {
                // Tur sürerken çekilenler sonraki turda tanınır; iş kalmayınca biter.
                while (true) {
                    val have = seen.stamps().associate { it.id to it.stamp }
                    val v = all
                    val live = v.mapTo(HashSet()) { it.id }
                    // Silinen dosyadan okunan yazı saklanmaz; dosya geri gelirse yeniden tanınır.
                    have.keys.filter { it !in live }.inParts { seen.drop(it) }
                    val todo = v.filter { have[it.id] != it.stamp }
                    unseen = todo.size
                    if (todo.isEmpty()) break
                    for (p in todo.chunked(24)) {
                        val out = p.map { s ->
                            while (power.isPowerSaveMode || nowPlaying.value || !front) delay(1500)
                            ensureActive()
                            eye.see(s).also { delay(15) }
                        }
                        // Tanıyıcı arızalıysa öğeler "bakıldı" sayılmaz; sonraki açılışta yeniden denenir.
                        seen.put(out.filter { it.id !in eye.failed })
                        if (eye.failed.size >= 5) return@launch
                        unseen -= p.size
                    }
                    if (eye.failed.isNotEmpty()) break
                }
            } finally { eye.close(); unseen = 0 }
        }.also { j -> j.invokeOnCompletion { x -> if (x == null && lookJob === j) lookJob = null } }
    }
    /** Uygulama önde mi? Arkadayken tanıma beklemede kalır. */
    @Volatile var front = true

    // ---- Benzer fotoğraflar ----

    fun findSimilar() {
        if (scan?.isActive == true) return
        scanning = 0f
        scan = viewModelScope.launch {
            try {
                val v = shown.filter { !it.video && !it.gif }
                val out = withContext(Dispatchers.Default) {
                    val old = db.prints().associateBy { it.id }
                    val sigs = arrayOfNulls<Sig>(v.size)
                    val todo = v.indices.filter { i ->
                        val p = old[v[i].id]
                        if (p != null && p.stamp == v[i].stamp) { sigs[i] = Sig(p.w, p.h, p.hash, p.tiny, p.sharp, p.clip); false } else true
                    }
                    var done = 0
                    for (part in todo.chunked(64)) {
                        val made = coroutineScope {
                            part.chunked(16).map { q ->
                                async(Dispatchers.IO) {
                                    q.mapNotNull { i ->
                                        val s = v[i]
                                        // Açılamayan dosya atlanır; "benzeri yok" sayılmasın diye özeti kaydedilmez.
                                        runCatching {
                                            val b = res.loadThumbnail(s.uri, Size(512, 512), null)
                                            val px = IntArray(b.width * b.height)
                                            b.getPixels(px, 0, b.width, 0, 0, b.width, b.height)
                                            i to sign(Pix(b.width, b.height, px), s.w, s.h)
                                        }.getOrNull()
                                    }
                                }
                            }.awaitAll().flatten()
                        }
                        db.putPrints(made.map { (i, g) -> sigs[i] = g; Print(v[i].id, v[i].stamp, g.w, g.h, g.hash, g.tiny, g.sharp, g.clip) })
                        done += part.size
                        scanning = done / todo.size.toFloat()
                    }
                    val x = extras
                    val ones = v.indices.mapNotNull { i -> sigs[i]?.let { One(v[i], it, x[v[i].id] ?: NONE) } }
                    gather(ones, { a, b -> runCatching { res.openInputStream(a.uri)!!.use { p -> res.openInputStream(b.uri)!!.use { q -> sameBytes(p, q) } } }.getOrDefault(false) }, { !isActive })
                }
                similar = out
            } catch (e: CancellationException) { throw e } catch (e: Throwable) { note = fail(e) } finally { scanning = null }
        }
    }
    fun stopScan() { scan?.cancel() }
}
