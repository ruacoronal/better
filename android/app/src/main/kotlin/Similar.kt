package io.github.ruacoronal.better

import kotlin.math.abs
import kotlin.math.ln
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sqrt

// Aynı ve benzer fotoğraflar: her fotoğrafın küçük bir özeti çıkarılır, özetler karşılaştırılır.
// Better yalnızca öneride bulunur; hiçbir öğeyi kendiliğinden seçmez ya da silmez.

/** ARGB piksel dizisi. */
class Pix(val w: Int, val h: Int, val px: IntArray)

private const val N = 12

class Sig(
    val w: Int,
    val h: Int,
    /** Komşu alanların aydınlık farkları (9×8). */
    val hash: Long,
    /** 12×12 aydınlık, ardından 4×4 iki renk farkı. */
    val tiny: ByteArray,
    val sharp: Float,
    /** Tamamen siyah ya da beyaza kaçmış alan oranı. */
    val clip: Float,
)

private fun luma(c: Int) = (c shr 16 and 255) * 0.299f + (c shr 8 and 255) * 0.587f + (c and 255) * 0.114f

/** Alan ortalamasıyla küçültme. */
fun shrink(p: Pix, w: Int, h: Int): Pix {
    if (w >= p.w && h >= p.h) return p
    val out = IntArray(w * h)
    for (y in 0 until h) {
        val y0 = (y.toLong() * p.h / h).toInt()
        val y1 = max(y0 + 1, ((y + 1).toLong() * p.h / h).toInt())
        for (x in 0 until w) {
            val x0 = (x.toLong() * p.w / w).toInt()
            val x1 = max(x0 + 1, ((x + 1).toLong() * p.w / w).toInt())
            var a = 0L; var r = 0L; var g = 0L; var b = 0L
            for (j in y0 until y1) for (i in x0 until x1) {
                val c = p.px[j * p.w + i]
                a += c ushr 24; r += c shr 16 and 255; g += c shr 8 and 255; b += c and 255
            }
            val n = ((y1 - y0) * (x1 - x0)).toLong()
            out[y * w + x] = ((a / n).toInt() shl 24) or ((r / n).toInt() shl 16) or ((g / n).toInt() shl 8) or (b / n).toInt()
        }
    }
    return Pix(w, h, out)
}

/** Laplace farkı, görüntünün kendi karşıtlığına bölünür: karanlık bir çekim bulanık sayılmaz. En keskin onda bir ölçülür. */
private fun sharpness(p: Pix): Float {
    if (p.w < 8 || p.h < 8) return 0f
    val y = FloatArray(p.px.size) { luma(p.px[it]) }
    val mean = y.average().toFloat()
    var s = 0.0
    for (v in y) s += (v - mean) * (v - mean)
    val dev = sqrt(s / y.size).toFloat()
    val v = FloatArray((p.w - 2) * (p.h - 2))
    var n = 0
    for (j in 1 until p.h - 1) for (i in 1 until p.w - 1) {
        val k = j * p.w + i
        v[n++] = abs(4 * y[k] - y[k - 1] - y[k + 1] - y[k - p.w] - y[k + p.w])
    }
    v.sort()
    val t = max(1, v.size / 10)
    var sum = 0.0
    for (i in v.size - t until v.size) sum += v[i]
    return (sum / t / (dev + 4)).toFloat()
}

/** `p`: küçük resim; `w`, `h`: dosyanın kendi ölçüleri. */
fun sign(p: Pix, w: Int, h: Int): Sig {
    val k = min(1f, 480f / max(p.w, p.h))
    val a = if (k < 1f) shrink(p, max(1, (p.w * k).roundToInt()), max(1, (p.h * k).roundToInt())) else p
    var hash = 0L
    val g = shrink(a, 9, 8)
    if (g.w == 9 && g.h == 8) for (j in 0 until 8) for (i in 0 until 8)
        if (luma(g.px[j * 9 + i + 1]) - luma(g.px[j * 9 + i]) > 2f) hash = hash or (1L shl (j * 8 + i))
    val tiny = ByteArray(N * N + 32)
    val s = shrink(a, N, N)
    for (i in 0 until N * N) tiny[i] = luma(s.px[if (s.px.size == N * N) i else 0]).toInt().toByte()
    val q = shrink(a, 4, 4)
    for (i in 0 until 16) {
        val c = q.px[if (q.px.size == 16) i else 0]
        val y = luma(c)
        tiny[N * N + i * 2] = (128 + ((c shr 16 and 255) - y) / 2).toInt().toByte()
        tiny[N * N + i * 2 + 1] = (128 + ((c and 255) - y) / 2).toInt().toByte()
    }
    val clip = a.px.count { val y = luma(it); y < 4 || y > 251 } / a.px.size.toFloat()
    return Sig(w, h, hash, tiny, sharpness(a), clip)
}

/** Aynı kare mi, ya da aynı anın başka çekimi mi? Pozlama farkı benzerliği bozmaz. */
fun alike(a: Sig, b: Sig): Boolean {
    if (java.lang.Long.bitCount(a.hash xor b.hash) > 14) return false
    fun ar(s: Sig) = ln(max(1, s.w).toFloat() / max(1, s.h))
    if (abs(ar(a) - ar(b)) > 0.05f) return false
    val n = N * N
    fun u(s: Sig, i: Int) = (s.tiny[i].toInt() and 255).toFloat()
    var ma = 0f; var mb = 0f
    for (i in 0 until n) { ma += u(a, i); mb += u(b, i) }
    ma /= n; mb /= n
    var da = 0f; var db = 0f; var worst = 0f
    for (i in 0 until n) {
        da += (u(a, i) - ma) * (u(a, i) - ma); db += (u(b, i) - mb) * (u(b, i) - mb)
        worst = max(worst, abs(u(a, i) - u(b, i)))
    }
    da = sqrt(da / n); db = sqrt(db / n)
    var tint = 0f
    for (i in n until n + 32) tint += abs(u(a, i) - u(b, i))
    tint /= 32
    val low = min(da, db)
    val hi = max(da, db)
    // Neredeyse düz görüntüler (gökyüzü, boş sayfa) birbirine çok benzer; yalnız tıpatıp olanlar eşleşir.
    if (low < 6f) return hi < 7f && abs(ma - mb) < 1.5f && tint < 1f && worst <= 3f
    val k = max(low / hi, 0.6f)
    val ka = if (da > db) k else 1f
    val kb = if (db > da) k else 1f
    var diff = 0f
    for (i in 0 until n) diff += abs((u(a, i) - ma) * ka - (u(b, i) - mb) * kb)
    return diff / n < min(low * 0.24f, 10f) && tint < 7f && abs(ma - mb) < 60f
}

enum class Why { SHARP, BIG, LIGHT, STARS, KEPT, FAV, OLDER }

/** `best`: önerilen öğenin sırası, belirgin bir fark yoksa -1. `some`: üstünlük öbeğin hepsine değil, kimisine karşı. */
class Alike(val v: List<Shot>, val same: Boolean, val best: Int, val why: Set<Why>, val some: Boolean = false)

class One(val shot: Shot, val sig: Sig, val extra: Extra)

private fun med(v: List<Float>) = v.sorted()[v.size / 2]

fun judge(v: List<One>, same: Boolean): Alike {
    val shots = v.map { it.shot }
    fun kept(o: One) = o.extra.albums.isNotEmpty() || o.extra.tags.isNotEmpty()
    if (same) {
        val i = v.indices.minWith(compareBy({ -v[it].extra.rating }, { !v[it].shot.fav }, { !kept(v[it]) }, { v[it].shot.stamp }, { v[it].shot.path.length }))
        val rest = v.filterIndexed { k, _ -> k != i }
        val w = when {
            rest.all { it.extra.rating < v[i].extra.rating } -> Why.STARS
            v[i].shot.fav && rest.none { it.shot.fav } -> Why.FAV
            kept(v[i]) && rest.none(::kept) -> Why.KEPT
            else -> Why.OLDER
        }
        return Alike(shots, true, i, setOf(w))
    }
    fun px(o: One) = o.sig.w.toFloat() * o.sig.h
    val ts = max(1e-6f, v.maxOf { it.sig.sharp })
    val tp = max(1f, v.maxOf(::px))
    fun score(o: One) = 0.5f * o.sig.sharp / ts + 0.35f * sqrt(px(o) / tp) - 0.6f * o.sig.clip + 0.12f * o.extra.rating + (if (kept(o)) 0.04f else 0f) + (if (o.shot.fav) 0.2f else 0f)
    val i = v.indices.maxBy { score(v[it]) }
    val b = v[i]
    val rest = v.filterIndexed { k, _ -> k != i }
    val why = LinkedHashSet<Why>()
    if (b.sig.sharp > 1.12f * med(rest.map { it.sig.sharp })) why += Why.SHARP
    if (px(b) > 1.15f * med(rest.map(::px))) why += Why.BIG
    if (b.sig.clip + 0.03f < med(rest.map { it.sig.clip })) why += Why.LIGHT
    if (rest.all { it.extra.rating < b.extra.rating }) why += Why.STARS
    if (b.shot.fav && rest.none { it.shot.fav }) why += Why.FAV
    if (kept(b) && rest.none(::kept)) why += Why.KEPT
    if (why.isNotEmpty()) return Alike(shots, false, i, why)
    // Çoğu iyi, biri kötüyse ortalamaya bakmak kötü olanı gizler.
    if (b.sig.sharp > 1.3f * rest.minOf { it.sig.sharp }) why += Why.SHARP
    if (px(b) > 1.3f * rest.minOf(::px)) why += Why.BIG
    return Alike(shots, false, if (why.isEmpty()) -1 else i, why, why.isNotEmpty())
}

/** Her öbek ilk fotoğrafına benzeyenlerden oluşur; "a b'ye, b c'ye benziyor" zinciriyle ilgisiz kareler birleşmez. */
fun gather(v: List<One>, identical: (Shot, Shot) -> Boolean, stop: () -> Boolean): List<Alike> {
    val lead = ArrayList<ArrayList<One>>()
    for ((i, o) in v.withIndex()) {
        if (i % 128 == 0 && stop()) return emptyList()
        val g = lead.firstOrNull { alike(it[0].sig, o.sig) }
        if (g != null) g += o else lead += arrayListOf(o)
    }
    val out = ArrayList<Alike>()
    for (g in lead) {
        if (g.size < 2) continue
        if (stop()) return emptyList()
        val f = g[0].shot
        out += judge(g, g.drop(1).all { it.shot.size == f.size && it.sig.w == g[0].sig.w && it.sig.h == g[0].sig.h && identical(f, it.shot) })
    }
    return out.sortedBy { !it.same }
}
