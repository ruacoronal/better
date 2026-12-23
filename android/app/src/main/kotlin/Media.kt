package io.github.ruacoronal.better

import java.text.Normalizer
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.util.Locale

/** Galerideki tek bir fotoğraf ya da video. Android sınıfı içermez; birim testinde de kurulabilir. */
data class Shot(
    val id: Long,
    val video: Boolean,
    val name: String,
    /** Depolama kökünden klasör yolu, "DCIM/Camera/" gibi. */
    val dir: String,
    val bucket: Long,
    val album: String,
    /** Çekim anı, ms. */
    val taken: Long,
    val size: Long,
    /** Döndürme uygulanmış ölçüler. */
    val w: Int,
    val h: Int,
    val dur: Long,
    val mime: String,
    val fav: Boolean = false,
    /** Dosyanın son değişme anı, sn: önbelleklerin geçerlilik damgası. */
    val stamp: Long = 0,
    /** Çöp kutusundaysa kalıcı silineceği an, sn. */
    val expires: Long = 0,
    val volume: String = "external_primary",
    /** `taken` gerçekten çekim anı mı, yoksa yalnızca dosyanın değişme anı mı? */
    val dated: Boolean = true,
    /** Kullanıcı tarihi düzelttiyse dosyadaki özgün çekim anı, yoksa 0. */
    val filed: Long = 0,
) {
    val origin get() = if (filed != 0L) filed else taken
    val path get() = volume + ":" + dir + name
    val day: LocalDate get() = Instant.ofEpochMilli(taken).atZone(ZoneId.systemDefault()).toLocalDate()
    val gif get() = mime == "image/gif"
    val raw get() = mime.contains("dng") || mime.contains("raw") || mime.startsWith("image/x-")
    val screenshot get() = !video && (dir.contains("screenshot", true) || name.startsWith("screenshot", true) || dir.contains("ekran görüntü", true))
    val recording get() = video && (dir.contains("screenrec", true) || dir.contains("screen rec", true) || name.startsWith("screen", true) || name.contains("ekran kayd", true))
    val edited get() = !video && EDITED.containsMatchIn(name)
    val pano get() = !video && w > 0 && h > 0 && maxOf(w, h) >= 2 * minOf(w, h) && maxOf(w, h) >= 3000 && !screenshot
}

private val EDITED = Regex("(?i)-(düzenlenmiş|edited)(-\\d+| \\(\\d+\\))?\\.")

/** Kullanıcının bir öğeye eklediği bilgiler ve fotoğraftan çıkarılanlar. */
data class Extra(val rating: Int = 0, val hidden: Boolean = false, val tags: Set<String> = emptySet(), val albums: Set<Long> = emptySet(), val camera: String = "",
    val caption: String = "", val things: Set<String> = emptySet(), val place: String = "", val flags: Int = 0,
    /** Fotoğraftan okunan yazı. */
    val words: String = "",
    /** Aranabilir her şey: tanınan nesneler, yer, açıklama ve okunan yazı; sadeleştirilmiş, her sözcüğün başında boşluk. */
    val look: String = "",
)

val NONE = Extra()

/** Büyük-küçük harf ve aksan ayrımı olmadan karşılaştırma biçimi: "Şile ILICA" → "sile ilica". */
fun fold(s: String): String {
    val t = Normalizer.normalize(s.replace('ı', 'i').replace('İ', 'I'), Normalizer.Form.NFD)
    val b = StringBuilder(t.length)
    for (c in t) if (Character.getType(c) != Character.NON_SPACING_MARK.toInt()) b.append(c)
    return b.toString().lowercase(Locale.ROOT)
}

private val STAMPED = Regex("""(?<!\d)((?:19[89]|20[0-4])\d)[-_.]?(0[1-9]|1[0-2])[-_.]?(0[1-9]|[12]\d|3[01])(?:[-_. T]*(?:at |saat )?([01]\d|2[0-3])[-_.:]?([0-5]\d)[-_.:]?([0-5]\d))?""")

/** Dosya adındaki tarih: "IMG-20240501-WA0003.jpg", "Screenshot_20240501-101112.png". Saat yoksa öğlen sayılır. */
fun dateInName(name: String): Long? {
    val m = STAMPED.find(name) ?: return null
    val (y, mo, d, h, mi, s) = m.destructured
    return runCatching {
        java.time.LocalDateTime.of(y.toInt(), mo.toInt(), d.toInt(), h.ifEmpty { "12" }.toInt(), mi.ifEmpty { "0" }.toInt(), s.ifEmpty { "0" }.toInt())
            .atZone(ZoneId.systemDefault()).toInstant().toEpochMilli()
    }.getOrNull()
}

enum class Group { DAY, MONTH, YEAR }

/** Zaman çizelgesinin düz satır listesi: başlıklar ve öğeler. */
sealed interface Cell {
    /** `first..last`: başlığın altındaki öğelerin sırası. */
    data class Head(val date: LocalDate, val group: Group, val first: Int, val last: Int) : Cell
    data class Item(val index: Int, val shot: Shot) : Cell
}

fun cells(shots: List<Shot>, group: Group): List<Cell> {
    val out = ArrayList<Cell>(shots.size + 64)
    var i = 0
    while (i < shots.size) {
        val d = shots[i].day
        fun key(x: LocalDate) = when (group) {
            Group.DAY -> x.toEpochDay()
            Group.MONTH -> x.year * 12L + x.monthValue
            Group.YEAR -> x.year.toLong()
        }
        var j = i
        while (j + 1 < shots.size && key(shots[j + 1].day) == key(d)) j++
        out += Cell.Head(d, group, i, j)
        for (k in i..j) out += Cell.Item(k, shots[k])
        i = j + 1
    }
    return out
}

/** Bilgilerin bağlı olduğu dosyanın kaydı. */
data class Known(val id: Long, val path: String, val size: Long, val taken: Long)

/**
 * Android medya kimlikleri kalıcı değildir: dosya taşınınca ya da medya veritabanı yeniden kurulunca değişebilir.
 * Kayıtlı her bilgiyi doğru dosyaya bağlar. Sonuç yalnızca değişenleri içerir: eski kimlik → yeni kimlik.
 * Dosyası bulunamayan kayıt silinmez; eksi bir kimlikle bekletilir (SD kart çıkarılmış olabilir).
 */
fun reconcile(known: List<Known>, shots: List<Shot>): Map<Long, Long> {
    val byId = shots.associateBy { it.id }
    val byPath = shots.associateBy { it.path }
    val byBody = HashMap<Triple<String, Long, Long>, Shot?>()
    for (s in shots) {
        val k = Triple(s.name, s.size, s.taken)
        // İki aday varsa hangisi olduğu bilinemez; tahmin edilmez.
        byBody[k] = if (k in byBody) null else s
    }
    val used = HashSet<Long>()
    val out = LinkedHashMap<Long, Long>()
    val lost = ArrayList<Known>()
    for (k in known) {
        val s = byId[k.id]
        if (s != null && (s.path == k.path || s.size == k.size && s.taken == k.taken)) used += k.id else lost += k
    }
    var next = minOf(0L, known.minOfOrNull { it.id } ?: 0L) - 1
    for (k in lost) {
        val name = k.path.substringAfterLast('/')
        val s = byPath[k.path] ?: byBody[Triple(name, k.size, k.taken)]
        if (s != null && used.add(s.id)) out[k.id] = s.id
        else if (k.id >= 0) out[k.id] = next--
    }
    return out
}

fun sizeText(b: Long, l: Locale = Locale.getDefault()): String = when {
    b >= 1_000_000_000 -> String.format(l, "%.1f GB", b / 1e9)
    b >= 1_000_000 -> String.format(l, "%.1f MB", b / 1e6)
    b >= 1000 -> String.format(l, "%.0f KB", b / 1e3)
    else -> "$b B"
}

fun clock(ms: Long): String {
    val s = ms.coerceAtLeast(0) / 1000
    return if (s >= 3600) String.format(Locale.ROOT, "%d:%02d:%02d", s / 3600, s / 60 % 60, s % 60) else String.format(Locale.ROOT, "%d:%02d", s / 60, s % 60)
}
