package io.github.ruacoronal.better

import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.exp
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.sin
import kotlin.math.sqrt

/** Renk ayarları; hepsi -100..100, tek yönlü olanlar 0..100. Sıfır değişiklik yok demektir. */
data class Look(
    val light: Int = 0,
    val contrast: Int = 0,
    val high: Int = 0,
    val shadow: Int = 0,
    val black: Int = 0,
    val warm: Int = 0,
    val tint: Int = 0,
    val sat: Int = 0,
    val vib: Int = 0,
    val sharp: Int = 0,
    val vignette: Int = 0,
    val fade: Int = 0,
    val mono: Boolean = false,
    val sepia: Int = 0,
) {
    val none get() = this == Look()

    /** Hazır ayarın `k` (0..1) kadarı. */
    fun part(k: Float): Look {
        fun s(v: Int) = (v * k).toInt()
        return Look(s(light), s(contrast), s(high), s(shadow), s(black), s(warm), s(tint), if (mono) (-100 * k).toInt() else s(sat), s(vib), s(sharp), s(vignette), s(fade), false, s(sepia))
    }

    /** İki ayarın toplamı: filtre, elle yapılan ayarın üstüne biner. */
    operator fun plus(o: Look): Look {
        fun a(x: Int, y: Int) = (x + y).coerceIn(-100, 100)
        return Look(a(light, o.light), a(contrast, o.contrast), a(high, o.high), a(shadow, o.shadow), a(black, o.black), a(warm, o.warm), a(tint, o.tint), a(sat, o.sat), a(vib, o.vib), a(sharp, o.sharp), a(vignette, o.vignette), a(fade, o.fade), mono || o.mono, a(sepia, o.sepia))
    }
}

/** Türkçe ad, İngilizce ad, ayar. */
class Filter(val tr: String, val en: String, val look: Look)

val FILTERS = listOf(
    Filter("Özgün", "Original", Look()),
    Filter("Canlı", "Vivid", Look(contrast = 14, vib = 45, sharp = 12)),
    Filter("Canlı sıcak", "Vivid warm", Look(contrast = 12, vib = 38, warm = 22)),
    Filter("Canlı soğuk", "Vivid cool", Look(contrast = 12, vib = 34, warm = -22)),
    Filter("Dramatik", "Dramatic", Look(contrast = 38, high = -30, shadow = -12, sat = -22, vignette = 22)),
    Filter("Altın saat", "Golden hour", Look(light = 6, warm = 40, tint = 6, high = -14, vib = 18, fade = 6)),
    Filter("Film", "Film", Look(contrast = -8, fade = 26, warm = 10, sat = -14, high = -12)),
    Filter("Pastel", "Pastel", Look(light = 12, contrast = -22, fade = 14, sat = -18, shadow = 18)),
    Filter("Siyah beyaz", "Mono", Look(mono = true, contrast = 8)),
    Filter("Gümüş", "Silver", Look(mono = true, contrast = -10, fade = 16, light = 6)),
    Filter("Noir", "Noir", Look(mono = true, contrast = 48, black = -20, vignette = 28)),
    Filter("Sepya", "Sepia", Look(sepia = 80, fade = 8, contrast = -4)),
)

private fun smooth(a: Float, b: Float, x: Float): Float {
    val t = ((x - a) / (b - a)).coerceIn(0f, 1f)
    return t * t * (3 - 2 * t)
}

/** Bir ayarın pikseller üzerindeki hesabı. Önizleme ile kayıt aynı kodu kullanır; bu yüzden sonuç ekranda görünenle aynıdır. */
class Tone(val k: Look) {
    /** Işık, karşıtlık, siyah ve soldurma kanal başına tek eğride toplanır. */
    private val curve = FloatArray(256) { i ->
        var v = i / 255f
        // Pozlama doğrusal ışıkta uygulanır, parlak uç yumuşakça sıkışır.
        if (k.light != 0) {
            val g = 2f.pow(k.light / 100f * 1.6f)
            val lin = v.pow(2.2f) * g
            v = (if (g > 1f) lin / (1 + lin * (g - 1) / g) else lin).pow(1 / 2.2f)
        }
        if (k.contrast != 0) {
            val c = k.contrast / 100f
            v = if (c > 0) {
                val s = 1 / (1 + exp(-(v - 0.5f) * 10f))
                val lo = 1 / (1 + exp(5f))
                v + ((s - lo) / (1 - 2 * lo) - v) * c * 0.75f
            } else 0.5f + (v - 0.5f) * (1 + c * 0.6f)
        }
        if (k.black != 0) v += k.black / 100f * 0.22f * (1 - v).coerceIn(0f, 1f).pow(3)
        if (k.fade != 0) v = v * (1 - k.fade / 100f * 0.22f) + k.fade / 100f * 0.13f
        v.coerceIn(0f, 1f)
    }
    private val gr = 1 + k.warm / 100f * 0.18f + k.tint / 100f * 0.05f
    private val gg = 1 - k.tint / 100f * 0.10f
    private val gb = 1 - k.warm / 100f * 0.22f + k.tint / 100f * 0.05f
    private val sat = 1 + k.sat / 100f

    /** `px`: tam görüntünün `y0` satırından başlayan `h` satırı; `fw`×`fh` tam ölçü (köşe karartma için). */
    fun run(px: IntArray, w: Int, h: Int, y0: Int, fw: Int, fh: Int) {
        val vg = k.vignette / 100f
        val cx = fw / 2f
        val cy = fh / 2f
        val rr = cx * cx + cy * cy
        for (y in 0 until h) {
            val dy = y + y0 - cy
            for (x in 0 until w) {
                val i = y * w + x
                val c = px[i]
                var r = curve[c shr 16 and 255]
                var g = curve[c shr 8 and 255]
                var b = curve[c and 255]
                if (k.high != 0 || k.shadow != 0) {
                    val l = r * 0.299f + g * 0.587f + b * 0.114f
                    var t = l
                    if (k.shadow != 0) t += k.shadow / 100f * 0.55f * (1 - smooth(0f, 0.62f, l)) * (if (k.shadow > 0) sqrt(l) * (1 - l) else l)
                    if (k.high != 0) t += k.high / 100f * 0.42f * smooth(0.38f, 1f, l) * (if (k.high > 0) (1 - l) * 1.6f else l * 0.8f)
                    val m = if (l > 1e-4f) (t / l).coerceIn(0f, 6f) else 1f
                    r *= m; g *= m; b *= m
                }
                r *= gr; g *= gg; b *= gb
                if (k.vib != 0 || sat != 1f || k.mono || k.sepia != 0) {
                    val l = r * 0.299f + g * 0.587f + b * 0.114f
                    val hi = max(r, max(g, b))
                    val s = if (hi > 1e-4f) (hi - min(r, min(g, b))) / hi else 0f
                    // Canlılık, zaten doygun renklere ve ten tonlarına daha az dokunur.
                    val skin = if (r > g && g > b) 0.5f else 1f
                    val m = if (k.mono) 0f else max(0f, sat + k.vib / 100f * (1 - s) * skin * 1.1f)
                    r = l + (r - l) * m; g = l + (g - l) * m; b = l + (b - l) * m
                    if (k.sepia != 0) {
                        val q = k.sepia / 100f
                        r += (l * 1.10f + 0.02f - r) * q; g += (l * 0.93f + 0.01f - g) * q; b += (l * 0.70f - b) * q
                    }
                }
                if (vg != 0f) {
                    val dx = x - cx
                    val d = smooth(0.25f, 1.1f, (dx * dx + dy * dy) / rr)
                    if (vg > 0) { val m = 1 - d * vg * 0.8f; r *= m; g *= m; b *= m }
                    else { val m = -d * vg * 0.7f; r += (1 - r) * m; g += (1 - g) * m; b += (1 - b) * m }
                }
                px[i] = (c and 0xFF000000.toInt()) or (u8(r) shl 16) or (u8(g) shl 8) or u8(b)
            }
        }
    }

    private fun u8(v: Float) = (v * 255f + 0.5f).toInt().coerceIn(0, 255)
}

/** Aydınlık üzerinden keskinleştirme. `src` `h + 2` satırdır: üstte ve altta birer komşu satır. Sonuç `h` satır. */
fun sharpen(src: IntArray, w: Int, h: Int, amount: Int): IntArray {
    val out = IntArray(w * h)
    val k = amount / 100f * 0.9f
    fun l(c: Int) = (c shr 16 and 255) * 0.299f + (c shr 8 and 255) * 0.587f + (c and 255) * 0.114f
    for (y in 0 until h) for (x in 0 until w) {
        val i = (y + 1) * w + x
        val c = src[i]
        val a = src[if (x > 0) i - 1 else i]
        val b = src[if (x < w - 1) i + 1 else i]
        val e = l(c) - (l(a) + l(b) + l(src[i - w]) + l(src[i + w])) / 4
        // Küçük farklar gürültüdür; keskinleştirilmez.
        val d = if (abs(e) < 1.5f) 0f else (e * k * 1.4f).coerceIn(-60f, 60f)
        fun p(s: Int) = ((c shr s and 255) + d).toInt().coerceIn(0, 255)
        out[y * w + x] = (c and 0xFF000000.toInt()) or (p(16) shl 16) or (p(8) shl 8) or p(0)
    }
    return out
}

/**
 * Kırpma ve döndürme. Sıra: çeyrek dönüş, aynalama, ince açı. İnce açıda görüntü çerçeveyi hep dolduracak kadar büyür;
 * köşelerde boşluk kalmaz. Kırpma alanı (`l,t,r,b`) bu çerçevenin 0..1 oranlarıdır.
 */
data class Geo(val rot: Int = 0, val flip: Boolean = false, val angle: Float = 0f, val l: Float = 0f, val t: Float = 0f, val r: Float = 1f, val b: Float = 1f) {
    val none get() = this == Geo()
    val whole get() = l == 0f && t == 0f && r == 1f && b == 1f

    /** Çeyrek dönüşten sonraki çerçeve ölçüsü. */
    fun frame(w: Float, h: Float) = if (rot % 2 == 0) w to h else h to w

    /** Aynalanmış görüntüde çeyrek dönüş ters yönde sayılır; ekranda yine saat yönünde döner. */
    fun turn(): Geo = copy(rot = (rot + if (flip) 3 else 1) % 4, l = 1 - b, t = l, r = 1 - t, b = r)
    fun mirror(): Geo = copy(flip = !flip, l = 1 - r, r = 1 - l, angle = -angle)

    /**
     * Kaynak pikselini çerçeve pikseline çeviren 2×3 dönüşüm: [a, b, c, d, e, f]; x' = a·x + b·y + c, y' = d·x + e·y + f.
     */
    fun matrix(w: Float, h: Float): FloatArray {
        val (fw, fh) = frame(w, h)
        val q = when (rot) { 0 -> floatArrayOf(1f, 0f, 0f, 1f); 1 -> floatArrayOf(0f, -1f, 1f, 0f); 2 -> floatArrayOf(-1f, 0f, 0f, -1f); else -> floatArrayOf(0f, 1f, -1f, 0f) }
        if (flip) { q[0] = -q[0]; q[1] = -q[1] }
        val t = Math.toRadians(angle.toDouble())
        val co = cos(t).toFloat()
        val si = sin(t).toFloat()
        val s = max(abs(co) + fh / fw * abs(si), abs(co) + fw / fh * abs(si))
        val a = s * (co * q[0] - si * q[2])
        val b = s * (co * q[1] - si * q[3])
        val d = s * (si * q[0] + co * q[2])
        val e = s * (si * q[1] + co * q[3])
        return floatArrayOf(a, b, fw / 2 - a * w / 2 - b * h / 2, d, e, fh / 2 - d * w / 2 - e * h / 2)
    }
}

/** 2×3 dönüşümün tersi. */
fun inv(m: FloatArray): FloatArray {
    val k = m[0] * m[4] - m[1] * m[3]
    val a = m[4] / k
    val b = -m[1] / k
    val d = -m[3] / k
    val e = m[0] / k
    return floatArrayOf(a, b, -a * m[2] - b * m[5], d, e, -d * m[2] - e * m[5])
}

/** Önce `n`, sonra `m`. */
fun mul(m: FloatArray, n: FloatArray) = floatArrayOf(
    m[0] * n[0] + m[1] * n[3], m[0] * n[1] + m[1] * n[4], m[0] * n[2] + m[1] * n[5] + m[2],
    m[3] * n[0] + m[4] * n[3], m[3] * n[1] + m[4] * n[4], m[3] * n[2] + m[4] * n[5] + m[5],
)

/** 0..255 aydınlık dağılımı: kırmızı, yeşil, mavi. */
fun histogram(px: IntArray): Array<IntArray> {
    val o = Array(3) { IntArray(256) }
    for (c in px) { o[0][c shr 16 and 255]++; o[1][c shr 8 and 255]++; o[2][c and 255]++ }
    return o
}
