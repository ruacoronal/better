package io.github.ruacoronal.better

import java.time.LocalDate
import java.time.temporal.ChronoUnit
import kotlin.math.asin
import kotlin.math.cos
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlin.math.sqrt

// Görüntüden çıkarılan bilgilerin Android'e bağlı olmayan bölümü; hepsi birim testinde çalışır.

/** `Seen.flags` bitleri. */
object Flag {
    const val TEXT = 1
    const val RECEIPT = 2
    const val CODE = 4
    const val SELFIE = 8
    const val MOTION = 16
    const val SLOW = 32
}

// ---- Nesneler ----

/** Tanıma modelinin İngilizce etiketleri ve Türkçeleri. Galeride işe yaramayan etiketler ("Toe", "Fun" gibi) alınmaz. */
private const val THINGS_RAW = """
Bonfire=Kamp ateşi;Comics=Çizgi roman;Iceberg=Buzdağı;Toy=Oyuncak;Statue=Heykel;Cheeseburger=Hamburger;Tractor=Traktör;Sled=Kızak;Aquarium=Akvaryum;Circus=Sirk;Beard=Sakal;Bridge=Köprü;Bird=Kuş;
Rafting=Rafting;Park=Park;Doll=Oyuncak bebek;Factory=Fabrika;Graduation=Mezuniyet;Porcelain=Porselen;Sunglasses=Güneş gözlüğü;Ferris wheel=Dönme dolap;Watercolor paint=Sulu boya;Cliff=Uçurum;
Badminton=Badminton;Safari=Safari;Bicycle=Bisiklet;Stadium=Stadyum;Boat=Tekne;Smile=Gülümseme;Surfboard=Sörf tahtası;Fast food=Hazır yemek;Sunset=Gün batımı;Hot dog=Sosisli;Bus=Otobüs;Sky=Gökyüzü;
Rock=Kaya;Dress=Elbise;Bear=Ayı;Tower=Kule;Person=İnsan;Swimwear=Mayo;Camping=Kamp;Playground=Oyun parkı;Bathroom=Banyo;Balloon=Balon;Concert=Konser;Construction=İnşaat;Reef=Resif;Picnic=Piknik;
Necklace=Kolye;Bracelet=Bileklik;Stairs=Merdiven;Computer=Bilgisayar;Chair=Sandalye;Poster=Afiş;Pier=İskele;Cave=Mağara;Tie=Kravat;Underwater=Su altı;Clown=Palyaço;Nightclub=Gece kulübü;
Cycling=Bisiklet sürme;Christmas=Noel;Church=Kilise;Clock=Saat;Cattle=Sığır;Jungle=Orman;Desk=Çalışma masası;Cuisine=Yemek;Cat=Kedi;Juice=Meyve suyu;Skyline=Şehir silueti;Stuffed toy=Peluş;
Cookie=Kurabiye;Tile=Fayans;Crochet=Tığ işi;Cola=Kola;Menu=Menü;Costume=Kostüm;Neon=Neon;Icicle=Buz sarkıtı;Dance=Dans;Dune=Kumul;Desert=Çöl;Dinosaur=Dinozor;Fire=Ateş;Bedroom=Yatak odası;
Couch=Kanepe;Whiteboard=Yazı tahtası;Hat=Şapka;Gelato=Dondurma;Jersey=Forma;Scarf=Atkı;Vacation=Tatil;Blackboard=Kara tahta;Monument=Anıt;Waterfowl=Su kuşu;Dalmatian=Dalmaçyalı;Speedboat=Sürat teknesi;
Coffee=Kahve;Soccer=Futbol;Food=Yemek;Fruit=Meyve;Presentation=Sunum;Swing=Salıncak;Forest=Orman;Flag=Bayrak;Jacket=Ceket;Pillow=Yastık;Glacier=Buzul;Gymnastics=Jimnastik;Flora=Bitki;Shell=Deniz kabuğu;
Ruins=Harabe;Backpacking=Doğa yürüyüşü;Horse=At;Crowd=Kalabalık;Curtain=Perde;Herd=Sürü;Insect=Böcek;Ice=Buz;Jewellery=Takı;Knitting=Örgü;Motorcycle=Motosiklet;Money=Para;Mosque=Cami;Tableware=Sofra;
Kayak=Kano;Receipt=Fiş;Lake=Göl;Lighthouse=Deniz feneri;Lego=Lego;Scuba diving=Dalış;Pool=Havuz;Musical instrument=Müzik aleti;Moon=Ay;Marriage=Düğün;Mobile phone=Telefon;Party=Parti;Nebula=Bulutsu;
Newspaper=Gazete;Piano=Piyano;Plant=Bitki;Passport=Pasaport;Penguin=Penguen;Palace=Saray;Paper=Kâğıt;Pizza=Pizza;Pet=Evcil hayvan;Skateboard=Kaykay;Surfing=Sörf;Rugby=Ragbi;River=Nehir;Rowing=Kürek;
Road=Yol;Running=Koşu;Room=Oda;Roof=Çatı;Star=Yıldız;Sports=Spor;Shoe=Ayakkabı;Space=Uzay;Swimming=Yüzme;School=Okul;Sushi=Suşi;Skiing=Kayak;Submarine=Denizaltı;Skyscraper=Gökdelen;Volcano=Yanardağ;
Television=Televizyon;Tattoo=Dövme;Train=Tren;Cup=Bardak;Vehicle=Araç;Handbag=El çantası;Event=Etkinlik;Wine=Şarap;Zoo=Hayvanat bahçesi;Monkey=Maymun;Fishing=Balık tutma;Heart=Kalp;Cappuccino=Kahve;
Bread=Ekmek;Sand=Kum;Soldier=Asker;Museum=Müze;Helicopter=Helikopter;Mountain=Dağ;Duck=Ördek;Turtle=Kaplumbağa;Crocodile=Timsah;Sneakers=Spor ayakkabı;Ring=Yüzük;Singer=Şarkıcı;Carnival=Karnaval;
Snowboarding=Snowboard;Rocket=Roket;Beach=Plaj;Rainbow=Gökkuşağı;Garden=Bahçe;Field=Tarla;Dog=Köpek;Flower=Çiçek;Cathedral=Katedral;Building=Bina;Airplane=Uçak;Bull=Boğa;Bench=Bank;Temple=Tapınak;
Butterfly=Kelebek;Marathon=Maraton;Kitchen=Mutfak;Castle=Kale;Aurora=Kuzey ışıkları;Racing=Yarış;Airliner=Uçak;Dam=Baraj;Groom=Damat;Vegetable=Sebze;Flowerpot=Saksı;Cake=Pasta;Fog=Sis;
Fireworks=Havai fişek;Farm=Çiftlik;Seal=Fok;Lightning=Şimşek;Van=Minibüs;Snorkeling=Şnorkel;Umbrella=Şemsiye;Sailboat=Yelkenli;Waterfall=Şelale;Animal=Hayvan;Lunch=Yemek;Baby=Bebek;Glasses=Gözlük;
Car=Araba;Aircraft=Uçak;Canyon=Kanyon;Meal=Yemek;Bride=Gelin;Pie=Turta;Bag=Çanta;Canoe=Kano;Barn=Ahır;Archery=Okçuluk;Child=Çocuk;Storm=Fırtına;Helmet=Kask
"""

/** İngilizce etiket → Türkçesi. */
val THINGS: Map<String, String> = THINGS_RAW.replace("\n", "").split(';').filter { '=' in it }.associate { it.substringBefore('=') to it.substringAfter('=') }

/** Aynı ada düşen etiketler ("Food", "Meal", "Lunch") tek öbektir; öbeğin anahtarı küçük harfli Türkçe addır. */
fun thingKey(label: String): String? = THINGS[label]?.let(::fold)
private val EN_OF: Map<String, String> = THINGS.entries.groupBy({ fold(it.value) }, { it.key }).mapValues { (_, v) -> v.minWith(compareBy({ BROAD.indexOf(it).let { i -> if (i < 0) 99 else i } }, { it.length }, { it })) }
private val TR_OF: Map<String, String> = THINGS.values.associateBy { fold(it) }
private val BROAD get() = listOf("Food", "Aircraft", "Forest", "Plant", "Coffee", "Skiing")
fun thingName(key: String, turkish: Boolean) = (if (turkish) TR_OF[key] else EN_OF[key]) ?: key

/** Kapak olarak gösterilmeye değmeyecek kadar genel öbekler; aranınca yine bulunur. */
val DULL = setOf("insan", "arac", "oda", "bina", "gokyuzu", "bitki", "kagit", "afis", "etkinlik", "sandalye", "fayans", "gulumseme", "kaya", "yol", "sakal", "bardak", "perde", "yastik", "sofra", "yildiz")

// ---- Yerler ----

class Place(val tr: String, val en: String, val lat: Double, val lon: Double)

private const val PLACES_RAW = """
Adana,37.00,35.32;Adıyaman,37.76,38.28;Afyonkarahisar,38.76,30.54;Ağrı,39.72,43.05;Aksaray,38.37,34.04;Amasya,40.65,35.83;Ankara,39.93,32.86;Antalya,36.89,30.71;Ardahan,41.11,42.70;Artvin,41.18,41.82;
Aydın,37.84,27.84;Balıkesir,39.65,27.88;Bartın,41.64,32.34;Batman,37.88,41.13;Bayburt,40.26,40.22;Bilecik,40.14,29.98;Bingöl,38.88,40.50;Bitlis,38.40,42.11;Bolu,40.74,31.61;Burdur,37.72,30.29;
Bursa,40.18,29.06;Çanakkale,40.15,26.41;Çankırı,40.60,33.61;Çorum,40.55,34.95;Denizli,37.78,29.09;Diyarbakır,37.91,40.23;Düzce,40.84,31.16;Edirne,41.68,26.56;Elazığ,38.68,39.22;Erzincan,39.75,39.49;
Erzurum,39.90,41.27;Eskişehir,39.78,30.52;Gaziantep,37.07,37.38;Giresun,40.91,38.39;Gümüşhane,40.46,39.48;Hakkâri,37.58,43.74;Hatay,36.20,36.16;Iğdır,39.92,44.04;Isparta,37.76,30.55;İstanbul=Istanbul,41.01,28.98;
İzmir=Izmir,38.42,27.14;Kahramanmaraş,37.58,36.93;Karabük,41.20,32.62;Karaman,37.18,33.22;Kars,40.60,43.10;Kastamonu,41.38,33.78;Kayseri,38.73,35.49;Kırıkkale,39.85,33.51;Kırklareli,41.73,27.22;Kırşehir,39.15,34.17;
Kilis,36.72,37.12;Kocaeli,40.77,29.94;Konya,37.87,32.48;Kütahya,39.42,29.98;Malatya,38.35,38.31;Manisa,38.61,27.43;Mardin,37.31,40.74;Mersin,36.80,34.63;Muğla,37.22,28.36;Muş,38.73,41.49;
Nevşehir,38.62,34.71;Niğde,37.97,34.68;Ordu,40.98,37.88;Osmaniye,37.07,36.25;Rize,41.02,40.52;Sakarya,40.77,30.40;Samsun,41.29,36.33;Siirt,37.93,41.94;Sinop,42.03,35.15;Sivas,39.75,37.02;
Şanlıurfa,37.16,38.79;Şırnak,37.52,42.46;Tekirdağ,40.98,27.51;Tokat,40.31,36.55;Trabzon,41.00,39.72;Tunceli,39.11,39.55;Uşak,38.68,29.41;Van,38.50,43.38;Yalova,40.65,29.27;Yozgat,39.82,34.81;Zonguldak,41.45,31.79;
Bodrum,37.03,27.43;Fethiye,36.62,29.12;Marmaris,36.85,28.27;Alanya,36.54,32.00;Kaş,36.20,29.64;Kuşadası,37.86,27.26;Çeşme,38.32,26.30;Ayvalık,39.32,26.69;Side,36.77,31.39;Göreme,38.64,34.83;Datça,36.73,27.69;
Lefkoşa=Nicosia,35.19,33.36;Girne=Kyrenia,35.34,33.32;Gazimağusa=Famagusta,35.12,33.94;Atina=Athens,37.98,23.73;Selanik=Thessaloniki,40.64,22.94;Rodos=Rhodes,36.43,28.22;Santorini,36.39,25.46;Girit=Crete,35.24,24.81;
Sofya=Sofia,42.70,23.32;Filibe=Plovdiv,42.15,24.75;Üsküp=Skopje,41.99,21.43;Belgrad=Belgrade,44.79,20.45;Saraybosna=Sarajevo,43.86,18.41;Mostar,43.34,17.81;Tiran=Tirana,41.33,19.82;Kotor,42.42,18.77;Dubrovnik,42.65,18.09;
Zagreb,45.81,15.98;Bükreş=Bucharest,44.43,26.10;Budapeşte=Budapest,47.50,19.04;Viyana=Vienna,48.21,16.37;Salzburg,47.81,13.06;Prag=Prague,50.08,14.44;Varşova=Warsaw,52.23,21.01;Krakov=Kraków,50.06,19.94;
Berlin,52.52,13.41;Hamburg,53.55,9.99;Münih=Munich,48.14,11.58;Frankfurt,50.11,8.68;Köln=Cologne,50.94,6.96;Stuttgart,48.78,9.18;Düsseldorf,51.23,6.78;Zürih=Zurich,47.37,8.54;Cenevre=Geneva,46.20,6.14;Bern,46.95,7.45;
Paris,48.86,2.35;Lyon,45.76,4.84;Marsilya=Marseille,43.30,5.37;Nice,43.70,7.27;Strazburg=Strasbourg,48.57,7.75;Brüksel=Brussels,50.85,4.35;Brugge=Bruges,51.21,3.22;Amsterdam,52.37,4.90;Rotterdam,51.92,4.48;
Londra=London,51.51,-0.13;Manchester,53.48,-2.24;Edinburgh,55.95,-3.19;Dublin,53.35,-6.26;Madrid,40.42,-3.70;Barselona=Barcelona,41.39,2.17;Sevilla=Seville,37.39,-5.99;Valencia,39.47,-0.38;Lizbon=Lisbon,38.72,-9.14;Porto,41.15,-8.61;
Roma=Rome,41.90,12.50;Milano=Milan,45.46,9.19;Venedik=Venice,45.44,12.32;Floransa=Florence,43.77,11.26;Napoli=Naples,40.85,14.27;Palermo,38.12,13.36;Valletta,35.90,14.51;
Kopenhag=Copenhagen,55.68,12.57;Stockholm,59.33,18.07;Oslo,59.91,10.75;Bergen,60.39,5.32;Helsinki,60.17,24.94;Reykjavik,64.15,-21.94;Riga,56.95,24.11;Vilnius,54.69,25.28;Tallinn,59.44,24.75;
Moskova=Moscow,55.76,37.62;Sankt Petersburg=Saint Petersburg,59.93,30.34;Kiev=Kyiv,50.45,30.52;Odessa=Odesa,46.48,30.73;Lviv,49.84,24.03;Kişinev=Chișinău,47.01,28.86;Tiflis=Tbilisi,41.72,44.79;Batum=Batumi,41.65,41.64;
Bakü=Baku,40.41,49.87;Gence=Ganja,40.68,46.36;Nahçıvan=Nakhchivan,39.21,45.41;Erivan=Yerevan,40.18,44.51;Tahran=Tehran,35.69,51.39;Tebriz=Tabriz,38.08,46.29;İsfahan=Isfahan,32.65,51.67;Bağdat=Baghdad,33.31,44.36;Erbil,36.19,44.01;
Şam=Damascus,33.51,36.29;Halep=Aleppo,36.20,37.13;Beyrut=Beirut,33.89,35.50;Kudüs=Jerusalem,31.77,35.21;Tel Aviv,32.09,34.78;Amman,31.95,35.93;Petra,30.33,35.44;Mekke=Mecca,21.39,39.86;Medine=Medina,24.47,39.61;Riyad=Riyadh,24.71,46.68;Cidde=Jeddah,21.49,39.19;
Doha,25.29,51.53;Dubai,25.20,55.27;Abu Dabi=Abu Dhabi,24.45,54.38;Kuveyt=Kuwait City,29.38,47.99;Manama,26.23,50.59;Maskat=Muscat,23.59,58.41;Kahire=Cairo,30.04,31.24;İskenderiye=Alexandria,31.20,29.92;Şarm El-Şeyh=Sharm El Sheikh,27.92,34.33;Hurgada=Hurghada,27.26,33.81;Luksor=Luxor,25.69,32.64;
Tunus=Tunis,36.81,10.18;Trablus=Tripoli,32.89,13.19;Cezayir=Algiers,36.74,3.09;Kazablanka=Casablanca,33.57,-7.59;Marakeş=Marrakesh,31.63,-7.99;Fas=Fez,34.03,-5.00;Lagos,6.52,3.38;Nairobi,-1.29,36.82;Zanzibar,-6.16,39.20;Cape Town,-33.92,18.42;Johannesburg,-26.20,28.05;
Taşkent=Tashkent,41.30,69.24;Semerkant=Samarkand,39.65,66.96;Buhara=Bukhara,39.77,64.42;Almatı=Almaty,43.24,76.89;Astana,51.17,71.43;Bişkek=Bishkek,42.87,74.59;Aşkabat=Ashgabat,37.95,58.38;Kabil=Kabul,34.56,69.21;
İslamabad=Islamabad,33.68,73.05;Karaçi=Karachi,24.86,67.01;Lahor=Lahore,31.55,74.34;Delhi,28.61,77.21;Agra,27.18,78.01;Mumbai,19.08,72.88;Goa,15.30,74.12;Bangalore,12.97,77.59;Katmandu=Kathmandu,27.72,85.32;Kolombo=Colombo,6.93,79.86;Maldivler=Maldives,4.18,73.51;
Bangkok,13.76,100.50;Phuket,7.88,98.39;Chiang Mai,18.79,98.98;Hanoi,21.03,105.85;Ho Chi Minh,10.82,106.63;Singapur=Singapore,1.35,103.82;Kuala Lumpur,3.14,101.69;Bali,-8.41,115.19;Cakarta=Jakarta,-6.21,106.85;Manila,14.60,120.98;
Hong Kong,22.32,114.17;Pekin=Beijing,39.90,116.41;Şanghay=Shanghai,31.23,121.47;Guangzhou,23.13,113.26;Taipei,25.03,121.57;Seul=Seoul,37.57,126.98;Busan,35.18,129.08;Tokyo,35.68,139.69;Osaka,34.69,135.50;Kyoto,35.01,135.77;
Sidney=Sydney,-33.87,151.21;Melbourne,-37.81,144.96;Auckland,-36.85,174.76;New York,40.71,-74.01;Boston,42.36,-71.06;Washington,38.91,-77.04;Chicago,41.88,-87.63;Miami,25.76,-80.19;Orlando,28.54,-81.38;Los Angeles,34.05,-118.24;San Francisco,37.77,-122.42;Las Vegas,36.17,-115.14;
San Diego,32.72,-117.16;Seattle,47.61,-122.33;Houston,29.76,-95.37;Dallas,32.78,-96.80;Denver,39.74,-104.99;Atlanta,33.75,-84.39;Honolulu,21.31,-157.86;Toronto,43.65,-79.38;Montreal,45.50,-73.57;Vancouver,49.28,-123.12;
Meksiko=Mexico City,19.43,-99.13;Cancun,21.16,-86.85;Havana,23.11,-82.37;Bogota,4.71,-74.07;Lima,-12.05,-77.04;Cusco,-13.53,-71.97;Santiago,-33.45,-70.67;Buenos Aires,-34.60,-58.38;Rio de Janeiro,-22.91,-43.17;Sao Paulo=São Paulo,-23.55,-46.63
"""

val PLACES: List<Place> = PLACES_RAW.replace("\n", "").split(';').map { l ->
    val p = l.split(',')
    Place(p[0].substringBefore('='), p[0].substringAfter('='), p[1].toDouble(), p[2].toDouble())
}
private val PLACE_BY = PLACES.associateBy { it.tr }

private fun km(a: Double, b: Double, c: Double, d: Double): Double {
    val r = Math.PI / 180
    val h = sin((c - a) * r / 2).pow(2) + cos(a * r) * cos(c * r) * sin((d - b) * r / 2).pow(2)
    return 12742 * asin(sqrt(h))
}

/** En yakın bilinen şehir; 120 km'den uzaksa yer bilinmiyor sayılır, uydurulmaz. */
fun placeOf(lat: Double, lon: Double): Place? {
    if (lat == 0.0 && lon == 0.0 || lat !in -90.0..90.0 || lon !in -180.0..180.0) return null
    return PLACES.minBy { km(lat, lon, it.lat, it.lon) }.takeIf { km(lat, lon, it.lat, it.lon) <= 120 }
}
fun placeName(key: String, turkish: Boolean) = if (turkish) key else PLACE_BY[key]?.en ?: key

// ---- Etkinlikler ----

/** Birkaç saat ya da birkaç gün süren, peş peşe çekilmiş öbek. */
class Happening(val from: LocalDate, val to: LocalDate, val shots: List<Shot>, val cover: Shot, val place: String)

/** `shots` yeniden eskiye sıralıdır. Bir günden uzun ara etkinliği bitirir; ekran görüntüleri sayılmaz. */
fun happenings(shots: List<Shot>, place: (Shot) -> String, least: Int = 8): List<Happening> {
    val v = shots.filter { !it.screenshot && !it.gif && (it.dir.startsWith("DCIM/") || place(it).isNotEmpty()) }
    val out = ArrayList<Happening>()
    var i = 0
    while (i < v.size) {
        var j = i
        while (j + 1 < v.size && v[j].taken - v[j + 1].taken <= 20 * 3_600_000L && ChronoUnit.DAYS.between(v[j + 1].day, v[i].day) < 21) j++
        if (j - i + 1 >= least) {
            val s = v.subList(i, j + 1).toList()
            val p = s.map(place).filter { it.isNotEmpty() }.groupingBy { it }.eachCount().maxByOrNull { it.value }?.key ?: ""
            out += Happening(s.last().day, s[0].day, s, cover(s), p)
        }
        i = j + 1
    }
    return out
}

/** Bir öbeği en iyi anlatan kare: favori, sonra yatay fotoğraf, sonra ortadaki. */
fun cover(v: List<Shot>): Shot {
    val mid = v.size / 2
    return v.withIndex().maxBy { (i, s) ->
        (if (s.fav) 1000.0 else 0.0) + (if (s.video) 0 else 200) + (if (s.screenshot || s.gif) -400 else 0) + (if (s.w >= s.h) 40 else 0) - kotlin.math.abs(i - mid) * 30.0 / v.size
    }.value
}

/** Aylar ve yıllar görünümünün satırları; `first` listedeki ilk öğenin sırasıdır. */
class Span(val date: LocalDate, val first: Int, val shots: List<Shot>)

fun spans(shots: List<Shot>, year: Boolean): List<Span> {
    val out = ArrayList<Span>()
    var i = 0
    while (i < shots.size) {
        val d = shots[i].day
        var j = i
        while (j + 1 < shots.size && shots[j + 1].day.let { it.year == d.year && (year || it.monthValue == d.monthValue) }) j++
        out += Span(d.withDayOfMonth(1).let { if (year) it.withMonth(1) else it }, i, shots.subList(i, j + 1))
        i = j + 1
    }
    return out
}

/** Sağdaki çubuğun işaretleri: her ayın ilk satırı ve oranı. */
class Mark2(val date: LocalDate, val row: Int, val at: Float)

fun marks(flat: List<Cell>): List<Mark2> {
    val out = ArrayList<Mark2>()
    var last = -1
    for ((i, c) in flat.withIndex()) {
        val d = when (c) { is Cell.Head -> c.date; is Cell.Item -> c.shot.day }
        val k = d.year * 12 + d.monthValue
        if (k != last) { out += Mark2(d.withDayOfMonth(1), i, i / flat.size.toFloat()); last = k }
    }
    return out
}

/** Çubukta üst üste binmeyecek yıl yazıları: aralarında en az `gap` oranı kalır. */
fun yearLabels(m: List<Mark2>, gap: Float): List<Mark2> {
    val out = ArrayList<Mark2>()
    for ((i, x) in m.withIndex()) {
        if (i > 0 && m[i - 1].date.year == x.date.year) continue
        if (out.isEmpty() || x.at - out.last().at >= gap) out += x
    }
    return out
}

// ---- Yazı ----

private val RECEIPT_WORDS = listOf("kdv", "toplam", "fis no", "tutar", "nakit", "kredi karti", "fatura", "vkn", "total", "subtotal", "tax", "vat", "invoice", "receipt", "change due")

/** Tanınan yazıdan "metin" ve "fiş" işaretleri. */
fun textFlags(words: String): Int {
    val f = " " + fold(words).replace(Regex("\\s+"), " ")
    val money = Regex("""\d+[.,]\d{2}(?!\d)""").findAll(f).count()
    val hits = RECEIPT_WORDS.count { f.contains(" $it") }
    return (if (words.count { it.isLetter() } >= 40) Flag.TEXT else 0) or (if (hits >= 2 && money >= 2) Flag.RECEIPT else 0)
}

enum class Find { LINK, MAIL, PHONE }

/** Yazının içindeki bağlantı, e-posta ve telefonlar; yazıldıkları sırayla ve bir kez. */
fun finds(t: String): List<Pair<Find, String>> {
    val out = LinkedHashMap<String, Triple<Int, Find, String>>()
    val mail = Regex("""[\w.+-]+@[\w-]+(?:\.[\w-]+)+""")
    val used = ArrayList<IntRange>()
    for (m in mail.findAll(t)) { out[m.value] = Triple(m.range.first, Find.MAIL, m.value); used += m.range }
    fun free(r: IntRange) = used.none { r.first <= it.last && it.first <= r.last }
    for (m in Regex("""(?i)\b(?:https?://|www\.)[^\s<>"']+|\b[a-z0-9-]+(?:\.[a-z0-9-]+)*\.(?:com|net|org|edu|gov|io|co|tr|de|uk|eu|app|dev|info)(?:/[^\s<>"']*)?\b""").findAll(t))
        if (free(m.range)) { val v = m.value.trimEnd('.', ',', ')', ';', ':'); out[v] = Triple(m.range.first, Find.LINK, v); used += m.range }
    for (m in Regex("""(?<![\w.,/-])\+?\(?\d[\d ()-]{7,17}\d(?![\w/-]|[.,]\d)""").findAll(t)) {
        val n = m.value.count { it.isDigit() }
        if (free(m.range) && n in 10..14 && !Regex("""\d{1,2}-\d{1,2}-\d{4}.*""").matches(m.value)) out[m.value] = Triple(m.range.first, Find.PHONE, m.value.trim())
    }
    return out.values.sortedBy { it.first }.map { it.second to it.third }
}

// ---- Hareketli fotoğraf ----

/** Hareketli fotoğrafın sonundaki videonun boyu, bayt; yoksa 0. Google'ın iki yazım biçimini de tanır. */
fun motionLength(xmp: String): Long {
    Regex("""MicroVideoOffset(?:="|>)(\d+)""").find(xmp)?.let { return it.groupValues[1].toLongOrNull() ?: 0 }
    if (!Regex("""MotionPhoto(?:="|>)1""").containsMatchIn(xmp)) return 0
    // Öğelerin sırası ve özniteliklerin sırası değişebilir; "MotionPhoto" öğesinin kendi etiketi içindeki boy alınır.
    for (m in Regex("""<(?:Container:Item|rdf:li)\b[^>]*>""").findAll(xmp)) {
        val s = m.value
        if (Regex("""Semantic="MotionPhoto"""").containsMatchIn(s)) return Regex("""Length="(\d+)"""").find(s)?.groupValues?.get(1)?.toLongOrNull() ?: 0
    }
    return 0
}

// ---- Nesne kesme ----

/** Kesilen nesne: `alpha` (0..255) yalnızca `l,t,w,h` alanını kaplar. */
class Cut(val l: Int, val t: Int, val w: Int, val h: Int, val alpha: ByteArray)

/**
 * Modelin olasılıklarından yumuşak kenarlı bir maske çıkarır. Yalnız dokunulan parçaya bağlı bölge alınır; kopuk lekeler atılır.
 * Dokunulan yerde nesne yoksa en yakın (kısa kenarın %8'i içindeki) parça denenir, o da yoksa null.
 */
fun cutOut(p: FloatArray, w: Int, h: Int, tx: Int, ty: Int): Cut? {
    val low = 0.35f
    val high = 0.65f
    fun on(i: Int) = p[i] >= low
    var seed = -1
    val reach = max(2, min(w, h) * 8 / 100)
    var best = Int.MAX_VALUE
    for (y in max(0, ty - reach)..min(h - 1, ty + reach)) for (x in max(0, tx - reach)..min(w - 1, tx + reach)) {
        val d = (x - tx) * (x - tx) + (y - ty) * (y - ty)
        if (d < best && p[y * w + x] >= high) { best = d; seed = y * w + x }
    }
    if (seed < 0) return null
    val got = BooleanArray(w * h)
    val q = IntArray(w * h)
    var a = 0
    var b = 1
    q[0] = seed; got[seed] = true
    var l = w; var t = h; var r = 0; var e = 0
    while (a < b) {
        val i = q[a++]
        val x = i % w
        val y = i / w
        l = min(l, x); r = max(r, x); t = min(t, y); e = max(e, y)
        if (x > 0 && !got[i - 1] && on(i - 1)) { got[i - 1] = true; q[b++] = i - 1 }
        if (x < w - 1 && !got[i + 1] && on(i + 1)) { got[i + 1] = true; q[b++] = i + 1 }
        if (y > 0 && !got[i - w] && on(i - w)) { got[i - w] = true; q[b++] = i - w }
        if (y < h - 1 && !got[i + w] && on(i + w)) { got[i + w] = true; q[b++] = i + w }
    }
    // Birkaç piksellik leke nesne değildir; bütün kareyi kaplayan sonuç da arka planı ayıramamış demektir.
    if (b < w * h / 1500 || b > w * h * 97L / 100) return null
    val cw = r - l + 1
    val ch = e - t + 1
    val m = ByteArray(cw * ch)
    for (y in 0 until ch) for (x in 0 until cw) {
        val i = (y + t) * w + x + l
        if (got[i]) m[y * cw + x] = (((p[i] - low) / (high - low)).coerceIn(0f, 1f).let { it * it * (3 - 2 * it) } * 255).roundToInt().toByte()
    }
    return Cut(l, t, cw, ch, m)
}

/** Kendiliğinden düzeltme: ışık dağılımına bakıp ölçülü bir ayar önerir. */
fun autoLook(px: IntArray): Look {
    if (px.isEmpty()) return Look()
    val n = IntArray(256)
    var sat = 0.0
    var red = 0.0
    var blue = 0.0
    for (c in px) {
        val r = c shr 16 and 255; val g = c shr 8 and 255; val b = c and 255
        n[(r * 54 + g * 183 + b * 19) shr 8]++
        val hi = max(r, max(g, b))
        if (hi > 0) sat += (hi - min(r, min(g, b))) / hi.toDouble()
        red += r; blue += b
    }
    fun at(q: Double): Int { var s = 0; for (i in 0..255) { s += n[i]; if (s >= px.size * q) return i }; return 255 }
    val lo = at(.01); val mid = at(.5); val hi = at(.99)
    // Bilerek karanlık (gece) ya da aydınlık (kar) kareler bütünüyle orta tona çekilmez.
    val light = ((112 - mid) * .28f).coerceIn(-14f, 24f)
    val contrast = ((200 - (hi - lo)) * .2f).coerceIn(0f, 22f)
    val shadow = if (at(.25) < 45) ((45 - at(.25)) * .8f).coerceAtMost(28f) else 0f
    val high = if (at(.9) > 225) -((at(.9) - 225) * .9f).coerceAtMost(26f) else 0f
    val vib = ((.42 - sat / px.size) * 60).coerceIn(0.0, 22.0)
    val cast = (blue - red) / px.size
    val warm = if (kotlin.math.abs(cast) > 14) (cast * .22).coerceIn(-10.0, 10.0) else 0.0
    return Look(light = light.roundToInt(), contrast = contrast.roundToInt(), high = high.roundToInt(), shadow = shadow.roundToInt(), vib = vib.roundToInt(), warm = warm.roundToInt())
}
