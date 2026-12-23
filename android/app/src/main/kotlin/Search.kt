package io.github.ruacoronal.better

import java.time.DayOfWeek
import java.time.LocalDate
import java.time.YearMonth
import java.time.temporal.TemporalAdjusters

/** Arama kutusundaki yazının çözülmüş hali. Koşulların hepsi birden aranır. */
data class Query(
    val words: List<String> = emptyList(),
    val from: LocalDate? = null,
    val to: LocalDate? = null,
    val month: Int = 0,
    val kinds: Set<Kind> = emptySet(),
    val stars: Int = 0,
    val tags: List<String> = emptyList(),
    val camera: List<String> = emptyList(),
    val album: List<String> = emptyList(),
    val fav: Boolean = false,
    val minSize: Long = 0,
) {
    val empty get() = this == Query()
}

enum class Kind { PHOTO, VIDEO, SCREENSHOT, GIF, PANO, RAW, SELFIE, MOTION, SLOW, RECORDING, TEXT, RECEIPT, CODE }

private val MONTHS = listOf(
    listOf("ocak", "january", "jan"), listOf("subat", "february", "feb"), listOf("mart", "march", "mar"), listOf("nisan", "april", "apr"),
    listOf("mayis", "may"), listOf("haziran", "june", "jun"), listOf("temmuz", "july", "jul"), listOf("agustos", "august", "aug"),
    listOf("eylul", "september", "sep"), listOf("ekim", "october", "oct"), listOf("kasim", "november", "nov"), listOf("aralik", "december", "dec"),
)
private val KINDS = mapOf(
    "foto" to Kind.PHOTO, "fotograf" to Kind.PHOTO, "fotograflar" to Kind.PHOTO, "photo" to Kind.PHOTO, "photos" to Kind.PHOTO,
    "video" to Kind.VIDEO, "videolar" to Kind.VIDEO, "videos" to Kind.VIDEO,
    "ekran" to Kind.SCREENSHOT, "screenshot" to Kind.SCREENSHOT, "screenshots" to Kind.SCREENSHOT,
    "gif" to Kind.GIF, "panorama" to Kind.PANO, "pano" to Kind.PANO, "raw" to Kind.RAW, "dng" to Kind.RAW,
    "selfie" to Kind.SELFIE, "selfies" to Kind.SELFIE, "ozcekim" to Kind.SELFIE, "canli" to Kind.MOTION, "motion" to Kind.MOTION, "belge" to Kind.TEXT, "belgeler" to Kind.TEXT, "documents" to Kind.TEXT,
    "fis" to Kind.RECEIPT, "fisler" to Kind.RECEIPT, "fatura" to Kind.RECEIPT, "receipt" to Kind.RECEIPT, "receipts" to Kind.RECEIPT, "qr" to Kind.CODE,
)

private fun size(v: String): Long {
    val m = Regex("""(\d+)(kb|mb|gb)?""").matchEntire(v) ?: return 0
    val n = m.groupValues[1].toLongOrNull() ?: return 0
    return n.coerceAtMost(1_000_000) * when (m.groupValues[2]) { "kb" -> 1_000L; "gb" -> 1_000_000_000L; else -> 1_000_000L }
}

/** "mayıs 2024 video", "etiket:tatil puan:4", "dün", "2023-07", "boyut:50mb" gibi yazıları çözer. */
fun parse(text: String, today: LocalDate = LocalDate.now()): Query {
    // "etiket:"yaz tatili"" gibi tırnaklı değerler tek parçadır.
    val parts = Regex("""[^\s":]+:"[^"]*"|"[^"]*"|\S+""").findAll(text).map { it.value }.toList()
    var q = Query()
    var year = 0
    var month = 0
    fun span(a: LocalDate, b: LocalDate) { q = q.copy(from = a, to = b) }
    var i = 0
    while (i < parts.size) {
        val quoted = parts[i].startsWith("\"")
        val p = fold(parts[i].replace("\"", ""))
        val next = parts.getOrNull(i + 1)?.let { fold(it) } ?: ""
        val key = if (quoted) "" else p.substringBefore(':', "")
        val v = p.substringAfter(':').trim()
        if (key.isNotEmpty() && v.isNotEmpty()) {
            when (key) {
                "etiket", "tag" -> { q = q.copy(tags = q.tags + v); i++; continue }
                "kamera", "camera" -> { q = q.copy(camera = q.camera + v); i++; continue }
                "album" -> { q = q.copy(album = q.album + v); i++; continue }
                "puan", "rating", "stars" -> v.toIntOrNull()?.let { q = q.copy(stars = it.coerceIn(0, 5)); i++ ; continue }
                "boyut", "size" -> size(v).takeIf { it > 0 }?.let { q = q.copy(minSize = it); i++; continue }
                "tur", "type" -> KINDS[v]?.let { q = q.copy(kinds = q.kinds + it); i++; continue }
            }
        }
        if (!quoted) {
            val m = MONTHS.indexOfFirst { p in it }
            val iso = Regex("""(\d{4})-(\d{1,2})(?:-(\d{1,2}))?""").matchEntire(p)
            val dot = Regex("""(\d{1,2})[./](\d{1,2})[./](\d{4})""").matchEntire(p)
            val done = when {
                iso != null -> runCatching {
                    val (y, mo, d) = iso.destructured
                    if (d.isEmpty()) YearMonth.of(y.toInt(), mo.toInt()).let { span(it.atDay(1), it.atEndOfMonth()) }
                    else LocalDate.of(y.toInt(), mo.toInt(), d.toInt()).let { span(it, it) }
                }.isSuccess
                dot != null -> runCatching {
                    val (d, mo, y) = dot.destructured
                    LocalDate.of(y.toInt(), mo.toInt(), d.toInt()).let { span(it, it) }
                }.isSuccess
                p.length == 4 && p.toIntOrNull() in 1970..2100 -> { year = p.toInt(); true }
                m >= 0 -> { month = m + 1; true }
                p == "bugun" || p == "today" -> { span(today, today); true }
                p == "dun" || p == "yesterday" -> { today.minusDays(1).let { span(it, it) }; true }
                (p == "bu" || p == "this") && next in setOf("hafta", "week") -> { i++; span(today.with(TemporalAdjusters.previousOrSame(DayOfWeek.MONDAY)), today); true }
                (p == "bu" || p == "this") && next in setOf("ay", "month") -> { i++; span(today.withDayOfMonth(1), today); true }
                (p == "bu" || p == "this") && next in setOf("yil", "year") -> { i++; span(today.withDayOfYear(1), today); true }
                (p == "gecen" || p == "last") && next in setOf("ay", "month") -> { i++; YearMonth.from(today).minusMonths(1).let { span(it.atDay(1), it.atEndOfMonth()) }; true }
                (p == "gecen" || p == "last") && next in setOf("yil", "year") -> { i++; year = today.year - 1; true }
                p == "favori" || p == "favoriler" || p == "favorite" || p == "favorites" -> { q = q.copy(fav = true); true }
                p == "ekran" && next.startsWith("goruntu") -> { i++; q = q.copy(kinds = q.kinds + Kind.SCREENSHOT); true }
                p in KINDS -> { q = q.copy(kinds = q.kinds + KINDS.getValue(p)); true }
                else -> false
            }
            if (done) { i++; continue }
        }
        if (p.isNotBlank()) q = q.copy(words = q.words + p)
        i++
    }
    if (q.from == null) {
        if (year > 0 && month > 0) YearMonth.of(year, month).let { span(it.atDay(1), it.atEndOfMonth()) }
        else if (year > 0) span(LocalDate.of(year, 1, 1), LocalDate.of(year, 12, 31))
        else if (month > 0) q = q.copy(month = month)
    }
    return q
}

fun Shot.isKind(k: Kind, e: Extra = NONE) = when (k) {
    Kind.PHOTO -> !video
    Kind.VIDEO -> video
    Kind.SCREENSHOT -> screenshot
    Kind.GIF -> gif
    Kind.PANO -> pano
    Kind.RAW -> raw
    Kind.SELFIE -> e.flags and Flag.SELFIE != 0
    Kind.MOTION -> e.flags and Flag.MOTION != 0
    Kind.SLOW -> e.flags and Flag.SLOW != 0
    Kind.RECORDING -> recording
    Kind.TEXT -> e.flags and Flag.TEXT != 0
    Kind.RECEIPT -> e.flags and Flag.RECEIPT != 0
    Kind.CODE -> e.flags and Flag.CODE != 0
}

fun hits(q: Query, s: Shot, e: Extra, albums: Map<Long, String>): Boolean {
    if (q.fav && !s.fav || e.rating < q.stars || s.size < q.minSize) return false
    if (q.kinds.isNotEmpty() && q.kinds.none { s.isKind(it, e) }) return false
    if (q.from != null || q.to != null || q.month > 0) {
        val d = s.day
        if (q.from != null && d < q.from || q.to != null && d > q.to || q.month > 0 && d.monthValue != q.month) return false
    }
    val tags = if (q.tags.isEmpty() && q.words.isEmpty()) emptyList() else e.tags.map(::fold)
    if (!q.tags.all { t -> tags.any { it.contains(t) } }) return false
    if (q.camera.isNotEmpty()) { val c = fold(e.camera); if (!q.camera.all { c.contains(it) }) return false }
    if (q.album.isEmpty() && q.words.isEmpty()) return true
    val al = e.albums.mapNotNull { albums[it]?.let(::fold) } + fold(s.album)
    if (!q.album.all { a -> al.any { it.contains(a) } }) return false
    if (q.words.isEmpty()) return true
    val name = fold(s.name)
    val cam = fold(e.camera)
    return q.words.all { w -> name.contains(w) || cam.contains(w) || al.any { it.contains(w) } || tags.any { it.contains(w) } || e.look.contains(" $w") }
}
