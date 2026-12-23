package io.github.ruacoronal.better

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.ZoneId

class IcerikTest {
    private fun ms(t: LocalDateTime) = t.atZone(ZoneId.systemDefault()).toInstant().toEpochMilli()
    private fun shot(id: Long, t: LocalDateTime, name: String = "a$id.jpg", dir: String = "DCIM/Camera/", video: Boolean = false, fav: Boolean = false, w: Int = 4000, h: Int = 3000) =
        Shot(id, video, name, dir, 1, "Camera", ms(t), 1000, w, h, 0, if (video) "video/mp4" else "image/jpeg", fav)
    private val noon = LocalDateTime.of(2024, 5, 10, 12, 0)

    @Test fun etiketler() {
        assertTrue(THINGS.size > 200)
        assertEquals("kopek", thingKey("Dog")); assertNull(thingKey("Toe"))
        // Her öbeğin iki dilde de adı vardır.
        for (k in THINGS.values.map(::fold).toSet()) { assertFalse(k, thingName(k, true) == k && k != fold(k)); assertTrue(k, thingName(k, false).first().isUpperCase()) }
        assertEquals("Yemek", thingName(thingKey("Lunch")!!, true)); assertEquals("Food", thingName(thingKey("Lunch")!!, false))
        for (k in DULL) assertTrue(k, k in THINGS.values.map(::fold))
    }

    @Test fun yerler() {
        assertTrue(PLACES.size > 250)
        assertEquals("İzmir", placeOf(38.44, 27.15)!!.tr); assertEquals("Paris", placeOf(48.85, 2.29)!!.tr)
        assertEquals("Athens", placeName(placeOf(37.97, 23.72)!!.tr, false))
        assertNull(placeOf(0.0, 0.0)); assertNull(placeOf(-40.0, -120.0)); assertNull(placeOf(99.0, 10.0))
        // Tarih çizgisinin iki yanı da birbirine yakındır; hiçbir yerde hata vermez.
        placeOf(-17.8, 179.9); placeOf(-17.8, -179.9)
        assertEquals("adlar tek olmalı", PLACES.size, PLACES.map { it.tr }.toSet().size)
        for (p in PLACES) assertEquals(p.tr, placeOf(p.lat, p.lon)!!.tr)
    }

    @Test fun etkinlikler() {
        val trip = (0 until 12).map { shot(100L + it, noon.minusHours(it * 6L)) }
        val lone = listOf(shot(1, noon.plusDays(20)), shot(2, noon.minusDays(30)))
        val e = happenings(listOf(lone[0]) + trip + lone[1], { if (it.id >= 100) "İzmir" else "" })
        assertEquals(1, e.size); assertEquals(12, e[0].shots.size); assertEquals("İzmir", e[0].place)
        assertEquals(noon.minusHours(66).toLocalDate(), e[0].from); assertEquals(noon.toLocalDate(), e[0].to)
        assertTrue(happenings(emptyList(), { "" }).isEmpty())
        // Her gün fotoğraf çekilse de etkinlik üç haftayı aşmaz ve hiçbir kare iki etkinliğe girmez.
        val daily = (0 until 200).map { shot(it.toLong(), noon.minusHours(it * 12L)) }
        val d = happenings(daily, { "" })
        assertTrue(d.size > 3); assertTrue(d.all { it.to.toEpochDay() - it.from.toEpochDay() <= 21 })
        assertEquals(d.sumOf { it.shots.size }, d.flatMap { it.shots }.map { it.id }.toSet().size)
    }

    @Test fun yillarAylar() {
        val v = listOf(shot(1, noon), shot(2, noon.minusDays(3)), shot(3, noon.minusMonths(1)), shot(4, noon.minusYears(1)))
        assertEquals(listOf(0, 3), spans(v, true).map { it.first }); assertEquals(listOf(3, 1), spans(v, true).map { it.shots.size })
        assertEquals(listOf(2, 1, 1), spans(v, false).map { it.shots.size }); assertEquals(LocalDate.of(2024, 5, 1), spans(v, false)[0].date)
        assertEquals(3L, cover(listOf(shot(1, noon, video = true), shot(2, noon), shot(3, noon, fav = true))).id)
    }

    @Test fun tarihCubugu() {
        val v = (0 until 60).map { shot(it.toLong(), noon.minusMonths(it.toLong())) }
        val flat = cells(v, Group.MONTH)
        val m = marks(flat)
        assertEquals(60, m.size); assertTrue(m.zipWithNext().all { (a, b) -> a.date > b.date && a.row < b.row && a.at < b.at })
        val y = yearLabels(m, .05f)
        assertEquals(listOf(2024, 2023, 2022, 2021, 2020, 2019), y.map { it.date.year })
        assertTrue(yearLabels(m, .3f).zipWithNext().all { (a, b) -> b.at - a.at >= .3f }); assertTrue(marks(emptyList()).isEmpty())
    }

    @Test fun yazidanBulunanlar() {
        val t = "Randevu: ali.veli@ornek.com.tr\nTel 0532 123 45 67 ya da +90 (212) 555 66 77\nhttps://ornek.com/a?b=1. www.site.org, toplam 1.250,00 TL 23.12.2026 12-05-2024 14:30"
        val f = finds(t)
        assertEquals(listOf("ali.veli@ornek.com.tr"), f.filter { it.first == Find.MAIL }.map { it.second })
        assertEquals(listOf("0532 123 45 67", "+90 (212) 555 66 77"), f.filter { it.first == Find.PHONE }.map { it.second })
        assertEquals(listOf("https://ornek.com/a?b=1", "www.site.org"), f.filter { it.first == Find.LINK }.map { it.second })
        assertTrue(finds("merhaba dünya. 1.234.567,89").isEmpty())
        assertEquals(Flag.RECEIPT, textFlags("MARKET A.Ş.\nEKMEK 12,50\nSÜT 34,90\nKDV 4,10\nTOPLAM 47,40") and Flag.RECEIPT)
        assertEquals(0, textFlags("Güzel bir gün"))
    }

    @Test fun hareketliFotograf() {
        assertEquals(12345, motionLength("""<rdf:Description GCamera:MicroVideo="1" GCamera:MicroVideoOffset="12345"/>"""))
        val a = """GCamera:MotionPhoto="1" <rdf:li><Container:Item Item:Semantic="Primary" Item:Length="0"/></rdf:li><rdf:li><Container:Item Item:Mime="video/mp4" Item:Semantic="MotionPhoto" Item:Length="777" Item:Padding="0"/></rdf:li>"""
        assertEquals(777, motionLength(a)); assertEquals(888, motionLength(a.replace("""Item:Semantic="MotionPhoto" Item:Length="777"""", """Item:Length="888" Item:Semantic="MotionPhoto"""")))
        assertEquals(0, motionLength(a.replace("""MotionPhoto="1"""", """MotionPhoto="0""""))); assertEquals(0, motionLength(""))
    }

    @Test fun nesneKesme() {
        val w = 100; val h = 100
        val p = FloatArray(w * h)
        fun box(l: Int, t: Int, r: Int, b: Int, v: Float = .95f) { for (y in t until b) for (x in l until r) p[y * w + x] = v }
        box(20, 30, 60, 70); box(80, 80, 95, 95)
        val k = cutOut(p, w, h, 40, 50)!!
        // Yalnız dokunulan parça gelir, öteki kutu gelmez.
        assertEquals(listOf(20, 30, 40, 40), listOf(k.l, k.t, k.w, k.h)); assertEquals(255, k.alpha[20 * 40 + 20].toInt() and 255)
        assertEquals("hemen yanına dokunmak da bulur", 20, cutOut(p, w, h, 17, 50)!!.l)
        assertNull(cutOut(p, w, h, 5, 5)); assertNull(cutOut(FloatArray(w * h) { 1f }, w, h, 50, 50)); assertNull(cutOut(FloatArray(w * h), w, h, 50, 50))
        p.fill(0f); box(50, 50, 52, 52); assertNull("leke nesne değildir", cutOut(p, w, h, 51, 51))
    }

    @Test fun otomatikDuzeltme() {
        fun grey(f: (Int) -> Int) = IntArray(1000) { val g = f(it).coerceIn(0, 255); 0xFF shl 24 or (g shl 16) or (g shl 8) or g }
        val dark = autoLook(grey { it / 12 }); assertTrue(dark.light > 5); assertTrue(dark.contrast > 5); assertTrue(dark.shadow > 0)
        assertTrue(autoLook(grey { 170 + it / 12 }).light < 0)
        val fine = autoLook(grey { it * 256 / 1000 }); assertTrue(kotlin.math.abs(fine.light) <= 6); assertTrue(fine.contrast <= 3)
        assertEquals(Look(), autoLook(IntArray(0)))
    }

    @Test fun icerikAramasi() {
        val s = shot(1, noon)
        val e = Seen(1, 0, "kopek|plaj", "Çıkış KAPISI 24B", "İzmir", Flag.TEXT or Flag.CODE)
        val x = Extra(things = setOf("kopek"), place = "İzmir", flags = e.flags, look = lookText("Annemin doğum günü") + e.look)
        fun h(q: String) = hits(parse(q, LocalDate.of(2026, 12, 23)), s, x, emptyMap())
        for (q in listOf("köpek", "dog", "beach", "izmir", "çıkış kapısı", "24b", "doğum", "köp", "qr", "belge", "köpek plaj")) assertTrue(q, h(q))
        for (q in listOf("kedi", "pisi", "selfie", "fiş")) assertFalse(q, h(q))
        assertNotNull(e.look)
    }

    @Test fun turler() {
        assertTrue(shot(1, noon, "IMG_1-düzenlenmiş.jpg").edited); assertTrue(shot(1, noon, "IMG_1-edited (2).jpg").edited); assertFalse(shot(1, noon, "credited.jpg").edited)
        assertTrue(shot(1, noon, "Screen_Recording_1.mp4", video = true).recording); assertFalse(shot(1, noon, "Screen_1.jpg").recording)
        val s = shot(1, noon).copy(taken = 5, filed = 9); assertEquals(9L, s.origin); assertEquals(5L, s.copy(filed = 0).origin)
    }
}
