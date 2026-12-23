package io.github.ruacoronal.better

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.LocalDate
import java.time.ZoneId
import kotlin.random.Random

private fun ms(d: LocalDate) = d.atTime(12, 0).atZone(ZoneId.systemDefault()).toInstant().toEpochMilli()
private fun shot(id: Long, name: String = "a$id.jpg", dir: String = "DCIM/Camera/", day: LocalDate = LocalDate.of(2024, 5, 1), size: Long = 1000 + id, video: Boolean = false, fav: Boolean = false, stamp: Long = id) =
    Shot(id, video, name, dir, 1, dir.trimEnd('/').substringAfterLast('/'), ms(day), size, 4000, 3000, 0, if (video) "video/mp4" else "image/jpeg", fav, stamp)

class SafTest {
    private val today = LocalDate.of(2026, 12, 23)

    @Test fun aramaTarihleri() {
        fun span(s: String) = parse(s, today).let { it.from to it.to }
        assertEquals(LocalDate.of(2024, 5, 1) to LocalDate.of(2024, 5, 31), span("Mayıs 2024"))
        assertEquals(LocalDate.of(2024, 5, 1) to LocalDate.of(2024, 5, 31), span("2024 may"))
        assertEquals(LocalDate.of(2023, 7, 1) to LocalDate.of(2023, 7, 31), span("2023-07"))
        assertEquals(LocalDate.of(2023, 7, 4) to LocalDate.of(2023, 7, 4), span("4.7.2023"))
        assertEquals(today.minusDays(1) to today.minusDays(1), span("dün"))
        assertEquals(LocalDate.of(2026, 12, 21) to today, span("bu hafta"))
        assertEquals(LocalDate.of(2026, 11, 1) to LocalDate.of(2026, 11, 30), span("geçen ay"))
        assertEquals(LocalDate.of(2025, 1, 1) to LocalDate.of(2025, 12, 31), span("last year"))
        assertEquals(8, parse("ağustos", today).month)
        // Geçersiz tarih yazı olarak aranır, çökmez.
        assertEquals(listOf("2023-13"), parse("2023-13", today).words)
        assertEquals(listOf("31.02.2024"), parse("31.02.2024", today).words)
    }

    @Test fun aramaKosullari() {
        val q = parse("""etiket:"yaz tatili" puan:4 video boyut:50mb kamera:Pixel "mayıs" deniz""", today)
        assertEquals(listOf("yaz tatili"), q.tags)
        assertEquals(4, q.stars)
        assertEquals(setOf(Kind.VIDEO), q.kinds)
        assertEquals(50_000_000L, q.minSize)
        assertEquals(listOf("pixel"), q.camera)
        assertEquals(listOf("mayis", "deniz"), q.words)
        assertEquals(0, q.month)
        assertEquals(setOf(Kind.SCREENSHOT), parse("ekran görüntüsü", today).kinds)
        assertTrue(parse("   ", today).empty)
        assertEquals(listOf("puan:cok"), parse("puan:cok", today).words)
    }

    @Test fun aramaEslesir() {
        val s = shot(1, "IMG_ŞİLE.jpg")
        val e = Extra(3, tags = setOf("Yaz Tatili"), albums = setOf(7), camera = "Google Pixel 9")
        val al = mapOf(7L to "Kırmızı Ev")
        fun h(t: String) = hits(parse(t, today), s, e, al)
        assertTrue(h("şile")); assertTrue(h("SILE")); assertTrue(h("etiket:yaz")); assertTrue(h("kirmizi")); assertTrue(h("pixel camera"))
        assertTrue(h("puan:3 mayıs")); assertFalse(h("puan:4")); assertFalse(h("video")); assertFalse(h("album:mavi")); assertFalse(h("favori"))
    }

    @Test fun gunlereBoler() {
        val a = LocalDate.of(2024, 5, 2)
        val v = listOf(shot(1, day = a), shot(2, day = a), shot(3, day = a.minusDays(1)), shot(4, day = a.minusMonths(1)), shot(5, day = a.minusYears(1)))
        fun heads(g: Group) = cells(v, g).filterIsInstance<Cell.Head>().map { it.first..it.last }
        assertEquals(listOf(0..1, 2..2, 3..3, 4..4), heads(Group.DAY))
        assertEquals(listOf(0..2, 3..3, 4..4), heads(Group.MONTH))
        assertEquals(listOf(0..3, 4..4), heads(Group.YEAR))
        assertEquals(0, cells(emptyList(), Group.DAY).size)
    }

    @Test fun bilgilerDogruDosyadaKalir() {
        fun known(s: Shot, id: Long = s.id) = Known(id, s.path, s.size, s.taken)
        val a = shot(1); val b = shot(2)
        assertTrue(reconcile(listOf(known(a), known(b)), listOf(a, b)).isEmpty())
        // Kimlikler yer değiştirmiş: veritabanı yeniden kurulmuş.
        assertEquals(mapOf(1L to 2L, 2L to 1L), reconcile(listOf(known(a), known(b)), listOf(a.copy(id = 2), b.copy(id = 1))))
        // Başka klasöre taşınmış, kimliği de değişmiş.
        assertEquals(mapOf(1L to 9L), reconcile(listOf(known(a)), listOf(a.copy(id = 9, dir = "Pictures/X/"))))
        // Yerinde düzenlenmiş: yol ve kimlik aynı.
        assertTrue(reconcile(listOf(known(a)), listOf(a.copy(size = 5))).isEmpty())
        // Dosya yok, kimliği başka fotoğrafa verilmiş: bilgi o fotoğrafa geçmez, bekletilir.
        val r = reconcile(listOf(known(a)), listOf(b.copy(id = 1)))
        assertTrue(r.getValue(1) < 0)
        // SD kart geri takılınca geri gelir.
        assertEquals(mapOf(-1L to 4L), reconcile(listOf(known(a, -1)), listOf(a.copy(id = 4))))
        // İki aday: tahmin yok.
        assertTrue(reconcile(listOf(known(a)), listOf(a.copy(id = 5, dir = "X/"), a.copy(id = 6, dir = "Y/"))).getValue(1) < 0)
        // İki bekleyen kayıt aynı kimliği almaz.
        val two = reconcile(listOf(known(a), known(b)), emptyList())
        assertEquals(2, two.values.toSet().size)
    }

    private fun photo(seed: Int, blur: Boolean = false, light: Int = 0): Pix {
        val r = Random(seed)
        val g = IntArray(64) { r.nextInt(30, 220) }
        val p = IntArray(400 * 300) { i ->
            val x = i % 400; val y = i / 400
            val c = g[(y / 38) * 8 + x / 50] + (if (blur) 0 else ((x / 3 + y / 3) % 2) * 24) + light
            val v = c.coerceIn(0, 255)
            (255 shl 24) or (v shl 16) or ((v * 9 / 10) shl 8) or (v * 7 / 10)
        }
        return Pix(400, 300, p)
    }

    @Test fun benzerleriBulur() {
        val v = listOf(photo(1), photo(1, light = 12), photo(1, blur = true), photo(2), photo(3)).mapIndexed { i, p -> One(shot(i + 1L), sign(p, 4000, 3000), NONE) }
        val g = gather(v, { _, _ -> false }, { false })
        assertEquals(1, g.size)
        assertEquals(listOf(1L, 2L, 3L), g[0].v.map { it.id })
        assertTrue(g[0].best in 0..1); assertTrue(Why.SHARP in g[0].why)
        assertTrue(gather(v, { _, _ -> false }, { true }).isEmpty())
    }

    @Test fun ayniDosyadaBilgisiOlanOnerilir() {
        val s = sign(photo(1), 4000, 3000)
        val a = shot(1, size = 7); val b = shot(2, size = 7)
        val g = gather(listOf(One(a, s, NONE), One(b, s, Extra(rating = 5))), { _, _ -> true }, { false })
        assertTrue(g[0].same); assertEquals(1, g[0].best); assertEquals(setOf(Why.STARS), g[0].why)
        assertEquals(setOf(Why.OLDER), judge(listOf(One(a, s, NONE), One(b, s, NONE)), true).why)
    }

    @Test fun etkisizAyarPikseliDegistirmez() {
        val p = IntArray(4096) { (255 shl 24) or Random(it).nextInt(0xFFFFFF) }
        val q = p.copyOf()
        Tone(Look()).run(q, 64, 64, 0, 64, 64)
        assertArrayEquals(p, q)
    }

    @Test fun ayarlarDogruYone() {
        fun one(l: Look, c: Int): Int { val a = intArrayOf(c); Tone(l).run(a, 1, 1, 0, 1, 1); return a[0] }
        fun r(c: Int) = c shr 16 and 255
        fun b(c: Int) = c and 255
        val g = 0xFF808080.toInt()
        assertTrue(r(one(Look(light = 50), g)) > 150); assertTrue(r(one(Look(light = -50), g)) < 105)
        assertTrue(one(Look(warm = 50), g).let { r(it) > b(it) + 15 })
        val dark = 0xFF303030.toInt(); val bright = 0xFFD0D0D0.toInt()
        assertTrue(r(one(Look(shadow = 60), dark)) > 0x30 + 8); assertTrue(r(one(Look(high = -60), bright)) < 0xD0 - 8)
        assertTrue(r(one(Look(shadow = 60), bright)) - 0xD0 in -2..2); assertTrue(r(one(Look(high = -60), dark)) - 0x30 in -2..2)
        assertEquals(0xFFFFFFFF.toInt(), one(Look(contrast = 60), 0xFFFFFFFF.toInt())); assertEquals(0xFF000000.toInt(), one(Look(contrast = 60), 0xFF000000.toInt()))
        val m = one(Look(mono = true), 0xFFCC3010.toInt()); assertEquals(r(m), b(m))
        // Yarı saydamlık korunur.
        assertEquals(0x40, one(Look(light = 20), 0x40808080) ushr 24)
        assertEquals(Look(), FILTERS[1].look.part(0f))
        // Tek renk ayar artan girdide azalmaz: basamak ya da ters dönme olmaz.
        for (l in listOf(Look(light = 100), Look(contrast = 100), Look(contrast = -100), Look(high = -100), Look(high = 100), Look(shadow = 100), Look(shadow = -100), Look(black = 100), Look(black = -100))) {
            val o = (0..255).map { r(one(l, (255 shl 24) or (it * 0x10101))) }
            assertTrue("$l $o", o.zipWithNext().all { (x, y) -> y >= x - 1 })
        }
    }

    @Test fun parcaliHesapTekSeferdekiyleAyni() {
        val p = photo(4)
        val k = Tone(Look(vignette = 60, contrast = 20))
        val a = p.px.copyOf(); k.run(a, 400, 300, 0, 400, 300)
        val b = IntArray(0).toMutableList()
        for (y in 0 until 300 step 64) { val h = minOf(64, 300 - y); val s = p.px.copyOfRange(y * 400, (y + h) * 400); k.run(s, 400, h, y, 400, 300); b += s.toList() }
        assertArrayEquals(a, b.toIntArray())
    }

    private fun at(m: FloatArray, x: Float, y: Float) = m[0] * x + m[1] * y + m[2] to m[3] * x + m[4] * y + m[5]
    private fun near(a: Pair<Float, Float>, x: Float, y: Float) { assertEquals(x, a.first, .01f); assertEquals(y, a.second, .01f) }

    @Test fun dondurmeVeAynalama() {
        near(at(Geo().turn().matrix(400f, 300f), 0f, 0f), 300f, 0f)
        near(at(Geo().mirror().matrix(400f, 300f), 0f, 0f), 400f, 0f)
        // Aynalayıp çevirmek: sol üst köşe önce sağ üste, sonra sağ alta gider.
        near(at(Geo().mirror().turn().matrix(400f, 300f), 0f, 0f), 300f, 400f)
        near(at(Geo().turn().mirror().matrix(400f, 300f), 0f, 0f), 0f, 0f)
        var g = Geo(l = .1f, t = .2f, r = .5f, b = .9f)
        repeat(4) { g = g.turn() }
        assertEquals(.1f, g.l, 1e-5f); assertEquals(.9f, g.b, 1e-5f); assertEquals(0, g.rot)
        val m = Geo(1, true, 7f).matrix(400f, 300f)
        near(at(mul(inv(m), m), 33f, 71f), 33f, 71f)
    }

    @Test fun inceAcidaKoselerBosKalmaz() {
        for (rot in 0..3) for (a in listOf(-45f, -12.5f, 3f, 30f, 45f)) {
            val g = Geo(rot, rot % 2 == 1, a)
            val (fw, fh) = g.frame(400f, 300f)
            val i = inv(g.matrix(400f, 300f))
            for ((x, y) in listOf(0f to 0f, fw to 0f, 0f to fh, fw to fh)) {
                val (sx, sy) = at(i, x, y)
                assertTrue("$g $sx $sy", sx in -.1f..400.1f && sy in -.1f..300.1f)
            }
        }
    }

    @Test fun addakiTarih() {
        fun d(s: String) = dateInName(s)?.let { java.time.Instant.ofEpochMilli(it).atZone(ZoneId.systemDefault()).toLocalDateTime().toString() }
        assertEquals("2024-05-01T12:00", d("IMG-20240501-WA0003.jpg"))
        assertEquals("2024-05-01T10:11:12", d("Screenshot_20240501-101112.png"))
        assertEquals("2023-07-04T18:30:05", d("Ekran 2023-07-04 18.30.05.png"))
        assertEquals("2021-12-31T23:59:59", d("PXL_20211231_235959123.jpg"))
        assertEquals(null, d("DSC_0042.jpg")); assertEquals(null, d("1234202405011.jpg")); assertEquals(null, d("20241399.jpg")); assertEquals(null, d("20230230.jpg"))
    }

    @Test fun ayniBaytlar() {
        /** Bir seferde en çok üç bayt veren akış: dosya sağlayıcıları da böyle parça parça okutabilir. */
        fun slow(b: ByteArray) = object : java.io.ByteArrayInputStream(b) { override fun read(x: ByteArray, o: Int, n: Int) = super.read(x, o, minOf(n, 3)) }
        val a = ByteArray(200_000) { (it * 7).toByte() }
        assertTrue(sameBytes(slow(a), a.inputStream()))
        assertTrue(sameBytes(ByteArray(0).inputStream(), ByteArray(0).inputStream()))
        assertFalse(sameBytes(slow(a), a.copyOf(199_999).inputStream()))
        assertFalse(sameBytes(a.inputStream(), a.copyOf().also { it[150_000]++ }.inputStream()))
    }

    @Test fun yazilar() {
        assertEquals("1:02:03", clock(3_723_000)); assertEquals("0:07", clock(7_900)); assertEquals("0:00", clock(-5))
        assertEquals("12.5 MB", sizeText(12_500_000, java.util.Locale.US)); assertEquals("isparta ilik", fold("ISPARTA ılık"))
    }
}
